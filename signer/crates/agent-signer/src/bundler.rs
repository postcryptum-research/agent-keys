//! ERC-4337 bundler RPC (v0.7): the alternative to bundling ourselves.
//!
//! A bundler takes the signed UserOperation over JSON-RPC, submits
//! `handleOps` from its own wallet and is paid from the account's (or the
//! paymaster's) EntryPoint deposit. It is untrusted infrastructure in our
//! model: it can delay or drop an operation, and it cannot change what the
//! operation calls or where its value goes, since the signature covers every
//! field. It does propose the gas figures the hardware signs, and
//! `preVerificationGas` and the fees are what pays it: a hostile bundler
//! would turn the account's gas budget into its own revenue (issue #148). So
//! its estimate is taken only up to [`FACTOR`] times the CLI's own, its fees
//! only up to [`FACTOR`] times the node's `maxFeePerGas` (or the config's
//! `bundlerFeeFloorWei` for the agent's operations, [`fee_ceiling`]), and
//! anything beyond is refused before the hardware signs.
//!
//! The RPC carries the operation *unpacked*: `initCode` as `factory` +
//! `factoryData`, `accountGasLimits` as two limits, `paymasterAndData` as
//! four fields. Quantities are hex strings.

use std::time::Duration;

use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::providers::{DynProvider, Provider};
use alloy::sol_types::SolValue;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::abi::IEntryPoint::PackedUserOperation;

/// `paymasterAndData` of EntryPoint v0.7 with no data of the paymaster's own:
/// `paymaster (20) ‖ verificationGasLimit (16) ‖ postOpGasLimit (16)`.
pub fn paymaster_and_data(paymaster: Address, verification_gas: u128, post_op_gas: u128) -> Bytes {
    let mut b = Vec::with_capacity(52);
    b.extend_from_slice(paymaster.as_slice());
    b.extend_from_slice(&verification_gas.to_be_bytes());
    b.extend_from_slice(&post_op_gas.to_be_bytes());
    Bytes::from(b)
}

/// Split a packed `(hi, lo)` word: `accountGasLimits` into (verification,
/// call), `gasFees` into (maxPriorityFee, maxFee).
pub fn split_gas(word: B256) -> (u128, u128) {
    let b = word.0;
    (
        u128::from_be_bytes(b[..16].try_into().expect("16 bytes")),
        u128::from_be_bytes(b[16..].try_into().expect("16 bytes")),
    )
}

fn hi_lo(word: B256) -> (u128, u128) {
    split_gas(word)
}

/// How far a bundler's figures may go: each gas figure at most twice the
/// CLI's own, each fee at most twice the node's `maxFeePerGas` (which already
/// holds twice the base fee). Honest bundlers sit well inside: Pimlico's
/// estimates on Base Sepolia were under the CLI's own (`docs/SECURE_ENCLAVE.md`
/// §13), and its fees on Base Sepolia, Base, Ethereum and Arbitrum were
/// 0.67 to 0.82 times the node's `maxFeePerGas` (2026-11-25). Twice bounds what
/// a hostile one can take to a small multiple of an honest bill, where the
/// review measured 72 times with no bound.
pub const FACTOR: u128 = 2;

/// `theirs` if it is at most `ceiling`, refused otherwise. A value too wide
/// for 128 bits is above any ceiling: a refusal, never a panic (issue #150).
pub fn bounded(name: &str, theirs: U256, ceiling: u128, of: &str) -> Result<u128> {
    bounded_by(name, theirs, ceiling, FACTOR, of)
}

/// The most a bundler's fee may be: [`FACTOR`] times the node's
/// `maxFeePerGas`, or `floor` where that is higher. `floor` is the config's
/// `bundlerFeeFloorWei` for an operation the agent signs under its mandate and
/// 0 for every other ([`floor_for`]): where a chain's base fee has fallen far
/// under a bundler's fixed floor, the relative bound alone refuses an honest
/// bundler (issue #239). The mandate's budget still caps what a bundler takes
/// from the agent's operations.
pub fn fee_ceiling(node_max_fee: u128, floor: u128) -> u128 {
    // saturating: a ceiling from the node's own figure, and the largest value is a right bound (rule 10)
    node_max_fee.saturating_mul(FACTOR).max(floor)
}

/// `bundlerFeeFloorWei` for an operation the agent signs under its mandate,
/// 0 for the owner's and the recovery key's, which no mandate bounds
/// ([`factor_for`]'s rule).
pub fn floor_for(under_mandate: bool, configured: u128) -> u128 {
    if under_mandate {
        configured
    } else {
        0
    }
}

/// A bundler's fee `theirs` if it is within [`fee_ceiling`], refused
/// otherwise. The refusal names the bound that applied; where that was the
/// node's, it names the config field for a chain whose fee is under the
/// bundler's own floor. Wider than 128 bits is a refusal, never a panic.
pub fn bounded_fee(name: &str, theirs: U256, node_max_fee: u128, floor: u128) -> Result<u128> {
    let relative = node_max_fee.saturating_mul(FACTOR);
    match u128::try_from(theirs) {
        Ok(v) if v <= fee_ceiling(node_max_fee, floor) => Ok(v),
        _ if floor > relative => bail!(
            "the bundler's {name} {theirs} is above {floor}, bundlerFeeFloorWei in the agent config: refusing to sign it \
             (docs/AGENT_CONFIG.md)"
        ),
        _ => bail!(
            "the bundler's {name} {theirs} is above {relative}, {FACTOR} times the node's maxFeePerGas: refusing to sign it. \
             Where the chain's fee is far under the bundler's own floor, bundlerFeeFloorWei in the agent config lets the \
             agent's operations pay up to a fee it names (docs/FAQ.md, \"Do I need a bundler or a gas wallet?\")"
        ),
    }
}

/// [`bounded`] with the multiple its refusal names: `times` is what
/// `ceiling` was multiplied from, [`FACTOR`] unless the config widened it.
fn bounded_by(name: &str, theirs: U256, ceiling: u128, times: u128, of: &str) -> Result<u128> {
    match u128::try_from(theirs) {
        Ok(v) if v <= ceiling => Ok(v),
        _ => bail!(
            "the bundler's {name} {theirs} is above {ceiling}, {times} times {of}: refusing to sign it \
             (docs/FAQ.md, \"Do I need a bundler or a gas wallet?\")"
        ),
    }
}

/// The most a bundler's `preVerificationGas` may be: [`FACTOR`] times the
/// larger of ours and what the operation's bytes cost a bundler on L1 — the
/// reference bundler's overheads (21000 per bundle, 18300 per operation, 4 per
/// word) with each byte at EIP-7623's floor rate (10 gas zero, 40 other), the
/// dearer of the two calldata schedules — so a large first operation is not
/// refused. `factor` is the config's `bundlerPreVerificationFactor`, 1 unless
/// the owner widened this bound for a chain whose bundlers fold the L1 data
/// fee into the figure: the ceiling is multiplied by it, and a product that
/// does not fit is a refusal.
pub fn pre_verification_ceiling(op: &PackedUserOperation, ours: u128, factor: u128) -> Result<u128> {
    // saturating: these are ceilings from our own figures, and the largest value is a right bound (rule 10)
    let packed = op.abi_encode();
    let bytes = packed.iter().fold(0u128, |sum, &b| sum.saturating_add(if b == 0 { 10 } else { 40 }));
    let words = u128::try_from(packed.len().div_ceil(32)).unwrap_or(u128::MAX);
    let l1 = 39_300u128.saturating_add(words.saturating_mul(4)).saturating_add(bytes); // 21000 + 18300
    FACTOR
        .saturating_mul(ours.max(l1))
        .checked_mul(factor)
        .ok_or_else(|| anyhow::anyhow!("the preVerificationGas ceiling times bundlerPreVerificationFactor {factor} does not fit a gas figure"))
}

/// The factor an operation's `preVerificationGas` ceiling is widened by: the
/// config's for an operation the agent signs under its mandate, 1 for every
/// other. The mandate's budget caps what a bundler can take from the agent's
/// operations; the owner's and the recovery key's have no policy, so for
/// them the ordinary ceiling stays whatever the config says.
pub fn factor_for(under_mandate: bool, configured: u128) -> u128 {
    if under_mandate {
        configured
    } else {
        1
    }
}

/// Write a bundler's estimate into `op`, whose gas fields still hold the
/// CLI's own figures: each one is the bound for the bundler's. Refused, and
/// `op` left as it was, if any figure goes beyond its bound.
/// `pre_verification_factor` widens the bound on `preVerificationGas` alone
/// ([`pre_verification_ceiling`]).
pub fn apply_estimate(op: &mut PackedUserOperation, est: &GasEstimate, pre_verification_factor: u128) -> Result<()> {
    const OURS: &str = "the CLI's own estimate";
    let (our_verification, our_call) = split_gas(op.accountGasLimits);
    let our_pre_verification = u128::try_from(op.preVerificationGas).map_err(|_| {
        anyhow::anyhow!("the operation's own preVerificationGas, {}, is beyond any real gas figure", op.preVerificationGas)
    })?;
    let pre_verification_times = FACTOR
        .checked_mul(pre_verification_factor)
        .ok_or_else(|| anyhow::anyhow!("bundlerPreVerificationFactor {pre_verification_factor} is beyond any real factor"))?;
    let pre_verification = bounded_by(
        "preVerificationGas",
        est.pre_verification_gas,
        pre_verification_ceiling(op, our_pre_verification, pre_verification_factor)?,
        pre_verification_times,
        "the larger of the CLI's own figure and the operation's calldata cost",
    )?;
    let verification =
        bounded("verificationGasLimit", est.verification_gas_limit, FACTOR.saturating_mul(our_verification), OURS)?;
    let call = bounded("callGasLimit", est.call_gas_limit, FACTOR.saturating_mul(our_call), OURS)?;
    let paymaster_and_data = if op.paymasterAndData.len() >= 52 {
        let pm = &op.paymasterAndData;
        let our_verification = u128::from_be_bytes(pm[20..36].try_into().expect("16 bytes"));
        let our_post_op = u128::from_be_bytes(pm[36..52].try_into().expect("16 bytes"));
        // Our paymaster runs no postOp (ours is 0, a bundler may say 1): its
        // two limits share one bound, twice the paymaster gas we set.
        let ceiling = FACTOR.saturating_mul(our_verification.saturating_add(our_post_op));
        let paymaster = |name, theirs: Option<U256>, ours| match theirs {
            Some(v) => bounded(name, v, ceiling, "the paymaster gas the CLI sets"),
            None => Ok(ours),
        };
        let verification =
            paymaster("paymasterVerificationGasLimit", est.paymaster_verification_gas_limit, our_verification)?;
        // A token paymaster refuses a postOp limit under a floor of its own (Circle's:
        // `additionalGasCharge`), and the CLI's figure is that floor with a margin. A bundler's
        // measured figure can be under it, so it is taken only where it is not below ours.
        let post_op = paymaster("paymasterPostOpGasLimit", est.paymaster_post_op_gas_limit, our_post_op)?.max(our_post_op);
        let mut repacked = Vec::with_capacity(pm.len());
        repacked.extend_from_slice(&pm[..20]);
        repacked.extend_from_slice(&verification.to_be_bytes());
        repacked.extend_from_slice(&post_op.to_be_bytes());
        repacked.extend_from_slice(&pm[52..]);
        Some(Bytes::from(repacked))
    } else {
        None
    };
    op.accountGasLimits = crate::kernel::pack_gas(verification, call);
    op.preVerificationGas = U256::from(pre_verification);
    if let Some(pm) = paymaster_and_data {
        op.paymasterAndData = pm;
    }
    Ok(())
}

/// The floor a bundler names when it refuses an operation as underpriced,
/// e.g. Pimlico's `maxPriorityFeePerGas must be at least 1000000 (current
/// maxPriorityFeePerGas: 100000)`. Returns the floor in wei.
pub fn min_priority_fee_from_error(message: &str) -> Option<u128> {
    let idx = message.find("maxPriorityFeePerGas must be at least")?;
    let rest = message.get(idx.checked_add("maxPriorityFeePerGas must be at least".len())?..)?;
    let digits: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// One tier of `pimlico_getUserOperationGasPrice`.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GasPrice {
    pub max_fee_per_gas: U256,
    pub max_priority_fee_per_gas: U256,
}

#[derive(Debug, Deserialize)]
struct GasPriceTiers {
    standard: GasPrice,
}

fn quantity(n: u128) -> Value {
    Value::String(format!("0x{n:x}"))
}

/// The v0.7 wire form of a packed operation.
pub fn to_rpc(op: &PackedUserOperation) -> Value {
    let (verification_gas, call_gas) = hi_lo(op.accountGasLimits);
    let (max_priority, max_fee) = hi_lo(op.gasFees);
    let mut v = json!({
        "sender": op.sender,
        "nonce": op.nonce,
        "callData": op.callData,
        "callGasLimit": quantity(call_gas),
        "verificationGasLimit": quantity(verification_gas),
        "preVerificationGas": op.preVerificationGas,
        "maxFeePerGas": quantity(max_fee),
        "maxPriorityFeePerGas": quantity(max_priority),
        "signature": op.signature,
    });
    if op.initCode.len() >= 20 {
        v["factory"] = json!(Address::from_slice(&op.initCode[..20]));
        v["factoryData"] = json!(Bytes::from(op.initCode[20..].to_vec()));
    }
    if op.paymasterAndData.len() >= 52 {
        let pm = &op.paymasterAndData;
        v["paymaster"] = json!(Address::from_slice(&pm[..20]));
        v["paymasterVerificationGasLimit"] =
            quantity(u128::from_be_bytes(pm[20..36].try_into().expect("16 bytes")));
        v["paymasterPostOpGasLimit"] = quantity(u128::from_be_bytes(pm[36..52].try_into().expect("16 bytes")));
        v["paymasterData"] = json!(Bytes::from(pm[52..].to_vec()));
    }
    v
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GasEstimate {
    pub pre_verification_gas: U256,
    pub verification_gas_limit: U256,
    pub call_gas_limit: U256,
    #[serde(default)]
    pub paymaster_verification_gas_limit: Option<U256>,
    #[serde(default)]
    pub paymaster_post_op_gas_limit: Option<U256>,
}

/// A bundler's receipt, as far as it is believed: the transaction it names.
/// Whether the operation is in that transaction, and how it ended there, is
/// read from the chain (`Session::send_op`; AK8-06 of the eighth audit): its
/// `success`, gas and block are the bundler's word and are not read.
#[derive(Debug, Deserialize)]
struct UserOpReceipt {
    receipt: InnerReceipt,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InnerReceipt {
    transaction_hash: B256,
}

pub struct Bundler {
    rpc: DynProvider,
    entry_point: Address,
    /// The config's `bundlerPreVerificationFactor`, 1 by default.
    pre_verification_factor: u128,
    /// The config's `bundlerFeeFloorWei`, 0 by default.
    fee_floor: u128,
}

impl Bundler {
    pub fn new(rpc: DynProvider, entry_point: Address, pre_verification_factor: u128, fee_floor: u128) -> Self {
        Self { rpc, entry_point, pre_verification_factor, fee_floor }
    }

    /// The fee floor for an operation: the config's for the agent's under its
    /// mandate, 0 for every other ([`floor_for`]).
    pub fn fee_floor_for(&self, under_mandate: bool) -> u128 {
        floor_for(under_mandate, self.fee_floor)
    }

    /// Refuse early if the bundler does not serve our EntryPoint.
    pub async fn check_entry_point(&self) -> Result<()> {
        // `()` would serialize to `null`; bundlers want an (empty) array.
        let supported: Vec<Address> = self
            .rpc
            .raw_request("eth_supportedEntryPoints".into(), json!([]))
            .await
            .context("eth_supportedEntryPoints")?;
        if !supported.contains(&self.entry_point) {
            bail!("bundler does not support EntryPoint {}; it offers {supported:?}", self.entry_point);
        }
        Ok(())
    }

    /// The bundler's own gas prices, when it publishes them
    /// (`pimlico_getUserOperationGasPrice`): the only way to know the floor
    /// it will enforce at `eth_sendUserOperation`. `None` when the method is
    /// not offered; the caller falls back to the node's estimate.
    pub async fn gas_price(&self) -> Option<GasPrice> {
        let tiers: Result<GasPriceTiers, _> =
            self.rpc.raw_request("pimlico_getUserOperationGasPrice".into(), json!([])).await;
        tiers.ok().map(|t| t.standard)
    }

    /// Apply the bundler's gas estimate to `op`, within the bounds of
    /// [`apply_estimate`]. The operation carries a placeholder signature of
    /// the real one's length: bundlers simulate without checking it, and the
    /// hash covers the gas fields, so the hardware signs once, after this.
    ///
    /// `under_mandate` says the agent signs it under its permission: only
    /// then does the config's factor widen the `preVerificationGas` ceiling
    /// ([`factor_for`]).
    pub async fn estimate(&self, op: &mut PackedUserOperation, under_mandate: bool) -> Result<GasEstimate> {
        let est: GasEstimate = self
            .rpc
            .raw_request("eth_estimateUserOperationGas".into(), (to_rpc(op), self.entry_point))
            .await
            .context("eth_estimateUserOperationGas")?;
        let factor = factor_for(under_mandate, self.pre_verification_factor);
        if factor > 1 {
            // said on every operation: the config widened what a bundler may take here
            if let Ok(ours) = u128::try_from(op.preVerificationGas) {
                eprintln!(
                    "bundler:        preVerificationGas is taken up to {} (bundlerPreVerificationFactor {factor} in the agent config)",
                    pre_verification_ceiling(op, ours, factor)?
                );
            }
        }
        apply_estimate(op, &est, factor)?;
        Ok(est)
    }

    /// Submit `op`, whose hash is `user_op_hash`, and return the bundler's
    /// userOpHash. The bundler's own answer, a JSON-RPC error, is its
    /// refusal, returned as it is: the caller holds it against the chain,
    /// since a bundler's word is not where the operation is (AK8-06). Any
    /// other failure (a timeout, a dropped connection, a gateway's 429 or
    /// 502, an answer that does not parse) may come after the bundler took
    /// it, and is a [`MayBeIncluded`](crate::chain::MayBeIncluded).
    pub async fn send(&self, op: &PackedUserOperation, user_op_hash: B256) -> Result<B256> {
        let sent = self.rpc.raw_request("eth_sendUserOperation".into(), (to_rpc(op), self.entry_point)).await;
        let refused = sent.as_ref().is_err_and(|e| e.is_error_resp());
        let sent = sent.context("eth_sendUserOperation");
        if refused {
            sent
        } else {
            sent.context(crate::chain::MayBeIncluded { user_op_hash, nonce: op.nonce })
        }
    }

    /// Whether a refusal came from the bundler's priority-fee floor, and
    /// what the floor is.
    pub fn fee_floor(error: &anyhow::Error) -> Option<u128> {
        min_priority_fee_from_error(&format!("{error:#}"))
    }

    /// Poll until the bundler names the transaction it says the operation is
    /// in (or `timeout` passes): that transaction's hash, for the caller to
    /// read from the chain.
    pub async fn wait(&self, user_op_hash: B256, timeout: Duration) -> Result<B256> {
        let started = std::time::Instant::now();
        loop {
            let receipt: Option<UserOpReceipt> = self
                .rpc
                .raw_request("eth_getUserOperationReceipt".into(), (user_op_hash,))
                .await
                .context("eth_getUserOperationReceipt")?;
            if let Some(r) = receipt {
                return Ok(r.receipt.transaction_hash);
            }
            if started.elapsed() > timeout {
                bail!("operation {user_op_hash} not included within {timeout:?}");
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pimlico_fee_floor() {
        let msg = "eth_sendUserOperation\n\nCaused by:\n    server returned an error response: error code -32602: \
                   maxPriorityFeePerGas must be at least 1000000 (current maxPriorityFeePerGas: 100000) - use \
                   pimlico_getUserOperationGasPrice to get the current gas price";
        assert_eq!(min_priority_fee_from_error(msg), Some(1_000_000));
        assert_eq!(min_priority_fee_from_error("AA24 signature error"), None);
        assert_eq!(min_priority_fee_from_error("maxPriorityFeePerGas must be at least"), None);
    }

    /// The sponsoring paymaster and a token paymaster go with the two limits
    /// and no data of their own: 52 bytes, in the EntryPoint's order.
    #[test]
    fn paymaster_and_data_is_the_two_limits_after_the_address() {
        let pm = Address::repeat_byte(0x31);
        let b = paymaster_and_data(pm, 200_000, 50_000);
        assert_eq!(b.len(), 52);
        assert_eq!(&b[..20], pm.as_slice());
        assert_eq!(u128::from_be_bytes(b[20..36].try_into().unwrap()), 200_000);
        assert_eq!(u128::from_be_bytes(b[36..52].try_into().unwrap()), 50_000);
        // no post-op gas for a paymaster without a postOp
        assert_eq!(&paymaster_and_data(pm, 100_000, 0)[36..], &[0u8; 16]);
    }

    #[test]
    fn gas_price_tiers_parse() {
        let v: GasPriceTiers = serde_json::from_value(json!({
            "slow": {"maxFeePerGas": "0x829b42b5", "maxPriorityFeePerGas": "0x829b42b5"},
            "standard": {"maxFeePerGas": "0x88d36a75", "maxPriorityFeePerGas": "0xf4240"},
            "fast": {"maxFeePerGas": "0x8f0b9234", "maxPriorityFeePerGas": "0x8f0b9234"}
        }))
        .unwrap();
        assert_eq!(v.standard.max_priority_fee_per_gas, U256::from(1_000_000u64));
        assert_eq!(v.standard.max_fee_per_gas, U256::from(0x88d36a75u64));
    }

    /// A sponsored operation for a deployed account as the CLI builds it:
    /// verification 300000, call 150000, preVerification 100000, paymaster
    /// verification 100000 and no postOp, a 65-byte placeholder signature.
    fn ours(init_code: usize) -> PackedUserOperation {
        let mut pm = vec![0x05u8; 20];
        pm.extend_from_slice(&100_000u128.to_be_bytes());
        pm.extend_from_slice(&0u128.to_be_bytes());
        PackedUserOperation {
            sender: Address::repeat_byte(0xd6),
            nonce: U256::from(7u64),
            initCode: Bytes::from(vec![0xabu8; init_code]),
            callData: Bytes::from(vec![0xe9u8; 228]),
            accountGasLimits: crate::kernel::pack_gas(300_000, 150_000),
            preVerificationGas: U256::from(100_000u64),
            gasFees: crate::kernel::pack_gas(1_000_000, 11_000_000),
            paymasterAndData: Bytes::from(pm),
            signature: Bytes::from(vec![0xffu8; 65]),
        }
    }

    /// Pimlico's answer for such an operation on Base Sepolia (the sponsored
    /// run of `docs/SECURE_ENCLAVE.md` §13, read back from its transaction).
    fn honest() -> GasEstimate {
        GasEstimate {
            pre_verification_gas: U256::from(49_175u64),
            verification_gas_limit: U256::from(109_000u64),
            call_gas_limit: U256::from(17_955u64),
            paymaster_verification_gas_limit: Some(U256::from(24_484u64)),
            paymaster_post_op_gas_limit: Some(U256::from(1u64)),
        }
    }

    fn paymaster_limits(op: &PackedUserOperation) -> (u128, u128) {
        let pm = &op.paymasterAndData;
        (u128::from_be_bytes(pm[20..36].try_into().unwrap()), u128::from_be_bytes(pm[36..52].try_into().unwrap()))
    }

    /// A token paymaster has a floor for its postOp gas limit: Circle's on Base Sepolia refused
    /// 12395, a bundler's measured figure, with `PostOpGasLimitTooLow(12395, 35000)` (2026-11-27).
    /// A bundler's figure under the CLI's own is not taken; one above it, within the bound, is.
    #[test]
    fn a_bundlers_post_op_figure_does_not_go_under_ours() {
        let with_token_paymaster = || {
            let mut op = ours(0);
            op.paymasterAndData = paymaster_and_data(Address::repeat_byte(0x31), 200_000, 50_000);
            op
        };
        let mut est = honest();
        est.paymaster_verification_gas_limit = Some(U256::from(60_000u64));
        est.paymaster_post_op_gas_limit = Some(U256::from(12_395u64));
        let mut op = with_token_paymaster();
        apply_estimate(&mut op, &est, 1).unwrap();
        assert_eq!(paymaster_limits(&op), (60_000, 50_000), "the floor stays; the verification figure is the bundler's");
        est.paymaster_post_op_gas_limit = Some(U256::from(70_000u64));
        let mut op = with_token_paymaster();
        apply_estimate(&mut op, &est, 1).unwrap();
        assert_eq!(paymaster_limits(&op).1, 70_000);
        // the sponsoring paymaster, which has no postOp: a bundler's 1 is still taken
        let mut op = ours(0);
        apply_estimate(&mut op, &honest(), 1).unwrap();
        assert_eq!(paymaster_limits(&op).1, 1);
    }

    #[test]
    fn an_honest_estimate_is_taken_as_given() {
        let mut op = ours(0);
        apply_estimate(&mut op, &honest(), 1).unwrap();
        assert_eq!(split_gas(op.accountGasLimits), (109_000, 17_955));
        assert_eq!(op.preVerificationGas, U256::from(49_175u64));
        assert_eq!(paymaster_limits(&op), (24_484, 1));
        assert_eq!(op.paymasterAndData[..20], [0x05u8; 20]);

        // up to twice ours, each figure, is still taken
        let mut op = ours(0);
        let est = GasEstimate {
            pre_verification_gas: U256::from(200_000u64),
            verification_gas_limit: U256::from(600_000u64),
            call_gas_limit: U256::from(300_000u64),
            paymaster_verification_gas_limit: Some(U256::from(200_000u64)),
            paymaster_post_op_gas_limit: None,
        };
        apply_estimate(&mut op, &est, 1).unwrap();
        assert_eq!(split_gas(op.accountGasLimits), (600_000, 300_000));
        assert_eq!(paymaster_limits(&op), (200_000, 0));
    }

    #[test]
    fn a_figure_beyond_twice_ours_is_refused_and_nothing_changes() {
        let inflate: [(&str, fn(&mut GasEstimate)); 5] = [
            // the review's figure: a 72-fold bill
            ("preVerificationGas 50000000", |e| e.pre_verification_gas = U256::from(50_000_000u64)),
            ("preVerificationGas 200001", |e| e.pre_verification_gas = U256::from(200_001u64)),
            ("verificationGasLimit 600001", |e| e.verification_gas_limit = U256::from(600_001u64)),
            ("callGasLimit 300001", |e| e.call_gas_limit = U256::from(300_001u64)),
            ("paymasterPostOpGasLimit 200001", |e| e.paymaster_post_op_gas_limit = Some(U256::from(200_001u64))),
        ];
        for (named, f) in inflate {
            let mut est = honest();
            f(&mut est);
            let mut op = ours(0);
            let before = op.clone();
            let err = apply_estimate(&mut op, &est, 1).unwrap_err().to_string();
            assert!(err.contains(&format!("the bundler's {named} is above")), "{err}");
            assert!(err.contains("refusing to sign it"), "{err}");
            assert_eq!(op.abi_encode(), before.abi_encode());
        }
    }

    #[test]
    fn a_quantity_wider_than_128_bits_is_refused_not_a_panic() {
        let wide = U256::from(1u8) << 128;
        let oversize: [fn(&mut GasEstimate, U256); 5] = [
            |e, v| e.pre_verification_gas = v,
            |e, v| e.verification_gas_limit = v,
            |e, v| e.call_gas_limit = v,
            |e, v| e.paymaster_verification_gas_limit = Some(v),
            |e, v| e.paymaster_post_op_gas_limit = Some(v),
        ];
        for f in oversize {
            for v in [wide, U256::MAX] {
                let mut est = honest();
                f(&mut est, v);
                let err = apply_estimate(&mut ours(0), &est, 1).unwrap_err().to_string();
                assert!(err.contains(&v.to_string()), "{err}");
            }
        }
        // the same check bounds the fees against the node's
        let fee = |v| bounded("maxFeePerGas", v, 2 * 11_000_000, "the node's maxFeePerGas");
        assert_eq!(fee(U256::from(7_350_000u64)).unwrap(), 7_350_000); // Pimlico's on Base Sepolia
        assert!(fee(U256::from(22_000_001u64)).is_err());
        assert!(fee(wide).is_err());
    }

    /// Issue #239: on Sepolia the node's maxFeePerGas was 50000032 wei while
    /// Pimlico asked 1155000003. The node's bound refuses it and names the
    /// config field; a floor above the ask takes it; the floor never lowers
    /// the node's bound, and a value too wide is refused, not a panic.
    #[test]
    fn a_fee_floor_takes_an_honest_bundler_on_a_chain_under_its_floor() {
        let (node, asked) = (50_000_032u128, U256::from(1_155_000_003u64));
        let refused = bounded_fee("maxFeePerGas", asked, node, 0).unwrap_err().to_string();
        assert!(refused.contains("is above 100000064, 2 times the node's maxFeePerGas: refusing to sign it"), "{refused}");
        assert!(refused.contains("bundlerFeeFloorWei"), "{refused}");
        assert_eq!(bounded_fee("maxFeePerGas", asked, node, 2_000_000_000).unwrap(), 1_155_000_003);
        let over = bounded_fee("maxFeePerGas", U256::from(2_000_000_001u64), node, 2_000_000_000).unwrap_err().to_string();
        assert!(over.contains("is above 2000000000, bundlerFeeFloorWei in the agent config: refusing to sign it"), "{over}");
        // a floor under the node's bound changes nothing
        assert_eq!(fee_ceiling(11_000_000, 1), 22_000_000);
        assert_eq!(bounded_fee("maxFeePerGas", U256::from(22_000_000u64), 11_000_000, 1).unwrap(), 22_000_000);
        assert!(bounded_fee("maxFeePerGas", U256::from(22_000_001u64), 11_000_000, 1).is_err());
        for wide in [U256::from(1u8) << 128, U256::MAX] {
            assert!(bounded_fee("maxFeePerGas", wide, node, 2_000_000_000).is_err());
        }
        // only the agent's operations get the floor
        assert_eq!(floor_for(true, 2_000_000_000), 2_000_000_000);
        assert_eq!(floor_for(false, 2_000_000_000), 0);
    }

    #[test]
    fn a_large_first_operation_raises_the_pre_verification_ceiling() {
        // a small operation: our own figure is the larger one
        assert_eq!(pre_verification_ceiling(&ours(0), 100_000, 1).unwrap(), 200_000);
        // 8 KiB of factory data costs a bundler more than 100000 on L1
        let big = ours(8192);
        let ceiling = pre_verification_ceiling(&big, 100_000, 1).unwrap();
        assert!(ceiling > 2 * (39_300 + 40 * 8192), "{ceiling}");
        let mut est = honest();
        est.pre_verification_gas = U256::from(400_000u64);
        apply_estimate(&mut big.clone(), &est, 1).unwrap();
        assert!(apply_estimate(&mut ours(0), &est, 1).is_err());
    }

    #[test]
    fn the_configured_factor_widens_the_pre_verification_ceiling_only() {
        // factor 1 is today's bound: 200000 taken, 200001 refused
        // factor 5: up to five times that, and no further
        assert_eq!(pre_verification_ceiling(&ours(0), 100_000, 5).unwrap(), 1_000_000);
        let with_pre = |v: u64| {
            let mut est = honest();
            est.pre_verification_gas = U256::from(v);
            est
        };
        let mut op = ours(0);
        apply_estimate(&mut op, &with_pre(1_000_000), 5).unwrap();
        assert_eq!(op.preVerificationGas, U256::from(1_000_000u64));
        assert!(apply_estimate(&mut ours(0), &with_pre(1_000_000), 1).is_err());
        let err = apply_estimate(&mut ours(0), &with_pre(1_000_001), 5).unwrap_err().to_string();
        assert!(err.contains("preVerificationGas 1000001 is above 1000000, 10 times"), "{err}");

        // the other limits stay at twice ours whatever the factor
        let mut est = honest();
        est.call_gas_limit = U256::from(300_001u64);
        assert!(apply_estimate(&mut ours(0), &est, 64).unwrap_err().to_string().contains("callGasLimit 300001 is above 300000, 2 times"));
        let mut est = honest();
        est.verification_gas_limit = U256::from(600_001u64);
        assert!(apply_estimate(&mut ours(0), &est, 64).is_err());

        // the owner's and the recovery key's operations keep the ordinary ceiling under any config
        assert_eq!(factor_for(true, 64), 64);
        assert_eq!(factor_for(false, 64), 1);
        let err = apply_estimate(&mut ours(0), &with_pre(200_001), factor_for(false, 64)).unwrap_err().to_string();
        assert!(err.contains("preVerificationGas 200001 is above 200000, 2 times"), "{err}");
        apply_estimate(&mut ours(0), &with_pre(200_001), factor_for(true, 64)).unwrap();

        // a product that does not fit is a refusal, not a wrapped ceiling
        assert!(pre_verification_ceiling(&ours(0), u128::MAX / 2, 2).is_err());
        assert!(apply_estimate(&mut ours(0), &honest(), u128::MAX).is_err());
    }
}
