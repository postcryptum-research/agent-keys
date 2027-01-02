//! x402 payments from the agent account (docs/ERC1271.md, "x402").
//!
//! An x402 server answers `402 Payment Required` and wants an EIP-3009
//! `TransferWithAuthorization` signed by the payer. The payer here is a smart
//! account, so the facilitator checks the signature with ERC-1271 — and
//! AgentPolicy vouches for exactly the authorizations the agent registered
//! first, in an ordinary operation held to the mandate:
//!
//! 1. register: an agent operation calls `AgentPolicy.x402Authorize(...)`;
//!    validation books its amount against the token budget;
//! 2. sign: the agent key signs the authorization digest (Kernel-wrapped);
//! 3. pay: the request is retried with the `PAYMENT-SIGNATURE` header.
//!
//! An authorization that expires unused is returned to the budget with
//! `x402 reclaim`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::providers::Provider;
use alloy::rpc::types::Filter;
use alloy::sol_types::{SolCall, SolEvent};
use alloy::transports::http::reqwest;
use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand_core::{OsRng, RngCore};
use serde_json::{json, Value};

use crate::abi::{IAgentPolicyX402, IEip3009Token, IErc1271, IKernel, X402Events};
use crate::agent::{open_signer, Role};
use crate::chain::{answer, ask_again, Session, ASK_AGAIN, ASK_EVERY};
use crate::kernel;
use crate::offer_receipt::{self, Offer, Receipt};

/// `isValidSignature` magic value.
const ERC1271_MAGIC: [u8; 4] = [0x16, 0x26, 0xba, 0x7e];
/// Shortest authorization lifetime we sign, whatever the server asks: the
/// registration has to be included before the payment can be presented. A
/// minute, the bound `end_with_period` keeps too (it refuses a minute or
/// less). An option that asks less than the two minutes signed before is
/// followed down to it (#488;
/// Quicknode's asks 60 s): its seller may refuse an authorization that
/// outlives its `maxTimeoutSeconds`, and an unsettled one is reclaimable
/// sooner.
const MIN_LIFETIME_SECS: u64 = 60;
/// Longest, whatever the server asks (issue #151): the amount stays booked
/// against the budget until `validBefore`, and `x402 reclaim` can return an
/// unsettled one only after it. Servers ask minutes (`@x402/core` 2.28, which
/// `examples/x402` runs on, defaults to 300 s); an hour leaves a slow
/// facilitator room and keeps a refused payment's amount booked an hour at
/// most.
const MAX_LIFETIME_SECS: u64 = 3600;

/// The lifetime to sign for a server's `maxTimeoutSeconds`: the server's
/// own, within a minute and an hour. The server's number is the most it
/// waits, so a shorter authorization still pays.
pub(crate) fn lifetime(max_timeout_secs: u64) -> u64 {
    max_timeout_secs.clamp(MIN_LIFETIME_SECS, MAX_LIFETIME_SECS)
}

/// One EIP-3009 authorization, as registered and as signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authorization {
    pub token: Address,
    pub to: Address,
    pub value: U256,
    pub valid_after: U256,
    pub valid_before: U256,
    pub nonce: B256,
}

/// The options and the signed offers of one `402` this client reads: each
/// option is compared with each offer, in no request's timeout (#781).
const MAX_LISTED: usize = 64;

/// The request `x402 fetch` and `pay_x402` send, the same way twice: first to
/// learn the price, then with the payment (#488).
pub struct Request {
    pub url: String,
    pub method: reqwest::Method,
    /// JSON, sent as `application/json`.
    pub body: Option<String>,
}

impl Request {
    /// `method` one of GET, POST, PUT, PATCH and DELETE, case aside: what a
    /// paid resource is asked with. Without one, GET, or POST with a body. A
    /// body must be JSON, the one type sent. Refused before anything is fetched.
    pub fn new(url: &str, method: Option<&str>, body: Option<String>) -> Result<Self> {
        use reqwest::Method;
        let method = match method.map(|m| m.trim().to_ascii_uppercase()) {
            None if body.is_some() => Method::POST,
            None => Method::GET,
            Some(m) => match m.as_str() {
                "GET" => Method::GET,
                "POST" => Method::POST,
                "PUT" => Method::PUT,
                "PATCH" => Method::PATCH,
                "DELETE" => Method::DELETE,
                _ => bail!("the method {m:?} is not one of GET, POST, PUT, PATCH and DELETE; nothing was fetched"),
            },
        };
        // the HTTP client sends them with the first request and leaves them out of the URL that answered,
        // where the payment goes: charged, and refused. The refusal does not repeat them
        if reqwest::Url::parse(url).is_ok_and(|u| !u.username().is_empty() || u.password().is_some()) {
            bail!("the URL carries a user or a password, which the paid request would not: name it without them; nothing was fetched");
        }
        if reqwest::Url::parse(url).is_ok_and(|u| !payable(&u)) {
            bail!("the URL is not https: {NOT_PAYABLE}. Name it with https (http is taken on this machine alone); nothing was fetched");
        }
        if let Some(body) = &body {
            serde_json::from_str::<Value>(body).context("the body is sent as application/json and must be JSON; nothing was fetched")?;
        }
        Ok(Self { url: url.to_string(), method, body })
    }

    /// The client of the first request, which follows redirects. One other than
    /// a GET stops at a 301, 302 or 303: a client sends such a one on as a GET
    /// without its body, and the price would be that GET's (#781).
    pub fn client(&self, timeout: std::time::Duration) -> Result<reqwest::Client> {
        let get = self.method == reqwest::Method::GET;
        let follow = reqwest::redirect::Policy::custom(move |to| match to.status().as_u16() {
            // #836: the price is not asked where the redirect leaves https for another machine
            _ if !payable(to.url()) => {
                let led = format!("a redirect led to {}, which is not https: {NOT_PAYABLE}. It was not followed; nothing was paid", to.url());
                to.error(led)
            }
            301..=303 if !get => to.stop(),
            _ => reqwest::redirect::Policy::default().redirect(to),
        });
        reqwest::Client::builder().timeout(timeout).redirect(follow).build().context("building the HTTP client")
    }

    /// Whether the URL that answered is another than the one asked. A
    /// fragment is no part of a request.
    fn redirected(&self, answered: &reqwest::Url) -> bool {
        redirected(&self.url, answered.as_str())
    }

    /// The request to `url`: the one named, or, for the paid one, the one that asked the price.
    pub(crate) fn send(&self, http: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
        let asked = http.request(self.method.clone(), url);
        match &self.body {
            Some(body) => asked.header(reqwest::header::CONTENT_TYPE, "application/json").body(body.clone()),
            None => asked,
        }
    }
}

/// Whether a URL may be asked its price and paid (#836): `https`, or `http`
/// on this machine, as a local seller and the local tests are reached. The
/// rule of the order book's address (`order::register_app_data`).
fn payable(url: &reqwest::Url) -> bool {
    url.scheme() == "https" || (url.scheme() == "http" && crate::chain::on_this_machine(url).is_some())
}

/// Why: what an unencrypted connection to another machine leaves open.
const NOT_PAYABLE: &str = "on an unencrypted connection to another machine nothing says that the price came from the seller, \
                           and the payment and the answer travel in the clear";

/// Whether `answered` is another URL than `asked`, a fragment aside.
fn redirected(asked: &str, answered: &str) -> bool {
    let bare = |url: &str| {
        reqwest::Url::parse(url).map(|mut u| {
            u.set_fragment(None);
            u
        })
    };
    !matches!((bare(asked), bare(answered)), (Ok(a), Ok(b)) if a == b)
}

/// What an option the account can pay asks: the token, the payee, the amount.
pub(crate) struct Terms {
    token: Address,
    to: Address,
    value: U256,
}

/// What a server answered to the first request (`x402_ask`).
pub(crate) enum Asked {
    /// No price asked: the answer itself, and whether an offer came beside it.
    Answer { status: u16, body: String, body_cut: bool, offered: bool },
    /// A `402`: the URL that answered, what it requires, each option of its
    /// `accepts` judged, and each option's own signed offer.
    Price { answered: reqwest::Url, required: Value, judged: Vec<Result<Terms, String>>, signed: Vec<Option<Offer>> },
}

/// One option of a quote: what the server lists, and whether this mandate
/// could pay it.
pub struct QuotedOption {
    /// The server's entry of `accepts`, as it came.
    listed: Value,
    /// The token, the payee and the amount, or why this account cannot pay it.
    payable: Result<(Address, Address, U256), String>,
    signed_offer: Option<Offer>,
}

/// What a URL asks, read without paying (`x402 quote`, #668).
pub struct Quote {
    method: String,
    url: String,
    status: u16,
    /// The URL that answered `402`: another than the one asked where the
    /// first request was redirected. None where no price was asked.
    answered: Option<String>,
    /// An offer beside an answer that is not a `402`: named, never paid.
    offered: bool,
    options: Vec<QuotedOption>,
    /// The option `x402 fetch` would pay with the same limits.
    would_pay: Option<usize>,
}

impl Quote {
    /// The lines of the quote: one of the answer, one of each option (and of
    /// its signed offer, where it has one), the option `x402 fetch` would
    /// pay, and that nothing was done. A reason carries a seller's words in
    /// quotes, escaped (`offer_terms`, `said`), so each line is one line.
    pub fn lines(&self) -> Vec<String> {
        let asked = format!("{} {}", self.method, self.url);
        let Some(answered) = &self.answered else {
            let beside = if self.offered { "; a payment offer came beside the answer, which is never paid" } else { "" };
            return vec![format!("{:<16}{asked} answered {}: no price is asked{beside}", "quote:", self.status)];
        };
        let at = if !redirected(&self.url, answered) { String::new() } else { format!(" at {answered}, where it redirected") };
        let mut out = vec![format!("{:<16}{asked} answered 402{at}: {} payment option(s)", "quote:", self.options.len())];
        for (i, o) in self.options.iter().enumerate() {
            let label = format!("option {i}:");
            match &o.payable {
                Ok((token, to, value)) => {
                    let seconds = o.listed.get("maxTimeoutSeconds").and_then(Value::as_u64).map_or(String::new(), |s| format!(", to settle within {s} s"));
                    out.push(format!("{label:<16}payable: {value} of {token} to {to}{seconds}"));
                }
                Err(why) => out.push(format!("{label:<16}not payable: {why}")),
            }
            if let Some(offer) = &o.signed_offer {
                out.push(format!("{:<16}signed offer: {}", "", offer.line(answered)));
            }
        }
        match self.would_pay {
            Some(i) => out.push(format!("{:<16}`x402 fetch` would pay option {i}, the cheapest this account can pay within the limits given", "quote:")),
            None => out.push(format!("{:<16}no option this account can pay", "quote:")),
        }
        out.push(format!(
            "{:<16}nothing was registered, signed or paid. The budget is judged when a payment is registered: `permission spent` shows what is left",
            "quote:"
        ));
        out
    }

    pub fn json(&self) -> Value {
        let options: Vec<Value> = self
            .options
            .iter()
            .map(|o| {
                let (terms, why) = match &o.payable {
                    Ok((token, to, value)) => (json!({"token": token.to_string(), "payee": to.to_string(), "amount": value.to_string()}), Value::Null),
                    Err(why) => (Value::Null, json!(why)),
                };
                json!({"payable": o.payable.is_ok(), "terms": terms, "why": why, "listed": o.listed, "signedOffer": o.signed_offer.as_ref().map(Offer::json)})
            })
            .collect();
        json!({"method": self.method, "url": self.url, "status": self.status, "answered": self.answered, "offered": self.offered, "options": options, "wouldPay": self.would_pay})
    }
}

/// The option to pay when the caller names none (#488): the cheapest the
/// account can pay within the caller's limits. Amounts of different tokens
/// are not compared, since their units differ: the token is that of the
/// first such option in the server's order, and of its options the smallest
/// amount is taken, the server's order deciding a tie.
fn cheapest(judged: &[Result<Terms, String>]) -> Option<usize> {
    let token = judged.iter().find_map(|j| j.as_ref().ok())?.token;
    judged
        .iter()
        .enumerate()
        .filter_map(|(i, j)| j.as_ref().ok().filter(|t| t.token == token).map(|t| (i, t.value)))
        .min_by_key(|(_, value)| *value)
        .map(|(i, _)| i)
}

/// A `PAYMENT-RESPONSE` that reports a successful settlement: `success` the
/// boolean `true`.
pub(crate) fn reports_success(settlement: &Option<Value>) -> bool {
    matches!(settlement, Some(s) if s.get("success") == Some(&Value::Bool(true)))
}

/// When the server reports a successful settlement and the token does not
/// show it, the token is asked again: this many times more, this far apart.
/// A settlement that took place can be a block behind on the RPC this side
/// reads (another node behind one endpoint, a facilitator answering on its
/// own node's view), and a payment that went through must not be reported
/// as not shown, least of all to a model that might then pay a second time.
const SETTLEMENT_REREADS: usize = 4;
const SETTLEMENT_REREAD_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// What a paid request ended with.
pub struct Paid {
    pub status: u16,
    pub body: String,
    /// The body was cut at the caller's cap (the MCP server's), the rest unread.
    pub body_cut: bool,
    /// The decoded `PAYMENT-RESPONSE` header (settlement), if any.
    pub settlement: Option<Value>,
    pub authorization: Option<Authorization>,
    /// The option paid: its index in the server's `accepts`.
    pub option: Option<usize>,
    /// The operation that registered the authorization under the mandate.
    pub registered: Option<crate::chain::Included>,
    /// What the token said of the authorization right after the server's
    /// answer (`authorizationState`): `Some(true)` used, `Some(false)` not
    /// used, `None` when there was nothing to ask or the token did not answer.
    pub at_token: Option<bool>,
    /// The first answer was not a 402 and still carried `PAYMENT-REQUIRED`:
    /// an offer that was not paid (see `note`).
    pub offered: bool,
    /// The idempotency key the payment carried, where the server announced
    /// x402's `payment-identifier` (#667).
    pub payment_id: Option<String>,
    /// The seller's signed offer of the option paid, and its signed receipt,
    /// where the server sent them (x402's `offer-receipt`, #665), each with
    /// who signed it. Statements of the seller's: neither moves anything.
    pub signed_offer: Option<Offer>,
    pub receipt: Option<Receipt>,
    /// Why this payment's line is not in the record, where one was asked for
    /// and could not be written (#781).
    pub not_recorded: Option<String>,
}

impl Paid {
    /// The server's word: a settlement it reports as successful (`success`
    /// the boolean `true`). No `PAYMENT-RESPONSE`, a failed one, an empty
    /// object or anything else is not that (#417).
    pub fn reported_settled(&self) -> bool {
        reports_success(&self.settlement)
    }

    /// The authorization that was registered and is not known to be paid,
    /// with why. Registered, its amount is booked against the mandate. What
    /// says it was paid is the token (#405, #417): an authorization the token
    /// shows as used is paid whatever the server reported, and one it does not
    /// show as used is booked whatever the server reported, a successful
    /// settlement included (asked again for a few seconds first, see
    /// `SETTLEMENT_REREADS`). The server's header decides only the words, and
    /// the case where the token could not be asked: then a reported success
    /// is not taken for a payment either.
    pub fn booked(&self) -> Option<(&Authorization, &'static str)> {
        let auth = self.authorization.as_ref()?;
        let why = match (self.at_token, self.reported_settled(), &self.settlement) {
            (Some(true), _, _) => return None,
            (Some(false), true, _) => "the server reported a successful settlement, and the token does not show the authorization as used yet",
            (None, true, _) => "the server reported a successful settlement, and the token could not be asked whether it took place",
            (_, false, None) => "the server reported no settlement",
            (_, false, Some(_)) => "the server reported no successful settlement",
        };
        Some((auth, why))
    }

    /// The other disagreement: the token shows the authorization as used and
    /// the server reported no successful settlement. The charge stays, and
    /// there is nothing to reclaim.
    pub fn paid_unreported(&self) -> Option<&Authorization> {
        (self.at_token == Some(true) && !self.reported_settled()).then_some(self.authorization.as_ref()).flatten()
    }

    /// What to say when the server refused the payment as a bad signature
    /// (#435): an `errorReason` that names the signature, in a settlement not
    /// reported successful, for a payment the token does not show as used.
    /// The signature was not sent unless the account itself accepted it
    /// (`x402_sign` asks `isValidSignature` first), so the refusal is likely
    /// the settlement's: a token asks the account through a call that needs
    /// more gas than a plain key's check, and a facilitator that settles with
    /// a fixed gas limit, or whose own wallet is short of gas, or on a node
    /// that has not seen the registration, reports the failed call as an
    /// invalid signature. Found on Base Sepolia on 2026-12-12: the same call
    /// passed with the node's gas and failed, with the facilitator's words, at
    /// 100,000; its maintainers found its wallet short of gas
    /// (x402-foundation/x402#4702).
    pub fn signature_refused(&self) -> Option<&'static str> {
        let names_signature = self
            .settlement
            .as_ref()
            .and_then(|s| s.get("errorReason"))
            .and_then(Value::as_str)
            .is_some_and(|reason| reason.to_ascii_lowercase().contains("signature"));
        (self.authorization.is_some() && self.at_token != Some(true) && !self.reported_settled() && names_signature).then_some(
            "the server refused the signature, and this account accepted the same signature when it was asked as a token asks \
             (`isValidSignature`) before the payment was sent. A smart account's check needs more gas than a plain key's: a \
             facilitator that settles with a fixed gas limit, or on a node that has not seen the registration yet, reports \
             it as an invalid signature, and so does one whose own wallet is short of gas. The fault is likely in the \
             settlement, not in the signature; another facilitator may settle the same kind of payment",
        )
    }

    /// What to say when the facilitator reported that its own wallet cannot
    /// pay the settlement's gas: x402's `invalid_exact_evm_facilitator_insufficient_balance`
    /// (x402-foundation/x402#4708, after #4702), which is the facilitator's
    /// shortage, not the payer's (`invalid_exact_evm_insufficient_balance`).
    /// For a payment the token does not show as used, in a settlement not
    /// reported successful.
    pub fn facilitator_short(&self) -> Option<&'static str> {
        let names_it = self
            .settlement
            .as_ref()
            .and_then(|s| s.get("errorReason"))
            .and_then(Value::as_str)
            .is_some_and(|reason| reason.to_ascii_lowercase().contains("facilitator_insufficient_balance"));
        (self.authorization.is_some() && self.at_token != Some(true) && !self.reported_settled() && names_it).then_some(
            "the facilitator reported that its own wallet cannot pay the settlement's gas: the payment was not settled, and \
             the fault is the facilitator's, not the account's or the signature's. Ask again later, or pay a seller that \
             settles through another facilitator",
        )
    }

    /// The note for a refused settlement, if one applies: the facilitator's
    /// own shortage, or a refusal of a signature the account accepted. Or,
    /// for an answer other than 402 that carried an offer, that nothing was
    /// paid (an external conformance check of the x402 client, C5): only a
    /// 402 withholds the resource, and paying beside one already sent would
    /// pay for it a second time or for nothing.
    pub fn note(&self) -> Option<String> {
        if self.offered {
            return Some(format!("the server answered {} and also sent PAYMENT-REQUIRED; only a 402 is paid: nothing was paid", self.status));
        }
        self.facilitator_short().or_else(|| self.signature_refused()).map(str::to_string)
    }

    /// The request did not end with the resource: an error status, or a
    /// redirect answered to the paid request, which is not followed.
    pub fn failed(&self) -> bool {
        self.status >= 400 || (self.authorization.is_some() && self.status >= 300)
    }
}

/// Why `x402 reclaim` left a registration of this permission where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// The token says the authorization's nonce was used, or cancelled (which
    /// marks it used): the charge stays, nothing to return.
    Settled,
    /// The chain's time has not passed its `validBefore`: it may yet settle.
    NotExpired,
    /// The token does not say whether it was used, and the policy, which asks
    /// it the same, returns nothing.
    Silent,
}

/// What a reclaim returned to the budget, and what it found and left (#405).
pub struct Reclaim {
    pub done: Vec<(Authorization, B256)>,
    pub kept: Vec<(Authorization, Kept)>,
    /// The blocks looked at, so that "nothing reclaimed" is not read as
    /// "nothing booked" (issue #116).
    pub blocks: (u64, u64),
    /// The latest block's time: the contract judges expiry by it.
    pub chain_time: u64,
    /// The transactions of the account's failed operations whose calls could
    /// not be read, and why the search for such operations ended early, where
    /// it did: what one of them registered is booked, and is not found here.
    pub unread: Vec<B256>,
    pub cut_short: Option<String>,
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A response's body: whole (the CLI), or at most `cap` bytes read chunk by
/// chunk and the rest left unread (the MCP server), with whether it was cut.
pub(crate) async fn body(mut resp: reqwest::Response, cap: Option<usize>) -> Result<(String, bool)> {
    let Some(cap) = cap else { return Ok((resp.text().await?, false)) };
    let mut kept = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        let room = cap.saturating_sub(kept.len());
        if chunk.len() > room {
            kept.extend(chunk.iter().take(room));
            return Ok((String::from_utf8_lossy(&kept).into_owned(), true));
        }
        kept.extend_from_slice(&chunk);
    }
    Ok((String::from_utf8_lossy(&kept).into_owned(), false))
}

pub(crate) fn header_json(resp: &reqwest::Response, name: &str) -> Result<Option<Value>> {
    let Some(h) = resp.headers().get(name) else { return Ok(None) };
    let raw = B64.decode(h.as_bytes()).with_context(|| format!("{name}: not base64"))?;
    Ok(Some(serde_json::from_slice(&raw).with_context(|| format!("{name}: not JSON"))?))
}

/// What an x402 offer asks, when the agent account can pay it, or why it
/// cannot. The account pays one way only: an EIP-3009
/// `TransferWithAuthorization` of a token this mandate pays x402 in, signed
/// under that token's own EIP-712 domain and vouched for through ERC-1271.
/// An offer that wants anything else would have the mandate register and
/// book an authorization the server cannot use, or that the mandate refuses,
/// so it is passed over before anything is signed:
/// - another scheme or network;
/// - a token the mandate does not pay x402 in;
/// - another transfer method than EIP-3009 (`extra.assetTransferMethod`);
/// - another signing domain than the token's: `extra.name` and
///   `extra.version`, when the offer states them, must give the token's
///   `DOMAIN_SEPARATOR`. Circle Gateway's batched settlement
///   (`GatewayWalletBatched`, its Nanopayments) is such a domain, and takes
///   signatures of a plain key only, not a smart account's;
/// - a payee off the token's payee list, where the config gives one, an
///   amount that is not a whole number above 0, or one above the token's
///   cap per operation in the config, `caps` (#488, and an external
///   conformance check of the x402 client, C2: with the cheapest taken,
///   such an offer would otherwise be chosen and refused on chain, and a
///   payable one never tried). A seller off the list is named with the
///   owner's step that adds it: `rotate`, the command that rotates the
///   permission in place, with `--add-payee` (#514). The config's cap only
///   narrows: where the chain's is higher, an option it would take is
///   passed over.
fn offer_terms(
    offer: &Value,
    network: &str,
    chain_id: u64,
    token_domains: &std::collections::HashMap<Address, B256>,
    payees: &[(Address, Vec<Address>)],
    caps: &[(Address, u128)],
    rotate: &str,
) -> Result<Terms, String> {
    if offer.get("scheme").and_then(Value::as_str) != Some("exact") {
        return Err(match offer.get("scheme").and_then(Value::as_str) {
            Some("batch-settlement") => "not the `exact` scheme but a payment channel (`batch-settlement`), which `channel pay` pays".into(),
            _ => "not the `exact` scheme".into(),
        });
    }
    if offer.get("network").and_then(Value::as_str) != Some(network) {
        return Err(format!("not on {network}"));
    }
    let Some(token) = offer.get("asset").and_then(Value::as_str).and_then(|s| s.parse::<Address>().ok()) else {
        return Err("no token address".into());
    };
    let Some(domain) = token_domains.get(&token) else {
        return Err(format!("{token} is not a token this mandate pays x402 in"));
    };
    let extra = offer.get("extra");
    if let Some(method) = extra.and_then(|e| e.get("assetTransferMethod")).and_then(Value::as_str) {
        if !method.trim().eq_ignore_ascii_case("eip3009") {
            return Err(format!("transfer method {method:?}; this account pays by EIP-3009 only"));
        }
    }
    let name = extra.and_then(|e| e.get("name")).and_then(Value::as_str);
    let version = extra.and_then(|e| e.get("version")).and_then(Value::as_str);
    // as a server may write it: case and spaces aside (#305)
    if name.is_some_and(|n| n.trim().eq_ignore_ascii_case("GatewayWalletBatched")) {
        return Err("Circle Gateway's batched settlement (GatewayWalletBatched), which takes a plain key's signature, not a smart account's".into());
    }
    if let (Some(name), Some(version)) = (name, version) {
        if eip712_domain(name, version, chain_id, token) != *domain {
            return Err(format!("its signing domain (name {name:?}, version {version:?}) is not the token's"));
        }
    }
    let Some(to) = offer.get("payTo").and_then(Value::as_str).and_then(|s| s.parse::<Address>().ok()) else {
        return Err("no payee address (`payTo`)".into());
    };
    if let Some((_, list)) = payees.iter().find(|(t, _)| *t == token) {
        if !list.contains(&to) {
            return Err(format!(
                "the seller {to} is not on the mandate's payee list for {token}; the owner adds it with `{rotate} --add-payee {token} {to}`"
            ));
        }
    }
    let value = match offer.get("amount").and_then(Value::as_str).map(str::parse::<U256>) {
        Some(Ok(value)) if !value.is_zero() => value,
        _ => return Err(format!("its amount ({}) is not a whole number above 0", said(offer.get("amount").unwrap_or(&Value::Null)))),
    };
    if let Some((_, cap)) = caps.iter().find(|(t, _)| *t == token) {
        if value > U256::from(*cap) {
            return Err(format!("the server asks {value} base units, above the mandate's per-operation cap {cap} of {token}"));
        }
    }
    Ok(Terms { token, to, value })
}

/// A value a server sent, as a line names it: a string in quotes, anything
/// else as its JSON, and in both every character a terminal would act on
/// escaped (a line break, an escape sequence, a change of writing direction).
/// A reason an option is not payable is read by a person or a model, and a
/// seller chooses the option's words.
pub(crate) fn said(sent: &Value) -> String {
    match sent {
        Value::String(text) => format!("{text:?}"),
        other => other.to_string().escape_debug().to_string(),
    }
}

/// A server's JSON on a line that a program reads back as JSON: the same
/// value, with every character a terminal or a reader of lines would act on
/// as its JSON escape. JSON itself escapes only those below 0x20 (#781).
pub fn json_line(sent: &Value) -> String {
    let mut line = String::new();
    for c in sent.to_string().chars() {
        // printed as itself by `escape_debug`, which escapes what is not to be printed; a quote and a
        // backslash are JSON's own here
        if c == '"' || c == '\\' || c == '\'' || c.escape_debug().eq([c]) {
            line.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                line.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    line
}

/// The EIP-712 domain separator of `name`, `version`, `chain_id` and
/// `verifying_contract`, as EIP-3009 tokens define it.
pub(crate) fn eip712_domain(name: &str, version: &str, chain_id: u64, verifying_contract: Address) -> B256 {
    use alloy::primitives::keccak256;
    let mut encoded = Vec::with_capacity(160);
    encoded.extend_from_slice(keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)").as_slice());
    encoded.extend_from_slice(keccak256(name.as_bytes()).as_slice());
    encoded.extend_from_slice(keccak256(version.as_bytes()).as_slice());
    encoded.extend_from_slice(&U256::from(chain_id).to_be_bytes::<32>());
    encoded.extend_from_slice(B256::left_padding_from(verifying_contract.as_slice()).as_slice());
    keccak256(&encoded)
}

/// The file a payment's record is appended to (`--record`), opened before
/// anything is registered: created where it is not there, for its owner
/// alone, since it lists what someone bought and from whom. A last line that
/// was not written whole is ended first, so that the next one stands alone.
pub(crate) fn open_record(path: &Path) -> Result<(std::fs::File, PathBuf)> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options
        .open(path)
        .with_context(|| format!("the record {} cannot be opened to append to; nothing was registered or signed", path.display()))?;
    if cut_line(path) {
        (&file).write_all(b"\n").with_context(|| format!("the record {} cannot be written to; nothing was registered or signed", path.display()))?;
    }
    Ok((file, path.to_path_buf()))
}

/// Whether the file at `path` ends inside a line. What is no regular file, or
/// cannot be read, is not judged.
fn cut_line(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let last = || -> std::io::Result<u8> {
        let mut file = std::fs::File::open(path)?;
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0u8];
        file.read_exact(&mut last)?;
        Ok(last[0])
    };
    path.is_file() && last().is_ok_and(|byte| byte != b'\n')
}

/// x402's `payment-identifier` extension, as a server's `extensions` names it.
const PAYMENT_IDENTIFIER: &str = "payment-identifier";

/// A payment's idempotency key (#667): `pay_` and 32 hexadecimal characters
/// from the system's random source, the form x402's own clients send. The
/// extension takes 16 to 128 letters, digits, hyphens and underscores.
fn fresh_payment_id() -> String {
    let mut raw = [0u8; 16];
    OsRng.fill_bytes(&mut raw);
    format!("pay_{}", hex::encode(raw))
}

/// The server's `extensions` with `id` put into the `payment-identifier` it
/// announced, as the extension asks of a client ("echoes the extension and
/// appends an `id`"): everything else as it came. `None` where the server
/// announced none in the extension's shape, an `info` object with a boolean
/// `required`: such `extensions` go back as they came, with nothing of ours
/// in them. An `id` the server put there itself is replaced: the key is the
/// client's to choose.
fn with_payment_id(extensions: &Value, id: &str) -> Option<Value> {
    let mut answered = extensions.clone();
    let info = answered.get_mut(PAYMENT_IDENTIFIER)?.get_mut("info")?.as_object_mut()?;
    info.get("required")?.as_bool()?;
    info.insert("id".to_string(), Value::String(id.to_string()));
    Some(answered)
}

/// The `extensions` a payment carries, where the server announced any, and
/// the payment's id where it asked for one.
pub(crate) fn answered_extensions(required: &Value) -> (Option<Value>, Option<String>) {
    let Some(extensions) = required.get("extensions").filter(|e| e.is_object()) else { return (None, None) };
    let id = fresh_payment_id();
    let Some(answered) = with_payment_id(extensions, &id) else { return (Some(extensions.clone()), None) };
    if let Some(theirs) = extensions.pointer("/payment-identifier/info/id") {
        eprintln!("x402:           the server's payment-identifier came with an id of its own ({}): this payment carries the client's", said(theirs));
    }
    eprintln!("payment id:     {id}");
    (Some(answered), Some(id))
}

impl Session {
    /// The AgentPolicy module this file's permission was installed with.
    pub async fn installed_policy(&self) -> Result<Address> {
        let pc = IKernel::new(self.account, self.provider.clone())
            .permissionConfig(self.cfg.permission_id()?)
            .call()
            .await?;
        let data = pc.policyData.first().context("the permission is not installed on the account")?;
        Ok(Address::from_slice(&data[2..]))
    }

    /// The first request of `x402 fetch`, and all of `x402 quote` (#668):
    /// what the server answers and, where it asks a price, each option it
    /// lists judged as a payment of it would be before anything is
    /// registered: the scheme and the network, the token and its signing
    /// domain, the mandate's payee list and cap per operation as the config
    /// gives them, the caller's limits (`within`), and the end of the
    /// option's own signed offer. Nothing is registered or signed here, and
    /// no key is used.
    pub(crate) async fn x402_ask(&self, http: &reqwest::Client, body_cap: Option<usize>, request: &Request, within: impl Fn(Address, U256) -> Result<()>) -> Result<Asked> {
        let asked = format!("{} {}", request.method, request.url);
        let first = request.send(http, &request.url).send().await.with_context(|| asked.clone())?;
        let answered = first.url().clone();
        if first.status().as_u16() != 402 {
            let status = first.status().as_u16();
            let offered = first.headers().contains_key("PAYMENT-REQUIRED");
            if request.method != reqwest::Method::GET && matches!(status, 301..=303) {
                let to = first.headers().get(reqwest::header::LOCATION).map_or("no Location".to_string(), |l| format!("{:?}", String::from_utf8_lossy(l.as_bytes())));
                eprintln!("redirected:     {status} to {to}, not followed: a {} would go on as a GET without its body", request.method);
            }
            let (body, body_cut) = body(first, body_cap).await.with_context(|| asked.clone())?;
            return Ok(Asked::Answer { status, body, body_cut, offered });
        }
        // a payment goes to the server that asked its price: said before anything of the answer is judged
        if request.redirected(&answered) {
            eprintln!("x402:           the price was asked at {answered}, where {} redirected: the payment goes there", request.url);
        }
        // v2 carries the requirements in a header; v1 servers in the body.
        let required = match header_json(&first, "PAYMENT-REQUIRED")? {
            Some(v) => v,
            None => {
                let (text, _) = body(first, body_cap).await.with_context(|| asked.clone())?;
                serde_json::from_str(&text).context("402 without PAYMENT-REQUIRED and without a JSON body")?
            }
        };
        if required.get("x402Version").and_then(Value::as_u64) != Some(2) {
            bail!("only x402 version 2 is supported; the server sent {}", said(required.get("x402Version").unwrap_or(&Value::Null)));
        }
        let network = format!("eip155:{}", self.dep.chain_id);
        let accepts = required.get("accepts").and_then(Value::as_array).context("402 without `accepts`")?;
        let offers = offer_receipt::offers(&required);
        if accepts.len() > MAX_LISTED || offers.len() > MAX_LISTED {
            bail!(
                "the 402 lists {} options and {} signed offers, and this client reads at most {MAX_LISTED} of each; nothing was registered or signed",
                accepts.len(),
                offers.len()
            );
        }
        // each option's terms, or why the account cannot pay it within the caller's limits
        let payees = self.cfg.payees()?;
        // each token's cap per operation, as the config gives it (C2)
        let caps = self
            .cfg
            .policy
            .tokens
            .iter()
            .map(|t| Ok((t.token, t.max_per_op.parse().context("tokens.maxPerOp")?)))
            .collect::<Result<Vec<_>>>()?;
        // the owner's in-place rotation, which `--add-payee` widens by a seller off the list (#514)
        let rotate = format!(
            "agent-signer permission rotate --agent {} --old-id {} {}",
            self.config_file.display(),
            self.cfg.permission_id,
            crate::chain::ROTATE_BRAKES
        );
        let judged: Vec<Result<Terms, String>> = accepts
            .iter()
            .map(|a| {
                let terms = offer_terms(a, &network, self.dep.chain_id, &self.token_domains, &payees, &caps, &rotate)?;
                within(terms.token, terms.value).map_err(|e| format!("{e:#}"))?;
                Ok(terms)
            })
            .collect();
        // The seller's signed offers (x402's `offer-receipt`, #665): each option's own, found by
        // its signed terms. An option whose own offer has ended is passed over
        let at = now();
        let signed: Vec<Option<Offer>> = accepts.iter().map(|a| offer_receipt::offer_for(offers, a, answered.as_str(), at)).collect();
        let judged: Vec<Result<Terms, String>> = judged
            .into_iter()
            .zip(&signed)
            .map(|(terms, offer)| terms.and_then(|t| offer.as_ref().and_then(|o| o.over(at)).map_or(Ok(t), Err)))
            .collect();
        Ok(Asked::Price { answered, required, judged, signed })
    }

    /// `x402 quote` (#668): the first request only, with each option the
    /// server lists judged by the function `x402 fetch` pays by, so that the
    /// two cannot answer differently.
    pub async fn x402_quote(&self, http: &reqwest::Client, request: &Request, within: impl Fn(Address, U256) -> Result<()>) -> Result<Quote> {
        let (method, url) = (request.method.to_string(), request.url.clone());
        match self.x402_ask(http, None, request, within).await? {
            Asked::Answer { status, offered, .. } => Ok(Quote { method, url, status, answered: None, offered, options: Vec::new(), would_pay: None }),
            Asked::Price { answered, required, judged, signed } => {
                let would_pay = cheapest(&judged);
                let accepts = required.get("accepts").and_then(Value::as_array).context("402 without `accepts`")?;
                let options = accepts
                    .iter()
                    .zip(judged)
                    .zip(signed)
                    .map(|((listed, terms), signed_offer)| QuotedOption { listed: listed.clone(), payable: terms.map(|t| (t.token, t.to, t.value)), signed_offer })
                    .collect();
                Ok(Quote { method, url, status: 402, answered: Some(answered.to_string()), offered: false, options, would_pay })
            }
        }
    }

    /// Send `request`; on `402`, pay one of the server's options with one of
    /// the mandate's x402 tokens and send it again with the payment: the
    /// option the caller names (`option`, its index in the server's
    /// `accepts`), or else the cheapest the account can pay (#488).
    /// An option above the token's `maxPerOp` in the config is passed over
    /// with its reason (C2), and `within(token, amount)` is the caller's
    /// local guard on top of it (`--max-amount`, or the MCP server's
    /// limits): an option it refuses is passed over with its error, before
    /// anything is registered, so the smaller of the two bounds holds.
    /// The requests go through the caller's clients (their
    /// timeout, and the MCP server's guard on addresses): the first through
    /// `http`, the paid one through `paid_http`, which must follow no redirect,
    /// so that the payment reaches no server but the one that asked the
    /// price (an external conformance check of the x402 client, C7). The
    /// paid request goes to the URL that answered `402`: where `http`
    /// follows redirects, the last of them. No body is read beyond
    /// `body_cap`.
    ///
    /// The seller's signed offer of the option paid and its signed receipt
    /// are read and their signers named (`offer_receipt.rs`, #665); an
    /// option whose own signed offer has ended is passed over. With `record`,
    /// one JSON line of the payment is appended to that file: it is opened
    /// before anything is registered, and written whatever became of the
    /// payment after its registration, an error included.
    #[allow(clippy::too_many_arguments)]
    pub async fn x402_fetch(
        &self,
        http: &reqwest::Client,
        paid_http: &reqwest::Client,
        body_cap: Option<usize>,
        request: &Request,
        option: Option<usize>,
        within: impl Fn(Address, U256) -> Result<()>,
        sponsored: bool,
        record: Option<&Path>,
    ) -> Result<Paid> {
        let (answered, required, judged, signed) = match self.x402_ask(http, body_cap, request, within).await? {
            // an offer beside an answer that is not a 402 is named, never paid (C5)
            Asked::Answer { status, body, body_cut, offered } => {
                return Ok(Paid { status, body, body_cut, settlement: None, authorization: None, option: None, registered: None, at_token: None, offered, payment_id: None, signed_offer: None, receipt: None, not_recorded: None });
            }
            Asked::Price { answered, required, judged, signed } => (answered, required, judged, signed),
        };
        let accepts = required.get("accepts").and_then(Value::as_array).context("402 without `accepts`")?;
        let offers = offer_receipt::offers(&required);
        let chosen = match option {
            Some(n) => match judged.get(n) {
                Some(Ok(_)) => n,
                Some(Err(why)) => bail!("option {n}, the one named, cannot be paid: {why}; nothing was registered or signed"),
                None => bail!("there is no option {n}: the server lists {} option(s), counted from 0; nothing was registered or signed", accepts.len()),
            },
            None => {
                let passed = judged.iter().enumerate().filter_map(|(i, j)| j.as_ref().err().map(|why| format!("option {i}: {why}")));
                let Some(i) = cheapest(&judged) else {
                    bail!("no payment option this account can pay; nothing was registered or signed ({})", passed.collect::<Vec<_>>().join("; "));
                };
                for line in passed {
                    eprintln!("x402:           passed over {line}");
                }
                i
            }
        };
        let (Some(accepted), Some(Ok(Terms { token, to, value }))) = (accepts.get(chosen), judged.get(chosen)) else {
            bail!("option {chosen}: not in the server's list");
        };
        let (accepted, token, to, value) = (accepted.clone(), *token, *to, *value);
        let how = if option.is_some() { "the one named" } else { "the cheapest this account can pay within the limits given" };
        eprintln!("x402:           option {chosen} of {}: {how}", accepts.len());
        let signed_offer = signed.get(chosen).cloned().flatten();
        match &signed_offer {
            Some(offer) => eprintln!("signed offer:   {}", offer.line(answered.as_str())),
            None if !offers.is_empty() => eprintln!("signed offer:   the server sent {} signed offer(s), none of this option's terms", offers.len()),
            None => {}
        }
        let astray = offer_receipt::misdirected(offers, &accepted, chosen);
        if astray > 0 {
            eprintln!("signed offer:   {astray} offer(s) name this option by acceptIndex and are not of its terms: not taken for it");
        }
        // An offer that names no whole signing domain has none to compare with
        // the token's: the authorization is signed in the token's own, read from
        // the chain, and the line says so (#305)
        let named = |key: &str| accepted.get("extra").and_then(|e| e.get(key)).and_then(Value::as_str).is_some();
        if !(named("name") && named("version")) {
            if let Some(domain) = self.token_domains.get(&token) {
                eprintln!("x402:           the offer names no complete signing domain: the authorization is signed in the token's own ({domain})");
            }
        }

        // as the option gives it; anything but a whole number of seconds is read as none
        let allowed = accepted.get("maxTimeoutSeconds").cloned().unwrap_or(Value::Null);
        let timeout = allowed.as_u64().unwrap_or(0);
        let mut nonce = [0u8; 32];
        OsRng.fill_bytes(&mut nonce);
        // Under a budget per period an authorization ends with the period it
        // is charged in: the policy refuses one usable later. It is usable
        // before `validBefore`, so that is the next period's first second at most.
        if timeout > MAX_LIFETIME_SECS {
            eprintln!("x402:           the server allows {timeout} s; the authorization lives {MAX_LIFETIME_SECS} s, the most this CLI signs");
        }
        if timeout < MIN_LIFETIME_SECS {
            eprintln!(
                "x402:           the option's maxTimeoutSeconds is {}: the authorization lives {MIN_LIFETIME_SECS} s, the least this CLI signs, since its registration goes first",
                said(&allowed)
            );
        }
        // The token and the policy go by the chain's clock, a facilitator by its own: where this
        // machine's is behind the chain's, an end counted from it may be past at the registration.
        let mut valid_before = now().max(self.chain_time().await?).saturating_add(lifetime(timeout));
        if let Some(next) = self.period_next().await? {
            let (capped, left) = end_with_period(valid_before, next, self.chain_time().await?)?;
            if capped < valid_before {
                valid_before = capped;
                eprintln!("x402:           the authorization ends with this budget period, in {left} s");
            }
        }
        let auth = Authorization {
            token,
            to,
            value,
            valid_after: U256::ZERO,
            valid_before: U256::from(valid_before),
            nonce: B256::from(nonce),
        };
        eprintln!("x402:           pay {value} of {token} to {to}, valid until {}", auth.valid_before);

        // the record is opened before anything is registered: no payment is made where its record cannot be opened (#665)
        let mut record = record.map(open_record).transpose()?;

        // 1. register — the mandate judges it like any other operation
        let policy = self.installed_policy().await?;
        let call = IAgentPolicyX402::x402AuthorizeCall {
            token,
            from: self.account,
            to,
            value,
            validAfter: auth.valid_after,
            validBefore: auth.valid_before,
            nonce: auth.nonce,
        };
        let inc = self.send_op(policy, U256::ZERO, call.abi_encode().into(), false, sponsored, None).await?;
        eprintln!("registered:     tx {} (block {})", inc.tx, inc.block);
        // what the record says of the payment whatever becomes of it from here on
        let mut line = json!({
            "time": now(),
            "account": self.account.to_string(),
            "chainId": self.dep.chain_id,
            "permissionId": self.cfg.permission_id.to_string(),
            "url": answered.as_str(),
            "method": request.method.as_str(),
            "option": chosen,
            "token": token.to_string(),
            "payee": to.to_string(),
            "amount": value.to_string(),
            "nonce": auth.nonce.to_string(),
            "validAfter": auth.valid_after.to_string(),
            "validBefore": auth.valid_before.to_string(),
            "registration": {"tx": inc.tx.to_string(), "block": inc.block},
            "signedOffer": signed_offer.as_ref().map(Offer::json),
        });
        let mut outcome = self.x402_pay(request, paid_http, body_cap, &answered, &required, &accepted, chosen, auth, inc, signed_offer, &mut line).await;
        if let Err(e) = &outcome {
            // the error's text can name the node's URL, and a record's lines are handed on (#680)
            line["error"] = json!(crate::chain::redact(&self.secrets, &format!("{e:#}")));
        }
        if let Some((file, path)) = &mut record {
            // one write of the whole line, so that two commands appending to one file do not mix theirs
            if let Err(e) = file.write_all(format!("{line}\n").as_bytes()) {
                eprintln!("record:         {} could not be written ({e}); its line: {}", path.display(), json_line(&line));
                let why = format!("the record could not be written ({e}): this payment has no line there");
                outcome = match outcome {
                    Ok(paid) => Ok(Paid { not_recorded: Some(why), ..paid }),
                    Err(failed) => Err(failed.context(why)),
                };
            }
        }
        outcome
    }

    /// The rest of a payment once its authorization is registered: sign,
    /// send the request again with the payment, read the answer and ask the
    /// token. Apart from `x402_fetch` so that the record gets its line
    /// whether this ends in a payment or in an error: each field of `line` is
    /// filled as it becomes known (#781).
    #[allow(clippy::too_many_arguments)]
    async fn x402_pay(
        &self,
        request: &Request,
        paid_http: &reqwest::Client,
        body_cap: Option<usize>,
        answered: &reqwest::Url,
        required: &Value,
        accepted: &Value,
        chosen: usize,
        auth: Authorization,
        inc: crate::chain::Included,
        signed_offer: Option<Offer>,
        line: &mut Value,
    ) -> Result<Paid> {
        let asked = format!("{} {answered}", request.method);
        let (to, value) = (auth.to, auth.value);
        // 2. sign the authorization under the permission
        let signature = self.x402_sign(&auth).await.with_context(|| {
            format!(
                "the payment is registered in tx {} and charged, and was not sent: nobody can settle it, and x402 reclaim returns it to the budget after {}",
                inc.tx, auth.valid_before
            )
        })?;

        // 3. pay
        let mut payload = json!({
            "x402Version": 2,
            "resource": required.get("resource"),
            "accepted": accepted,
            "payload": {
                "signature": signature.to_string(),
                "authorization": {
                    "from": self.account.to_string(),
                    "to": to.to_string(),
                    "value": value.to_string(),
                    "validAfter": auth.valid_after.to_string(),
                    "validBefore": auth.valid_before.to_string(),
                    "nonce": auth.nonce.to_string(),
                },
            },
        });
        // what the server announced goes back as it came (x402 v2, section 5.1.2). One thing is
        // added, where the server asked for it: this payment's id in a `payment-identifier` (#667)
        let (extensions, payment_id) = answered_extensions(required);
        line["paymentId"] = json!(payment_id);
        if let Some(extensions) = extensions {
            payload["extensions"] = extensions;
        }
        let header = B64.encode(serde_json::to_vec(&payload)?);
        // registered and signed: a request that fails from here on (a timeout
        // among them) leaves a payment the server may not have settled
        let paying = || {
            format!(
                "{asked} with the payment registered in tx {}; if the server did not settle it, x402 reclaim returns it to the budget after {}",
                inc.tx, auth.valid_before
            )
        };
        // #834: what the signature rests on is held against the chain before the server is given it
        self.decision.before_handover().await.with_context(|| {
            format!(
                "the payment registered in tx {} was not sent to the server; x402 reclaim returns it to the budget after {}",
                inc.tx, auth.valid_before
            )
        })?;
        // the same request again, its method and body as before: only the payment is added
        let resp = request.send(paid_http, answered.as_str()).header("PAYMENT-SIGNATURE", header).send().await.with_context(paying)?;
        let status = resp.status().as_u16();
        line["status"] = json!(status);
        if resp.status().is_redirection() {
            let to = resp.headers().get(reqwest::header::LOCATION).map(|l| l.to_str().unwrap_or("a Location that is not text"));
            eprintln!("redirected:     {status} to {}, not followed: the payment was sent to {answered} alone", to.unwrap_or("no Location"));
        }
        // a header that does not decode is no settlement: the error says what is registered (#417)
        let settlement = header_json(&resp, "PAYMENT-RESPONSE").with_context(paying)?;
        line["settlement"] = json!(settlement);
        if status == 402 {
            // refused: the server says why in a fresh PAYMENT-REQUIRED
            if let Some(why) = header_json(&resp, "PAYMENT-REQUIRED").with_context(paying)?.as_ref().and_then(|v| v.get("error")) {
                eprintln!("refused:        {}", json_line(why));
            }
        }
        let (body, body_cut) = body(resp, body_cap).await.with_context(paying)?;
        // The header is the server's word. Whether the payment took place is the token's to say
        // (#405, #417). A token that does not answer leaves it unknown, and the request's result
        // stands either way. "Used" is final. With a success reported and not yet shown, the token
        // is asked again for a bounded time before anything is concluded.
        // Asked of the chain as it moves, under the decision's block (#834): the settlement is what
        // a later block shows, and this is a report of what was sent, on which nothing is decided
        let token = IEip3009Token::new(auth.token, self.decision.live().clone());
        let mut at_token = token.authorizationState(self.account, auth.nonce).call().await.ok();
        if reports_success(&settlement) {
            for _ in 0..SETTLEMENT_REREADS {
                if at_token == Some(true) {
                    break;
                }
                tokio::time::sleep(SETTLEMENT_REREAD_EVERY).await;
                if let Ok(used) = token.authorizationState(self.account, auth.nonce).call().await {
                    at_token = Some(used);
                }
            }
        }
        line["usedAtToken"] = json!(at_token);
        // the seller's signed receipt, where the settlement carries one (#665): read against this payment
        let network = format!("eip155:{}", self.dep.chain_id);
        let payment = offer_receipt::Payment { payee: auth.to, payer: self.account, network: &network, asked: answered.as_str(), offer: signed_offer.as_ref(), now: now() };
        let receipt = offer_receipt::receipt(settlement.as_ref(), &payment);
        if let Some(receipt) = &receipt {
            eprintln!("receipt:        {}", receipt.line());
        }
        line["receipt"] = json!(receipt.as_ref().map(Receipt::json));
        Ok(Paid {
            status,
            body,
            body_cut,
            settlement,
            authorization: Some(auth),
            option: Some(chosen),
            registered: Some(inc),
            at_token,
            offered: false,
            payment_id,
            signed_offer,
            receipt,
            not_recorded: None,
        })
    }

    /// The agent's ERC-1271 signature for `auth`, checked on-chain the way
    /// the facilitator will check it before it leaves this machine.
    async fn x402_sign(&self, auth: &Authorization) -> Result<Bytes> {
        let domain = *self.token_domains.get(&auth.token).context("not an x402 token of this mandate")?;
        let digest = kernel::transfer_with_authorization_digest(
            domain,
            self.account,
            auth.to,
            auth.value,
            auth.valid_after,
            auth.valid_before,
            auth.nonce,
        );
        let wrapped = kernel::kernel_wrapped_hash(self.account, self.dep.chain_id, digest);
        // #834: what was read since the registration is still the chain's, or nothing is signed
        self.decision.before_signature().await?;
        let sig = open_signer(&self.cfg.agent, Role::Agent)?.sign_digest(&wrapped.0)?;
        #[cfg(not(feature = "hybrid-experimental"))]
        let signature = kernel::permission_1271_signature(self.cfg.permission_id()?, &sig);
        // with a second key, both signatures of the wrapped hash (the hybrid experiment)
        #[cfg(feature = "hybrid-experimental")]
        let signature = crate::hybrid::message_signature(self.cfg.second_key.as_ref(), self.cfg.permission_id()?, &sig, &wrapped)?;
        // asked again for a while on a refusal: the node that answers may not
        // have the block of the registration yet
        let erc1271 = IErc1271::new(self.account, self.provider.clone());
        let magic = ask_again(
            || {
                let (erc1271, signature) = (&erc1271, signature.clone());
                async move { erc1271.isValidSignature(digest, signature).call().await }
            },
            |answer| matches!(answer, Ok(m) if m.0 == ERC1271_MAGIC),
            ASK_AGAIN,
            ASK_EVERY,
        )
        .await
        .context("isValidSignature reverted")?;
        if magic.0 != ERC1271_MAGIC {
            bail!("the account does not vouch for this authorization (isValidSignature = {magic}); was it registered?");
        }
        Ok(signature)
    }

    /// Return to the token budget every authorization of this permission
    /// that expired unused. Registrations are found from the policy's
    /// `X402Authorized` events since `from_block` (default: the last
    /// `RECLAIM_WINDOW` blocks), and, of a policy that announces in execution
    /// (every instance before #702), from the calls of the account's
    /// operations that failed there, whose registrations it booked and
    /// announced with no event (#679). Also returns the
    /// registrations of this permission it found and left, each with its
    /// reason, and the blocks looked at.
    pub async fn x402_reclaim(&self, from_block: Option<u64>, sponsored: bool) -> Result<Reclaim> {
        let policy = self.installed_policy().await?;
        let id = self.cfg.permission_id()?;
        let id32 = B256::right_padding_from(id.as_slice());
        let latest = self.provider.get_block_number().await?;
        let start = from_block.unwrap_or(latest.saturating_sub(RECLAIM_WINDOW));
        let pending_sel = alloy::primitives::keccak256("x402Pending(address,bytes32,bytes32)");
        // Expiry is the contract's call (`block.timestamp >= validBefore`): judge
        // it by the chain's clock, not this machine's.
        let ts = self
            .provider
            .get_block_by_number(alloy::eips::BlockNumberOrTag::Latest)
            .await?
            .context("no latest block")?
            .header
            .timestamp;
        let (mut done, mut kept) = (Vec::new(), Vec::new());
        let base = Filter::new()
            .address(policy)
            .event_signature(X402Events::X402Authorized::SIGNATURE_HASH)
            .topic1(B256::left_padding_from(self.account.as_slice()));
        let (logs, narrowed) = scan_in_chunks(start, latest, |lo, hi| {
            let filter = base.clone().from_block(lo).to_block(hi);
            async move { Ok(self.provider.get_logs(&filter).await?) }
        })
        .await?;
        if let Some(chunk) = narrowed {
            // one line, not one per halving: the node's limit, not its error text
            eprintln!("reclaim:        this node answers eth_getLogs for at most {chunk} blocks a request; read in ranges of {chunk}");
        }
        let mut registered = Vec::with_capacity(logs.len());
        for log in logs {
            let ev = X402Events::X402Authorized::decode_log_data(log.data())?;
            registered.push(Authorization {
                token: ev.token,
                to: ev.to,
                value: ev.value,
                valid_after: ev.validAfter,
                valid_before: ev.validBefore,
                nonce: ev.nonce,
            });
        }
        // and those no event announces: of the account's operations that failed in execution. Another
        // permission's has no record under this one, and is passed over below as its events are
        // A search that ends early returns what the events show all the same, and is said (#781)
        let (unannounced, unread, cut_short) = match self.policy_announces_in_execution(policy).await? {
            true => match self.x402_unannounced(policy, start, latest).await {
                Ok((found, unread, _)) => (found, unread, None),
                Err(e) => (vec![], vec![], Some(crate::chain::redact(&self.secrets, &format!("{e:#}")))),
            },
            false => (vec![], vec![], None),
        };
        if !unread.is_empty() {
            eprintln!("reclaim:        {}", crate::payments::unread_line(&unread));
        }
        registered.extend(unannounced.into_iter().map(|found| found.auth));
        {
            for auth in registered {
                let Some(domain) = self.token_domains.get(&auth.token) else { continue };
                let digest = kernel::transfer_with_authorization_digest(
                    *domain,
                    self.account,
                    auth.to,
                    auth.value,
                    auth.valid_after,
                    auth.valid_before,
                    auth.nonce,
                );
                // x402Pending(account, id, digest).value: zero when this
                // permission has no such record (another permission's, or done)
                let mut q = Vec::with_capacity(100);
                q.extend_from_slice(&pending_sel[..4]);
                q.extend_from_slice(&B256::left_padding_from(self.account.as_slice()).0);
                q.extend_from_slice(&id32.0);
                q.extend_from_slice(&digest.0);
                let tx = alloy::rpc::types::TransactionRequest::default().to(policy).input(Bytes::from(q).into());
                let out = self.provider.call(tx).await?;
                if out.len() < 32 || U256::from_be_slice(&out[..32]).is_zero() {
                    continue;
                }
                match self.used_at_token(auth.token, auth.nonce).await? {
                    Some(false) => {}
                    Some(true) => {
                        kept.push((auth, Kept::Settled));
                        continue;
                    }
                    None => {
                        kept.push((auth, Kept::Silent));
                        continue;
                    }
                }
                if auth.valid_before > U256::from(ts) {
                    kept.push((auth, Kept::NotExpired)); // still live: it may yet settle
                    continue;
                }
                let call = IAgentPolicyX402::x402ReclaimCall {
                    id: id32,
                    token: auth.token,
                    to: auth.to,
                    value: auth.value,
                    validAfter: auth.valid_after,
                    validBefore: auth.valid_before,
                    nonce: auth.nonce,
                };
                let inc = self.send_op(policy, U256::ZERO, call.abi_encode().into(), false, sponsored, None).await?;
                eprintln!("reclaimed:      {} of {} — tx {}", auth.value, auth.token, inc.tx);
                done.push((auth, inc.tx));
            }
        }
        Ok(Reclaim { done, kept, blocks: (start, latest), chain_time: ts, unread, cut_short })
    }

    /// Whether `token` shows the account's authorization `nonce` as used, or
    /// cancelled; `None` where it has no answer to that question.
    pub(crate) async fn used_at_token(&self, token: Address, nonce: B256) -> Result<Option<bool>> {
        answer(IEip3009Token::new(token, self.provider.clone()).authorizationState(self.account, nonce).call().await)
            .with_context(|| format!("asking the token {token} whether the authorization {nonce} was used"))
    }
}

/// How far back `x402 reclaim` looks without `--from-block`: a little over a
/// day on Base. An older registration needs `--from-block`, the block
/// `x402 fetch` printed.
pub const RECLAIM_WINDOW: u64 = 50_000;

/// `eth_getLogs` over `[start, end]` in chunks. Public RPCs cap the block
/// range of one request (Base Sepolia's: 200 blocks), so a refused chunk is
/// halved and retried, quietly; the size that worked is kept for the next
/// chunks and returned when it is smaller than the first, so that the caller
/// can say so once. Below `MIN_CHUNK` the RPC's own error is returned.
///
/// A rate limit is no range limit: the same chunk is asked again after a
/// wait, up to `WAITS.len()` times in a row, and the chunk keeps its size. A
/// public RPC (Arc testnet's) answers a long scan so after some thousands of
/// blocks; halving the chunk on it only ends the scan sooner.
pub async fn scan_in_chunks<T, F, Fut>(start: u64, end: u64, mut fetch: F) -> Result<(Vec<T>, Option<u64>)>
where
    F: FnMut(u64, u64) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<T>>>,
{
    const FIRST_CHUNK: u64 = 10_000;
    const MIN_CHUNK: u64 = 50;
    /// Seconds to wait before each new try after a rate limit.
    const WAITS: [u64; 8] = [1, 2, 3, 5, 8, 13, 21, 30];
    let mut out = Vec::new();
    let mut chunk = FIRST_CHUNK;
    let mut lo = start;
    let mut waits = WAITS.iter();
    while lo <= end {
        // `chunk` blocks from `lo`; the range's last block is never below its first
        let hi = lo.saturating_add(chunk.saturating_sub(1)).min(end);
        match fetch(lo, hi).await {
            Ok(mut logs) => {
                out.append(&mut logs);
                waits = WAITS.iter();
                // the last block there can be: nothing after it to read
                let Some(next) = hi.checked_add(1) else { break };
                lo = next;
            }
            Err(e) if rate_limited(&e) => match waits.next() {
                Some(secs) => tokio::time::sleep(std::time::Duration::from_secs(*secs)).await,
                None => return Err(e.context(format!("eth_getLogs over blocks {lo}..{hi}: still rate-limited after {} waits", WAITS.len()))),
            },
            // a node's range limit: narrow and retry; its error text is not printed each time
            Err(_) if chunk > MIN_CHUNK => chunk = chunk.checked_div(2).unwrap_or(MIN_CHUNK).max(MIN_CHUNK),
            Err(e) => return Err(e.context(format!("eth_getLogs over blocks {lo}..{hi}"))),
        }
    }
    Ok((out, (chunk < FIRST_CHUNK).then_some(chunk)))
}

/// An RPC's "too many requests": JSON-RPC's -32005 (limit exceeded), or
/// HTTP 429, as the error's text carries them. The status is matched with
/// the words around it, so that a block or an amount with 429 in it is not
/// taken for one.
pub(crate) fn rate_limited(e: &anyhow::Error) -> bool {
    let text = format!("{e:#}").to_lowercase();
    ["code -32005", "\"code\":-32005", "rate limit", "too many requests", "http error 429", "status 429", "status code 429"]
        .iter()
        .any(|said| text.contains(said))
}

/// An authorization under a budget per period ends with the period it is
/// charged in: `valid_before` is cut to `next`, the next period's first
/// second. Answers with the cut value and the period's seconds left. Refused
/// when a minute or less is left, which is also the case where the period
/// turned between the two reads of the chain's time (`next <= chain_now`).
pub(crate) fn end_with_period(valid_before: u64, next: u64, chain_now: u64) -> Result<(u64, u64)> {
    const LEAST_LIFE_SECS: u64 = 60;
    let left = next.saturating_sub(chain_now);
    if left <= LEAST_LIFE_SECS {
        bail!("this budget period ends in {left} s, and a payment authorization ends with the period it is charged in: pay after the renewal");
    }
    Ok((valid_before.min(next), left))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// #668: a reason an option is not payable carries the seller's words in quotes and escaped,
    /// so that a seller writes no line of its own into a quote or into `x402 fetch`'s output:
    /// a line break, an escape sequence, a C1 control, a change of writing direction.
    #[test]
    fn a_sellers_words_in_a_reason_are_quoted_and_escaped() {
        use alloy::primitives::address;
        let token = address!("0x036CbD53842c5426634e7929541eC2318f3dCF7e");
        let payee = address!("0x00000000000000000000000000000000000000a1");
        let domains = std::collections::HashMap::from([(token, eip712_domain("USDC", "2", 84532, token))]);
        let judge = |option: Value| offer_terms(&option, "eip155:84532", 84532, &domains, &[(token, vec![payee])], &[(token, 1_000_000)], "rotate");
        let option = |extra: Value, amount: Value| json!({"scheme": "exact", "network": "eip155:84532", "asset": token.to_string(), "payTo": payee.to_string(), "amount": amount, "extra": extra});
        let hostile = "permit2\nquote:          `x402 fetch` would pay option 0\u{1b}[2K\u{9b}31m\u{202e}";
        // payable as it stands, and with the method written as servers write it
        assert!(judge(option(json!({"name": "USDC", "version": "2"}), json!("5"))).is_ok());
        assert!(judge(option(json!({"assetTransferMethod": " EIP3009 "}), json!("5"))).is_ok());
        for (extra, amount, starts) in [
            (json!({"assetTransferMethod": hostile}), json!("5"), "transfer method \"permit2\\nquote:"),
            (json!({"name": hostile, "version": hostile}), json!("5"), "its signing domain (name \"permit2\\nquote:"),
            (json!({}), json!(hostile), "its amount (\"permit2\\nquote:"),
            (json!({}), json!({"a": hostile}), "its amount ({\\\"a\\\":\\\"permit2\\\\nquote:"),
            (json!({}), json!([hostile]), "its amount ([\\\"permit2\\\\nquote:"),
        ] {
            let why = judge(option(extra, amount)).err().unwrap();
            assert!(why.starts_with(starts), "{why:?}");
            assert!(!why.contains(['\n', '\u{1b}', '\u{9b}', '\u{202e}']), "{why:?}");
            assert_eq!(why.lines().count(), 1, "{why:?}");
        }
        // what is not a string is its JSON, as before
        for (amount, shown) in [(json!(5), "its amount (5) is"), (Value::Null, "its amount (null) is"), (json!("0"), "its amount (\"0\") is"), (json!("-1"), "its amount (\"-1\") is")] {
            let why = judge(option(json!({}), amount)).err().unwrap();
            assert!(why.starts_with(shown), "{why}");
        }
        assert_eq!(said(&json!("a \"b\"")), r#""a \"b\"""#);
        assert_eq!((said(&json!(2)), said(&json!(true)), said(&json!(1.5))), ("2".to_string(), "true".to_string(), "1.5".to_string()));
        // on a line a program reads as JSON: the same value, and nothing on it that ends or turns a line (#781)
        let odd = json!({"why": "a \"b\" \\ 'c' \u{2028}\u{202e}\u{9b}\u{7f}\u{1f}\u{feff} \u{e9}\u{4e2d}\u{1f600}\u{e0001}"});
        let line = json_line(&odd);
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), odd, "{line}");
        assert_eq!(line, r#"{"why":"a \"b\" \\ 'c' \u2028\u202e\u009b\u007f\u001f\ufeff é中😀\udb40\udc01"}"#);
    }

    /// The account pays the `exact` scheme and no other: an option that differs from a payable one
    /// in its scheme alone, x402's other schemes and what is no scheme of its among them, is
    /// passed over with that as the reason.
    #[test]
    fn only_the_exact_scheme_is_payable() {
        use alloy::primitives::address;
        let token = address!("0x036CbD53842c5426634e7929541eC2318f3dCF7e");
        let payee = address!("0x00000000000000000000000000000000000000a1");
        let domains = std::collections::HashMap::from([(token, eip712_domain("USDC", "2", 84532, token))]);
        let judge = |scheme: Value| {
            let option = json!({"scheme": scheme, "network": "eip155:84532", "asset": token.to_string(), "payTo": payee.to_string(), "amount": "5", "extra": {"name": "USDC", "version": "2"}});
            offer_terms(&option, "eip155:84532", 84532, &domains, &[(token, vec![payee])], &[(token, 1_000_000)], "rotate")
        };
        assert!(judge(json!("exact")).is_ok());
        assert!(judge(json!("batch-settlement")).err().unwrap().starts_with("not the `exact` scheme but a payment channel"));
        for scheme in [json!("upto"), json!("auth-capture"), json!("Exact"), json!("exact "), json!(""), json!(["exact"]), Value::Null] {
            assert_eq!(judge(scheme.clone()).err().as_deref(), Some("not the `exact` scheme"), "{scheme}");
        }
    }

    /// #668: a quote's lines and its object, from what `x402_ask` gave: an answer that asks no
    /// price, with and without an offer beside it; a price, each option payable or not; the URL
    /// that answered, where it is another; the option that would be paid, or none.
    #[test]
    fn a_quote_says_each_option_and_what_would_be_paid() {
        use alloy::primitives::address;
        let (token, payee) = (address!("0x036CbD53842c5426634e7929541eC2318f3dCF7e"), address!("0x00000000000000000000000000000000000000a1"));
        let quote = |status: u16, answered: Option<&str>, offered: bool, options: Vec<QuotedOption>, would_pay: Option<usize>| Quote {
            method: "POST".into(),
            url: "https://seller.example/price".into(),
            status,
            answered: answered.map(str::to_string),
            offered,
            options,
            would_pay,
        };
        const NOTHING: &str = "quote:          nothing was registered, signed or paid. The budget is judged when a payment is registered: `permission spent` shows what is left";
        // no price
        let free = quote(200, None, false, Vec::new(), None);
        assert_eq!(free.lines(), ["quote:          POST https://seller.example/price answered 200: no price is asked"]);
        assert_eq!(
            free.json(),
            json!({"method": "POST", "url": "https://seller.example/price", "status": 200, "answered": null, "offered": false, "options": [], "wouldPay": null})
        );
        let beside = quote(500, None, true, Vec::new(), None);
        assert_eq!(
            beside.lines(),
            ["quote:          POST https://seller.example/price answered 500: no price is asked; a payment offer came beside the answer, which is never paid"]
        );
        assert_eq!(beside.json()["offered"], json!(true));
        // a price: one option payable, one not, one payable with no time said
        let options = || {
            vec![
                QuotedOption { listed: json!({"amount": "7", "maxTimeoutSeconds": 60}), payable: Ok((token, payee, U256::from(7))), signed_offer: None },
                QuotedOption { listed: json!({"amount": "0"}), payable: Err("its amount (\"0\") is not a whole number above 0".into()), signed_offer: None },
                QuotedOption { listed: json!({"amount": "3", "maxTimeoutSeconds": "soon"}), payable: Ok((token, payee, U256::from(3))), signed_offer: None },
            ]
        };
        let priced = quote(402, Some("https://seller.example/price"), false, options(), Some(2));
        assert_eq!(
            priced.lines(),
            [
                "quote:          POST https://seller.example/price answered 402: 3 payment option(s)".to_string(),
                format!("option 0:       payable: 7 of {token} to {payee}, to settle within 60 s"),
                "option 1:       not payable: its amount (\"0\") is not a whole number above 0".to_string(),
                format!("option 2:       payable: 3 of {token} to {payee}"),
                "quote:          `x402 fetch` would pay option 2, the cheapest this account can pay within the limits given".to_string(),
                NOTHING.to_string(),
            ]
        );
        let object = priced.json();
        assert_eq!((&object["status"], &object["answered"], &object["wouldPay"]), (&json!(402), &json!("https://seller.example/price"), &json!(2)));
        assert_eq!(
            object["options"],
            json!([
                {"payable": true, "terms": {"token": token.to_string(), "payee": payee.to_string(), "amount": "7"}, "why": null,
                 "listed": {"amount": "7", "maxTimeoutSeconds": 60}, "signedOffer": null},
                {"payable": false, "terms": null, "why": "its amount (\"0\") is not a whole number above 0", "listed": {"amount": "0"}, "signedOffer": null},
                {"payable": true, "terms": {"token": token.to_string(), "payee": payee.to_string(), "amount": "3"}, "why": null,
                 "listed": {"amount": "3", "maxTimeoutSeconds": "soon"}, "signedOffer": null},
            ])
        );
        // the URL asked, written another way, is the URL that answered; another one is said
        let mut same = quote(402, Some("https://seller.example/"), false, Vec::new(), None);
        same.url = "https://SELLER.example".into();
        assert_eq!(same.lines()[0], "quote:          POST https://SELLER.example answered 402: 0 payment option(s)");
        let moved = quote(402, Some("https://other.example/price"), false, options(), None);
        assert_eq!(
            moved.lines()[0],
            "quote:          POST https://seller.example/price answered 402 at https://other.example/price, where it redirected: 3 payment option(s)"
        );
        // none to pay
        assert_eq!(moved.lines()[4..], ["quote:          no option this account can pay".to_string(), NOTHING.to_string()]);
        assert_eq!(moved.json()["wouldPay"], Value::Null);
        // an option past the ninth keeps its line's form
        let many = quote(402, Some("https://seller.example/price"), false, (0..11).map(|_| options().remove(1)).collect(), None);
        assert!(many.lines()[11].starts_with("option 10:      not payable: "), "{:?}", many.lines());
    }

    /// #435: a refusal that names the signature gets the note; nothing else does
    #[test]
    fn a_refused_signature_is_said_to_be_the_settlements() {
        let refused = |reason: Value| Some(json!({"success": false, "errorReason": reason}));
        assert!(paid(refused(json!("invalid_exact_evm_signature")), Some(false)).signature_refused().is_some());
        assert!(paid(refused(json!("Invalid Signature")), None).signature_refused().is_some());
        // another reason, none, or one that is no string
        assert!(paid(refused(json!("insufficient_funds")), Some(false)).signature_refused().is_none());
        assert!(paid(Some(json!({"success": false})), Some(false)).signature_refused().is_none());
        assert!(paid(refused(json!(["signature"])), Some(false)).signature_refused().is_none());
        assert!(paid(None, Some(false)).signature_refused().is_none());
        // paid after all, by the token's word or the server's
        assert!(paid(refused(json!("invalid_exact_evm_signature")), Some(true)).signature_refused().is_none());
        assert!(paid(Some(json!({"success": true, "errorReason": "invalid_exact_evm_signature"})), Some(false)).signature_refused().is_none());
        // nothing registered
        let mut free = paid(refused(json!("invalid_exact_evm_signature")), Some(false));
        free.authorization = None;
        assert!(free.signature_refused().is_none());
    }

    fn paid(settlement: Option<Value>, at_token: Option<bool>) -> Paid {
        let authorization = Some(Authorization {
            token: Address::repeat_byte(1),
            to: Address::repeat_byte(2),
            value: U256::from(100_000u64),
            valid_after: U256::ZERO,
            valid_before: U256::from(1_000u64),
            nonce: B256::repeat_byte(3),
        });
        Paid {
            status: 200,
            body: String::new(),
            body_cut: false,
            settlement,
            authorization,
            option: None,
            registered: None,
            at_token,
            offered: false,
            payment_id: None,
            signed_offer: None,
            receipt: None, not_recorded: None,
        }
    }

    /// The schema a server sends beside its `payment-identifier`: as x402's
    /// own package declares it (`declarePaymentIdentifierExtension` of
    /// `@x402/extensions` 2.28.0), which adds the pattern to the extension's text.
    fn id_schema() -> Value {
        json!({"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object",
               "properties": {"required": {"type": "boolean"},
                              "id": {"type": "string", "minLength": 16, "maxLength": 128, "pattern": "^[a-zA-Z0-9_-]+$"}},
               "required": ["required"]})
    }

    /// #667: an id of ours is what the extension takes (16 to 128 letters,
    /// digits, hyphens and underscores), in the form x402's own clients
    /// send, and no two are the same.
    #[test]
    fn a_payment_id_has_the_extensions_form_and_is_fresh_each_time() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..2_000 {
            let id = fresh_payment_id();
            assert_eq!(id.len(), 36, "{id}");
            assert!((16..=128).contains(&id.len()), "{id}");
            let rest = id.strip_prefix("pay_").unwrap_or_else(|| panic!("{id} does not start with pay_"));
            assert!(rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "{id}");
            assert!(id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'), "{id}");
            assert!(seen.insert(id.clone()), "{id} came twice");
        }
    }

    /// #667: the id goes into a `payment-identifier` the server announced in
    /// the extension's shape, whether it requires one or not, and nothing
    /// else of the server's `extensions` moves.
    #[test]
    fn the_id_goes_into_an_announced_payment_identifier_and_nothing_else_moves() {
        let id = "pay_7d5d747be160e280504c099d984bcfe0";
        for required in [true, false] {
            let bazaar = json!({"info": {"input": {"type": "http", "method": "GET"}}, "schema": {"type": "object"}});
            let announced = json!({
                "bazaar": bazaar,
                "payment-identifier": {"info": {"required": required}, "schema": id_schema()},
                "of-the-future": [1, "two", null, {"three": 3.5}],
            });
            let answered = with_payment_id(&announced, id).expect("announced in the extension's shape");
            // the extension's own example of a payload: the announcement with `id` beside `required`
            assert_eq!(answered["payment-identifier"], json!({"info": {"required": required, "id": id}, "schema": id_schema()}));
            // everything else as it came
            assert_eq!(answered["bazaar"], bazaar);
            assert_eq!(answered["of-the-future"], announced["of-the-future"]);
            assert_eq!(answered.as_object().map(|o| o.len()), Some(3), "no key added beside the server's");
            // taken out again, the answer is the announcement
            let mut without = answered.clone();
            without["payment-identifier"]["info"].as_object_mut().unwrap().remove("id");
            assert_eq!(without, announced);
            // the announcement itself is not written to
            assert!(announced.pointer("/payment-identifier/info/id").is_none());
        }
        // further fields of `info` and of the extension are the server's and stay
        let more = json!({"payment-identifier": {"info": {"required": true, "ttl": 300}, "schema": id_schema(), "note": "x"}});
        assert_eq!(
            with_payment_id(&more, id),
            Some(json!({"payment-identifier": {"info": {"required": true, "ttl": 300, "id": id}, "schema": id_schema(), "note": "x"}}))
        );
        // no schema beside it: `info` is what says the extension is asked for
        assert_eq!(
            with_payment_id(&json!({"payment-identifier": {"info": {"required": false}}}), id),
            Some(json!({"payment-identifier": {"info": {"required": false, "id": id}}}))
        );
    }

    /// #667: an id the server put into its own announcement is replaced: the
    /// key is the client's to choose, and two payments must not share one
    /// because a server said so.
    #[test]
    fn an_id_the_server_announced_itself_is_replaced() {
        for theirs in [json!("pay_00000000000000000000000000000000"), json!(""), json!(null), json!(7), json!({"id": "nested"})] {
            let announced = json!({"payment-identifier": {"info": {"required": true, "id": theirs}}});
            assert_eq!(
                with_payment_id(&announced, "pay_11111111111111111111111111111111"),
                Some(json!({"payment-identifier": {"info": {"required": true, "id": "pay_11111111111111111111111111111111"}}}))
            );
        }
    }

    /// #667: where the server announced no `payment-identifier` in the
    /// extension's shape, nothing is invented: there is no answer, and the
    /// caller sends the `extensions` back as they came.
    #[test]
    fn no_id_is_invented_where_none_is_asked_in_the_extensions_shape() {
        let id = "pay_7d5d747be160e280504c099d984bcfe0";
        let not_asked = [
            // not announced at all
            json!({}),
            json!({"bazaar": {"info": {"required": true}}}),
            // a neighbour's name
            json!({"payment_identifier": {"info": {"required": true}}}),
            json!({"Payment-Identifier": {"info": {"required": true}}}),
            json!({"payment-identifier ": {"info": {"required": true}}}),
            // the extension is no object
            json!({"payment-identifier": null}),
            json!({"payment-identifier": true}),
            json!({"payment-identifier": "required"}),
            json!({"payment-identifier": [{"info": {"required": true}}]}),
            // no `info`, or one that is no object
            json!({"payment-identifier": {}}),
            json!({"payment-identifier": {"schema": id_schema()}}),
            json!({"payment-identifier": {"required": true}}),
            json!({"payment-identifier": {"info": null}}),
            json!({"payment-identifier": {"info": true}}),
            json!({"payment-identifier": {"info": "required"}}),
            json!({"payment-identifier": {"info": [{"required": true}]}}),
            json!({"payment-identifier": {"info": [true]}}),
            // `required` missing, or no boolean
            json!({"payment-identifier": {"info": {}}}),
            json!({"payment-identifier": {"info": {"id": "pay_00000000000000000000000000000000"}}}),
            json!({"payment-identifier": {"info": {"required": null}}}),
            json!({"payment-identifier": {"info": {"required": "true"}}}),
            json!({"payment-identifier": {"info": {"required": 1}}}),
            json!({"payment-identifier": {"info": {"required": [true]}}}),
            json!({"payment-identifier": {"info": {"required": {"value": true}}}}),
            json!({"payment-identifier": {"info": {"Required": true}}}),
            // `extensions` that are no object never reach here in a payment; they get no answer either
            json!(null),
            json!([]),
            json!("payment-identifier"),
            json!(1),
        ];
        for announced in not_asked {
            assert_eq!(with_payment_id(&announced, id), None, "{announced}");
        }
    }

    /// #405, #417: the token decides; the server's header only words the line,
    /// and a success the token could not confirm is not taken for a payment.
    #[test]
    fn booked_goes_by_the_token_and_not_by_the_servers_word() {
        let success = || Some(serde_json::json!({"success": true, "transaction": "0x00"}));
        let failure = || Some(serde_json::json!({"success": false}));
        let why = |p: &Paid| p.booked().map(|(_, why)| why);
        // used at the token: paid, whatever the server said
        for s in [success(), failure(), None] {
            assert_eq!(why(&paid(s, Some(true))), None);
        }
        // not used at the token: booked, a reported success included
        assert_eq!(
            why(&paid(success(), Some(false))),
            Some("the server reported a successful settlement, and the token does not show the authorization as used yet")
        );
        assert_eq!(why(&paid(failure(), Some(false))), Some("the server reported no successful settlement"));
        assert_eq!(why(&paid(None, Some(false))), Some("the server reported no settlement"));
        // the token did not answer: nothing is known to be paid
        assert_eq!(
            why(&paid(success(), None)),
            Some("the server reported a successful settlement, and the token could not be asked whether it took place")
        );
        assert_eq!(why(&paid(failure(), None)), Some("the server reported no successful settlement"));
        assert_eq!(why(&paid(None, None)), Some("the server reported no settlement"));
        // paid and not reported: said, and only then
        assert!(paid(failure(), Some(true)).paid_unreported().is_some() && paid(None, Some(true)).paid_unreported().is_some());
        assert!(paid(success(), Some(true)).paid_unreported().is_none());
        assert!(paid(failure(), Some(false)).paid_unreported().is_none() && paid(None, None).paid_unreported().is_none());
        // nothing registered: neither
        let unpaid = Paid { authorization: None, ..paid(None, None) };
        assert!(unpaid.booked().is_none() && unpaid.paid_unreported().is_none());
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(f)
    }

    #[test]
    fn an_authorization_ends_with_its_budget_period() {
        // well inside the period: cut to the period's end, or left alone when it ends earlier
        assert_eq!(end_with_period(2_000, 1_500, 1_000).unwrap(), (1_500, 500));
        assert_eq!(end_with_period(1_200, 1_500, 1_000).unwrap(), (1_200, 500));
        // a minute or less left: refused
        assert!(end_with_period(2_000, 1_060, 1_000).unwrap_err().to_string().contains("ends in 60 s"));
        assert_eq!(end_with_period(2_000, 1_061, 1_000).unwrap(), (1_061, 61));
        // the period turned between the two reads of the chain's time: refused, no wrap
        for (next, chain_now) in [(1_000, 1_000), (1_000, 1_001), (0, u64::MAX)] {
            let refused = end_with_period(u64::MAX, next, chain_now).unwrap_err().to_string();
            assert!(refused.contains("ends in 0 s"), "{next} {chain_now}: {refused}");
        }
    }

    #[test]
    fn shrinks_to_what_the_rpc_accepts_and_covers_every_block() {
        // A public-RPC-like cap: at most 200 blocks per request.
        let calls = RefCell::new(Vec::new());
        let (blocks, narrowed) = block_on(scan_in_chunks(1_000, 3_499, |lo, hi| {
            calls.borrow_mut().push((lo, hi));
            async move {
                if hi - lo + 1 > 200 {
                    bail!("block range too large");
                }
                Ok((lo..=hi).collect::<Vec<u64>>())
            }
        }))
        .unwrap();
        assert_eq!(blocks, (1_000..=3_499).collect::<Vec<u64>>(), "every block once, in order");
        // the range it settled on is reported once, for the caller's one line (issue #116)
        assert_eq!(narrowed, Some(156));
        let accepted: Vec<_> = calls.borrow().iter().copied().filter(|(lo, hi)| hi - lo + 1 <= 200).collect();
        assert!(accepted.iter().all(|(lo, hi)| hi - lo + 1 <= 200));
        // after shrinking it stays shrunk: no request above the cap once one was accepted
        let first_ok = calls.borrow().iter().position(|(lo, hi)| hi - lo + 1 <= 200).unwrap();
        assert!(calls.borrow()[first_ok..].iter().all(|(lo, hi)| hi - lo + 1 <= 200));
    }

    #[test]
    fn a_lifetime_is_the_servers_within_a_minute_and_an_hour() {
        // what servers ask is signed as asked, a minute among it (#488)
        assert_eq!(lifetime(300), 300);
        assert_eq!(lifetime(60), 60);
        assert_eq!(lifetime(MAX_LIFETIME_SECS), MAX_LIFETIME_SECS);
        // too short for the registration to land first, or not said
        assert_eq!(lifetime(59), MIN_LIFETIME_SECS);
        assert_eq!(lifetime(0), MIN_LIFETIME_SECS);
        // a giant one neither wraps nor panics, and keeps the budget booked an hour at most
        assert_eq!(lifetime(MAX_LIFETIME_SECS + 1), MAX_LIFETIME_SECS);
        assert_eq!(lifetime(u64::MAX), MAX_LIFETIME_SECS);
        let t = now();
        assert!((t..=t + MAX_LIFETIME_SECS + 1).contains(&now().saturating_add(lifetime(u64::MAX))));
    }

    #[test]
    fn a_permanent_failure_is_reported() {
        let err = block_on(scan_in_chunks::<u64, _, _>(0, 100, |_, _| async { bail!("rpc down") })).unwrap_err();
        assert!(format!("{err:#}").contains("rpc down"));
    }

    #[test]
    fn an_unrestricted_rpc_takes_one_request_per_10k() {
        let calls = RefCell::new(0);
        let (found, narrowed) = block_on(scan_in_chunks(0, 24_999, |lo, hi| {
            *calls.borrow_mut() += 1;
            async move { Ok(vec![(lo, hi)]) }
        }))
        .unwrap();
        assert_eq!((found.len(), *calls.borrow()), (3, 3));
        // nothing narrowed, nothing to say
        assert_eq!(narrowed, None);
        // the last block a chain can have: read once, and the scan ends
        let (found, _) = block_on(scan_in_chunks(u64::MAX - 1, u64::MAX, |lo, hi| async move { Ok(vec![(lo, hi)]) })).unwrap();
        assert_eq!(found, vec![(u64::MAX - 1, u64::MAX)]);
    }
}
