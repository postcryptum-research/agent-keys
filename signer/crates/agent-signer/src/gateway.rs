//! Transfers at Circle's Gateway under the mandate (docs/CIRCLE.md, "Gateway").
//!
//! Gateway keeps a balance of the account in its wallet on each chain. A
//! transfer is a burn intent: Circle asks the account once, by ERC-1271,
//! when the transfer is requested at Circle's API, then signs an attestation
//! that the minter on the destination chain takes, and later burns on the
//! source with its own key without asking the account again. Under the
//! mandate the agent first registers the intent with the policy
//! (`orderRegister` at the venue's `GatewayIntentDecoder`): the decoder holds
//! it to a route of the owner's, the policy charges its value and its fee cap
//! and vouches for exactly its digest until its `vouchUntil`.
//!
//! `gateway deposit` puts a route's token into the wallet; `gateway
//! transfer` registers an intent, signs it and asks Circle's API for the
//! attestation; `gateway mint` takes the attestation to the minter as the
//! agent's operation on the destination; `gateway balance` and `gateway
//! status` read.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use alloy::primitives::{keccak256, Address, Bytes, B256, U256};
use alloy::providers::Provider;
use alloy::sol_types::SolCall;
use alloy::transports::http::reqwest;
use anyhow::{bail, Context, Result};
use rand_core::{OsRng, RngCore};
use serde_json::{json, Value};

use crate::abi::{IErc20Allowance, IErc20Symbol, IGatewayMinter, IGatewayWallet, IVenueDecoder};
use crate::agent::{VenueEntry, VenueKind};
use crate::chain::{Session, VenueOnChain};
use crate::kernel;
use owner_core::review::RENEWS;

/// Circle's Gateway API on the test networks. It takes no key.
pub const TESTNET_API: &str = "https://gateway-api-testnet.circle.com";
/// The most of one answer of Circle's API that is read.
const API_BODY_CAP: usize = 256 * 1024;
/// One attestation, and a set of them (Gateway's `Attestations.sol`).
const ATTESTATION_MAGIC: [u8; 4] = [0xff, 0x6f, 0xb3, 0x34];
const ATTESTATION_SET_MAGIC: [u8; 4] = [0x1e, 0x12, 0xdb, 0x71];
/// The transfer spec's byte encoding (`TransferSpec.sol`).
const TRANSFER_SPEC_MAGIC: [u8; 4] = [0xca, 0x85, 0xde, 0xf7];
/// The spec's bytes with no `hookData`: the magic, three four-byte words, ten words, the hook data's length.
const SPEC_LENGTH: usize = 340;
/// `deposit(address,uint256)` of the wallet.
const DEPOSIT: [u8; 4] = [0x47, 0xe7, 0xef, 0x24];
/// No transfer is vouched for closer than this to the end of its budget
/// period: Circle may read the chain up to five minutes late, and its
/// attestation lives about ten, so the mint stays in the period it is charged in.
const PERIOD_MARGIN_SECS: u64 = 900;
/// The least a transfer is vouched for, after the period's margin.
const LEAST_VOUCH_SECS: u64 = 60;
/// `maxBlockHeight` is Circle's least, the source's head plus the wallet's
/// withdrawal delay, and one fiftieth of that delay more: the API wants it
/// that far ahead, and a nearer end narrows the time in which Circle may burn.
const HEIGHT_MARGIN_DIVISOR: u64 = 50;
/// A request Circle refuses for its signature is asked again this often while
/// the account vouches: Circle reads a block up to five minutes old.
const RETRY_EVERY: Duration = Duration::from_secs(15);
/// ... and for at most this long.
const RETRY_FOR: Duration = Duration::from_secs(360);

/// A burn intent of the account, with the decoder's own `vouchUntil`
/// (`GatewayIntentDecoder.Intent`). The depositor and the signer are both the
/// account; `hookData` is always empty.
pub struct Intent {
    pub max_block_height: U256,
    pub max_fee: U256,
    pub source_domain: u32,
    pub destination_domain: u32,
    pub source_contract: Address,
    pub destination_contract: Address,
    pub source_token: Address,
    pub destination_token: Address,
    pub account: Address,
    pub recipient: Address,
    pub caller: Address,
    pub value: U256,
    pub salt: B256,
    pub vouch_until: u64,
}

fn word(a: Address) -> B256 {
    B256::left_padding_from(a.as_slice())
}

impl Intent {
    /// The eight addresses of the spec, in its order.
    fn addresses(&self) -> [Address; 8] {
        [
            self.source_contract,
            self.destination_contract,
            self.source_token,
            self.destination_token,
            self.account,
            self.recipient,
            self.account,
            self.caller,
        ]
    }

    /// What the policy registers: `abi.encode(GatewayIntentDecoder.Intent)`, sixteen words.
    pub fn encode(&self) -> Bytes {
        let mut out = Vec::with_capacity(16 * 32);
        out.extend_from_slice(&self.max_block_height.to_be_bytes::<32>());
        out.extend_from_slice(&self.max_fee.to_be_bytes::<32>());
        for n in [1u32, self.source_domain, self.destination_domain] {
            out.extend_from_slice(&U256::from(n).to_be_bytes::<32>());
        }
        for a in self.addresses() {
            out.extend_from_slice(word(a).as_slice());
        }
        out.extend_from_slice(&self.value.to_be_bytes::<32>());
        out.extend_from_slice(self.salt.as_slice());
        out.extend_from_slice(&U256::from(self.vouch_until).to_be_bytes::<32>());
        out.into()
    }

    /// The spec's byte encoding: what Circle's attestation carries, and
    /// whose `keccak256` is the transfer spec hash the wallet and the minter
    /// record.
    pub fn spec_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(SPEC_LENGTH);
        out.extend_from_slice(&TRANSFER_SPEC_MAGIC);
        for n in [1u32, self.source_domain, self.destination_domain] {
            out.extend_from_slice(&n.to_be_bytes());
        }
        for a in self.addresses() {
            out.extend_from_slice(word(a).as_slice());
        }
        out.extend_from_slice(&self.value.to_be_bytes::<32>());
        out.extend_from_slice(self.salt.as_slice());
        out.extend_from_slice(&0u32.to_be_bytes());
        out
    }

    /// The burn intent as Circle's API takes it: numbers of 256 bits as
    /// decimal strings, addresses as left-padded words, `hookData` empty.
    pub fn json(&self) -> Value {
        let [source_contract, destination_contract, source_token, destination_token, depositor, recipient, signer, caller] =
            self.addresses().map(|a| word(a).to_string());
        json!({
            "maxBlockHeight": self.max_block_height.to_string(),
            "maxFee": self.max_fee.to_string(),
            "spec": {
                "version": 1,
                "sourceDomain": self.source_domain,
                "destinationDomain": self.destination_domain,
                "sourceContract": source_contract,
                "destinationContract": destination_contract,
                "sourceToken": source_token,
                "destinationToken": destination_token,
                "sourceDepositor": depositor,
                "destinationRecipient": recipient,
                "sourceSigner": signer,
                "destinationCaller": caller,
                "value": self.value.to_string(),
                "salt": self.salt.to_string(),
                "hookData": "0x",
            },
        })
    }
}

/// The destination's `maxBlockHeight` and the spec of one attestation of
/// Circle's (`Attestations.sol`): magic, the height, the spec's length, the
/// spec. A set of attestations is refused: a transfer here is one intent.
pub fn attested_spec(attestation: &[u8]) -> Result<(U256, &[u8])> {
    let magic = attestation.get(..4).context("the attestation is shorter than its magic")?;
    if magic == ATTESTATION_SET_MAGIC {
        bail!("Circle answered with a set of attestations for one transfer");
    }
    if magic != ATTESTATION_MAGIC {
        bail!("the attestation's magic 0x{} is not Gateway's", hex::encode(magic));
    }
    let height = U256::from_be_slice(attestation.get(4..36).context("the attestation ends before its block height")?);
    let length: [u8; 4] = attestation.get(36..40).context("the attestation ends before its spec's length")?.try_into()?;
    let spec = attestation.get(40..).unwrap_or_default();
    if usize::try_from(u32::from_be_bytes(length))? != spec.len() {
        bail!("the attestation's spec is not as long as the attestation says");
    }
    if spec.len() < SPEC_LENGTH || spec.get(..4) != Some(&TRANSFER_SPEC_MAGIC[..]) {
        bail!("the attestation does not carry a transfer spec of Gateway's");
    }
    Ok((height, spec))
}

/// A word of the spec's byte encoding, from its offset (`TransferSpec.sol`).
fn spec_word(spec: &[u8], at: usize) -> Result<B256> {
    let end = at.checked_add(32).context("a word past the spec")?;
    Ok(B256::from_slice(spec.get(at..end).context("the spec ends before a word it must have")?))
}

fn spec_address(spec: &[u8], at: usize) -> Result<Address> {
    let w = spec_word(spec, at)?;
    if w[..12].iter().any(|b| *b != 0) {
        bail!("an address of the spec has bits above its 160");
    }
    Ok(Address::from_slice(&w[12..]))
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What `gateway transfer` is asked for.
pub struct TransferAsked {
    pub decoder: Option<Address>,
    pub token: Option<Address>,
    pub to_domain: u32,
    pub to: Option<Address>,
    pub amount: U256,
    pub max_fee: Option<U256>,
    pub vouch_for: u32,
    pub dry_run: bool,
    pub sponsored: bool,
}

/// The HTTP client for Circle's API, and for the paid request of `x402 fetch`: no redirect is
/// followed, and each request ends after `timeout`.
pub fn client(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder().timeout(timeout).redirect(reqwest::redirect::Policy::none()).build().context("building the HTTP client")
}

/// One request to Circle's API: its status and its body, cut at the cap.
async fn ask(http: &reqwest::Client, api: &str, path: &str, body: Option<&Value>) -> Result<(u16, String)> {
    let url = format!("{}{path}", api.trim_end_matches('/'));
    let req = match body {
        Some(b) => http.post(&url).json(b),
        None => http.get(&url),
    };
    let resp = req.send().await.with_context(|| format!("asking Circle's Gateway API at {url}"))?;
    let status = resp.status().as_u16();
    let (text, cut) = crate::x402::body(resp, Some(API_BODY_CAP)).await?;
    if cut {
        bail!("Circle's Gateway API answered {path} with more than {API_BODY_CAP} bytes: not read");
    }
    Ok((status, text))
}

/// A short form of an answer for an error: its first characters.
fn said(text: &str) -> String {
    text.chars().take(400).collect()
}

impl Session {
    /// The config's Gateway venue: the named one, or the only venue.
    fn gateway_venue(&self, decoder: Option<Address>) -> Result<(&VenueEntry, &VenueOnChain)> {
        let (v, on) = self.venue(decoder)?;
        if v.kind != VenueKind::Gateway {
            bail!("the venue {} is not one of Circle's Gateway (kind `gateway`)", v.decoder);
        }
        Ok((v, on))
    }

    /// Deposit `amount` of a route's token into Circle's Gateway wallet: one
    /// operation of two calls, the deposit's registration with the policy and
    /// `deposit(token, amount)` at the wallet, which the decoder admits only
    /// where the owner allows deposits. Nothing is charged: the funds stay
    /// the account's, in Circle's wallet, and the owner's allowance to the
    /// wallet bounds what can go there.
    pub async fn gateway_deposit(&self, decoder: Option<Address>, token: Option<Address>, amount: U256, sponsored: bool) -> Result<Value> {
        let (v, on) = self.gateway_venue(decoder)?;
        if !v.deposits {
            bail!("the owner allows no deposits under this mandate (`deposits` of the venue {}): the owner deposits with a root operation", v.decoder);
        }
        let tokens = v.sold_tokens();
        let token = match token {
            Some(t) if tokens.contains(&t) => t,
            Some(t) => bail!("{t} is no route's token under this mandate"),
            None if tokens.len() == 1 => tokens[0],
            None => bail!("the mandate's routes spend several tokens: name one with --token"),
        };
        if amount.is_zero() {
            bail!("a deposit of nothing");
        }
        let data: Bytes = [&DEPOSIT[..], word(token).as_slice(), &amount.to_be_bytes::<32>()].concat().into();
        let config = v.config()?;
        let d = IVenueDecoder::new(v.decoder, self.provider.clone());
        d.judge(self.account, config.clone(), data.clone())
            .call()
            .await
            .with_context(|| format!("the venue's decoder {} refuses this deposit", v.decoder))?;
        let erc20 = IErc20Allowance::new(token, self.provider.clone());
        let allowed = erc20.allowance(self.account, on.place).call().await.context("reading the allowance to the wallet")?;
        if allowed < amount {
            bail!(
                "the account lets Circle's Gateway wallet {} take {allowed} of {token}, less than this deposit: the owner gives the allowance with the mandate and renews it with `permission allowance`",
                on.place
            );
        }
        let balance = erc20.balanceOf(self.account).call().await.context("reading the account's balance")?;
        if balance < amount {
            bail!("the account holds {balance} of {token}, less than this deposit");
        }
        let policy = self.installed_policy().await?;
        // the registration, then the deposit it admits: two legs of one operation
        let batch = vec![(policy, U256::ZERO, kernel::order_register_calldata(v.decoder, &config, &data)), (on.place, U256::ZERO, data)];
        let inc = self.send_batch(batch, false, sponsored, None).await?;
        let counted = match self.dep.chain_id {
            5_042_002 => "Circle counts a deposit on Arc testnet after about one block (half a second)",
            84_532 | 11_155_111 => "Circle counts a deposit here once Ethereum has finalized it: about 65 Ethereum blocks, 13 to 19 minutes",
            _ => "Circle counts a deposit once the chain has finalized it",
        };
        Ok(json!({
            "tx": inc.tx.to_string(),
            "block": inc.block,
            "wallet": on.place.to_string(),
            "token": token.to_string(),
            "deposited": amount.to_string(),
            "counted": counted,
        }))
    }

    /// A transfer at Gateway along one of the mandate's routes: the intent
    /// built here, held to the route before anything is signed, asked of the
    /// decoder, registered (charged its value and fee cap), signed by the
    /// account, and sent to Circle's API, whose attestation must carry
    /// exactly the registered spec. With `dry_run`, nothing is registered,
    /// signed or sent: the request is printed with its signature to come.
    pub async fn gateway_transfer(&self, http: &reqwest::Client, api: &str, a: &TransferAsked) -> Result<Value> {
        let (v, on) = self.gateway_venue(a.decoder)?;
        let routes = v.gateway_routes()?;
        let to = a.to.unwrap_or(self.account);
        let there: Vec<_> = routes.iter().filter(|r| r.destination_domain == a.to_domain && a.token.is_none_or(|t| r.source_token == t)).collect();
        if there.is_empty() {
            bail!("no route of this mandate goes to Circle's domain {}{}", a.to_domain, a.token.map(|t| format!(" in {t}")).unwrap_or_default());
        }
        let route = there.iter().find(|r| (if r.recipient.is_zero() { self.account } else { r.recipient }) == to).with_context(|| {
            format!(
                "no route of this mandate to domain {} pays {to}: each route pays the account itself or the one recipient the owner named for it. Nothing was signed",
                a.to_domain
            )
        })?;
        if a.token.is_none() && there.iter().any(|r| r.source_token != route.source_token) {
            bail!("routes to domain {} spend several tokens: name one with --token", a.to_domain);
        }
        if a.amount.is_zero() {
            bail!("a transfer of nothing");
        }
        if a.vouch_for == 0 || a.vouch_for > v.max_life {
            bail!("--vouch-for {} s: under this mandate the account vouches for a transfer at most {} s (`maxLife`)", a.vouch_for, v.max_life);
        }

        // Until when the account vouches: within the venue's life, and ending
        // a margin before the budget period does, so that the mint, which may
        // come later, falls in the period the transfer is charged in
        let now = self.chain_time().await?;
        let mut until = now.checked_add(u64::from(a.vouch_for)).context("vouchUntil does not fit a timestamp")?;
        if let Some(next) = self.period_next().await? {
            let last = next.saturating_sub(1).saturating_sub(PERIOD_MARGIN_SECS);
            if last < now.saturating_add(LEAST_VOUCH_SECS) {
                bail!(
                    "this budget period ends in {} s, and a transfer ends {PERIOD_MARGIN_SECS} s before the period it is charged in: ask after the renewal",
                    next.saturating_sub(now)
                );
            }
            if until > last {
                until = last;
                eprintln!("vouch:          {} s, to {PERIOD_MARGIN_SECS} s before this budget period ends, not the {} s asked for", until.saturating_sub(now), a.vouch_for);
            }
        }

        // Circle's least block height: the source's head and the wallet's withdrawal delay
        let wallet = IGatewayWallet::new(on.place, self.provider.clone());
        let delay = u64::try_from(wallet.withdrawalDelay().call().await.context("reading the wallet's withdrawalDelay()")?)
            .context("the wallet's withdrawal delay does not fit 64 bits")?;
        let head = self.provider.get_block_number().await?;
        let height = head
            .checked_add(delay)
            .and_then(|h| h.checked_add(delay.checked_div(HEIGHT_MARGIN_DIVISOR)?))
            .context("the intent's block height does not fit 64 bits")?;
        let mut salt = [0u8; 32];
        OsRng.fill_bytes(&mut salt);
        let mut intent = Intent {
            max_block_height: U256::from(height),
            max_fee: U256::ZERO,
            source_domain: wallet.domain().call().await.context("reading the wallet's domain()")?,
            destination_domain: route.destination_domain,
            source_contract: on.place,
            destination_contract: route.destination_contract,
            source_token: route.source_token,
            destination_token: route.destination_token,
            account: self.account,
            recipient: to,
            caller: Address::ZERO,
            value: a.amount,
            salt: B256::from(salt),
            vouch_until: until,
        };
        // Circle's fee: the one given, or the one Circle's estimate fills in; within the route's cap
        intent.max_fee = match a.max_fee {
            Some(fee) => fee,
            None => self.estimated_fee(http, api, &intent).await?,
        };
        if intent.max_fee > route.max_fee {
            bail!(
                "a fee cap of {} is above the {} this route allows Circle: nothing was signed{}",
                intent.max_fee,
                route.max_fee,
                if a.max_fee.is_none() { " (the fee is Circle's estimate; --max-fee sets one)" } else { "" }
            );
        }
        let charged = intent.value.checked_add(intent.max_fee).context("the amount and the fee cap overflow")?;

        // The decoder's word, the digest Circle will ask about: a refusal costs nothing
        let order = intent.encode();
        let config = v.config()?;
        let d = IVenueDecoder::new(v.decoder, self.provider.clone());
        let judged = d
            .judge(self.account, config.clone(), order.clone())
            .call()
            .await
            .with_context(|| format!("the venue's decoder {} refuses this transfer under the owner's routes", v.decoder))?;
        let digest = judged.digest;
        let spec = intent.spec_bytes();
        let spec_hash = keccak256(&spec);
        eprintln!(
            "transfer:       {} of {} to {to} at domain {}, Circle's fee at most {}, vouched for until {until}",
            intent.value, intent.source_token, intent.destination_domain, intent.max_fee
        );
        let available = wallet.availableBalance(intent.source_token, self.account).call().await.context("reading the account's balance in the wallet")?;
        if available < charged {
            bail!("the account's balance in Circle's Gateway wallet is {available} of {}, less than the transfer and its fee cap ({charged}): `gateway deposit` first", intent.source_token);
        }

        let mut request = json!([{ "burnIntent": intent.json(), "signature": "", "contractSigner": true }]);
        let mut out = json!({
            "transferSpecHash": spec_hash.to_string(),
            "digest": digest.to_string(),
            "charged": charged.to_string(),
            "token": intent.source_token.to_string(),
            "order": order.to_string(),
        });
        if a.dry_run {
            request[0]["signature"] = json!("<the account's 70-byte signature, made after the registration>");
            out["request"] = request;
            out["sent"] = json!(false);
            return Ok(out);
        }

        // Sign first: a signer that fails has charged nothing. Then register, and ask the account as Circle will
        let policy = self.installed_policy().await?;
        let signature = self.sign_for_account(digest).await?;
        let inc = self
            .send_op(policy, U256::ZERO, kernel::order_register_calldata(v.decoder, &config, &order), false, a.sponsored, None)
            .await?;
        eprintln!("registered:     tx {} (block {}): {charged} of {} charged to the budget", inc.tx, inc.block, intent.source_token);
        out["registeredIn"] = json!(inc.tx.to_string());
        let booked = format!(
            "the transfer is registered (tx {}) and {charged} of {} is charged to the budget ({RENEWS})",
            inc.tx, intent.source_token
        );
        if let Some(magic) = self.refused_by_account(digest, &signature).await? {
            bail!("the account does not vouch for the transfer (isValidSignature = {magic}): {booked}; nothing was sent to Circle");
        }
        request[0]["signature"] = json!(signature.to_string());
        // The result is printed only on success. A failure from here on says what the registered
        // transfer is checked with and sent again with, so that no second one is registered and
        // charged (#603): its order bytes, its spec hash and the request as signed
        let kept = format!(
            "A second `gateway transfer` would register a second transfer, charged again. This one is the request below, which can be \
             put to Circle's `/v1/transfer` again as it is: one spec hash is minted once at most (`gateway mint --spec-hash`), and \
             `order vouch --order` says whether the account still vouches for it.\n\
             order:            {order}\ntransferSpecHash: {spec_hash}\nrequest:          {request}"
        );
        // An answer that does not say whether Circle took the transfer: none, one cut short, a
        // front end's, or a success that cannot be read. Only Circle's own refusal is "not delivered"
        let unknown = |what: String| format!("booked, and whether Circle took the transfer is not known: {what}. {booked}. {kept}");

        // #834: what was read since the registration is held against the chain before Circle is given the signature
        self.decision.before_handover().await.with_context(|| format!("{booked}; nothing was sent to Circle. {kept}"))?;
        // Circle reads a block up to five minutes old: a refusal of the signature is asked again while the account vouches
        let started = std::time::Instant::now();
        let (status, text) = loop {
            let (status, text) = ask(http, api, "/v1/transfer", Some(&request)).await.with_context(|| unknown("the request had no answer that could be read".into()))?;
            let again = status == 400
                && text.to_ascii_lowercase().contains("signature")
                && started.elapsed().saturating_add(RETRY_EVERY) < RETRY_FOR
                && unix_now().saturating_add(RETRY_EVERY.as_secs()) < until;
            if !again {
                break (status, text);
            }
            eprintln!("circle:         {status}, the signature not yet seen; asking again in {} s", RETRY_EVERY.as_secs());
            tokio::time::sleep(RETRY_EVERY).await;
        };
        if (400..500).contains(&status) {
            bail!("booked, not delivered: Circle answered {status}: {}. {booked}. {kept}", said(&text));
        }
        if !(200..300).contains(&status) {
            bail!("{}", unknown(format!("the answer was {status}: {}", said(&text))));
        }
        let answer: Value = serde_json::from_str(&text).with_context(|| unknown(format!("Circle answered {status} with what is not JSON: {}", said(&text))))?;
        let field = |name: &str| -> Result<String> {
            answer[name].as_str().map(str::to_owned).with_context(|| unknown(format!("Circle answered {status} without `{name}`")))
        };
        let attestation = Bytes::from(hex::decode(field("attestation")?.trim_start_matches("0x")).context("the attestation is not hex")?);
        let operator = field("signature")?;
        let (dest_height, attested) = attested_spec(&attestation).with_context(|| format!("not minted: {booked}"))?;
        // The minter mints what the attestation says: it must be the transfer the account vouched for
        if attested != spec.as_slice() {
            bail!(
                "Circle's attestation is of another transfer (spec {}) than the one the account vouched for (spec {spec_hash}): refused, not minted. {booked}",
                keccak256(attested)
            );
        }
        out["transferId"] = answer["transferId"].clone();
        out["attestation"] = json!(attestation.to_string());
        out["signature"] = json!(operator);
        out["attestationMaxBlockHeight"] = json!(dest_height.to_string());
        out["expirationBlock"] = answer["expirationBlock"].clone();
        out["fees"] = answer["fees"].clone();
        out["intent"] = intent.json();
        Ok(out)
    }

    /// Circle's fee for `intent` from `/v1/estimate`: the `maxFee` it fills in.
    /// Only the fee is taken; every other field is the intent built here.
    async fn estimated_fee(&self, http: &reqwest::Client, api: &str, intent: &Intent) -> Result<U256> {
        let mut partial = intent.json();
        if let Some(o) = partial.as_object_mut() {
            o.remove("maxFee");
        }
        let (status, text) = ask(http, api, "/v1/estimate", Some(&json!([partial]))).await?;
        if !(200..300).contains(&status) {
            bail!("Circle's estimate answered {status}: {} (--max-fee sets the fee cap without it)", said(&text));
        }
        let answer: Value = serde_json::from_str(&text).context("Circle's estimate is not JSON")?;
        // the testnet API answers a bare list (read on 2026-12-19); its OpenAPI names the list `body` beside `fees`
        let first = if answer.is_array() { &answer[0] } else { &answer["body"][0] };
        let fee = first["burnIntent"]["maxFee"].as_str().context("Circle's estimate names no maxFee (--max-fee sets one)")?;
        fee.parse::<U256>().with_context(|| format!("Circle's estimated maxFee {fee:?} is not a number"))
    }

    /// Mint on this chain, the destination, what an attestation of Circle's
    /// carries: the agent's operation `gatewayMint(attestation, signature)`
    /// at the minter, under this config's mandate. Only the attestation of
    /// `spec_hash`, the transfer `gateway transfer` registered and printed,
    /// is minted; and only at a minter of this chain's domain, for a caller
    /// this account may be, before its block height, once.
    pub async fn gateway_mint(&self, attestation: Bytes, signature: Bytes, spec_hash: B256, sponsored: bool) -> Result<Value> {
        let (height, spec) = attested_spec(&attestation)?;
        let hash = keccak256(spec);
        if hash != spec_hash {
            bail!("the attestation is of the spec {hash}, not of {spec_hash}, the transfer the account vouched for: not minted");
        }
        let domain_bytes: [u8; 4] = spec.get(12..16).context("the spec ends before its destination")?.try_into()?;
        let destination_domain = u32::from_be_bytes(domain_bytes);
        let minter = spec_address(spec, 48)?;
        let token = spec_address(spec, 112)?;
        let recipient = spec_address(spec, 176)?;
        let caller = spec_address(spec, 240)?;
        let value = U256::from_be_bytes(spec_word(spec, 272)?.0);
        if self.provider.get_code_at(minter).await?.is_empty() {
            bail!("nothing is deployed at the attestation's minter {minter} on this chain: this config's chain is not the transfer's destination");
        }
        let m = IGatewayMinter::new(minter, self.provider.clone());
        let here = m.domain().call().await.context("reading the minter's domain()")?;
        if here != destination_domain {
            bail!("the minter {minter} here is of Circle's domain {here}, and the transfer goes to domain {destination_domain}: this config's chain is not the destination");
        }
        if !caller.is_zero() && caller != self.account {
            bail!("only {caller} may submit this mint, and this account is {}", self.account);
        }
        let head = self.provider.get_block_number().await?;
        if height < U256::from(head) {
            bail!("the attestation expired at block {height} of this chain, which is at {head}: Circle's balance stays the account's, and the account's charge stays: {RENEWS}");
        }
        if m.isTransferSpecHashUsed(hash).call().await.context("reading the minter's record of the spec")? {
            bail!("the spec {hash} is minted already");
        }
        let data: Bytes = IGatewayMinter::gatewayMintCall { attestationPayload: attestation, signature }.abi_encode().into();
        let inc = self.send_op(minter, U256::ZERO, data, false, sponsored, None).await?;
        Ok(json!({
            "tx": inc.tx.to_string(),
            "block": inc.block,
            "minter": minter.to_string(),
            "token": token.to_string(),
            "recipient": recipient.to_string(),
            "value": value.to_string(),
            "transferSpecHash": hash.to_string(),
        }))
    }

    /// The account's balance in Circle's Gateway wallet on this chain, for
    /// each token of the venue's routes: what the wallet holds now, and what
    /// Circle's API counts (a deposit is counted once the chain finalized it).
    pub async fn gateway_balance(&self, http: &reqwest::Client, api: &str, decoder: Option<Address>) -> Result<Value> {
        let (v, on) = self.gateway_venue(decoder)?;
        let wallet = IGatewayWallet::new(on.place, self.provider.clone());
        let domain = wallet.domain().call().await.context("reading the wallet's domain()")?;
        // whoever deposits: `sold_tokens` has a route's token only where the agent may
        let mut tokens: Vec<Address> = Vec::new();
        for route in &v.routes {
            if !tokens.contains(&route.source_token) {
                tokens.push(route.source_token);
            }
        }
        let mut rows = Vec::new();
        for token in tokens {
            let available = wallet.availableBalance(token, self.account).call().await.context("reading the wallet's availableBalance")?;
            let symbol = IErc20Symbol::new(token, self.provider.clone()).symbol().call().await.unwrap_or_default();
            let body = json!({"token": symbol, "sources": [{"domain": domain, "depositor": self.account.to_string()}]});
            let circle = match ask(http, api, "/v1/balances", Some(&body)).await {
                Ok((200, text)) => serde_json::from_str::<Value>(&text).unwrap_or(Value::String(said(&text))),
                Ok((status, text)) => json!(format!("{status}: {}", said(&text))),
                Err(e) => json!(format!("{e:#}")),
            };
            rows.push(json!({"token": token.to_string(), "symbol": symbol, "inTheWallet": available.to_string(), "circle": circle}));
        }
        Ok(json!({"wallet": on.place.to_string(), "domain": domain, "account": self.account.to_string(), "balances": rows}))
    }

    /// Circle's record of a transfer (`/v1/transfer/{id}`), and for each of
    /// its intents whether the wallet on this chain has burned it.
    pub async fn gateway_status(&self, http: &reqwest::Client, api: &str, decoder: Option<Address>, id: &str) -> Result<Value> {
        let (_, on) = self.gateway_venue(decoder)?;
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            bail!("{id:?} is not a transfer id of Circle's");
        }
        let (status, text) = ask(http, api, &format!("/v1/transfer/{id}"), None).await?;
        if status != 200 {
            bail!("Circle answered {status}: {}", said(&text));
        }
        let record: Value = serde_json::from_str(&text).context("Circle's record is not JSON")?;
        let wallet = IGatewayWallet::new(on.place, self.provider.clone());
        let mut burned = Vec::new();
        for intent in record["burnIntents"].as_array().into_iter().flatten() {
            let Some(hash) = intent["transferSpecHash"].as_str().and_then(|h| h.parse::<B256>().ok()) else { continue };
            let here = wallet.isTransferSpecHashUsed(hash).call().await.context("reading the wallet's record of the spec")?;
            burned.push(json!({"transferSpecHash": hash.to_string(), "burnedHere": here}));
        }
        Ok(json!({"circle": record, "wallet": on.place.to_string(), "burned": burned}))
    }
}
