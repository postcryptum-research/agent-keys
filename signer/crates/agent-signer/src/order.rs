//! Orders at a trading venue under the mandate (issue #80).
//!
//! An order is not a call the agent makes at the venue. The agent registers
//! it with the policy (`AgentPolicy.orderRegister`): the policy asks the
//! venue's decoder whether the order is within the owner's terms, charges
//! the sold amount to the token's budget, and from then on the account
//! vouches for exactly that order when the venue asks (ERC-1271). The venue
//! takes the tokens through the allowance the owner gave with the mandate.
//!
//! `order sell` registers an order and prints it with the agent's signature,
//! in the form the venue's order book takes. It sends it nowhere: handing the
//! order to an order book is what makes it live.
//!
//! A swap is the other kind of venue: a call the account makes itself, at a
//! router, in the same operation that registers it. `order swap` sends both
//! as one operation; nothing is left to be filled later. `order call` does
//! the same for a call at a venue of rules, where the owner wrote a rule for
//! every argument word of each function the agent may call.

use alloy::eips::BlockId;
use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::providers::Provider;
use alloy::rpc::types::TransactionRequest;
use alloy::transports::http::reqwest;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

use crate::abi::{IErc1271, IErc20Allowance};
use rand_core::{OsRng, RngCore};

use crate::agent::{open_signer, Role, VenueEntry, VenueKind};
use crate::chain::{ask_again, Session, VenueOnChain, ASK_AGAIN, ASK_EVERY};
use crate::kernel::{self, CowSellOrder, OneInchOrder, SwapOrder};
use owner_core::review::RENEWS;

const ERC1271_MAGIC: [u8; 4] = [0x16, 0x26, 0xba, 0x7e];

/// A venue's operation that failed, said as `said` (not made, nothing
/// charged; or included and reverted, charged). An operation that went out
/// and was not seen included says so itself ([`MayBeIncluded`]) and is passed
/// on as it is: "not made" would be wrong for it. So does one whose `--nonce`
/// an included operation used ([`NonceUsed`]): that operation may be this step.
///
/// [`MayBeIncluded`]: crate::chain::MayBeIncluded
/// [`NonceUsed`]: crate::chain::NonceUsed
pub(crate) fn not_made(e: anyhow::Error, said: impl std::fmt::Display + Send + Sync + 'static) -> anyhow::Error {
    if e.downcast_ref::<crate::chain::MayBeIncluded>().is_some() || e.downcast_ref::<crate::chain::NonceUsed>().is_some() {
        e
    } else {
        e.context(said)
    }
}

/// An order in its venue's own form.
pub enum VenueOrder {
    Cow(CowSellOrder),
    OneInch(OneInchOrder),
}

/// A swap as the chain has it.
pub struct Swapped {
    pub tx: B256,
    pub block: u64,
    /// The amount sold, as asked.
    pub sold: U256,
    /// By how much the account's balance of the bought token grew in the swap's block.
    pub bought: U256,
    /// The least the router was told to pay, or revert.
    pub least: U256,
    /// The router the swap was made at: the venue's own contract.
    pub router: Address,
}

impl Swapped {
    pub fn json(&self) -> Value {
        json!({
            "tx": self.tx.to_string(),
            "block": self.block,
            "sold": self.sold.to_string(),
            "bought": self.bought.to_string(),
            "leastBought": self.least.to_string(),
            "router": self.router.to_string(),
        })
    }
}

/// A call at a venue of rules as the chain has it.
pub struct Called {
    pub tx: B256,
    pub block: u64,
    /// The contract the call was made at: the venue's own.
    pub venue: Address,
    /// The token the call's charged word is in; zero where its function charges nothing.
    pub token: Address,
    /// The amount charged to that token's budget.
    pub charged: U256,
    /// The operation's EntryPoint nonce, for `--nonce` of a retry.
    pub nonce: U256,
    pub user_op_hash: B256,
}

impl Called {
    pub fn json(&self) -> Value {
        json!({
            "tx": self.tx.to_string(),
            "block": self.block,
            "venue": self.venue.to_string(),
            "chargedToken": self.token.to_string(),
            "charged": self.charged.to_string(),
            "nonce": format!("{:#x}", self.nonce),
            "userOpHash": self.user_op_hash.to_string(),
        })
    }
}

/// A registered order, ready for the venue.
pub struct Placed {
    pub order: VenueOrder,
    /// CoW Swap: the document the order's `appData` is the hash of, where
    /// the config has it (#670).
    pub app_data_document: Option<String>,
    pub digest: B256,
    pub signature: Bytes,
    pub tx: B256,
    pub account: Address,
}

impl Placed {
    /// The order as its venue takes it.
    pub fn json(&self) -> Value {
        match &self.order {
            VenueOrder::Cow(o) => self.cow_json(o),
            VenueOrder::OneInch(o) => self.one_inch_json(o),
        }
    }

    /// As 1inch's order book takes an order (`POST /orderbook/v4.1/<chain>`):
    /// its hash, the signature and the eight fields, with no extension.
    /// `order` is the same eight words ABI-encoded, for a taker that fills at
    /// the router itself (`fillContractOrder(order, signature, makingAmount, 1 << 255)`).
    fn one_inch_json(&self, o: &OneInchOrder) -> Value {
        json!({
            "orderHash": self.digest.to_string(),
            "signature": self.signature.to_string(),
            "data": {
                "salt": o.salt.to_string(),
                "maker": o.maker.to_string(),
                "receiver": Address::ZERO.to_string(),
                "makerAsset": o.maker_asset.to_string(),
                "takerAsset": o.taker_asset.to_string(),
                "makingAmount": o.making_amount.to_string(),
                "takingAmount": o.taking_amount.to_string(),
                "makerTraits": o.traits().map(|t| t.to_string()),
                "extension": "0x",
            },
            "order": o.encode().map(|b| b.to_string()),
            "expiration": o.expiration,
            "registeredIn": self.tx.to_string(),
        })
    }

    /// As CoW's order book takes an order (`POST /api/v1/orders`). Its uid
    /// is digest ‖ owner ‖ validTo.
    fn cow_json(&self, o: &CowSellOrder) -> Value {
        let uid: Bytes = [self.digest.as_slice(), self.account.as_slice(), &o.valid_to.to_be_bytes()].concat().into();
        let mut order = json!({
            "sellToken": o.sell_token.to_string(),
            "buyToken": o.buy_token.to_string(),
            "receiver": Address::ZERO.to_string(),
            "sellAmount": o.sell_amount.to_string(),
            "buyAmount": o.buy_amount.to_string(),
            "validTo": o.valid_to,
            "appData": o.app_data.to_string(),
            "feeAmount": "0",
            "kind": "sell",
            "partiallyFillable": false,
            "sellTokenBalance": "erc20",
            "buyTokenBalance": "erc20",
            "signingScheme": "eip1271",
            "signature": self.signature.to_string(),
            "from": self.account.to_string(),
            "uid": uid.to_string(),
            "registeredIn": self.tx.to_string(),
        });
        // The signed order carries the hash. Where the config has the document, the order book gets
        // the document itself, which it must know to act on the order, and the hash to check it
        // against (#670): CoW's order book takes `appData` in either form.
        if let Some(document) = &self.app_data_document {
            order["appData"] = json!(document);
            order["appDataHash"] = json!(o.app_data.to_string());
        }
        order
    }
}

/// What CoW's order book did with a document handed to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    New,
    AlreadyThere,
}

/// Hands `document` to the CoW order book at `order_book` (`PUT
/// /api/v1/app_data/{hash}`) and reads it back (`GET`), so that an order
/// carrying the hash alone is one that order book can act on (#670). The
/// order book's answers are held to ours: the hash it names for the
/// document, and the document it returns for the hash, byte for byte.
pub async fn register_app_data(http: &reqwest::Client, order_book: &str, document: &str) -> Result<Stored> {
    /// The most of an answer that is read.
    const CAP: usize = 64 * 1024;
    let base: reqwest::Url = order_book.parse().with_context(|| format!("the order book's address {order_book} is not a URL"))?;
    if base.scheme() != "https" && !crate::chain::on_this_machine(&base).is_some_and(|_| base.scheme() == "http") {
        bail!("the order book's address {order_book} is not an https URL: its answer says whether the document is registered");
    }
    let hash = owner_core::app_data::hash(document);
    let url = format!("{}/api/v1/app_data/{hash}", order_book.trim_end_matches('/'));
    // the order book's words, escaped and cut: they go into an error as what it said
    let said = |text: &str| format!("\"{}\"", text.chars().take(400).collect::<String>().escape_debug());

    let resp = http.put(&url).json(&json!({"fullAppData": document})).send().await.with_context(|| format!("handing the document to the order book at {url}"))?;
    let status = resp.status().as_u16();
    let (text, _) = crate::x402::body(resp, Some(CAP)).await?;
    let stored = match status {
        201 => Stored::New,
        200 => Stored::AlreadyThere,
        _ => bail!("the order book did not take the document: {url} answered {status}, {}", said(&text)),
    };
    let named: Option<B256> = serde_json::from_str::<String>(&text).ok().and_then(|h| h.parse().ok());
    if named != Some(hash) {
        bail!("the order book answered {} where the document's hash is {hash}: it is not registered there under this hash", said(&text));
    }

    let resp = http.get(&url).send().await.with_context(|| format!("reading the document back from {url}"))?;
    let status = resp.status().as_u16();
    let (text, cut) = crate::x402::body(resp, Some(CAP)).await?;
    if status != 200 || cut {
        bail!("the order book took the document and does not return it: {url} answered {status}, {}", said(&text));
    }
    let back = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("fullAppData").and_then(Value::as_str).map(str::to_string));
    if back.as_deref() != Some(document) {
        bail!("the order book returns another document for {hash} than the one handed to it: {}", said(&text));
    }
    Ok(stored)
}

impl Session {
    /// The config's venue: the named one, or the only one.
    pub(crate) fn venue(&self, decoder: Option<Address>) -> Result<(&VenueEntry, &VenueOnChain)> {
        let venues = &self.cfg.policy.venues;
        let v = match decoder {
            Some(d) => venues.iter().find(|v| v.decoder == d).with_context(|| format!("{d} is not a venue decoder of this config"))?,
            None if venues.len() == 1 => &venues[0],
            None if venues.is_empty() => bail!("the config's mandate has no `venues`"),
            None => bail!("the config has several venues: name one with --venue <decoder>"),
        };
        Ok((v, self.venues.get(&v.decoder).context("venue not read from the chain")?))
    }

    /// A sale against the config's terms and the account's funds, before
    /// anything is signed: the pair is listed, the price is not under its
    /// lowest, something is sold, and the venue's allowance and the
    /// account's balance cover it. `what` is "order" or "swap".
    async fn check_sale(
        &self,
        v: &VenueEntry,
        on: &VenueOnChain,
        what: &str,
        sell_token: Address,
        buy_token: Address,
        sell_amount: U256,
        buy_amount: U256,
    ) -> Result<()> {
        let pair = v
            .pairs
            .iter()
            .find(|p| p.sell_token == sell_token && p.buy_token == buy_token)
            .with_context(|| format!("selling {sell_token} for {buy_token} is not a pair of this mandate"))?;
        let (min_buy, per_sell): (U256, U256) = (pair.min_buy.parse().context("minBuy")?, pair.per_sell.parse().context("perSell")?);
        let enough = match (buy_amount.checked_mul(per_sell), sell_amount.checked_mul(min_buy)) {
            (Some(offered), Some(least)) => offered >= least,
            _ => bail!("the amounts are too large to compare with the lowest price"),
        };
        if !enough {
            bail!("{buy_amount} for {sell_amount} is below the mandate's lowest price ({min_buy} per {per_sell})");
        }
        if sell_amount.is_zero() {
            bail!("an {what} that sells nothing");
        }
        let token = IErc20Allowance::new(sell_token, self.provider.clone());
        let allowed = token.allowance(self.account, on.spender).call().await.context("reading the venue's allowance")?;
        if allowed < sell_amount {
            bail!(
                "the account lets the venue's spender {} take {allowed} of {sell_token}, less than this {what} sells: the owner gives the allowance with the mandate and renews it with `permission allowance`",
                on.spender
            );
        }
        let balance = token.balanceOf(self.account).call().await.context("reading the account's balance")?;
        if balance < sell_amount {
            bail!("the account holds {balance} of {sell_token}, less than this {what} sells");
        }
        Ok(())
    }

    /// Swap at a router under the mandate, at a venue of kind `uniswap`: one
    /// operation of two calls, the swap's registration with the policy and
    /// the router call the venue's decoder builds (`SwapRouter02Decoder`):
    /// the bought token to the account, no native value, no price limit.
    /// The policy admits that call only as the leg after its registration.
    ///
    /// Checked here first against the config's terms; the policy's own check
    /// is the one that counts. The amount sold is charged to the token's
    /// budget when the operation is validated: a swap that reverts when it
    /// runs (the market moved under `buy_amount`) was charged all the same,
    /// and the charge is not given back (`RENEWS`). The operation's
    /// calls are run before anything is sent, so a swap that would revert
    /// now is found then and costs nothing; one that reverts because the
    /// pool moved in between is the case that is charged.
    pub async fn order_swap(
        &self,
        decoder: Option<Address>,
        sell_token: Address,
        buy_token: Address,
        sell_amount: U256,
        buy_amount: U256,
        fee: u32,
        sponsored: bool,
    ) -> Result<Swapped> {
        let (v, on) = self.venue(decoder)?;
        match v.kind {
            VenueKind::Uniswap => {}
            VenueKind::Rules => bail!("the venue {} takes calls, not swaps: `order call`", v.decoder),
            VenueKind::Cowswap | VenueKind::OneInch => bail!("the venue {} takes orders, not swaps: `order sell`", v.decoder),
            VenueKind::Seaport => bail!("the venue {} takes bids at Seaport, which this CLI does not build: an agent builds the order with its own tooling and registers it under the mandate", v.decoder),
            VenueKind::Gateway => bail!("the venue {} takes transfers at Circle's Gateway: `gateway deposit`, `gateway transfer`", v.decoder),
            VenueKind::Jobs => bail!("the venue {} takes jobs at an escrow: `job open`, `job fund`, `job refund`", v.decoder),
            VenueKind::Channels => bail!("the venue {} takes deposits into payment channels: `channel pay`, `channel withdraw`", v.decoder),
        }
        let config = v.config()?;
        self.check_sale(v, on, "swap", sell_token, buy_token, sell_amount, buy_amount).await?;
        let swap = SwapOrder { token_in: sell_token, token_out: buy_token, fee, amount_in: sell_amount, amount_out_minimum: buy_amount };
        let fits = "the fee tier does not fit the router's 24 bits";
        let (encoded, call) = (swap.encode().context(fits)?, swap.call(self.account).context(fits)?);
        // The decoder's own word on the call: it builds the bytes the policy
        // will hold the next leg to. Other bytes here would be refused there,
        // after the gas was spent on finding out.
        let d = crate::abi::IVenueDecoder::new(v.decoder, self.provider.clone());
        let theirs = d.swapCall(self.account, encoded.clone()).call().await.context("asking the venue's decoder for the swap's call")?;
        if theirs != call {
            bail!("the decoder {} builds another call for this swap than this tool does: nothing was sent", v.decoder);
        }
        eprintln!("swap:           sell {sell_amount} of {sell_token} for at least {buy_amount} of {buy_token}, in the pool of fee tier {fee}");

        let policy = self.installed_policy().await?;
        let bought = IErc20Allowance::new(buy_token, self.provider.clone());
        let before = bought.balanceOf(self.account).call().await.context("reading the account's balance of the bought token")?;
        // the registration, then the call it admits: two legs of one operation
        let batch = vec![(policy, U256::ZERO, kernel::order_register_calldata(v.decoder, &config, &encoded)), (on.place, U256::ZERO, call)];
        let inc = self
            .send_batch(batch, false, sponsored, None)
            .await
            .map_err(|e| not_made(e, format!("the swap was not made. If nothing was sent (the calls were run first and one reverted, or the mandate refused), nothing was charged. If the operation was included and its execution reverted, the amount sold was charged to the token's budget all the same, and is not given back: {RENEWS}")))?;
        // the receipt's node has the block; another may lag behind it
        let mut after = None;
        for _ in 0..15 {
            if let Ok(b) = bought.balanceOf(self.account).block(BlockId::number(inc.block)).call().await {
                after = Some(b);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        let after = after.with_context(|| format!("the swap is in tx {} (block {}), and no node served that block within 15 s to read what was bought", inc.tx, inc.block))?;
        Ok(Swapped { tx: inc.tx, block: inc.block, sold: sell_amount, bought: after.saturating_sub(before), least: buy_amount, router: on.place })
    }

    /// A call at a venue of rules (kind `rules`, `CallRulesDecoder`): one
    /// operation of two calls, the call's registration with the policy and
    /// the call itself, at the venue's one contract. The decoder holds every
    /// argument word of `data` to the owner's rule for it.
    ///
    /// The decoder is asked first, so that a call the rules refuse costs no
    /// operation; the policy asks it again, and that is the check that
    /// counts. Where the function charges a word, the amount is charged to
    /// the token's budget when the operation is validated: a call that
    /// reverts when it runs was charged all the same, and the charge is not
    /// given back (`RENEWS`).
    ///
    /// `allowances` (`<token>:<spender>:<amount>` each) are for a function
    /// that pulls a token it does not charge, as a second token of a
    /// liquidity position (#242): the operation opens each allowance before
    /// the registration and takes it back after the call. The mandate judges
    /// those legs by the allow-list, so the token is one it limits and lets
    /// the agent approve, and the amount is charged under that token's limit.
    ///
    /// `pinned` is the EntryPoint nonce of an earlier attempt of the same
    /// call (`--nonce`, as for `op send`): a retry after a timeout is then
    /// that operation again, included once at most, and refused once it was.
    pub async fn order_call(&self, decoder: Option<Address>, data: Bytes, allowances: &[String], sponsored: bool, pinned: Option<U256>) -> Result<Called> {
        let (v, on) = self.venue(decoder)?;
        if v.kind != VenueKind::Rules {
            bail!("the venue {} is not a venue of rules: `order sell` places an order, `order swap` makes a swap, `job` opens and funds a job, `channel pay` pays requests through a channel", v.decoder);
        }
        let config = v.config()?;
        let d = crate::abi::IVenueDecoder::new(v.decoder, self.provider.clone());
        let judged = d
            .judge(self.account, config.clone(), data.clone())
            .call()
            .await
            .with_context(|| format!("the rules of the venue {} refuse this call: its function is not listed, it is not as long as its rules, or an argument does not pass its rule", v.decoder))?;
        // what the function charges, if it charges: the venue's allowance and the account's balance cover it
        if !judged.mostSold.is_zero() {
            let token = IErc20Allowance::new(judged.sellToken, self.provider.clone());
            let allowed = token.allowance(self.account, on.spender).call().await.context("reading the venue's allowance")?;
            if allowed < judged.mostSold {
                bail!(
                    "the account lets the venue's spender {} take {allowed} of {}, less than this call is charged: the owner gives the allowance with the mandate and renews it with `permission allowance`",
                    on.spender,
                    judged.sellToken
                );
            }
            let balance = token.balanceOf(self.account).call().await.context("reading the account's balance")?;
            if balance < judged.mostSold {
                bail!("the account holds {balance} of {}, less than this call is charged", judged.sellToken);
            }
        }
        eprintln!("call:           {} bytes to {}, charged {} of {}", data.len(), on.place, judged.mostSold, judged.sellToken);

        let policy = self.installed_policy().await?;
        // the registration, then the call it admits: two legs of one operation, next to
        // each other as the policy requires, between the allowances opened and taken back
        let (mut batch, closing) = crate::chain::allowance_legs(allowances)?;
        if !batch.is_empty() {
            eprintln!("allowances:     {} opened before the call and taken back after it, each charged under its token's limit", batch.len());
        }
        batch.push((policy, U256::ZERO, kernel::order_register_calldata(v.decoder, &config, &data)));
        batch.push((on.place, U256::ZERO, data));
        batch.extend(closing);
        let inc = self
            .send_batch(batch, false, sponsored, pinned)
            .await
            .map_err(|e| not_made(e, format!("the call was not made. If nothing was sent (the calls were run first and one reverted, or the mandate refused), nothing was charged. If the operation was included and its execution reverted, what the call is charged was charged to the token's budget all the same, and is not given back: {RENEWS}")))?;
        Ok(Called { tx: inc.tx, block: inc.block, venue: on.place, token: judged.sellToken, charged: judged.mostSold, nonce: inc.nonce, user_op_hash: inc.user_op_hash })
    }

    /// Register a sell order under the mandate and sign it. Checked here
    /// first against the config's terms, so that an order the policy would
    /// refuse costs no operation; the policy's own check is the one that
    /// counts.
    pub async fn order_sell(
        &self,
        decoder: Option<Address>,
        sell_token: Address,
        buy_token: Address,
        sell_amount: U256,
        buy_amount: U256,
        valid_for: u32,
        sponsored: bool,
    ) -> Result<Placed> {
        let (v, on) = self.venue(decoder)?;
        let config = v.config()?;
        match v.kind {
            VenueKind::Uniswap => bail!("the venue {} takes swaps, not orders: `order swap`", v.decoder),
            VenueKind::Rules => bail!("the venue {} takes calls, not orders: `order call`", v.decoder),
            VenueKind::Seaport => bail!("the venue {} takes bids at Seaport, which this CLI does not build: an agent builds the order with its own tooling and registers it under the mandate", v.decoder),
            VenueKind::Gateway => bail!("the venue {} takes transfers at Circle's Gateway: `gateway deposit`, `gateway transfer`", v.decoder),
            VenueKind::Jobs => bail!("the venue {} takes jobs at an escrow: `job open`, `job fund`, `job refund`", v.decoder),
            VenueKind::Channels => bail!("the venue {} takes deposits into payment channels: `channel pay`, `channel withdraw`", v.decoder),
            VenueKind::Cowswap | VenueKind::OneInch => {}
        }
        self.check_sale(v, on, "order", sell_token, buy_token, sell_amount, buy_amount).await?;
        if valid_for == 0 || valid_for > v.max_life {
            bail!("an order may live at most {} s under this mandate (--valid-for {valid_for})", v.max_life);
        }

        // Under a budget per period an order ends with the period it is
        // charged in: the policy refuses one that could be filled later.
        let now = self.chain_time().await?;
        let mut until = now.checked_add(u64::from(valid_for)).context("the order's last second does not fit a timestamp")?;
        if let Some(next) = self.period_next().await? {
            const LEAST_LIFE_SECS: u64 = 60;
            // the period's seconds left; none if the chain's clock is already past its end
            let left = next.saturating_sub(now);
            if left <= LEAST_LIFE_SECS {
                bail!("this budget period ends in {left} s, and an order ends with the period it is charged in: place it after the renewal");
            }
            let last = next.saturating_sub(1);
            if until > last {
                until = last;
                eprintln!("order:          lives {} s, to the end of this budget period, not the {valid_for} s asked for", until.saturating_sub(now));
            }
        }
        let valid_to = u32::try_from(until).context("validTo")?;
        // the order in its venue's form, the bytes its decoder reads, and the digest the venue will ask for
        let (order, encoded, digest) = match v.kind {
            VenueKind::Cowswap => {
                let app_data = v.app_data.context("the CoW Swap venue names no `appData`")?;
                let o = CowSellOrder { sell_token, buy_token, sell_amount, buy_amount, valid_to, app_data };
                let (encoded, digest) = (o.encode(), o.digest(on.domain));
                (VenueOrder::Cow(o), encoded, digest)
            }
            VenueKind::OneInch => {
                // The router keeps one bit per maker and nonce for an order
                // filled whole: two live orders of one nonce would fill once
                // between them. So a nonce from the system's random source,
                // one whose bit the router still has clear.
                let d = crate::abi::IVenueDecoder::new(v.decoder, self.provider.clone());
                let mut found = None;
                for _ in 0..8 {
                    let (mut salt, mut nonce) = ([0u8; 32], [0u8; 8]);
                    OsRng.fill_bytes(&mut salt);
                    OsRng.fill_bytes(&mut nonce[3..]);
                    let o = OneInchOrder {
                        salt: U256::from_be_bytes(salt),
                        maker: self.account,
                        maker_asset: sell_token,
                        taker_asset: buy_token,
                        making_amount: sell_amount,
                        taking_amount: buy_amount,
                        expiration: u64::from(valid_to),
                        nonce: u64::from_be_bytes(nonce),
                    };
                    let encoded = o.encode().context("the order's expiration does not fit a 1inch order")?;
                    if d.untouched(self.account, encoded.clone()).call().await.context("reading the order's bit at the router")? {
                        let digest = o.digest(on.domain).context("the order's expiration does not fit a 1inch order")?;
                        found = Some((VenueOrder::OneInch(o), encoded, digest));
                        break;
                    }
                }
                found.context("eight random nonces were all used at the router: try again")?
            }
            VenueKind::Uniswap => bail!("the venue {} takes swaps, not orders: `order swap`", v.decoder),
            VenueKind::Rules => bail!("the venue {} takes calls, not orders: `order call`", v.decoder),
            VenueKind::Seaport => bail!("the venue {} takes bids at Seaport, which this CLI does not build: an agent builds the order with its own tooling and registers it under the mandate", v.decoder),
            VenueKind::Gateway => bail!("the venue {} takes transfers at Circle's Gateway: `gateway deposit`, `gateway transfer`", v.decoder),
            VenueKind::Jobs => bail!("the venue {} takes jobs at an escrow: `job open`, `job fund`, `job refund`", v.decoder),
            VenueKind::Channels => bail!("the venue {} takes deposits into payment channels: `channel pay`, `channel withdraw`", v.decoder),
        };
        eprintln!("order:          sell {sell_amount} of {sell_token} for at least {buy_amount} of {buy_token}, until {valid_to}");

        let policy = self.installed_policy().await?;
        // An order is its digest: the same amounts until the same second are
        // the same order, and the policy registers one once.
        if self.registered_until(policy, digest, BlockId::latest()).await?.is_some() {
            bail!("this order (the same tokens and amounts, until {valid_to}) is already registered under the mandate: an order differs by an amount or by its lifetime (--valid-for)");
        }
        // 1. sign it under the permission first: the signature does not depend on
        // the registration, and a signer that fails then has charged nothing
        let signature = self.sign_for_account(digest).await?;

        // 2. register: the mandate judges it like any other operation
        let call = kernel::order_register_calldata(v.decoder, &config, &encoded);
        let inc = self.send_op(policy, U256::ZERO, call, false, sponsored, None).await?;
        eprintln!("registered:     tx {} (block {})", inc.tx, inc.block);

        // 3. ask the account the way the venue will
        if let Some(magic) = self.refused_by_account(digest, &signature).await? {
            bail!("the account does not vouch for this order (isValidSignature = {magic}), although it is registered (tx {}) and charged to the budget: an order's charge is not given back, {RENEWS}", inc.tx);
        }
        Ok(Placed { order, app_data_document: v.document()?.map(str::to_string), digest, signature, tx: inc.tx, account: self.account })
    }

    /// The last second the account vouches for `digest` under this
    /// permission on `policy` (`x402Pending`: its `validBefore`, up to and at
    /// which the policy vouches), `None` when it is not registered: an
    /// order, an x402 payment or a Gateway transfer. Read as of the block `at`.
    pub(crate) async fn registered_until(&self, policy: Address, digest: B256, at: BlockId) -> Result<Option<U256>> {
        let mut q = alloy::primitives::keccak256("x402Pending(address,bytes32,bytes32)")[..4].to_vec();
        q.extend_from_slice(&B256::left_padding_from(self.account.as_slice()).0);
        q.extend_from_slice(&B256::right_padding_from(self.cfg.permission_id()?.as_slice()).0);
        q.extend_from_slice(&digest.0);
        let pending = self.provider.call(TransactionRequest::default().to(policy).input(Bytes::from(q).into())).block(at).await?;
        // `Pending`: the charged value (zero: no registration), then `validBefore`
        if pending.get(..32).is_none_or(|v| U256::from_be_slice(v).is_zero()) {
            return Ok(None);
        }
        Ok(Some(U256::from_be_slice(pending.get(32..64).context("the policy's x402Pending answer ends before its validBefore")?)))
    }

    /// The account's ERC-1271 signature over `digest` under this permission:
    /// the agent key over Kernel's wrapped hash, as the permission's 70 bytes
    /// (`0x02 ‖ permissionId ‖ 0xff ‖ r ‖ s`). It holds only for a digest the
    /// mandate registered, until the registration's end.
    ///
    /// What was read before it is held against the chain first (#834): the
    /// key signs nothing on a block that did not stay part of the chain.
    pub(crate) async fn sign_for_account(&self, digest: B256) -> Result<Bytes> {
        self.decision.before_signature().await?;
        let wrapped = kernel::kernel_wrapped_hash(self.account, self.dep.chain_id, digest);
        let sig = open_signer(&self.cfg.agent, Role::Agent)?.sign_digest(&wrapped.0)?;
        #[cfg(not(feature = "hybrid-experimental"))]
        let signature = kernel::permission_1271_signature(self.cfg.permission_id()?, &sig);
        // with a second key, both signatures of the wrapped hash (the hybrid experiment)
        #[cfg(feature = "hybrid-experimental")]
        let signature = crate::hybrid::message_signature(self.cfg.second_key.as_ref(), self.cfg.permission_id()?, &sig, &wrapped)?;
        Ok(signature)
    }

    /// The account asked as a venue asks it (`isValidSignature`): `None`
    /// when it vouches, else its answer. A refusal is asked again for a
    /// while, since the node that answers may not have the registration's
    /// block yet.
    pub(crate) async fn refused_by_account(&self, digest: B256, signature: &Bytes) -> Result<Option<alloy::primitives::FixedBytes<4>>> {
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
        Ok((magic.0 != ERC1271_MAGIC).then_some(magic))
    }

    /// The account's signature for an order registered earlier at a venue
    /// whose orders this CLI does not build (a bid at Seaport, a transfer at
    /// Gateway sent by other tooling): the venue's decoder gives the order's
    /// digest, the policy must hold it registered under this permission and
    /// not yet ended, and the account must vouch for it with the signature
    /// before it is given out. Nothing is sent.
    pub async fn order_vouch(&self, decoder: Option<Address>, order: Bytes) -> Result<(B256, Bytes)> {
        let (v, _) = self.venue(decoder)?;
        let d = crate::abi::IVenueDecoder::new(v.decoder, self.provider.clone());
        let judged = d
            .judge(self.account, v.config()?, order)
            .call()
            .await
            .with_context(|| format!("the venue's decoder {} refuses this order under the config's terms", v.decoder))?;
        if judged.validTo.is_zero() {
            bail!("the decoder {} reads this as a call, which the account makes itself, not an order it vouches for", v.decoder);
        }
        let policy = self.installed_policy().await?;
        let Some(until) = self.registered_until(policy, judged.digest, BlockId::latest()).await? else {
            bail!("the order (digest {}) is not registered under this permission: the agent's key signs only what the mandate holds registered", judged.digest);
        };
        let now = self.chain_time().await?;
        if until < U256::from(now) {
            bail!("the order (digest {}) was registered until {until}, and the chain's time is {now}: the account no longer vouches for it", judged.digest);
        }
        let signature = self.sign_for_account(judged.digest).await?;
        if let Some(magic) = self.refused_by_account(judged.digest, &signature).await? {
            bail!("the account does not vouch for the order (digest {}; isValidSignature = {magic}): nothing is given out", judged.digest);
        }
        Ok((judged.digest, signature))
    }
}
