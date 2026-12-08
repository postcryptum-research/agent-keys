# Audit 4: the carry-over install, from `0359e51` to `c1b13e9`, 2026-12-02

An internal audit, the fourth of its kind: a re-audit of the changes that
add the carry-over install form and the install-time refusals on top of
[`audit3`](../audit3/README.md). It is not an external audit.

- **Date:** 2026-12-02 (UTC). Findings are numbered `AK-2026-12-02-NN`.
- **State of the project:** test networks only; no transaction was sent to
  a network by the audit. The changes were merged, and `master` was held at
  the audited commit, with no change to the product code, until the audit
  reported (#300). The instances on the test networks were the earlier
  build until their redeploy, and "fixed" below names source commits and
  pull requests only.

## Scope

| Part | Base | Audited head |
|---|---|---|
| The eighteen-word carry-over install (#287, #296) and its `permission rotate` (#297); the install-time refusals and a decoder's call held to the allow-list's guards (#282, #285, #289); the token-paymaster test (#298); the phone's note on a payee list for the gas token (#299) | `0359e51a09c18f1e93902587fc8373c4350668da` | `c1b13e970af9f523f909761966bbd4c9afae8170` |

Read and gone over as an attacker would:

- `contracts/src`: `AgentPolicy.sol` (the router, `checkUserOpPolicy`,
  `_enterPeriod`, `_judgeExecute` and `_judgeVenueCall`, `_registerOrder`
  and `_registerX402`, `_shapeOk` and `_readAnswer`, `spentBefore` and
  `tokenSpentBefore`, `pauseFlags`), `policy/PolicyInstall.sol` (the
  eighteen-word carry-over install), `policy/PolicyRules.sol`,
  `policy/PolicyStorage.sol`.
- `mobile/owner-core/src`: `review.rs`, `kernel.rs`, `facts.rs`: the decode
  and canonical re-encode of the eighteen-word form, `CARRY_POLICIES`, the
  check of gas beyond the payees, the display of the native face.
- `signer/crates/agent-signer/src`: `chain.rs` (`predecessor`,
  `rotate_calldata`, `permission show`, the counterfactual `create`,
  `send_raw_at`, the native face), `bundler.rs` (the fee floor), `phone.rs`
  (the binding of the pairing session), `x402.rs` (the refusal of an offer,
  the EIP-712 domain), `abi.rs`.

Not read by this audit, of the difference between the two commits in the
product code: in `signer/crates/agent-signer/src`, the changes to
`agent.rs` and `main.rs` and the parts of `chain.rs` not named above; in
`mobile/owner-core/src`, one changed line each in `enroll.rs` and
`ffi.rs`; the changes to the owner apps (`mobile/android`'s
`MainActivity.kt`, `mobile/ios`'s `Http.swift`); the version and licence
fields of the apps and of `owner-core` (`build.gradle.kts`, `project.yml`,
`mobile/owner-core/Cargo.toml` and its lock file); and, in
`signer/Cargo.lock`, the move of `ruint` (the big-integer library under
the signer's `U256`) from 1.21.0 to 1.21.1 and of three packages'
`windows-sys` from 0.61.2 to 0.52.0. The next audit reads them.

## Method

The difference was read and checked first. The carry-over's custody and
liveness, the install-time refusals, the call path a decoder admits, and
the signer's value paths (the bundler's fee floor, x402, the pairing
binding) were then tried by hand against the guards an agent, a bundler or
an x402 server can reach. Tests ran in separate copies of the repository.

## Verdict

**No Critical, no High, no Medium. 2 Low, 1 Info, 2 notes; one reported
item was found not to be a fault.** No path in what was read lets an
untrusted party (the agent, a bundler, an x402 server) drain or refill a
mandate, exceed it, or lose funds. Each finding is either a way for an
owner to harm their own mandate or a matter of the CLI's robustness.

This is a statement about the source at `c1b13e9`, not about deployed
bytecode. At that commit the phone's list of predecessors a carry may read
(`CARRY_POLICIES`) was empty, so `AK-2026-12-02-01` was hardening and not
a live risk.

| # | Severity | Where | Summary | Issue | Fix | State |
|---|---|---|---|---|---|---|
| AK-2026-12-02-01 | Low | `PolicyInstall`, the carry-over | A carried period marker with no upper bound lets a predecessor that lies leave the new installation refusing every operation, which is worse than a fresh install | #301 | #307 | fixed; the remainder (a marker reachable but far ahead) is accepted, see below |
| AK-2026-12-02-02 | none | the CLI's read of `policyData` | Reported as a panic on a short `policyData` | #302 | none | not a fault |
| AK-2026-12-02-03 | Low | the pairing listener | `--listen` with an unspecified address binds every interface, while the locality check reads only the host advertised in the QR | #303 | #306 | fixed |
| AK-2026-12-02-04 | Info | the phone's review | The predecessor's code hash is decoded and neither shown nor checked in the review | #304 | #307 | fixed |
| two notes | none | `chain.rs`, `x402.rs` | The bundler's priority floor unbounded on a retry; x402 offer checks that can be passed by | #305 | #308 | fixed |

## The findings

### AK-2026-12-02-01 (Low): a carried period marker without an upper bound

The eighteen-word install form carries the predecessor's spent amounts
into the new installation, so that a rotation does not reset the budget
inside a period. `_carryOver` wrote the predecessor's period marker as it
came: `c.periodSeen = before.seen`, a `uint48` from the predecessor's
`spentBefore()` answer, bounded only by the decode mask. Validation then
takes `periodSeen` as a floor that only rises, and requires the period's
window to fit in 48 bits.

An honest `AgentPolicy` predecessor does no harm: it answers truthfully.
The gap is a predecessor whose code hash matches the expected one and
which is a minimal proxy over an implementation that can change. It can
answer `seen = 2^48 - 1` at a matching period and face; then for any
period of 2 or more no index is both at or above the floor and inside the
48-bit window, and every later operation fails validation. A fresh install
(`periodSeen = 0`) always works, so on liveness "zeros are the worst
answer" did not hold. On custody it holds: `c.spent` is the smaller of the
carried amount and the budget.

It fails closed: operations are refused and no funds are lost. The agent
cannot reach it: install runs only in the owner's root operation, and the
agent neither supplies install data nor names the predecessor. It is
recovered by uninstalling and installing again in the zero form.

**Fixed in #307.** `_carryOver` refuses a carried marker whose window no
operation could reach, and one whose window starts at or after the
mandate's last second. **Accepted:** a marker that is reachable but far
ahead. The contract cannot bound it, since that takes the clock at
install, and under enable mode install runs in validation, where reading
the clock is banned (ERC-7562). It is kept out by the phone's check of the
predecessor's code hash (`AK-2026-12-02-04`).

### AK-2026-12-02-02 (not a fault): the CLI's read of `policyData`

Reported as a panic where the CLI reads an address out of a permission's
`policyData` entry that is shorter than expected. It is not a fault: the
CLI's ABI declares `policyData` as `bytes22[]`, a fixed-width element, so
each entry decodes as exactly 22 bytes or the decode of the permission
fails with an error. The slice read is always 20 bytes. Closed on #302.

### AK-2026-12-02-03 (Low): the pairing listener's bind address

The pairing session binds its listener to the address given by `--listen`.
An unspecified one (`0.0.0.0`, `::`, or the IPv4-mapped `::ffff:0.0.0.0`)
opens the listener on every interface of the host, a public one included,
while the locality check read only the host advertised in the QR. The
session still rests on an HMAC answer, a commitment check and a
short-lived token, so nothing can be drained or substituted; a host with
several interfaces could expose the listener. The owner has to pass the
flag, and the default is safe. **Fixed in #306:** an unspecified `--listen`
is refused with the reason.

### AK-2026-12-02-04 (Info): the predecessor's code hash in the review

In the eighteen-word form the predecessor's code hash was decoded and not
shown to the owner in the review's "Continues" line, nor checked against
what the build knows, so the owner could not tell which predecessor the
carry reads from. **Fixed in #307:** the review shows the hash and says
whether it is the one this build knows, is not checked, or does not match.

### Two notes (#305)

Neither lets anything be spent past a mandate.

1. **The bundler's priority floor.** On a retry the CLI wrote the floor a
   bundler named in its error into `maxPriorityFeePerGas` with no bound of
   its own. What the policy books for gas comes from `maxFeePerGas`, which
   stayed the ceiling, so the budget held; still a bundler's error set a
   field of an operation the agent signs.
2. **x402 offer checks.** The method name was compared exactly, so another
   case or a space passed it, and the EIP-712 domain check ran only when
   the offer named both name and version. The signed authorization binds
   its own `verifyingContract`, so only the refusal before signing was
   weakened.

**Fixed in #308:** the floor is bounded, and the offer checks are hardened.
