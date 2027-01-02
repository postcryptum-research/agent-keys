# Contracts

The modules sit in an ERC-4337 smart account, a ZeroDev Kernel v3.3 behind
EntryPoint v0.7. Kernel calls each module from the account, so in every
module call `msg.sender` is the account; the modules have no owner, and they
keep their state per account, in slots of the form ERC-7562 lets an
account's validation touch, `keccak256(account ‖ x) + n` (rule 4 in
`CLAUDE.md`). The paymaster is the one contract with an owner. Addresses
are those of Base Sepolia (chain 84532), from
`contracts/deployments/84532.json`, which keeps earlier instances under
versioned names. Each contract answers `VERSION()`: 0.1.0 for every
contract in development, until the commit given to the first external
audit or deployed first to a mainnet is tagged; from then on a change to a
contract's bytecode raises it (house rule 9). The instances listed are as
commit `3b9ce1a843149b4bc276110018a649c45d702728` builds them, the commit
of the redeploy of 2027-01-01, which left in place each contract whose code
is what the redeploy of 2026-12-31 built; every contract is at 0.1.0, and Sepolia, Arc testnet, BNB
Smart Chain testnet and Arbitrum Sepolia have them at the same addresses,
but the decoders that read a chain's venues
([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md)).

| Contract | What it is | Who calls it | Base Sepolia |
|---|---|---|---|
| `P256Validator` | the owner key, as the account's root | Kernel, from the account | `0xb273D9a23DaAa333E64db1ab19777E10bAC621D1` |
| `P256RecoveryValidator` | the recovery key, granted only `changeRootValidator` | Kernel, from the account | `0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0` |
| `TimelockedP256RecoveryValidator` | the recovery key behind a delay, granted only `changeRootValidator` | Kernel, from the account; any wallet, to start a recovery | `0x197D696d5f8001ECFFA033B6c90f5Df5398290Be` |
| `P256Signer` | the agent key, as one Kernel permission | Kernel, from the account | `0xDe183670683619450b54123e5E922a8A59750493` |
| `AgentPolicy` | the agent's mandate, as that permission's policy | Kernel, from the account; the account, for x402 and orders | `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8` |
| `P256Point` | the on-curve check (library) | the key modules, at install | none: compiled into them |
| `SafeNonceAssert` | the replay guard of an agent's Safe transaction | the account, in a batch | `0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0` |
| `IShapeJudge` | what a shape judge is to the policy (interface, #251) | the policy; `PolicyInstall` | none: an interface |
| `SafeShapes` | the shape judge for Safes: where the calls inside a Safe transaction and a `multiSend` batch lie (#251) | the policy, in validation; `PolicyInstall`, at install | `0xCAa4Cfcf96fF2069d4A158C5df625963854dBD14` |
| `PolicyStorage` | the policy's storage, one layout (library) | the policy and its fixed parts | none: compiled into them |
| `PolicyRules` | the keys and rules the policy's validation and its parts share (library) | the policy and its fixed parts | none: compiled into them |
| `PolicyLedger` | the per-operation sums, notes and charges the policy's validation and `PolicyRecords` share (abstract contract, #251) | the policy and `PolicyRecords` | none: compiled into them |
| `PolicyInstall` | the install of a mandate, as fixed code of the policy (#251) | the policy, by DELEGATECALL, in the owner's operation | `0xF85106135c2becaE384C19677927099beC784B7b` |
| `PolicyViews` | the views of a mandate, as fixed code of the policy (#251) | the policy's fallback, by DELEGATECALL, for anyone who reads the policy | `0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b` |
| `PolicyRecords` | the registration of x402 authorizations and of a venue's orders, the reclaim of an authorization and a venue's refund, as fixed code of the policy (#251) | the policy, by DELEGATECALL: in validation, and through its fallback for the two reclaims | `0xB057b23cd583D79B44205454533c847FaF17fbD3` |
| `IAgentPolicy` | the whole interface at the policy's address: its own functions and those its fallback sends to its parts (interface) | the tests; `PolicyInstall`, asking a predecessor | none: an interface |
| `WhitelistPaymaster` | a gas sponsor with a budget per account | the EntryPoint; its owner | `0x38Ee9954eF664b6B5CEA0106bba6392E0551410a` |
| `IVenueDecoder` | what a trading venue is to the policy (interface) | the policy; the owner's tools | none: an interface |
| `IVenueRefund` | what the decoder of a venue that can give a payment back adds to it (interface, #674) | the policy; the owner's tools | none: an interface |
| `IVenueChannel` | what the decoder of a venue that pays out by vouchers adds to it (interface, #673) | `VoucherValidator` | none: an interface |
| `CowSwapDecoder` | CoW Protocol's orders under that interface | the policy; the owner's tools | `0x1b002dBb3E58f00de2de635B4A79D0B339F8495a` |
| `VenuePairs` | the listed pairs and their lowest prices (library) | the 1inch and swap decoders | none: compiled into them |
| `OneInchLimitOrderDecoder` | plain 1inch limit orders under that interface | the policy; the owner's tools | `0x9bDa51b71b09422521973d2cddaa1502871E4cFf` |
| `VenueCalls` | how a call is named between a decoder and the policy (library) | the policy; the decoders that judge a call | none: compiled into them |
| `SwapRouter02Decoder` | a swap at Uniswap's SwapRouter02, as a call the account makes | the policy; the owner's tools | `0x6fcc3076ae3A61fD5861a286f922B2b44407eE98` |
| `CallRulesDecoder` | calls at one contract, each argument word held to a rule | the policy; the owner's tools | one per contract it speaks for: `0x14b82e2cBF35926B6221d008e5A89DB1BD5D4887` for Aave V3's pool, `0xC5135aC6A911B692173F2626dD57ff1D80d16F62` for CCTP's messenger, `0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438` for USYC's Teller (Arc testnet) |
| `SeaportBidDecoder` | a bid for one NFT at Seaport 1.6 under that interface | the policy; the owner's tools | `0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7` |
| `GatewayIntentDecoder` | a transfer at Circle's Gateway (a burn intent), and a deposit into its wallet, under that interface | the policy; the owner's tools | `0xB203b623D276c6655d7EB472511956E80cdc4cf0` (Sepolia, Base Sepolia, Arc testnet and Arbitrum Sepolia) |
| `JobEscrowDecoder` | a job paid through an ERC-8183 escrow, as calls the account makes as its client | the policy; the owner's tools | on Arc testnet only: `0x63C043e2C40E708a92277c080E86Bdd327fa5596` |
| `X402ChannelDecoder` | a deposit into a payment channel of x402's `batch-settlement` scheme, and its withdrawal, under that interface | the policy; `VoucherValidator`; the owner's tools | `0x7e20036d0fA06E975AF51a729f2C7370f61029e3` |
| `VoucherValidator` | the account's answer for the vouchers its agent signs on such channels, as a validator beside the permission (#673) | Kernel, from the account, when a seller claims or asks | `0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6` |
| `DemoCounter` | a demo target | anyone; the agent in demos | `0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3` |

The addresses are the file's current entries [V `contracts/deployments/84532.json`].

## P256Validator

`contracts/src/P256Validator.sol`. An ERC-7579 validator for an account
owned by a raw P-256 key held in hardware: the owner's YubiKey, phone or
chip. The signature is the bare `abi.encodePacked(r, s)`, 64 bytes, over the
hash the account hands over, checked through the RIP-7212 precompile by
Solady's `P256.verifySignature`, which refuses a high `s` [V source;
`contracts/lib/solady/src/utils/P256.sol`].

**Who calls it, and when.** Kernel, from the account [V
`contracts/lib/kernel/src/Kernel.sol`, `core/ValidationManager.sol`]:

- `onInstall` when the account is created with this validator as root
  (`initialize`), when it is made root (`changeRootValidator`), or when it is
  installed as a further validator (`installValidations`);
- `validateUserOp` in the validation phase of an operation signed with the
  owner key (the EntryPoint calls the account, the account calls the
  validator);
- `isValidSignatureWithSender` when anyone asks the account
  `isValidSignature` with a signature for this validator, and, while it is
  root, to check the signature that enables a new validator (Kernel's enable
  mode);
- `onUninstall` from `uninstallValidation`. Kernel goes on with the
  uninstall even if this call reverts (`ModuleLib.uninstallModule`), and
  refuses to uninstall the root validator [V `utils/ModuleLib.sol`,
  `ValidationManager.sol` `_clearValidationData`].

**State per account.** `publicKeys[account] = (x, y)`; `x == 0` means no
key. The account is the mapping's key, so the two words sit at
`keccak256(account ‖ slot)` and the word after it: storage ERC-7562
associates with the account [V source]. One key per account per instance:
a second P-256 key on the same account needs a second contract, which is
what `P256RecoveryValidator` and `TimelockedP256RecoveryValidator` are.

**Functions.**

- `onInstall(abi.encode(x, y))`: enrolls the key. Reverts `AlreadyInitialized`
  if the account has one here, `InvalidPublicKey` if the data is not exactly
  64 bytes, the point is not on P-256, or it is the curve's point with
  x = 0, which the module would read as "no key". Emits
  `P256KeyRegistered(account, x, y)`.
- `onUninstall(bytes)`: deletes the key; reverts `NotInitialized` if there is
  none. The data is not read.
- `validateUserOp(userOp, userOpHash)`: `0` if `userOp.signature` verifies
  over `userOpHash` under the account's key, `1` otherwise, with no time
  range. A bad signature does not revert.
- `isValidSignatureWithSender(sender, hash, signature)`: the ERC-1271 magic
  value or `0xffffffff`. `sender` is not read.
- `isModuleType(t)`: true only for `MODULE_TYPE_VALIDATOR`;
  `isInitialized(account)`; the getter `publicKeys(account)`.

**Rules.** A signature is exactly 64 bytes; `s` is in the low half; the key
is on P-256 with both coordinates below p, checked once at install; the
install data is the key and nothing more, since #154: the instance before
it, `0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2` (`p256ValidatorV2` on Base
Sepolia), refuses only shorter data and ignores bytes past the 64 [V source,
`test_validatorInstallDataIsExactlyTheKey`]. The key's x is not 0, since
[#577](https://github.com/postcryptum-research/agent-keys/issues/577): the curve has two such points, and a key
with x = 0 would be stored and read as none, so that it verifies nothing and
a second install writes over it [V source,
`test_install_refusesThePointWithXZero`]. The instance below has the rule,
as the one before it does; those from before 2026-12-24 take such a key
([`DEPLOYMENTS.md`](DEPLOYMENTS.md), "The modules that hold keys, as they
were before").

**Base Sepolia.** `0xb273D9a23DaAa333E64db1ab19777E10bAC621D1`
(`p256Validator`); earlier, `p256ValidatorV1` to `p256ValidatorV4` [V `contracts/deployments/84532.json`].

## P256RecoveryValidator

`contracts/src/P256RecoveryValidator.sol`. `P256Validator` under its own
address, for a cold recovery key. Kernel keys a validator's state by
(validator contract, account), so a second key on the same account needs a
second contract. The owner installs it with the recovery key and grants it
the single selector `changeRootValidator`: with it, the recovery key makes
itself root and hands root to a new owner key [V source; `docs/RESILIENCE.md`].

**Who calls it, and when.** As `P256Validator`. In use, its
`validateUserOp` runs for the recovery operation (`owner recover`), whose
call Kernel admits only if its selector was granted to this validator [V
`contracts/lib/kernel/src/Kernel.sol` `validateUserOp`, `grantAccess`].

**State per account, functions, events and errors.** Those of
`P256Validator`, inherited unchanged, with two exceptions:
`isValidSignatureWithSender` returns `0xffffffff` (`ERC1271_INVALID`) to
every request, and `validateUserOp` asks the account which validation is
its root (`rootValidator()`, the account's own storage) [V source].

**Rules.**

- It never vouches for an ERC-1271 signature. Kernel asks an
  installed validator to check one without looking at the selectors granted
  to it, so a recovery key that could sign messages would sign permits for the
  account without ever becoming root [V source; `docs/RESILIENCE.md` §0, item 5].
- Until it is the account's root it accepts one call, byte for byte:
  `changeRootValidator(this validator, address(1), "", "")`, the takeover
  to itself with nothing to install, the form the CLI sends (#816). Kernel
  asks a validator that is not the root only whether the call's selector
  was granted to it, and `changeRootValidator` makes its argument the root
  without comparing it with the validator that signed: without this rule
  the recovery key's signature on a takeover that named another validator
  of the account would make that one the root, and a grant of a second
  selector would give the key that function before any takeover. As root
  it signs for the account, as `P256Validator` does
  (`test_recovery_takesOverToItselfAlone`,
  `test_recovery_aWiderGrantOpensNothing`; proven in
  `contracts/test/P256RecoveryProof.t.sol`, `docs/FUZZING.md`).
  `TimelockedP256RecoveryValidator` has held the same rule since it was
  written.

**Base Sepolia.** `0xDfAc574bC734652BBbaf830A539f597BeD47Cbd0`
(`p256RecoveryValidator`), since 2027-01-01; earlier,
`p256RecoveryValidatorV1` to `p256RecoveryValidatorV5`, which do not hold
the rule above in their own code
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#the-instances-of-2026-12-31-that-it-replaced)) [V
`contracts/deployments/84532.json`].

## TimelockedP256RecoveryValidator

`contracts/src/TimelockedP256RecoveryValidator.sol`. The recovery key of
`P256RecoveryValidator` behind a delay the owner chose at install
([#557](https://github.com/postcryptum-research/agent-keys/issues/557)). An
account has its recovery key on one of the two. Here a recovery is announced
before it happens: a start is recorded on chain, and only after the delay can
the key make itself root, so an owner who still has their key has that time to
take the recovery key away. Why, and how long: [`RESILIENCE.md`](RESILIENCE.md)
§3.4.

**Who calls it, and when.** Any wallet calls `start` with the recovery key's
signature (`owner recover --start`): the key can send no operation of the
account before the delay is over. Kernel calls `validateUserOp` for the
takeover (`owner recover`) and, while the recovery key is root, for the
handover (`owner set-root --as-recovery`) [V source].

**State per account.** The key's `x` and `y`, then one word with the delay and
the time from which the recovery on record can take root (0 with none on
record); beside them `starts[account]`, the number of starts so far. All of it
sits at `keccak256(account ‖ slot)` and the words after it [V source,
`test_validationTouchesTheAccountsSlotsOnly`].

**Functions.**

- `onInstall(abi.encode(x, y, delay))`: enrolls the key with its delay in
  seconds, from `MIN_DELAY` (one day; ten minutes on an instance deployed
  for a test network) to `MAX_DELAY` (30 days). Reverts
  `AlreadyInitialized`, `InvalidPublicKey` (not exactly 96 bytes, a point
  off P-256, or the curve's point with x = 0, which the module would read as
  "no key") or `InvalidDelay(delay)`. Emits
  `RecoveryKeyRegistered(account, x, y, delay)`.
- `onUninstall(bytes)`: deletes the key, the delay and any start on record.
  `starts` stays, so that no earlier signature starts a recovery again when
  the same key comes back.
- `start(account, signature)`: `signature` is `r ‖ s` by the recovery key over
  `startHash(account)`. Records `readyAt`, the delay from now, and emits
  `RecoveryStarted(account, readyAt, expiresAt)`. The start can be used for
  `WINDOW` (7 days) after `readyAt`. Reverts `NotInitialized`, `InvalidStart`,
  and `AlreadyStarted(readyAt)` while one can still be used.
- `startHash(account)`: `keccak256(abi.encode(START_TAG, chainid, this,
  account, starts[account]))`, so a signature works once, on one chain, for
  one account.
- `validateUserOp(userOp, userOpHash)`: while another validator is root, only
  `changeRootValidator` to this validator, byte for byte, with a start on
  record; it answers with the range from `readyAt` to `expiresAt`, and the
  EntryPoint refuses the operation outside it. While this validator is root:
  any operation the recovery key signed, and the first of them clears the
  start. Anything else is `1`.
- `recovery(account)`: `(delay, readyAt, expiresAt)`; `publicKeys(account)`,
  as `P256Validator` answers it; `isInitialized(account)`; `isModuleType(t)`.

**Rules.**

- Validation reads no clock: the time is the EntryPoint's to judge
  (ERC-7562) [V `test_validationReadsNoClock`].
- A start stays on record until the recovery key acts as root. A takeover
  that failed is sent again and does not cost another delay
  [V `test_aTakeoverThatFailedCanBeSentAgain`].
- No call cancels a start alone. It would leave a thief the key and another
  try. The owner uninstalls the validator or installs it with another key,
  and the start goes with the old one
  [V `test_replacingTheKeyEndsTheStart`, `test_removingTheKeyEndsTheStart`].
- It never vouches for an ERC-1271 signature, as `P256RecoveryValidator`
  does not, and not as root either [V `test_neverSignsMessages`].
- `MIN_DELAY` is fixed when an instance is deployed, by the one argument of
  its constructor: one day, in which an owner can see a start that is not
  theirs and stop it, or ten minutes where `rehearsal` is true, so that a
  recovery can be rehearsed. The deploy script says true on the test
  networks and on the local chain only, and records the instance's answer
  beside its address (`timelockedP256RecoveryValidatorMinDelay`). No install
  goes under the instance's least, whatever tool sends it: the bound for an
  account that holds value is in the contract, not only in the tools
  ([#588](https://github.com/postcryptum-research/agent-keys/issues/588), after AK8-17 of the eighth audit,
  [#566](https://github.com/postcryptum-research/agent-keys/issues/566))
  [V `test_theLeastDelayIsFixedAtDeployment`,
  `test_theLeastRecoveryDelayIsTenMinutesOnTheTestNetworksOnly`]. A missing
  or malformed argument deploys nothing, and a zero one gives one day: the
  safe side needs no word. The CLI asks the instance for its least before an
  install and refuses under it, and the owner app shows any delay under one
  day in a bold row on every network ([`RESILIENCE.md`](RESILIENCE.md) §3.4).

## P256Signer

`contracts/src/P256Signer.sol`. A Kernel permission signer for a raw P-256
key held in hardware: the agent's key. Where `P256Validator` makes a key the
account's root, this module makes it one permission, which authorizes only
what the policies installed with it allow (`AgentPolicy`) [V source].

**Who calls it, and when.** Kernel, from the account [V
`contracts/lib/kernel/src/core/ValidationManager.sol`]:

- `onInstall` when the owner installs a permission whose signer this is
  (`permission add`, `permission rotate`), with
  `bytes32(id) ‖ abi.encode(x, y)`, where `id` is Kernel's 4-byte permission
  id, left-aligned (`_installPermission`);
- `checkUserOpSignature` in the validation phase of an operation whose nonce
  selects the permission, after the permission's policies have passed it (a
  refusing policy reverts the validation) (`_validateUserOp`,
  `_checkUserOpPolicy`). Kernel removes the policies' parts and the `0xff`
  signer marker from the signature and hands over `r ‖ s`;
- `checkSignature` for an ERC-1271 request naming the permission, after the
  policies' `checkSignaturePolicy` has passed it (`_checkPermissionSignature`).
  `AgentPolicy` refuses every such request but a registered x402
  authorization or order (`docs/ERC1271.md`);
- `onUninstall` when the owner uninstalls the permission (`permission
  revoke`, `permission rotate`), with `bytes32(id) ‖ …`; Kernel goes on even
  if this call reverts (`_uninstallPermission`, `ModuleLib.uninstallModule`).

**State per account.** `publicKeys[id][account] = (x, y)`, `x == 0` meaning
no key, and `usedIds[account]`, the number of the account's permissions with
a key here. The account is the innermost key of both mappings, so the slots
are `keccak256(account ‖ keccak256(id ‖ slot))` (+1) and
`keccak256(account ‖ slot)`: storage ERC-7562 associates with the account
[V source].

**Functions.**

- `onInstall(bytes32(id) ‖ abi.encode(x, y))`: enrolls the permission's key.
  Reverts `AlreadyInitialized` if that id has a key for the account,
  `InvalidPublicKey` if the data is not exactly 96 bytes, the point is not
  on P-256, or it is the curve's point with x = 0. Increments `usedIds`.
  Emits `P256SignerRegistered(account, id, x, y)`.
- `onUninstall(bytes32(id) ‖ …)`: deletes the key, decrements `usedIds`;
  reverts `NotInitialized` if that id has no key.
- `checkUserOpSignature(id, userOp, userOpHash)`: `0` if the signature
  verifies under the permission's key, `1` otherwise, with no time range; a
  bad signature does not revert.
- `checkSignature(id, sender, hash, signature)`: the ERC-1271 magic value or
  `0xffffffff`. `sender` is not read.
- `isModuleType(t)`: true only for `MODULE_TYPE_SIGNER`; `isInitialized(account)`
  (true while `usedIds[account] > 0`); the getters `publicKeys(id, account)`
  and `usedIds(account)`.

**Rules.** As `P256Validator`'s: 64-byte signature, low `s`, a key on P-256
checked at install, install data of exactly the id and the key since #154
(the instance before it, `0xa19e6061b1C193573e5fe46c39363FfDd5CCA22E`,
`p256SignerV2` on Base Sepolia, ignores bytes past the 96). Keys are scoped
per (permission id, account) [V source,
`test_signerInstallDataIsExactlyTheIdAndTheKey`]. The key's x is not 0,
since [#577](https://github.com/postcryptum-research/agent-keys/issues/577): such a key would be stored and
read as none, verify nothing, and count in `usedIds` for good, because its
uninstall finds no key and reverts before the count is lowered [V source,
`test_signerRefusesThePointWithXZero`]. The instance below has the rule,
as the one before it does; those from before 2026-12-24 take such a key.

**Base Sepolia.** `0xDe183670683619450b54123e5E922a8A59750493`
(`p256Signer`); earlier, `p256SignerV1` to `p256SignerV4`
[V `contracts/deployments/84532.json`].

## AgentPolicy

`contracts/src/AgentPolicy.sol`. The agent's mandate: an ERC-7579 policy in
a Kernel permission, installed with `P256Signer` under one permission id.
The signer proves that the agent signed; this policy decides whether what
it signed is within the mandate the owner installed, and Kernel asks it
first [V source; `contracts/lib/kernel/src/core/ValidationManager.sol`
`_validateUserOp`]. One deployment serves every account; it has no owner
and no admin function, and an account reaches only its own mandates [V
source].

**Who calls it, and when.** [V
`contracts/lib/kernel/src/core/ValidationManager.sol`, source]

- Kernel, from the account: `onInstall` when a permission with this policy
  is installed (`permission add`, `permission rotate`, and the account's
  creation with its first permission), with `bytes32(id) ‖` the install
  data (`_installPermission`); `onUninstall` when it is uninstalled
  (`permission revoke`, `permission rotate`), with `bytes32(id) ‖ …`.
  Kernel goes on with the uninstall even if this call reverts
  (`_uninstallPermission`, `ModuleLib.uninstallModule`).
- The EntryPoint's validation path, through Kernel: `checkUserOpPolicy` for
  an operation whose nonce selects the permission, before the signer's
  `checkUserOpSignature`. Kernel hands the policy its part of the
  signature as `userOp.signature`, and reverts `PolicyFailed` when the
  policy returns a failure, which undoes what the policy wrote on the way
  (`_checkUserOpPolicy`).
- Kernel, from the account's `isValidSignature`: `checkSignaturePolicy`
  for an ERC-1271 request naming the permission, with the unwrapped hash.
  Kernel holds the window returned against the clock, then asks the signer
  (`_checkPermissionSignature`).
- The account, in the execution phase: `x402Authorize` and `orderRegister`,
  which only leave a record once validation has registered the call, and
  `x402Reclaim` and `venueReclaim`, by the agent (with `(agentPolicy,
  x402Reclaim)` or `(agentPolicy, venueReclaim)` on its allow-list) or the
  owner [V source; `docs/AGENT_CONFIG.md`]. The registration itself, in
  validation, and the two reclaims run in the fixed `PolicyRecords` (below).
- Anyone, for a view: the CLI and the phone's tools in `eth_call`, a
  successor's install asking what an ended installation spent (#287), any
  contract by STATICCALL. The views, `setGuardian` and `pause`, and
  `x402Reclaim` and `venueReclaim` are not in this contract's code: its fallback runs them in
  its fixed parts (below), at this address, with this ABI.

**State per account.** [V source: `PolicyStorage.Layout`]

- `configs[id][account]`: a permission's `Config`, in four slots:
  (`validUntil`, 0 meaning not installed; `epoch`; `maxValuePerOp`),
  (`budget`; `spent`), (`validAfter`; `period`; `periodSeen`; `nativeFace`;
  `hasTotal`; `maxFeePerGas`), (`total`; `totalSpent`), the last read and
  written only with `hasTotal`.
- `usedIds[account]`: how many of the account's permissions have a mandate
  here.
- Keyed by the mandate, `m = keccak256(id, epoch)`, one installation of a
  permission: the allow-list `allowed[keccak256(m, target, selector)]`
  (`Allowed`, one slot: the call's kind, 0 not allowed, 1 a plain call, 2 a
  wallet transaction and 3 a batch, read by the mandate's shape judge for
  the selector, #251; and `unlimited`, whether the mandate limits nothing on
  the target, which install writes once the limits are known, so that a call
  to a contract without one reads no limit); the shape judges `shapes[keccak256(m, selector)]`
  (`ShapePin`: the judge, its role and who paused it, one slot); the
  selectors each judge was pinned for, packed in one word
  (`judgeSelectors[keccak256(m, judge)]`); the native token's ERC-20
  face `nativeFaces[m]` (`NativeFacePin`: the token and 18 minus its
  decimals, one slot), with the flag `Config.nativeFace`, which validation
  reads in a slot it reads already; the guardian
  `guardians[keccak256(m)]` and who paused a module
  `modulePaused[keccak256(m, module)]`, read in validation for a venue
  decoder, and the same per venue tag `venueTagPaused[venueTag(m,
  decoder)]`, read by `checkSignaturePolicy` for an order (#251, decision 2);
  the token limits `tokens[keccak256(m, token)]` (`TokenState`, three
  slots: what `tokenLimit()` answers as `TokenLimit`, and in the second
  slot, beside the count, the window the count is in and whether the token
  has a total); the tokens' totals `tokenTotals[keccak256(m, token)]`
  (`TotalState`, one slot: the total and what was charged to it), read only
  where there is one; the payee lists `payees[keccak256(m, token, payee)]`; the
  registered x402 authorizations and orders `x402[keccak256(m, digest)]`
  (`Pending`, two slots) and the window each was charged in,
  `chargedIn[keccak256(m, digest)]`; what was paid at a venue from an
  operation's own approval and has not come back,
  `paid[keccak256(m, payment, token)]` (`Paid`, two slots: the sum, the part
  of it charged in the period of the last charge, and that period plus one),
  where `payment` is the judged call's hash bound to the venue (#674); the venues
  `venues[keccak256(m, decoder)]` (`VenuePin`, two slots) and
  `venueAt[keccak256(m, decoder)]` (`VenueAt`, two slots: the venue's own
  contract and its spender, as install read them, #817).
- `venuePlaces[place][account]`: every venue's own contract, decoder and
  spender the account has pinned in any mandate; never cleared.

These mappings are the members of one layout, `PolicyStorage.Layout`
(`contracts/src/policy/PolicyStorage.sol`), so that the fixed code the
policy reaches by DELEGATECALL (#251) reads and writes the same storage
without inheritance. The layout sits at slot 0, and each mapping keeps the
slot it had as a state variable. In every mapping the account is the
innermost key, so each slot is
`keccak256(account ‖ x) + n` with `n` at most 3: storage ERC-7562 lets the
account's validation read and write. With the account outermost the same
data would sit in slots a rule-enforcing bundler refuses (#83) [V source;
`contracts/test/SenderStorage.t.sol`
`test_senderStorage_theEarlierLayoutWouldNotPass`]. Uninstalling moves the
epoch on, so nothing of an earlier installation is found again, and a
reinstall starts from empty lists and zero counters [V
`test_probe2_reinstallForgetsTheEarlierLimitsAndEntries`], unless it names
the ended installation it continues (the eighteen-word form below, #287). What an
operation has moved of each token, and its notes (its period, its orders'
window, the call a decoder judged in the leg before), are kept in
transient storage, in the account's slots too [V source;
`test_senderStorage_transientTotalsAreInTheAccountsSlots`].

**Install data.** `bytes32(id) ‖ abi.encode(...)` in one of ten forms,
told apart by the first word, the offset of `targets`; a mandate is
encoded in the shortest form that holds it [V source]:

| Head words | Parameters | For |
|---|---|---|
| seven | `address[] targets, bytes4[] selectors, uint128 maxValuePerOp, uint128 budget, uint48 validUntil, TokenCap[] tokens, uint48 validAfter` | a plain mandate |
| eight | the seven, then `TokenPayees[] payees`, not empty | payee lists |
| ten | the eight (`payees` may be empty), then `uint32 period, Venue[] venues` | a budget per period, with venues or without |
| eleven | the ten (`period` may be 0 when there are no venues), then `IdCap[] ids`, not empty | limits per id of an ERC-6909 contract (#186) |
| twelve | the eleven (`ids` may be empty), then `ShapeJudge[] shapes`, not empty | a Safe transaction or a batch on the allow-list: each needs the shape judge that reads it (#251) |
| fourteen | the twelve (`shapes` may be empty), then `NativeFace face` inline: an ERC-20 that moves the native balance, one of the mandate's limited tokens, and its decimals (at most 18) | on a chain whose gas token is also an ERC-20 (Arc's USDC): what that token's limit charges counts against the native limits too, one budget (#251) |
| eighteen | the fourteen (`face` may be `(0, 0)`: none), then `Predecessor carry` inline: an ended installation of this account, `(policy, codeHash, id, epoch)` | a rotation that keeps the spent amounts: the new installation starts from the predecessor's counts instead of zero (#287, below) |
| twenty-one | the eighteen (`carry` may be `(0, 0, 0, 0)`: none), then `uint128 native, TokenTotal[] tokens, IdTotal[] ids` | a total over the mandate's life beside its budget per period, for the native budget, tokens and ids (#470, below) |
| twenty-two | the twenty-one (the totals may be none, and `period` 0 without them), then `uint64 maxFeePerGas`, not 0 | a ceiling on the price per gas (#514, below) |
| twenty-three | the twenty-two, then `GasPaymaster[] paymasters`, one to four | the paymasters the mandate accepts (#514, below) |

`TokenCap` is `(token, maxPerOp, budget, domainSeparator)`, the token's
EIP-712 domain separator non-zero to allow x402 payments in it;
`TokenPayees` is `(token, payees)`; `Venue` is `(decoder, codeHash,
configHash)`; `IdCap` is `(token, id, maxPerOp, budget)`; `ShapeJudge`
is `(judge, codeHash)`; `NativeFace` is `(token, decimals)`, two words inline; `Predecessor` is `(policy, codeHash, id, epoch)`, four words inline; `TokenTotal` is `(token, total)` and `IdTotal` is `(token, id, total)`; `GasPaymaster` is `(paymaster, token, price)`. A first word that is none of the ten is refused before anything is read (`test_gas_aHeadOfNoFormIsRefused`). The
contract decodes as loosely as `abi.decode` does; that the owner sees
exactly what is installed rests on the reviewing app, which accepts
canonical encodings only [V source].

**Functions.**

- `onInstall(data)`: installs the mandate. Reverts `AlreadyInitialized` if
  the id has one for the account, `UnknownEntryPoint` if the account does
  not answer `entrypoint()`, `UnreadValidators` if it does not answer
  `validationConfig`, `ForbiddenTarget` for an entry no agent may
  have, `InvalidConfig` for malformed data or a broken rule. Emits
  `AgentPolicySet(account, id, validUntil, maxValuePerOp, budget)`. The
  code that does it is `PolicyInstall` (below), which the policy runs by
  DELEGATECALL on its own storage; the errors and the event are the
  policy's, with the same signatures.
- **A total over the mandate's life** (#470). With a budget per period, a
  mandate can give each budget once in every period until `validUntil`; the
  twenty-one-word form adds a total over its whole life beside the native
  budget, a token's or an id's:
  - A total needs a period, and the form at least one total; each total is
    at least its budget, a token's or an id's needs that token's or id's
    limit, and names it once; a total of 0 in a list is refused
    (`InvalidConfig`) `[V contracts/test/Totals.t.sol]`.
  - Every charge that adds to a budget adds to its total as well: the native
    value and the gas the account pays, the native face's token, a token's
    transfers and allowances, x402 registrations, venue orders, calls a
    decoder prices and an id's charges. Past the total it is refused where
    a charge past the budget is, with the same result. `x402Reclaim` and
    `venueReclaim` return to the total all that came back, whatever period
    it was charged in, and never below zero.
  - A token that is the native face and has a total of its own is bound
    twice, by its own total and by the native total, as its budgets bind
    it twice today: what moves it counts against both.
  - In a rotation (below), a total starts from the predecessor's count of
    the same total, cut to the new total, where the predecessor kept one;
    from zero otherwise, so what was spent before a total existed is not
    counted. A new total below the carried count installs, and refuses
    every charge: the owner's way to stop a mandate in place.
  - Views: `total(account, id)`, `tokenTotal(account, id, token)` and
    `idTotal(account, id, token, tokenId)` give `(total, totalSpent)`, both 0
    without one; `totalSpentBefore(account, id, epoch)` and
    `tokenTotalSpentBefore(account, id, epoch, token)` give the same for an
    ended installation, as the carry asks them.
  - The CLI writes the form from `policy.total`, `tokens[].total` and
    `tokenIds[].total`, and `permission show`, `spent` and `review` read
    the views ([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).
  - Deployed: the instance of 2026-12-17 on Base Sepolia, Sepolia and Arc
    testnet was the first with totals, and every one since has them. An
    instance from before 2026-12-17 refuses
    the form at install and has none of these views
    ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)).
  - Gas: a mandate without totals reads and writes nothing more. With them,
    the native total takes one more slot and a token's total another
    (`contracts/benchmarks/gas.json`, `totals`: an agent operation 91,405
    gas without totals and 91,913 with them, 103,405 and 105,913 with the
    policy's storage cold; a token transfer 94,642 and 96,093, and 112,642
    and 118,093).
- **Carrying the counts over** (#287). Without it a rotation, to a new
  policy or to the same one, gives the agent a full budget again within the
  period, since a new installation counts from zero; an owner who rotates
  to tighten a mandate would refill it. In the eighteen-word form the
  install names the ended installation it continues, and starts from its
  counts:
  - The predecessor must have code, the code the owner pinned
    (`EXTCODEHASH`), and be asked by STATICCALL within 100,000 gas each
    time; an answer of another length, or a revert, refuses the install,
    since a fresh start instead would refill the budgets.
  - It must have ended: the named epoch is one below the id's epoch now,
    and the id is not installed again. So the order of a rotation stays
    uninstall first, then install, in one batch, and an installation still
    in force can never be continued: its remainder cannot be spent there as
    well as here (`test_refusesAPredecessorStillInstalled`,
    `test_refusesAnInstallationThatIsNotTheLast`).
  - The counts read are the installing account's own: the views are keyed
    by the caller, so another account naming this one's installation finds
    nothing and is refused (`test_refusesAnotherAccountsInstallation`).
  - What is carried: under the same `period` only, since a count is of a
    window, the native count and the window it counts for (with the same
    native face only, since it holds the face's charges; a window no
    operation could reach under the period, `seen * period` past 48 bits,
    refuses the install, since it would refuse every operation for good,
    #301), and the count of
    each token and each id the new mandate limits, with its window. Each
    count is cut to the new budget. Limits, allow-list, payee lists, venues
    and judges are not carried: they are what the owner signs anew.
    Registered x402 authorizations and orders are not carried either; what
    they charged is in the counts.
  - The guardian and the pauses are carried too (#846), under any period: a
    rotation lifts no brake. The new mandate starts with the predecessor's
    guardian, and each shape judge and venue decoder it pins starts with
    the pause it had under the predecessor, with the bit of who set it, the
    owner's or the guardian's, so each may still lift what was theirs. The
    pause is written where `pause` writes it: a judge's pins, the venue's
    tag, the module's own record. A module the predecessor did not pin was
    never paused under it, and one the new mandate does not pin takes
    nothing over. Before, a new installation started with no guardian and
    nothing paused, and the owner's tools set both again by calls in the
    rotation's batch, from what a node showed: a guardian or a pause the
    node hid was gone, and the agent's calls through a paused module ran
    again (#838). Where the predecessor is this policy, the install reads
    its own record of the ended installation; another instance is asked
    two views, `guardianBefore(account, id, epoch)` and
    `pausedBefore(account, id, epoch, module)`, which answer for any ended
    installation of the id and revert `NotEnded` for one in force, as
    `tokenSpentBefore` does. An instance from before them has neither and
    refuses the call without a word: that is no answer, nothing is carried
    from it, and the install goes on, since its counts are still to carry;
    the owner's tools set both for such a predecessor, as before. Any other
    refusal, and an answer that is not one word, an address or the two
    bits, refuses the install (`test_refusesABrakesAnswerThatIsNotAPolicys`).
    A mandate that names no predecessor starts with no guardian and nothing
    paused, under a new id and under the same one
    (`test_aMandateThatNamesNoPredecessorStartsWithNoBrake`).
  - "No answer" must not be what an operation's gas can make. Whoever
    prepares an operation chooses its gas, validation may not read the gas
    left (ERC-7562), and a call that runs out of gas looks like a call the
    predecessor did not know. So the order holds it: each of these
    questions is asked before a write of the install that the gas left
    after a starved question cannot pay for. A question starved of gas had
    all but a sixty-fourth of what the install had left, under 1,600 gas
    whatever the answer takes within its 100,000, and the first entry of
    the mandate's allow-list, written after the last question, takes
    20,000. The tests try an install at every amount of gas it can end
    with, against a policy and against a stand-in whose answer takes nearly
    all a question is given, and each try is refused or carries everything
    (`test_noGasMakesACarryForgetABrake`, `..._theHeaviestAnswer`; the same
    for the totals, `test_noGasMakesACarryForgetATotal`, whose question
    can go unanswered too). A question moved after the install's last
    write fails the heavy one ([`FUZZING.md`](FUZZING.md)).
  - Whatever the predecessor answers, the new installation accepts no
    operation the same mandate installed plainly would refuse: a count
    above zero, or a later window, only refuses more
    (`testFuzz_aCarryNeverAcceptsWhatAPlainInstallRefuses`, and the two
    Kontrol proofs `check_carried_token` and `check_carried_native`,
    [`FUZZING.md`](FUZZING.md)).
  - The two views a successor asks, on the predecessor:
    `spentBefore(account, id, epoch)` gives the ended installation's
    native count, `(period, spent, seen, face, shift)`, for the id's last
    installation only, while the id is not installed again, since those
    counters stay in the id's `Config` until its next install; and
    `tokenSpentBefore(account, id, epoch, token)` gives a token's or an
    id's `(spent, seen)` (an id as `idAsset(token, id)` names it), for any
    ended installation. Both revert `NotEnded` otherwise. Instances
    deployed before 2026-12-03 have neither view, so a carry is from the
    instance of that day on ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)).
  - `permission rotate` writes the form by default, with the old
    permission's epoch now in force (it ends in the same batch). The
    policy cannot know that a plain install should have named a
    predecessor, so the tool does not choose the plain form on a node's
    answer: where the old installation is not shown, or a policy does not
    answer for an ended one, the rotation is refused, and `--no-carry`,
    the owner's word, is the one way to a start from zero (#837). The phone's review shows
    the predecessor ([`AGENT_CONFIG.md`](AGENT_CONFIG.md),
    [`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)).
  - A carried window that starts at or after the mandate's own last second
    refuses the install as well: each window is cut to `validUntil`, so no
    operation could ever pass. Both checks are of the native window. A
    token's or an id's carried window refuses nothing: under any window
    but its own, that count starts afresh at its next charge
    [V `PolicyLedger._tokenSpent`].
  - A window that is reachable, inside the mandate's validity, but far
    ahead would refuse every operation until it comes. The contract cannot
    tell it from the clock at install
    (under Kernel's enable mode the install runs in validation, where the
    clock is not read), and an honest predecessor never answers one: the
    EntryPoint took its operations only inside their windows. What keeps a
    dishonest one out is the phone's review, which accepts as a predecessor
    only a policy its build knows, at the code hash it knows (#304). Should
    one slip through, nothing is spent: an uninstall and a plain reinstall
    recover the mandate.
  - Same policy, same id: the id's `Config` holds the old counts until this
    install writes it, so the predecessor is asked before anything is
    written (`test_carriesTheCountsOnTheSamePolicyAndId`).
  - In Kernel's enable mode the install runs in the validation of the
    operation that first uses the permission. The questions to the
    predecessor are STATICCALLs reading its slots of the same account, and
    such an operation gets the verdicts of an ordinary one under ERC-7562
    (trace 11 of [`scripts/erc7562`](../scripts/erc7562/README.md), from
    `an_enable_mode_install_carries_the_spent_amounts`, gated in CI).
- `nativeFace(account, id)`: the native token's ERC-20 face the current
  mandate names, `(token, decimals)`, or zero. Where one is named,
  `checkUserOpPolicy` adds what the mandate's limit of that token charged
  in the operation, scaled to 18 decimals, to the native value: it counts
  against `maxValuePerOp` and the native budget with the value sent and the
  gas (`test_face_*`). A reclaimed x402 payment in the face returns its
  charge to the token's budget and, scaled the same way, to the native
  budget and its total, by the token's own two rules: the native count
  while it is in the period the payment was registered in, the total
  always, each giving back at most what it holds; the token's own count of
  the period is the one of the four that is subtracted exactly, by an
  operation that would revert, and the reclaim with it, if the count held
  less (AK8-11 of the eighth
  audit, [#566](https://github.com/postcryptum-research/agent-keys/issues/566);
  `test_face_registeringAndReclaimingUsesNoBudgetUp`,
  `test_aReclaimAtTheFaceReturnsTheNativeBudgetAndItsTotal`). Before, a
  payment registered and reclaimed with nothing paid stayed charged to the
  native budget, and repeating it used that budget up. The gas of the
  registering operation does not return, and neither does anything for a
  token that is not the face. A reclaim reads the permission's current
  installation alone, so a payment registered under an earlier one returns
  nothing here
  (`test_aRegistrationOfAnEarlierInstallationReturnsNothingNative`). The
  return rests on the token's own word that the authorization was not used
  (`authorizationState`), as the return to the token's budget does: a face
  that answered falsely would free native budget for value that did move.
  The face is the chain's own ERC-20 of its gas token, and the CLI and the
  phone take no other as one.
- `setGuardian(id, guardian)`: from the account (the owner's step), names
  the guardian of the permission's current mandate, or zero for none;
  reverts `NotInitialized` if the id has no mandate. Emits
  `GuardianSet(account, id, guardian)`. `guardian(account, id)` reads it.
  A mandate that continues an installation starts with that one's
  guardian and pauses (#846, "Carrying the counts over" above); any other
  starts with neither.
- `pauseFlags(account, id, module)` (#264): who paused a module, as two
  booleans, the owner's and the guardian's
  (`test_guardian_whoPausedIsReadable`); `paused` answers whether either
  is set. `permission show` says which.
- `pause(account, id, module, paused)`: from the mandate's guardian or the
  account, pauses one module of the mandate, a shape judge (each of its
  pins, found from the selectors recorded at install, without calling the
  judge) or a venue decoder, or lifts the pause. A pause holds the caller's
  bit, the owner's or the guardian's: the owner's lift clears both, the
  guardian's its own only, so the guardian never lifts what the owner
  paused (`test_guardian_neverLiftsTheOwnersPause`). While either bit is
  set, validation refuses the module's calls and the rest of the mandate
  runs. A venue's pause reaches its orders registered before it: the
  record of an order (`Pending.venueTag`) names its venue by tag, the pause
  writes the tag's flags (`venueTagPaused`), and `checkSignaturePolicy`
  vouches for no order whose venue is paused, until the pause is lifted
  (`test_order_aPauseReachesTheOrdersRegisteredBeforeIt`). The tag is the
  low 80 bits of the venue's pause key with the lowest bit set (79 bits of
  entropy); two tags that met would refuse each other's orders, never admit
  one. Reverts
  `NotTheGuardian` for anyone else, `NotAModule` for an address that is
  none of the mandate's modules. Emits `ModulePaused(account, id, module,
  paused)` (#251, decision 2; `test_guardian_*`,
  `test_order_aPausedVenueIsRefusedUntilThePauseIsLifted`). Both run in
  `PolicyInstall`, by DELEGATECALL. `paused(account, id, module)` reads
  whether a module of the mandate is paused. The CLI's `permission
  guardian` and `permission pause` send them from the account; the owner's
  phone reads both ([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).
- `onUninstall(bytes32(id) ‖ …)`: sets `validUntil` and `validAfter` to 0,
  moves the epoch on, decrements `usedIds`; reverts `NotInitialized` if
  the id has no mandate. The venue places stay.
- `checkUserOpPolicy(id, userOp)`: if every call passes,
  `packValidationData(validAfter, validUntil)` with the window cut to the
  operation's period and orders; `1` otherwise. Token amounts and the
  native spend are charged on the way.
- `checkSignaturePolicy(id, sender, hash, sig)` (view): if `hash` is a
  registered x402 authorization or order of the current installation, a
  window from the mandate's `validAfter` to the earlier of the
  registration's end and `validUntil`; `1` otherwise. `sender` and `sig`
  are not read.
- `x402Authorize(token, from, to, value, validAfter, validBefore, nonce)`:
  the call by which an operation registers a payment. Validation reads it
  from the operation, books it and emits `X402Authorized`; executed, it does
  nothing.
- `x402Reclaim(id, token, to, value, validAfter, validBefore, nonce)`:
  gives back the charge of an authorization that expired unused. Reverts
  `X402NotRegistered` (not registered, or for another token),
  `X402StillLive` (before `validBefore`) or `X402Settled` (the token
  reports the nonce used or cancelled). Emits `X402Reclaimed`. Its code is
  `PolicyRecords`', run through the fallback.
- `orderRegister(decoder, config, order)`: the same for an order, and for a
  call a decoder judged: validation books it and emits `OrderRegistered`.
- `venueReclaim(id, decoder, order)`: asks a venue for a refund and gives
  back the charge of what the account received (#674, "A venue's refund"
  below). Reverts `VenueUnavailable`, `NothingPaid`, `NothingCameBack`, or as
  the decoder or the venue does. Emits `VenueReclaimed`. Its code is
  `PolicyRecords`', run through the fallback.
- Views: `configs(account, id)` (the first six fields of `Config`),
  `period(account, id)`, `isAllowed(account, id, target, selector)`,
  `tokenLimit(account, id, token)`, `idAsset(token, tokenId)` (the key an
  ERC-6909 id's limit is read under: `tokenLimit(account, id,
  idAsset(token, tokenId))`), `payeeAllowed(account, id, token,
  payee)`, `x402Pending(account, id, digest)` (four words since #259:
  `value`, `validBefore`, `venueTag`, `token`; a reader of the first word
  only, as the CLI is, is unaffected), `venue(account, id,
  decoder)`, `venuePaid(account, id, place, token, name)` (what the mandate
  paid at the venue `place` under that name and has not got back, as `Paid`),
  `venuePlace(account, place)`, `usedIds(account)`,
  `isModuleType(t)` (true only for `MODULE_TYPE_POLICY`) and
  `isInitialized(account)`; the constants `SAFE_EXEC_TRANSACTION`,
  `MULTI_SEND`, `NONCE_CHECK` and `TRANSFER_WITH_AUTHORIZATION_TYPEHASH`,
  and the immutables `NONCE_ASSERT`, the `SafeNonceAssert` address it was
  deployed with, `INSTALL`, `VIEWS` and `RECORDS`, its three fixed parts.

**The fallback and the parts** (#251, the second and third steps of the
division). `AgentPolicy` holds the code validation runs but the
registrations; its other functions are in three fixed parts, each deployed
on its own: `setGuardian` and `pause` in `PolicyInstall`, which also holds
the install `onInstall` runs; the twenty-five views in `PolicyViews`
(`usedIds`, `configs`, `period`, `maxFeePerGas`, `paymaster`,
`spentBefore`, `tokenSpentBefore`, `totalSpentBefore`,
`tokenTotalSpentBefore`, `guardianBefore`, `pausedBefore`, `total`,
`tokenTotal`, `idTotal`, `venuePlace`,
`venue`, `venuePaid`, `isAllowed`, `tokenLimit`, `payeeAllowed`,
`x402Pending`, `guardian`, `nativeFace`, `paused`, `pauseFlags`); and
`x402Reclaim` and `venueReclaim` in `PolicyRecords`, which also holds the two registrations validation runs
[V source].

- *The table.* The fallback compares the call's selector with the parts'
  own selectors, written in its code: the two above go to `INSTALL`,
  the two reclaims to `RECORDS`, the twenty-five to `VIEWS`, by DELEGATECALL on
  this contract's storage with the caller still the caller, and the part's
  answer or revert is the call's. Any other selector reverts with nothing,
  as a call this contract did not know did before the division; so do
  calldata shorter than a selector and a call with value. No storage names
  a part and nothing can change the table: only the three immutables are
  ever called through it (`testFuzz_parts_theFallbackReachesItsPartsOnly`,
  `testFuzz_parts_anUnknownSelectorReverts`,
  `test_parts_shortCalldataAndValueRevert`). No entry point of validation
  or of install is in it: `onInstall` is this contract's own, and
  `PolicyRecords`' `registerX402` and `registerOrder` are reached only from
  this contract's validation (`test_parts_theInterfaceIsThePolicyAndItsTable`,
  `test_parts_theRecordsAloneChangeNothingOfAnAccount`).
- *What validation reaches.* `checkUserOpPolicy` calls the views and the
  install code never, and `PolicyRecords` by DELEGATECALL only, for a leg
  that calls `x402Authorize` or `orderRegister` (`_register`);
  `checkSignaturePolicy` runs in this contract alone
  (`testFuzz_parts_validationReachesTheRecordsOnly`,
  `test_parts_anX402RegistrationRunsInTheRecordsPart`,
  `test_order_registeredThroughTheRecordsPart`; the CLI's local-chain
  tests, each operation traced and gated by
  [`scripts/erc7562`](../scripts/erc7562/README.md), traces 16 and 17). A
  view called in `eth_call` or inside another contract's STATICCALL
  answers alike: the part writes nothing, so a static frame holds through
  the DELEGATECALL (`test_parts_aViewAnswersInACallAndInAStaticCall`).
- *Held at construction.* The constructor takes `(nonceAssert, install,
  installCodeHash, views, viewsCodeHash, records, recordsCodeHash)` and
  refuses, with `WrongPart(part)`, a part without code or with any other
  code hash than the one given: the parts swapped, another hash, an empty
  address, a delegation designator (EIP-7702) pointing at the right code,
  records code of another build (`test_parts_aPartWithOtherCodeIsRefused`).
  It refuses a `nonceAssert` without code the same way (#717): a call to an
  address without code succeeds, so every pairing with such a guard would
  pass and check nothing.
  The deploy script gives the code hashes of its own build of each part
  (`policyCreationCode`), so the policy's creation code, and with it its
  CREATE2 address, commits to its parts' code; its runtime code holds their
  addresses. A part's code cannot change after: none has a SELFDESTRUCT, so
  a part's code hash stays as a bundler simulated it (ERC-7562, COD-010),
  `PolicyViews` has no instruction that writes, logs or calls, and
  `PolicyRecords` calls code by STATICCALL but for one CALL, a venue's
  refund, which no validation reaches
  (`test_parts_theViewsWriteNothingAndNeitherPartCanGo`,
  `test_reclaim_theRefundIsThePolicysOnlyCall`).
- *One interface.* `IAgentPolicy` declares every function, event and error
  at the policy's address. The `AgentPolicy` artifact holds this
  contract's own functions only; a tool binding to the policy takes its
  ABI from `IAgentPolicy` (the CLI and the phone write the functions they
  call themselves, unchanged). A view answers as before the division, word
  for word, the carry views' `NotEnded` included (`PolicyFuzzViews`).

**Events and errors.** `PolicyInstall`, called directly instead of through
the policy, writes only its own storage, which the policy never reads, but
can emit `AgentPolicySet`, `GuardianSet` and `ModulePaused` from its own
address, and `PolicyRecords` `X402Reclaimed` from its own: an indexer
filters these events by the policy's address (#285).
`AgentPolicySet` at install; `X402Authorized` and `OrderRegistered`,
records for wallets, emitted in validation where the policy books the
payment, the order or the judged call (#702), so that each says "the policy
booked it": it stands also where the operation's execution then fails, a
refused registration has none, and neither has a call of `x402Authorize` or
`orderRegister` that no operation carried. In a transaction of `handleOps`
they stand before the EntryPoint's `BeforeExecution`, not beside their
operation's own `UserOperationEvent`. Both name `msg.sender`, so an account
can only emit them for itself. `X402Reclaimed` is emitted in execution. The
instances from before 2026-12-31 emit the first two in execution
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)): there an operation that fails in
execution is charged and leaves no event.
Errors: `InvalidConfig`, `ForbiddenTarget(target, selector)` (selector 0
for a target refused as a place of the mandate's own venues),
`UnknownEntryPoint`, `UnreadValidators`, `X402NotRegistered`, `X402StillLive`, `X402Settled`,
`NotEnded`, `NotTheGuardian`, `NotAModule`, `WrongPart(part)` at
construction, and Kernel's `AlreadyInitialized` and `NotInitialized` [V
source]. The parts raise and emit theirs with the same signatures, at the
policy's address; `AgentPolicy` declares them too, so that its artifact's
ABI decodes them. In
validation a refusal is the result `1` where the policy can return one;
input that `abi.decode` or Solady's batch decoder cannot read reverts,
which refuses the operation all the same [I].

**Rules it enforces.** [V source; the tests named]

- *Calls.* Only `execute`, a single call or a batch, revert-on-failure: no
  delegatecall, no "try" mode, which would let a failed nonce assertion
  pass (`test_policy_rejectsBatchAndMalformedCalls`). Every call's
  (target, selector) is on the allow-list. Selector `0x00000000` is a
  plain transfer and admits empty calldata only: 1 to 3 bytes, or a body
  that starts with four zero bytes, would run the target's fallback
  (`test_probe2_oneToThreeBytesAreRefusedOnEveryPath`). A batch's pointer
  array ends within the batch's own bytes, or the batch is refused: the
  decoder the account runs does not check that, and past the end the
  account and the policy would read different bytes
  (`test_batch_aPointerArrayPastTheEndIsRefused`;
  [`THIRD_PARTIES.md`](THIRD_PARTIES.md), point 2).
  The policy cuts the batch's bytes out of the call by hand, and the
  account takes them through Solidity's decoder: a fuzz test lays a batch
  out with other offsets and declared lengths and holds that whatever the
  policy accepts, the account reads as calls on the allow-list with the
  values the policy charged
  (`testFuzz_batch_executionDataIsReadAsKernelReadsIt`). A batch whose
  array length is enormous is read by neither: the decoder checks its
  pointers in a loop that ends only with the gas, in the policy as in the
  account, and an operation whose validation runs out of gas is not
  included (`test_batch_anEnormousPointerArrayIsReadByNeither`).
- *Native value.* What an operation moves, Safe transactions and batch
  legs included, is at most `maxValuePerOp`, and is charged to `budget`
  together with the gas the account pays for itself (the EntryPoint's
  prefund, when there is no paymaster) (`test_agent_valueCapAndBudget`,
  `test_gas_selfPaidCountsAgainstBudget`). Who pays is read as the
  EntryPoint reads it, by the address in the paymaster field and not by
  the field's length: an empty field means the account, and its gas is
  counted; a field that names no paymaster (shorter than its 52 fixed
  bytes, or the zero address) is refused, because the EntryPoint would
  take that operation's prefund from the account with nothing counted
  (#244; `test_gas_aPaymasterFieldThatNamesNoPaymasterIsRefused`,
  `test_gas_aPaymasterFieldShorterThanItsFixedPartIsRefused`). So is a
  field that names the account itself, which the EntryPoint would ask to
  pay as a paymaster (#282; `test_gas_aPaymasterFieldThatNamesTheAccountIsRefused`).
- *Tokens.* `transfer`, `transferFrom`, `approve` and `increaseAllowance`
  of a token need a limit. Their amounts, summed over the operation's
  calls with x402 registrations and orders, are at most the token's
  `maxPerOp`, and are charged to its budget. A token with a limit is
  callable through these four functions only: install refuses a mandate
  with another entry on it, and validation such a call
  (`test_token_selectorWithoutLimitIsRefused`,
  `test_tokenCapPerOperation_legsAddUp`,
  `test_probe2_installRefusesEveryUnmeteredFunctionOnALimitedToken`). And
  the four go to a token with a limit only: such an entry on any other
  target would be refused at every operation, so install refuses the
  mandate (#175, `test_probe2_installRefusesAMeteredFunctionWithoutALimit`).
  `transferFrom(from, to, amount)` is held by its amount and its recipient;
  its source is not judged. A mandate that lists it lets the agent move
  what others approved to the account, and inside a Safe transaction what
  others approved to the Safe, within the token's limits and to its payees
  (#247; `test_token_transferFromMovesWhatOthersApproved`). ERC-6909's
  `transferFrom(sender, receiver, id, amount)` is held the same way: by
  the id's limits, not by its sender.
  ERC-721's `approve(to, tokenId)` and `transferFrom` carry the ERC-20
  selectors, so on an NFT contract they are metered functions and need a
  limit, which an NFT contract does not meaningfully have: they cannot be
  listed for one.
- *Ids of an ERC-6909 contract (#186).* `transfer(receiver, id, amount)`,
  `transferFrom(sender, receiver, id, amount)` and `approve(spender, id,
  amount)` need a limit for the id they name (`IdCap`, in the eleven-word
  form). The amounts, summed over the operation's calls, are at most the
  id's `maxPerOp` and are charged to its budget, which follows the
  mandate's period as a token's does; an id without a limit is refused. A
  contract with limits per id is callable through these three functions
  only, so not through `setOperator`, whose operator could move every id
  past the limits; and the three go to a contract with such limits only.
  Install refuses a mandate that breaks either, and one whose contract
  also has a `TokenCap`, an id listed twice, the zero address or a limit
  wider than 128 bits (`test_ids_anIdIsHeldToItsLimits`,
  `test_ids_installRules`, `test_period_anIdsBudgetIsPerPeriod`; through a
  Safe and the legs of its batch, `test_ids_heldThroughASafeAndItsBatch`). An
  allowance of an id still has to be withdrawn in the same operation,
  as below, and its amount is charged when it is given. An id has a
  payee list as a token has, under its `idAsset` in the install's
  `TokenPayees` (#514): with one, `transfer` and `transferFrom` pay a
  listed receiver only and `approve` names a listed spender only, the
  address word whole (`test_ids_aPayeeListBindsTheReceiverAndTheSpender`).
  Install refuses an id without a list on a contract whose `transfer` or
  `transferFrom` the allow-list names, and a list for an id without a
  limit; with `approve` alone an id may have none
  (`test_ids_anOpenIdIsRefusedAtInstall`). The ids are installed before the
  lists, so that a list can find the id's limit. No x402 for an id.
  An id's limit is kept as a token's, under a key made of the contract
  and the id (the low 160 bits of a tagged hash; `idAsset`). The
  contract's runtime size is 20,525 bytes of the 24,576 a
  contract may have, with the calls through a decoder (below) in it, the
  reading of Safe transactions in the `SafeShapes` judge and the install in
  `PolicyInstall` [V `forge inspect AgentPolicy deployedBytecode`,
  2026-11-29; 19,554 before #263 and #264, the size deployed]: the next change
  has 5,022 bytes
  ([#224](https://github.com/postcryptum-research/agent-keys/issues/224)).
  An approval is charged like a transfer; what the spender later pulls is
  not seen.
- *No standing allowances.* An allowance the agent grants (`approve` or
  `increaseAllowance` of more than 0) must be withdrawn with
  `approve(spender, 0)` later in the same operation, by the same holder:
  the account for its own calls, the Safe for calls inside its
  transaction. An operation that ends with one open is refused. So nothing
  the agent granted outlives the operation, and a revoke leaves no spender
  able to pull. Allowances the owner grants (a venue's spender, say) are
  not the agent's and are not counted. A call a venue's decoder judged may
  not grant at all (`approve`, `increaseAllowance`, `setApprovalForAll`,
  `setOperator`, an ERC-6909 `approve`, ERC-777's `authorizeOperator`): it
  carries no withdrawal (#282;
  `test_poolRules_neverAnAllowanceOrAnOperatorGrant`)
  (`test_allowances_noneOutlivesTheOperation`,
  `test_allowances_theHolderWithdrawsWhatItGranted`; the fuzzing model
  holds it too). [V source, tests] The same holds for an operator grant,
  `setApprovalForAll(operator, true)` of ERC-721 and ERC-1155: it must be
  withdrawn with `setApprovalForAll(operator, false)` in the same operation
  (`test_allowances_anOperatorGrantIsWithdrawnInTheSameOperation`, #176).
  ERC-6909 is held whole: `setOperator(operator, true)` is withdrawn with
  `setOperator(operator, false)`, and an allowance of one id,
  `approve(spender, id, amount)`, with the same function, spender and id
  and amount 0; `setOperator` can be listed only for a contract without
  limits per id, and `approve(spender, id, amount)` only for one with them
  (`test_allowances_anERC6909OperatorIsWithdrawnByItsOwnFunction`,
  `test_allowances_anERC6909AllowanceIsWithdrawnForItsId`). A grant is
  withdrawn by its own function only: each kind has its own flag, so on a
  contract that has two of these functions one does not close what the
  other opened. ERC-777's `authorizeOperator` is withdrawn by a different
  function, `revokeOperator`, and the policy does not pair them: a mandate
  that lists `authorizeOperator` is refused at install
  (`test_allowances_noMandateListsAnERC777OperatorGrant`); `revokeOperator`
  only takes a grant away and may be listed. An ERC-777 token is best
  listed, if at all, as an ERC-20 with a limit, which confines it to the
  four metered functions. A protocol's own operator grant under another
  name is a call the policy allows or refuses and does not read, as any
  unmetered selector, and what it grants can stand. The phone's review
  names the grants it knows on the entry: beside the standards' own,
  Morpho Blue's `setAuthorization(address,bool)` (`0xeecea000`), Compound
  III's `allow(address,bool)` (`0x110496e5`) and Aave's
  `approveDelegation(address,uint256)` (`0xc04a8a10`), each with the line
  that the policy does not read it and the grant stands [V
  `an_operator_grant_is_named_on_the_screen`; the selectors by `cast sig`].
  A function the build does not know is shown by its selector alone. An allowance or a grant that has
  to stand across operations is the owner's to make.
  What the rule reads is the calls of the operation, and validation cannot
  see how they end. A call that reverts takes the whole operation's
  execution with it, the grant included (only the default execution type
  is admitted, and a Safe's batch is one `multiSend`). A token whose
  `approve(spender, 0)` returns `false` and changes nothing, where its
  `approve(spender, x)` took effect, would leave that allowance standing:
  the account does not read a token's return value. So a token given a
  limit must be one whose `approve(spender, 0)` clears the allowance; the
  widely used ones do. The same is assumed of an allow-listed contract's
  `setApprovalForAll(operator, false)`. [I: no such token is known to us; the requirement
  is on the owner's choice of tokens]
- *Gas price.* With a ceiling (the twenty-two-word form, #514), an
  operation whose `maxFeePerGas` is above it is refused; the priority fee
  is not held apart, since the EntryPoint charges at most `maxFeePerGas`
  per gas. The gas the account pays itself is counted at the operation's
  own price, at most the ceiling. The ceiling is in the `Config`'s third
  slot, which validation reads already, and is written at every install,
  0 in the shorter forms (`test_gas_aPriceAboveTheCeilingIsRefused`,
  `test_gas_theAccountsGasIsCountedAtTheOperationsPrice`,
  `test_gas_installRules`). View: `maxFeePerGas(account, id)`.
- *Paymasters.* An operation through a paymaster (the paymaster field's
  first twenty bytes, as the EntryPoint reads it) is refused unless the
  mandate names it (the twenty-three-word form, #514); a field shorter than
  its 52 fixed bytes is refused too. For a sponsor, named with no token and
  no price, nothing is charged. One named with a token and a price is charged, in
  validation, to that token's cap per operation, budget and total, the
  most the operation can cost as the EntryPoint prefunds it with a
  paymaster (`(verificationGasLimit + callGasLimit + preVerificationGas +
  paymasterVerificationGasLimit + paymasterPostOpGasLimit) *
  maxFeePerGas`) times the price per 10^18 wei, rounded up; never given
  back. The charge bounds what the agent spends on gas and not what the
  paymaster takes: that goes through the account's allowance to it, which
  no validation sees, so the owner gives one budget of the billed token at
  most, and a sponsor none (#561;
  `test_paymaster_theAllowanceBoundsWhatItTakesNotTheCharge`,
  `test_paymaster_aSponsorTakesWhatAnAllowanceLetsIt`). Install refuses
  none or more than four, the zero address, the
  account, the policy, one named twice, a token without a price or a
  price without a token, a price past 88 bits, a token without a limit,
  and a paymaster off its token's payee list
  (`test_paymaster_aSponsorBillsNothing`,
  `test_paymaster_aTokenPaymastersBillIsChargedToItsToken`,
  `test_paymaster_aCutFieldOfANamedOneIsRefused`,
  `testFuzz_paymaster_whoPaysIsWhatTheEntryPointReads`,
  `test_paymaster_installRules`). The view `paymaster(account, id,
  paymaster)` is `PolicyViews`', run through the policy's fallback on its
  storage, as the other views are: called on the policy, its answer is the
  `PaymasterPin`.
- *Window.* The operation is valid from `validAfter` up to and at
  `validUntil`; the policy returns the window and the EntryPoint enforces
  it (`test_schedule_windowIsEnforced`). The window `checkUserOpPolicy`
  returns is never empty and never ends at 0, which the EntryPoint would
  read as no end [V source; `_parseValidationData` in
  `contracts/lib/account-abstraction/contracts/core/Helpers.sol`]. A
  window of one second counts as empty (`from >= until`): under a period,
  the mandate's last second is not usable where it is the first second of
  its period's window, nor its first second where that is a window's last,
  and under a period of one second no operation passes at all [V source:
  `_enterPeriod` and the last check of `checkUserOpPolicy`]. The install
  takes such a period; the command line refuses what would install it and
  the phone's review refuses the install (#568).
- *Payee lists.* For a token with a list, `transfer` and `transferFrom`
  pay a listed address only, `approve` and `increaseAllowance` name a
  listed spender only, and an x402 authorization pays a listed address
  only; an address word with bits above its 160 is refused
  (`test_payees_transferOnlyToAListedAddress`,
  `test_payees_dirtyAddressWordIsRefused`). A listed spender can move its
  allowance wherever it likes. No mandate says "pay anyone" (#514): install
  refuses a token without a list beside a `transfer` or `transferFrom` of
  it on the allow-list, or with a domain separator (x402 in it), in every
  form. A token without a list where the agent names no recipient of it is
  `"none"`, paid to nobody, and installs: beside its `approve` alone, which
  the agent withdraws in the operation that gives it, or with no entry on
  it, a venue's token (`test_payees_anOpenListIsRefusedAtInstall`). A
  mandate installed open on an earlier instance keeps working there until
  it is rotated; `permission show` names it.
- *x402.* `x402Authorize` in an operation registers an EIP-3009
  authorization: the account's own call (not from a Safe), paying from the
  account, in a token with a limit and a domain separator, judged like a
  transfer, recorded once under its EIP-712 digest. A `validBefore` of 0
  is refused, here and for orders (their `validTo` is recorded the same
  way): Kernel reads an end of 0 as no end at all.
  `checkSignaturePolicy` vouches for that digest only, within the
  mandate's window and up to `validBefore`. `x402Reclaim` gives back the
  charge of one that expired unused (`test_x402_registrationIsHeldToTheMandate`,
  `test_x402_anAuthorizationWithoutAnEndIsRefused`,
  `test_x402_notFromInsideASafe`,
  `test_x402_reclaimReturnsBudgetOfExpiredUnused`; `docs/ERC1271.md`).
- *Orders through a venue's decoder.* `orderRegister` in an operation is
  put to the decoder it names (`IVenueDecoder.judge`), by `STATICCALL`
  with at most 150,000 gas, and only if the decoder is one of the
  mandate's venues, its code hash is the one pinned and `config` hashes to
  the pinned config hash; the answer must be exactly five words that fit
  their types. The most the order sells is charged like a transfer of its
  token, which must have a limit and no payee list: what is sold goes to
  whoever fills the order. The operation's window is cut to begin no
  earlier than the order's `notBefore` and to end at its `validTo`, so an
  order that can no longer be filled is not registered; its digest is
  then vouched for up to and at `validTo`. An order's charge is never
  given back, since whether a venue filled it cannot be read from the
  venue for good; a payment made there as a call can come back, below (`test_order_decoderCodeIsPinned`,
  `test_order_decoderAnswersAreHeldToTheirForm`,
  `test_order_onlyALimitedTokenWithoutAPayeeList`,
  `test_order_notRegisteredEarlierThanItsLifetime`).
- *Calls through a venue's decoder.* A decoder that answers `judge` with
  a `validTo` of zero has judged a call the account makes now, not an
  order a venue fills later; its `digest` is then the hash of that call's
  value and calldata ([`VenueCalls`](#venuecalls)). The policy binds that
  hash to the decoder's own venue, the address install read from
  `venue()` and kept in the mandate (#817), and keeps it for the length
  of the operation. The next leg of the
  account's batch must then be exactly that call, at that venue, or the
  operation is refused; a registration that is the batch's last leg, or
  that is not in a batch, is refused where validation ends. So:
  - a decoder speaks for its own venue's contract only: not the account,
    not this policy, not a contract on the allow-list, not another venue's
    contract, not its own spender
    (`test_call_onlyAtTheDecodersOwnVenue`);
  - the venue is the one install judged, whatever the decoder answers
    afterwards. The pinned code hash does not fix what `venue()` answers
    where the decoder is a proxy or reads state, and install refuses the
    account, the policy, the EntryPoint and the account's validators as a
    venue: a decoder asked again at each registration could name one of
    them then, and the call after the registration would be the account's
    call to itself, `changeRootValidator` or `upgradeTo`. So the decoder is
    not asked again, and a call a decoder judged is never a call to the
    account or to the policy, whatever the record holds
    (`test_kept_theCallIsAtTheVenueOfTheInstall`,
    `test_kept_aDecoderCannotNameTheAccountOrThePolicyLater`,
    `test_kept_theAccountAndThePolicyAreNeverAJudgedCallsTarget`);
  - even where an owner pinned a decoder that names one as its venue, a
    call is never admitted at Permit2, at a token with a limit or at an
    ERC-6909 contract with id limits: what the mandate counts itself is
    reached by its own rules only (`test_call_whatNoDecoderOpens`,
    `test_call_aDecoderDoesNotOpenAContractWithIdLimits`);
  - the call's native value counts against the cap per operation and the
    budget like any leg's (`test_call_itsNativeValueCounts`);
  - when the decoder prices the call (`mostSold` not zero), that amount
    is charged like an order's: the token must have a limit and no payee
    list, and the cap per operation and the budget hold
    (`test_call_chargedAsTheDecoderSays`,
    `test_call_aTokenWithAPayeeListIsNotCharged`);
  - a call that names no amount, a job escrow's `fund`, is paid from what
    the account approved in the same operation, and only from that (#674).
    The decoder answers so with two words together, `AS_APPROVED` and its
    mark ([`VenueCalls`](#venuecalls)). The policy keeps, for the length of
    the operation, what the account's last `approve` set for each token and
    spender; the registration asks for one of the decoder's token to its
    spender, the address install read from `spender()` and kept (#817;
    `test_kept_theApprovalIsToTheSpenderOfTheInstall`), and uses it up.
    The approval was charged when it was judged,
    so nothing is charged a second time. Without one the operation is
    refused: an allowance somebody else left is counted by no budget. The
    token must have a limit and no payee list here too. An approval inside a
    Safe's transaction is the Safe's, and `increaseAllowance` adds to what
    validation may not read: neither pays for a call, and an increase takes
    the note of an earlier `approve` away
    What it paid is recorded, for a refund (below)
    (`test_asApproved_theApprovalIsTheCharge`,
    `test_asApproved_onlyWithTheDecodersMark`,
    `test_asApproved_aSafesApprovalIsNotTheAccounts`,
    `test_job_whichApprovalPaysAJob`);
  - nothing is recorded and nothing is vouched for: a call registers as
    often as it is made (`test_call_theJudgedCallIsMadeAndNoOther`);
  - the decoder's `notBefore` holds as for an order: the operation is not
    valid earlier (`test_call_aDecodersNotBeforeHolds`).
  A call that reverts when the operation runs was still charged at
  validation, as a transfer is; the period returns it. An order that ends
  at second zero is taken for a call that no leg can be, and is refused
  (`test_call_anOrderEndingAtZeroIsNotACall`). The rule is held by
  `contracts/test/VenueCallPairing.t.sol`.
- *A venue's refund* (#674). What an operation paid at a venue from its own
  approval is recorded under the mandate, by the venue, the call and the
  token: the sum, and the part of it charged in the last period. When the
  venue gives it back, `venueReclaim(id, decoder, order)` returns the charge:
  - the policy asks the decoder ([`IVenueRefund`](#ivenuerefund)) which call
    returns the payment, makes that call at the venue itself, between two
    readings of the account's balance, and takes what the balance grew by, at
    most what is recorded. The venue's word is taken for nothing, so an
    escrow whose rules are replaced can keep the tokens and cannot raise the
    budget (`test_reclaim_whatTheAccountReceived`,
    `test_reclaim_nothingCameBack`);
  - of what came back, the last period's part goes first. It returns to the
    token's count, and at the native face to the native count, only while that
    count is still in the period of the charge. The totals get all of it
    (`test_reclaim_paidInTwoPeriods`, `test_reclaim_inALaterPeriod`,
    `test_reclaim_inTheNativeFace`);
  - only of a venue of the current installation, with the code the owner
    pinned and not paused; what an earlier installation paid returns to none
    (`test_reclaim_onlyAVenueOfTheMandateAsPinned`,
    `test_reclaim_notUnderALaterInstallation`);
  - one at a time: a refund asked for inside another's call is refused, since
    both would count the inner one's tokens (`test_reclaim_oneAtATime`);
  - what came back in any other call was measured by nobody, and its charge
    stays: a refund somebody else asked for first, or one the venue sent of
    itself (`test_job_aRefundThePolicyDidNotAskForStaysCharged`);
  - a budget given back is there for later operations. A payment of the same
    bundle was already judged without it, since every validation of a bundle
    runs before its executions (`test_job_aRefundAndAPaymentInOneBundle`);
  - a payment whose operation was accepted and then failed in execution stays
    charged and recorded. If the payment is made in a later operation, both
    are recorded under the one name, and the refund is still at most what came
    back (`test_job_paidAtTheSecondAttempt`).

  The venue asked is the one the mandate kept at install, and a decoder that
  names another afterwards moves neither the call nor the record (#817;
  `test_reclaim_atTheVenueOfTheInstall`).

  The call is the policy's own, and whoever calls `venueReclaim` under a
  mandate of theirs chooses the decoder that names it, and with the decoder
  the venue their own install kept. So anyone can have the
  policy call any function of any contract that may be a venue, with no
  value; never the policy itself, which install refuses as a venue and which
  a decoder can no longer name afterwards (#817). It holds no
  mandate, no allowance and no token, and no contract here gives its address
  a right (`test_reclaim_theCallCarriesNoRight`). One thing follows for an
  owner: a token sent to the policy by mistake is anyone's.
- *Budget per period.* With `period` set, every budget, native and per
  token, counts in windows of `period` seconds from the Unix epoch.
  Validation reads no clock, so the operation names its window in six
  bytes of its signature, the policy's part; the validity is cut to that
  window, a window earlier than one seen is refused, and a later one
  starts the budgets afresh. An x402 authorization or order must end with
  the window it is charged in. Across a boundary an agent can spend two
  budgets in a short time, and no more
  (`test_period_theOperationNamesItsPeriod`,
  `test_period_twiceTheBudgetAcrossABoundaryAndNoMore`,
  `test_period_anOrderEndsWithThePeriodItIsChargedIn`). A mandate with
  venues needs a period: it is what returns an unfilled order's part of
  the budget.
- *Venue places.* Installing a venue asks its decoder for the venue's own
  contract (`venue()`) and its spender (`spender()`), once: the mandate
  keeps both answers, and a registration, the call after it and a reclaim
  go by what it kept (#817). The venue, the
  decoder and the spender may not be among the mandate's targets, and are
  marked for the account: no mandate of the account may name them,
  whichever was installed first, at install and again in validation. At
  the venue an order could be signed past the decoder (CoW:
  `setPreSignature`), and the spender holds the owner's allowance of the
  sold tokens (CoW: the vault relayer)
  (`test_trading_theVenueIsNoTargetUnderAnyMandate`,
  `test_trading_theVenuesSpenderIsNoTargetUnderAnyMandate`). One path
  leads to a venue's own contract: a call its decoder judged, above. The
  account's EntryPoint may be neither a venue nor its spender, as it may
  not be a target: its deposit's `withdrawTo` would be a decoder's call
  (#282; `test_poolRules_theEntryPointIsNeverAVenue`).
- *Forbidden targets.* The account itself (Kernel's `grantAccess`,
  `installValidations`, `changeRootValidator`, `execute`: the mandate
  would widen or replace itself), its EntryPoint (read from the account at
  install, so that the deposit's `withdrawTo` can never be allowed), a
  validator the account has installed (read from the account's
  `validationConfig` at install, whatever the function: it holds the
  account's keys), a module's `onInstall` and `onUninstall` on any target
  (a module keys them on the calling account: through them the account's
  own modules would take a new key or lose theirs), this
  policy except `x402Authorize`, `x402Reclaim`, `orderRegister` and
  `venueReclaim`,
  Permit2 at `0x000000000022D473030F116dDEE9F6B43aC78BA3`, and the venue
  places. The hooks are refused on the venue path as well, where a
  decoder's call is judged by its selector, and a venue whose place or
  spender is one of the account's validators is refused at install
  (`test_poolRules_theAccountsValidatorIsNeverAVenue`,
  `test_poolRules_neverAModulesInstallHook`). All are refused at install,
  and all but the EntryPoint and the account's validators again in
  validation, where reading the account would cost a call per operation.
  So a validator installed after the mandate is not seen by it: of this
  project's validators that costs nothing, since they have no function
  beside the hooks, which are refused on any target; a validator of
  another party with more functions is kept off a mandate by installing it
  before the mandate, or by a new mandate
  (`test_policy_install_refusesSelfTargets`,
  `test_policy_install_refusesTheAccountsValidatorsAndModuleHooks`,
  `test_policy_install_refusesAnAccountThatDoesNotAnswerForItsValidators`,
  `test_probe2_moduleHookPlantedInStorageIsRefusedOnEveryPath`,
  `test_probe2_installRefusesPermit2WhateverTheFunction`,
  `test_probe2_permit2PlantedInStorageIsRefusedOnEveryPath`). Permit2
  holds one allowance per token and its own `approve` names who may pull
  it, a call the policy does not read. That closes the one well-known
  contract of the kind, not the kind: any allow-listed contract that holds
  an allowance from the account can move it. Permit2 sits at that address
  where the usual CREATE2 factory deployed it, not on every chain
  (zkSync-style chains differ), so the constant is to be checked before
  the policy goes to a new chain [V source].
- *Safes.* `(safe, execTransaction)` is admitted only as the leg right
  after `SafeNonceAssert.check(safe, n)` in the account's batch, with
  `safe` a whole address word: a word with bits above the low 160 is
  refused in validation, since `check` would revert on it at execution
  with the operation already charged
  (`test_safe_theGuardedAddressIsAWholeWord`). The same is asked of the
  address words of `execTransaction` itself (`to`, `gasToken`,
  `refundReceiver`): a Safe whose decoder validates them would revert at
  execution (`test_safe_theTransactionsAddressesAreWholeWords`). The call
  inside is judged against the same mandate; `gasPrice` must be 0, or the
  Safe would pay a refund to a receiver the agent picks; `safeTxGas` and
  `baseGas` must be 0 too, since a Safe given a `safeTxGas` does not
  revert when its inner call does, and validation would have counted a
  call that was not made, the withdrawal of an allowance among them
  (#190, `test_safe_aTransactionThatMayFailQuietlyIsRefused`). With all
  three at 0, an inner call that fails at execution fails the operation,
  and nothing of it stands (`test_safe_aFailingInnerCallFailsTheOperation`,
  run through the EntryPoint, the Safe and the token) [V
  `contracts/lib/safe-smart-account/contracts/Safe.sol`, the `GS013`
  rule]. A Safe's guard can only add a refusal to this. A module enabled
  on the Safe is another matter: `execTransactionFromModule` runs without
  `execTransaction`'s rules, so a mandate that lets the agent reach a
  module of the Safe rests on that module's own checks, and enabling one
  is the owner's to weigh [I from `ModuleManager.sol` in the same tree].
  Safes do not
  nest; a DELEGATECALL goes only into an allow-listed `multiSend` that is
  still a target the agent may reach (not made a venue's place since, by
  another mandate of the account), whose every leg is a CALL that passes
  the mandate. One allow-list entry admits
  its call directly, through a Safe and as a batch leg alike
  (`test_safe_unguardedIsRefused`,
  `test_safe_refusesDelegatecallRefundsAndNesting`,
  `test_trading_aVenuePlaceIsNoLongerASafesBatcher`,
  `test_batch_everyLegIsJudged`).
  The Safe transaction and the batch are read by the `SafeShapes` judge
  (below), which says where the calls inside them lie; the policy slices
  its own calldata at those positions, only within it, and judges each
  call itself (`test_safe_aJudgesPositionsOutsideTheCalldataAreRefused`).
- *A permission with an execution hook.* Kernel requires such a
  permission's `callData` to be `executeUserOp`'s selector followed by the
  `execute(...)` call, and runs that call as it is (`Kernel.sol:264-271`,
  `300`). The policy strips that one prefix and judges the call as any
  other, so a hook (a price check, say) adds checks around the call and
  never replaces the mandate. A second prefix is refused
  (`test_hook_aHookedPermissionIsHeldToTheMandate`). [V source, test]
  Today the phone's review refuses an install that carries a hook and
  the CLI builds the plain form only; a hook needs those two, not a new
  policy.

**Instances.** The current one, `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`,
is `agentPolicy` on the five test networks: the divided policy (#251), built
from commit `3b9ce1a843149b4bc276110018a649c45d702728` and deployed on
2027-01-01, with every rule of this section and its parts at
`0xF85106135c2becaE384C19677927099beC784B7b` (`PolicyInstall`),
`0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b` (`PolicyViews`, the instance of
2026-12-31, whose code is the same) and
`0xB057b23cd583D79B44205454533c847FaF17fbD3` (`PolicyRecords`) [V the files in
`contracts/deployments/`, `docs/DEPLOYMENTS.md`]. The instances it replaced
stay recorded, each with the commit named in `docs/DEPLOYMENTS.md`; each
lacks what the one after it lacks, and what its own entry says.

- On the five chains: `0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`
  (`agentPolicyV20` on Base Sepolia, `agentPolicyV13` on Sepolia,
  `agentPolicyV8` on Arc testnet, `agentPolicyV4` on BNB Smart Chain testnet
  and Arbitrum Sepolia), built from
  `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`: the instance of 2026-12-31 (on
  Arc testnet of 2026-12-28, by a trial whose commit builds the same code),
  with its parts at `0x505E7d9Cd593995F97830be300E71F719d5397EB`
  (`policyInstallV6`, and `policyInstallV3` on the last two),
  `0xc68dDe069E874E59d4d05a3FB107F1e593d67c7b` (`policyViews`, the current
  policy's too) and `0xC9DBE8adb0B4b99Fe466e8cBeF34cAf31Ac1812F`
  (`policyRecordsV3`). It asks a venue's decoder for `venue()` and
  `spender()` again at each registration and each reclaim, where the
  current one judges by what install kept, and it does not refuse by a rule
  of its own a call a decoder judged at the account or at the policy
  (#817). Its install takes a shape judge named twice in one mandate
  (#819). It answers its counts and totals, so a rotation off it carries
  them.
- On the five chains: `0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`
  (`agentPolicyV19` on Base Sepolia, `agentPolicyV12` on Sepolia,
  `agentPolicyV7` on Arc testnet, `agentPolicyV3` on BNB Smart Chain testnet
  and Arbitrum Sepolia), built from
  `e43ff74dccabb8be9e9c46a72bed673f30c915d6`: the instance of 2026-12-24,
  with its parts at `0x33Ea6608713c08197CD604008eFBF11f6399253E`
  (`policyInstallV5`, and `policyInstallV2` on the last two),
  `0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660` (`policyViewsV1`) and
  `0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4` (`policyRecordsV2`). It
  announces a payment, an order or a judged call when the operation runs and
  not where it is booked (#702), and has no refund from a venue (#674): no
  `venueReclaim` and no `venuePaid`, and a call that names no amount is
  refused. It answers its counts and totals, so a rotation off it carries
  them.
- On the five chains: `0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`
  (`agentPolicyV18` on Base Sepolia, `agentPolicyV11` on Sepolia,
  `agentPolicyV6` on Arc testnet, `agentPolicyV2` on BNB Smart Chain testnet
  and Arbitrum Sepolia), built from
  `fd7833891db5a21163feeb7060dca434ccfb4d82`: the instance of 2026-12-22,
  with its records code at `0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`
  (`policyRecordsV1`) and the other two parts of the instance of 2026-12-24.
  One thing more is missing in it: a reclaimed x402 payment in the native
  token's face returns its charge to the token's budget and not to the
  native one (AK8-11). It answers its counts and totals, so a rotation off
  it carries them.
- On the five chains: `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`
  (`agentPolicyV17` on Base Sepolia, `agentPolicyV10` on Sepolia,
  `agentPolicyV5` on Arc testnet, `agentPolicyV1` on BNB Smart Chain testnet
  and Arbitrum Sepolia), built from
  `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`: the instance of 2026-12-18 (on
  the last two, 2026-12-19). It has every rule of this section but those of
  #514: it installs a token or an ERC-6909 id without a payee list, holds
  no ceiling on the price per gas and names no paymaster. It answers its
  views and registers x402 authorizations and orders itself, at the same
  ABI. It answers for an ended installation's counts and totals, so a
  rotation off it carries them; its install code, which it created, is
  `0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b` (`policyInstallV4`, and
  `policyInstallV1` on the last two).
- On the three chains: `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`
  (`agentPolicyV16` on Base Sepolia, `agentPolicyV9` on Sepolia,
  `agentPolicyV4` on Arc testnet), built from
  `bcc8515366bd6f62193537a0f008fc70e5c269dd`: the instance of 2026-12-17,
  replaced on 2026-12-18. It has every rule of this section but those of
  #514 and one more: it does not refuse, among a mandate's targets or a venue's places,
  a validator the account has installed, nor a module's `onInstall` and
  `onUninstall` (#495); the CLI and the phone refuse such a mandate before
  anything is signed. It answers for an ended installation's counts and
  totals, so a rotation off it carries them; its install code is
  `0xC2e068259b443bfE291453f6762F2e8A89a1a428` (`policyInstallV3`).
- On the three chains: `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`
  (`agentPolicyV15` on Base Sepolia, `agentPolicyV8` on Sepolia,
  `agentPolicyV3` on Arc testnet), built from
  `db685896acc99c6197cf970369921c4ba6c9011f`: the instance of 2026-12-03 (on
  Arc testnet, 2026-12-04), replaced on 2026-12-17. It has every rule of
  this section but the target rule of #495 and the totals over a mandate's
  life (#470), and it answers for an ended installation's counts, so a
  rotation off it carries them; its install code is
  `0x3c47a6353D173A369436D5b8617D6AC817c86A45` (`policyInstallV2`).
- On the three chains: `0xB9028D3f62B18c2673e7139D7beCa63Dbd5c9cdF`
  (`agentPolicyV14` on Base Sepolia, `agentPolicyV7` on Sepolia,
  `agentPolicyV2` on Arc testnet), built from
  `0359e51a09c18f1e93902587fc8373c4350668da`: the divided policy of
  2026-11-28, replaced on 2026-12-03; its install code is
  `0x4Ff335c1811c6cDfF6CA228f3C438175B2985218` (`policyInstallV1`).
- On the three chains: `0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6`
  (`agentPolicyV13` on Base Sepolia, `agentPolicyV6` on Sepolia,
  `agentPolicyV1` on Arc testnet), built from
  `b11adb7cf2dcb2660b4c93c81c62f8945e246706`: the whole policy, with
  periods, venues, a call a venue's decoder judged (#222) and the venue's
  spender as a place (#149); no shape judges, no guardian, no one budget,
  and gas past the native budget through a paymaster field naming the zero
  address (#244).

- Sepolia: `0x2511FF556aa1534676A34F9B715232917e04FE5e` (`agentPolicyV3` in
  `contracts/deployments/11155111.json`; before it, `agentPolicyV1` and
  `agentPolicyV2`). The runtime code of commit
  `8904478693c020e40f676b5161c67a1faa39105f`, with periods and venues; it
  marks the venue's contract and the decoder as venue places but not the
  spender (#149) [V `docs/DEPLOYMENTS.md`, Sepolia].
- Base Sepolia: `0x12b7E79974CC4F4181a40Aa11f9d3170018ae0E2` (`agentPolicyV9`
  in `contracts/deployments/84532.json`; before it, `agentPolicyV1` to
  `agentPolicyV8`). The pre-trading policy, equal outside its immutable
  slots to what commit `175acbf3a3127e804a45a3e4dd097165f0a4c922` builds
  [V `docs/DEPLOYMENTS.md`, Base Sepolia]: it takes the seven- and
  eight-word forms only, and has no periods, no venues and no
  `orderRegister` [V `contracts/src/AgentPolicy.sol` at that commit].

## P256Point

`contracts/src/P256Point.sol`. A library with one internal function,
`isOnCurve(x, y)`, compiled into `P256Validator`, `P256Signer` and
`TimelockedP256RecoveryValidator`, which call it in `onInstall`; it has no
instance of its own [V source]. An off-curve
key would make every signature fail and lock the account, or the
permission, out.

**Rules.** Both coordinates below the field prime p; not (0, 0);
y² ≡ x³ + a·x + b (mod p) with P-256's a = p − 3 and b [V source]. The
curve has two points with x = 0, (0, ±√b), since b is a square modulo p;
the check accepts them, while the modules read `x == 0` as "no key", so such
a key, once stored, would verify nothing [V source; b's Legendre symbol
modulo p computed as 1]. A key made in a chip is one of them with a chance
of about 2^-255 [I]. Each module therefore refuses such a key in its own
`onInstall`, beside this check: `TimelockedP256RecoveryValidator`, where a
recovery that answers for nothing would not be noticed until it is needed
(AK8-16 of the eighth audit) [V `test_installDataIsTheKeyAndADelayInBounds`],
and `P256Validator`, `P256RecoveryValidator` with it, and `P256Signer`
([#577](https://github.com/postcryptum-research/agent-keys/issues/577)) [V
`test_install_refusesThePointWithXZero`,
`test_signerRefusesThePointWithXZero`].

## SafeShapes

`contracts/src/judges/SafeShapes.sol`. The shape judge for Safes, the first
of the division of `AgentPolicy` (#251), and the interface it implements,
`IShapeJudge` (`contracts/src/judges/IShapeJudge.sol`): a contract without
state that reads a
`Safe.execTransaction` call and a `multiSend` batch and says where the
calls inside them lie, as positions in the bytes it was given. It reads
the words the Safe and `MultiSendCallOnly` read, the way they read them:
the head words of `execTransaction`, which must ask for no refund
(`safeTxGas`, `baseGas` and `gasPrice` 0) and carry whole address words;
and the packed legs of a batch, CALL legs only, at least one.

**Pinned per mandate.** A mandate with a Safe transaction or a batch on
its allow-list pins the judge in the twelve-word form, by address and code
hash. Its `shapes()` answers the selectors it reads and their roles:
`execTransaction` as a wallet transaction, `multiSend` as a batch: eight at
most, none of them a selector the policy owns (no data, the token
functions it meters, its own entry points), and the judge's selectors are
recorded so that `pause` never calls it. Install
pins each selector to it, once per mandate, and writes each such
allow-list entry with its kind. A judge named twice in one mandate is
refused, whatever it answers the second time (#819): a judge whose
`shapes()` is not fixed could answer two lists with no selector in common,
both would be pinned, and the one record `pause` goes by would hold the
second alone, so that a pause left the first list working
(`test_shapes_aJudgeNamedTwiceIsRefusedWhateverItAnswers`).

**Asked as a decoder is asked** (#263). Validation calls the pinned judge
by `STATICCALL` with at most `SHAPE_GAS` (300,000 gas), and takes its
answer only in its exact encoding: `ok` 0 or 1, the array at offset 0x40,
five words for each call and nothing after, each target an address, each
`delegate` 0 or 1, each call's data inside the bytes it was read from. A
revert, a judge that burns its gas, and any other answer are its no, a
refusal; validation never reverts on a judge
(`test_judge_aMalformedAnswerIsARefusal`,
`test_judge_aRevertOrABurnIsARefusal`). The bound is measured for this
judge: a `multiSend` of 64 legs takes 233,344 gas to read and one of 128
legs 673,864, its answer growing in memory; 300,000 admits 64
(`test_judge_aBatchOf64LegsIsReadWithinTheBound`), where the decoders'
150,000 would refuse a batch of about 40. A Safe transaction or a batch without its
judge is refused at install
(`test_shapes_aSafeTransactionOrABatchWithoutItsJudgeIsRefused`); one
written into storage as a plain entry is refused at validation
(`test_shapes_aSafeTransactionAsAPlainEntryIsRefusedAtValidation`). The
policy knows no judge of its own: each mandate reads its Safe transactions
with the judge it pinned (`test_shapes_eachMandateUsesTheJudgeItPinned`).
Install refuses a judge whose code is an EIP-7702 delegation designator
(code beginning with `0xef`, which no contract can be deployed with since
EIP-3541): its holder could point it at other code at any time (#285;
`test_shapes_aDelegatedJudgeIsRefused`). Other code at an address with code
cannot change after (EIP-6780), so the code hash is checked at install and
not at every operation; the one exception, a contract created, pinned and
destroyed within one transaction, needs a SELFDESTRUCT in the code the
owner reviewed. What a code hash cannot show: a judge that is a proxy, or
that reads its answer from storage someone can write, keeps its hash while
its judgment changes; so does a venue's decoder, whose hash is checked at
every use. "Verified in this build" on the owner's screen means the code,
not what that code reads.

**What the policy trusts.** It bounds the positions a judge answers to its
own calldata, and takes the judge's word on each call's target, value and
kind: a judge is trusted as the owner pins it. A judge that reverts makes
validation revert, a refusal for the mandate that pinned it. A wallet
transaction is paired with the Safe's nonce guard (`SafeNonceAssert`); a
judge for another kind of wallet would need a guard of its own, which is
not built.

**Who calls it, and when.** `AgentPolicy`, with a static call to
`read(selector, data)`, in the validation phase; `PolicyInstall`, with
`shapes()`, at install. It reads no storage and no clock (ERC-7562), and it
does not revert on what it is given: what it cannot read is answered
`ok == false` (`testFuzz_theJudgeDoesNotRevert`).

**What it holds.** That its positions slice out exactly the inner call and
the legs Solidity's decoder reads from any well-formed encoding
(`testFuzz_aSafeTransactionIsReadAsTheSafeDecodesIt`,
`testFuzz_aBatchIsReadLegByLeg`), and that a refund, a gas figure for the
Safe's own call, a dirty address word, data outside the calldata, a
DELEGATECALL leg, a cut leg and an empty batch are refused
(`contracts/test/SafeShapes.t.sol`).

**What it costs** [V `test_measure_validationGas_*` in
`contracts/test/AgentPermission.t.sol`, 2026-11-28], against the policy
before the division: validation of a Safe transaction costs 7,383 gas more
(50,086), and of a Safe `multiSend` of two legs 18,173 more (78,386): for
each judge read, the read of its pin, a cold static call, the check of its
answer (2,097 and 5,128 of those, #263, measured 2026-11-29), the copy of the
calldata into it and the judge's own reading. A plain call and a token
transfer cost 161 more, 150 of it the check for a native face. The judge reads each word
with one calldata load, which costs about half of reading it through a
calldata slice: the batch's legs cost about 2,300 gas each to read, from
4,350 [V `testFuzz_theWordReadsAnswerAsTheSlicesDid` holds the answers to
the slice reading's, 2026-11-28]. A judge that read a wallet transaction
and its batch in one call would save about 3,000 more [V, measured by
reading the batch twice, 2026-11-28]; not done.

**On a chain** [V Base Sepolia, 2026-11-28; each receipt read afterwards].
A Safe 1.3.0, `0x99Cf13c58e1338d3517c83ea3304DF81d31C6612`, owned 1-of-1
by the account `0xae7b1a3f214d27C55129896CD92B742C311C8BC8`, without
modules or a guard, created through the canonical factory
[`0xc2f2dfc3d22522afb58c0f270af2f1de0f07f3341d43c95dc17eba2c42ea879f`](https://sepolia.basescan.org/tx/0xc2f2dfc3d22522afb58c0f270af2f1de0f07f3341d43c95dc17eba2c42ea879f).
The account's owner key moved its mandate to one that also allows that
Safe's `execTransaction`, and the CLI pinned this judge by its code hash
(permission `0x61726335` removed, `0x61726336` installed):
[`0xa40e4c596298284fe9f43b245451ab48f6ebb4592139e5fe4ed5176b2f7c8643`](https://sepolia.basescan.org/tx/0xa40e4c596298284fe9f43b245451ab48f6ebb4592139e5fe4ed5176b2f7c8643).
The agent's operations were signed by its key, paid by the account and
relayed by the CLI's own `handleOps`; a refusal below sent nothing.

| Step | Result |
|---|---|
| The agent increments the demo counter through the Safe | [`0x3ba3a5c815e1ab6dca07279b664b320586eb71becb59534fc17848ccca2e0b29`](https://sepolia.basescan.org/tx/0x3ba3a5c815e1ab6dca07279b664b320586eb71becb59534fc17848ccca2e0b29): counter 3 to 4, Safe nonce 0 to 1 |
| The agent calls the Safe's `addOwnerWithThreshold` through the Safe | refused in validation (`AA23`, Kernel's `PolicyFailed(0)`): the inner call is not on the allow-list |
| The owner names a guardian for the mandate, the gas wallet `0x52370eE170c0E2767B32687166791973a0dE7966` | [`0x693dc7093be3c3e06b940b26c86e78d5d4cd8284bf7f3f5a46197afea27163b8`](https://sepolia.basescan.org/tx/0x693dc7093be3c3e06b940b26c86e78d5d4cd8284bf7f3f5a46197afea27163b8) |
| The guardian pauses this judge in the mandate | [`0x1639ca3409d4387993eb53150ba363c67fc7446141d151ddbdbade72a5b88b56`](https://sepolia.basescan.org/tx/0x1639ca3409d4387993eb53150ba363c67fc7446141d151ddbdbade72a5b88b56) |
| The agent increments the counter through the Safe | refused in validation (`PolicyFailed(0)`): the judge is paused |
| The agent increments the counter as a plain call | [`0x317db7bca7d4773444125be41d152163ec8b7fd21ab8d8b8cef8303f76c0e6ab`](https://sepolia.basescan.org/tx/0x317db7bca7d4773444125be41d152163ec8b7fd21ab8d8b8cef8303f76c0e6ab): counter 5; the rest of the mandate runs |
| The guardian lifts its pause | [`0x6b356bbf9f376bae72597cbd524e6b25d2ba196264758f027c40551d2643890b`](https://sepolia.basescan.org/tx/0x6b356bbf9f376bae72597cbd524e6b25d2ba196264758f027c40551d2643890b) |
| The agent increments the counter through the Safe | [`0x84ab9ccc80ba580269c67076a758a93b916add54a1f9570dc91f8ecbb42ec8f2`](https://sepolia.basescan.org/tx/0x84ab9ccc80ba580269c67076a758a93b916add54a1f9570dc91f8ecbb42ec8f2): counter 6, Safe nonce 2 |

Through a public bundler the CLI refused to sign: the bundler's
`preVerificationGas` (334,758) was above the CLI's ceiling (200,000), as
Base's figure carries the cost of the operation's data on L1;
`bundlerPreVerificationFactor` in the config widens that ceiling
([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).

## PolicyInstall

`contracts/src/policy/PolicyInstall.sol`. The install of a mandate, moved
out of `AgentPolicy` (#251): the decoding of the forms of install
data, the shape judges and their selectors, the allow-list with each
entry's kind and its forbidden targets, the token limits, the payee lists,
the period and venues, the id limits, and the rules that tie them
together. Its code is what `AgentPolicy`'s was, reading the mandate's
keys through `PolicyRules` and its storage through `PolicyStorage`.

**Who calls it, and when.** `AgentPolicy`, from `onInstall`, and from its fallback for `setGuardian` and `pause` (#251, decision 2), by
DELEGATECALL: in the execution phase of the owner's operation, or in the
validation of an account's first operation, whose `initCode` installs its
first mandate through a staked factory; there it touches only the account's
slots of the policy and calls code by STATICCALL alone. The account stays the caller and
the policy's storage is what it writes. In the source it is deployed on its
own, by CREATE2, before the policy, which is constructed with its address
and code hash and holds the address as `INSTALL` (`AgentPolicy`, "The
fallback and the parts"); the instances on the test networks were created
by their policy's constructor, at its CREATE address with nonce 1. Called
directly, or run by any other contract's DELEGATECALL, it writes that
contract's storage, which installs no mandate the policy reads, and two
policies on one `PolicyInstall` keep their own mandates
(`test_install_theInstallCodeWritesThePolicysStorageOnlyThroughThePolicy`,
`test_parts_theInstallCodeAloneIsThePolicysOnlyThroughThePolicy`).

**What it costs** [V `test_measure_installGas`, `forge build --sizes`,
2026-11-28; the size again 2026-11-29], against the policy before the
division: `AgentPolicy` is 3,912 bytes smaller (20,525 of 24,437; 19,554
before #263 and #264); `PolicyInstall` is 12,409, with its
own copy of the shared rules. An install of two entries and a token limit
costs 10,633 gas more (188,979): one cold DELEGATECALL, the data encoded
for it, and each entry's kind. What validation costs, by shape, is in the
section on `SafeShapes` and in
[`ARCHITECTURE.md`](ARCHITECTURE.md#what-it-costs).

## PolicyViews

`contracts/src/policy/PolicyViews.sol`. The twenty-five views of a mandate,
moved out of `AgentPolicy` (#251, the second step of the division) with
their signatures, answers and errors as they were: what anyone may read of
a mandate at the policy's address, and what an ended installation spent,
who its guardian was and what it had paused, which a successor's install
asks for (#287, #470, #846). It reads the policy's
storage through `PolicyStorage` and the mandate's keys through
`PolicyRules`, as the policy and `PolicyInstall` do, so all three read the
same slots; the two slot helpers it shares with the policy (`window`, a
token's window and total, and `pending`, a registration) moved into
`PolicyRules` with it.

**Who calls it, and when.** `AgentPolicy`'s fallback, by DELEGATECALL, on
the policy's storage, for whoever asked the policy: in `eth_call`, inside
another contract's STATICCALL, or from a successor's install, which may run
in Kernel's enable mode in a bundle's validation; validation of an
operation never reaches it. Called on its own address it reads its own
storage, which holds no mandate. It writes nothing, logs nothing and calls
nothing: its code has no instruction that would
(`test_parts_theViewsWriteNothingAndNeitherPartCanGo`).

**Deployed** on its own, by CREATE2, after `PolicyInstall` and before
`AgentPolicy`, which is constructed with its address and code hash
(`Deploy.s.sol`, `deployPolicyAndParts`; `DeployScript.t.sol`,
`test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses`). The deployments
file records it as `policyViews`, on the test networks since 2026-12-22.

**What it costs** [V `forge build --sizes`, `test_measure_aViewThroughTheFallback`,
2026-12-20]: 5,481 bytes. `AgentPolicy` is 19,647 bytes with its fallback
(23,950 before), and its creation code 20,060 (43,980, when it held
`PolicyInstall`'s, of the 49,152 EIP-3860 allows). A view through the
fallback, the policy and its storage cold, costs 17,069 gas where the
policy answering it itself cost 13,568: a cold DELEGATECALL and the table.
Since the third step, 17,119: the table's comparison for `x402Reclaim`
comes first.

## PolicyRecords

`contracts/src/policy/PolicyRecords.sol`. The registration of what the
account will vouch for, moved out of `AgentPolicy` (#251, the third step
of the division) with its code as it was: an x402 authorization
(`registerX402`) and a venue's order or call (`registerOrder`), each judged
like a transfer of its token, held to the token's cap per operation, its
budget in the operation's period and its total, its payee list, and
recorded for `checkSignaturePolicy`; `x402Reclaim`, which gives back the
charge of an authorization that expired unused (`AgentPolicy`, "x402" and
"Orders through a venue's decoder", and [`ERC1271.md`](ERC1271.md)); and,
since #674, `venueReclaim`, which gives back the charge of what a venue
returned (`AgentPolicy`, "A venue's refund"). It
reads the mandate's keys through `PolicyRules` and keeps the operation's
sums and notes through `PolicyLedger`, an abstract contract of internal
functions that `AgentPolicy` inherits too: the cap per operation
(`_movedThisOperation`), a charge to a token's budget and total
(`_tokenSpent`), and the transient notes the rest of validation reads
(`PERIOD_NOW`, `PERIOD_NEXT`, `NOT_BEFORE`, `NOT_AFTER`, `EXPECTED_CALL`),
each defined once.

**Who calls it, and when.** `AgentPolicy`, by DELEGATECALL, on the policy's
storage and transient storage with the account as the caller:
`registerX402` and `registerOrder` from `checkUserOpPolicy`, for a leg of
the account's own that calls the policy's `x402Authorize` or
`orderRegister` with no value (`_register`), in the ERC-4337 validation
phase; `x402Reclaim` and `venueReclaim` from the fallback, when the account
calls them on the policy, in the execution phase. So a registration is charged against the
same cap per operation, budget and total as the operation's transfers,
ids and paymaster bill, in the period the operation names, and its notes
cut the operation's window, as when the code was the policy's own
(`PolicyFuzzRecords`, `PolicyFuzzTotalsRecords`, `TradingFuzzRecords`:
every decision, validation word, reclaim, view and ERC-1271 answer the same
as the build of commit `8a611f58662767b34697f1e6ab0829e7a34f6e84`). A
revert in it is the validation's, as before. In validation it touches only
the account's slots of the policy and transient storage, reads no clock
and calls a venue's decoder by STATICCALL alone (ERC-7562;
`testFuzz_parts_validationReachesTheRecordsOnly`, traces 16 and 17 of
[`scripts/erc7562`](../scripts/erc7562/README.md)); `x402Reclaim`, which
reads the clock and asks the token, and `venueReclaim`, which calls the
venue, are reached in execution only. Called on
its own address, or run by any other contract's DELEGATECALL, any of the
four reads and writes that contract's storage, which holds no mandate the
policy reads, and changes nothing of any account at the policy
(`test_parts_theRecordsAloneChangeNothingOfAnAccount`,
`test_parts_aReclaimRunsInTheRecordsThroughTheFallback`). Its two
registrations are not in the policy's table: called on the policy they
revert.

**Deployed** on its own, by CREATE2, after `PolicyInstall` and
`PolicyViews` and before `AgentPolicy`, which is constructed with its
address and code hash (`Deploy.s.sol`, `deployPolicyAndParts`;
`DeployScript.t.sol`,
`test_thePolicyIsDeployedAfterItsPartsAtTheirAddresses`). The deployments
file records it as `policyRecords`, on the test networks since 2026-12-22.

**What it costs** [V `forge build --sizes`, `test_measure_validationGas_*`,
2026-12-20]: 6,318 bytes. `AgentPolicy` is 15,587 bytes (19,647 before),
8,989 under EIP-170, and its creation code 16,133. A registration pays the
DELEGATECALL: an x402 registration 89,152 gas of validation with the part
cold, 86,808 with it warm, where the build before cost 85,423 and 85,579;
a CoW order 148,639 and 125,319, where it cost 144,757 and 123,937. An
operation that registers nothing pays 228 to 268 gas less
([`ARCHITECTURE.md`](ARCHITECTURE.md#what-it-costs)).

## SafeNonceAssert

`contracts/src/SafeNonceAssert.sol`. Binds an agent's Safe transaction to
the Safe nonce it was meant for. A Safe accepts a pre-validated signature
(`v = 1`) from an owner calling it whatever its nonce, so the same
`execTransaction` sent twice runs twice [V source].

**Who calls it, and when.** The account, in the execution phase, as the
first call of a Kernel batch `[check(safe, n), safe.execTransaction(...)]`.
`AgentPolicy` admits an agent's Safe transaction only in that form: it holds
this contract's address as `NONCE_ASSERT` and takes a call to it as the
guard of the call that follows, which must go to the same Safe [V
`contracts/src/AgentPolicy.sol` `_judgeAccountBatch`, `_judgeGuarded`]. The
first copy moves the Safe to `n + 1`; a replay fails the check and reverts
the batch.

**State.** None, and no owner. It reads the Safe's `nonce()` during
execution, where the validation rules of ERC-7562 do not apply [V source].

**Function.** `check(safe, expected)` (view): returns if `safe.nonce()` is
`expected`, else reverts `SafeNonceMismatch(safe, expected, actual)`.

**Base Sepolia.** `0x1Ae2E92D00Ec0520dBbF9f6e20bc18C9B9CefCD0`
(`safeNonceAssert`), the one the current `AgentPolicy` names; earlier,
`safeNonceAssertV1` and `safeNonceAssertV2` [V `contracts/deployments/84532.json`].

## WhitelistPaymaster

`contracts/src/WhitelistPaymaster.sol`. Sponsors gas for the accounts its
owner lists, each with a gas budget and a per-operation cap, so that one
compromised agent cannot drain the deposit shared by all. It judges who
sends an operation, never what the operation does [V source]. Built on
eth-infinitism's `BasePaymaster` for EntryPoint v0.7. Each sponsor deploys
their own: the owner is a constructor argument, because a deployment through
the deterministic CREATE2 deployer would otherwise make that proxy the
owner [V source].

**Who calls it, and when.**

- The EntryPoint, in the validation phase of an operation that names this
  paymaster: `validatePaymasterUserOp`, which checks the caller and runs
  `_validatePaymasterUserOp` [V `contracts/lib/account-abstraction/contracts/core/BasePaymaster.sol`];
- the owner: `setSponsored`, and from `BasePaymaster` `withdrawTo`,
  `addStake`, `unlockStake` and `withdrawStake`;
- anyone: `deposit`, which adds to the paymaster's deposit at the EntryPoint.

**State per account.** `sponsorships[account] = (remaining, maxPerOp)`, two
`uint128` in one slot (2^128 − 1 wei is about 3.4e20 ETH). Keyed by the
operation's sender, so the slot is `keccak256(account ‖ slot)`: storage
ERC-7562 associates with the sender, which even an unstaked paymaster may
read and write [V source].

**Functions.**

- `setSponsored(account, budget, maxPerOp)` (owner): sets, and replaces,
  the account's sponsorship; a zero budget delists it. Emits
  `Sponsored(account, budget, maxPerOp)`.
- `sponsored(account)`: true while the account has budget left, whatever its
  `maxPerOp`.
- `sponsorships(account)`: the getter.
- `_validatePaymasterUserOp` (internal): refuses, with
  `SIG_VALIDATION_FAILED`, an operation whose `maxCost` exceeds `maxPerOp` or
  `remaining`; otherwise takes `maxCost` off `remaining` and sponsors it, with
  an empty context.

Errors are `BasePaymaster`'s (`"Sender not EntryPoint"`) and OpenZeppelin
`Ownable`'s (`OwnableUnauthorizedAccount`); it declares none of its own [V
source].

**Rules.** Every operation is charged its maximum cost (`maxCost`, from its
gas limits and fee cap) at validation, with no refund. The empty context
means the EntryPoint calls no `postOp` [V source]. By ERC-7562 that needs no
paymaster stake [I, the source's own comment]; `paymaster stake` exists for
bundlers that ask for one all the same (`docs/ARCHITECTURE.md`, roadmap
item 3.5).

**Base Sepolia.** `0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`
(`whitelistPaymaster`; its owner is `paymasterOwner` in the same file);
earlier, `whitelistPaymasterV1` to `whitelistPaymasterV3` [V
`contracts/deployments/84532.json`].

## IVenueDecoder

`contracts/src/venues/IVenueDecoder.sol`. What a trading venue is to the
policy (issue #80): a contract without state that reads one of the venue's
orders and says what it can cost. By the interface's terms, the mandate
names a decoder by its address, its code hash and the hash of the owner's
`config`; the policy asks it with `STATICCALL` inside validation and charges
and records what it answers, so a decoder reads no storage there [V source].
`AgentPolicy` asks `judge` when the agent registers an order, from the code
of its `PolicyRecords` run by DELEGATECALL, so that the decoder sees the
policy as its caller, and `venue()` and `spender()` when a mandate that
trades at the venue is installed, and not again: the mandate keeps what they
answered (#817) [V `contracts/src/policy/PolicyRecords.sol`
`_askDecoder`, `contracts/src/policy/PolicyInstall.sol` `_installTrading`].

**Functions.**

- `judge(account, config, order)` (inside validation): reverts unless the
  config allows the order; returns the token it spends, the most it can take
  (fees included), the earliest time it may be registered, its `validTo` and
  the digest the venue will ask the account to vouch for.
- `untouched(account, order)` (outside validation, after `validTo`; may read
  the venue's storage): whether the venue's present record shows nothing of
  the order filled or cancelled. No proof of the past: where a venue lets the
  record be cleared, a filled order reads as untouched.
- `venue()`: the venue's own contract, which a mandate may not name as a
  target.
- `spender()`: who takes the sell token from the account; the owner's tools
  approve it (the allowance). Like the venue's contract and the decoder, a
  mandate may not name it as a target, since through it the allowance
  would move (issue #149).

**An order, or a call.** A decoder says which it judged by `validTo`. Not
zero: an order, recorded and vouched for until then. Zero: a call the
account makes in the next leg of the same operation, at the venue the
mandate kept at install; `digest`
is then `VenueCalls.digest(value, calldata)`, `notBefore` is zero or the
earliest time the call may be made, and `mostSold` may be zero when the
call takes nothing the decoder prices; a token the decoder names must then
still have a limit and no payee list (#282;
`test_poolRules_aZeroChargeNamesALimitedTokenOnly`). A call that names no
amount and takes what the account approved before it is answered with
`mostSold = VenueCalls.AS_APPROVED` and `notBefore =
VenueCalls.AS_APPROVED_MARK` (#674) [V
`contracts/src/policy/PolicyRecords.sol` `registerOrder`,
`contracts/src/AgentPolicy.sol` `_judgeVenueCall`]. The
interface's own text describes orders: the file is not changed, so that the
source of the deployed `CowSwapDecoder` stays as it is.

## IVenueRefund

`contracts/src/venues/IVenueRefund.sol`. One function that the decoder of a
venue adds to `IVenueDecoder` where the venue can give a payment back and
anyone may ask it to (#674) [V source]:

- `refund(order)` (outside validation): for the call `judge` was given,
  the token it was paid in, the name it was recorded under (the `digest`
  `judge` answered) and the calldata that asks the venue for the refund, with
  no native value. Reverts for an order nothing can come back from.

`AgentPolicy.venueReclaim` asks it, makes that call itself and measures what
the account received ("A venue's refund" above). Only `JobEscrowDecoder`
implements it. A venue whose payment comes back only when the payer itself
asks cannot: the call is the policy's.

## IVenueChannel

`contracts/src/venues/IVenueChannel.sol`. What the decoder of a venue adds where
the account's deposits are paid out to a seller by vouchers ([#673](https://github.com/postcryptum-research/agent-keys/issues/673)).
A deposit is an order like any other: `judge` judges it, and the policy charges
and records it. `voucher(account, channel, amount, deposits)` answers with the
channel's token, the hash the venue asks the account to vouch for, bound to the
venue and the chain, and the digest `judge` gave for each of the deposits. It is
asked outside validation, by `VoucherValidator`. Only `X402ChannelDecoder`
implements it.

## CowSwapDecoder

`contracts/src/venues/CowSwapDecoder.sol`. `IVenueDecoder` for CoW
Protocol's GPv2 orders [V source].

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. The settlement's address, its EIP-712 domain separator and
its vault relayer are read once in the constructor and kept as immutables
(`venue`, `domainSeparator`, `spender`) [V source].

**Config.** `abi.encode(Config)`: the one `appData` orders must carry,
`maxLife` (the most seconds between registering an order and its `validTo`)
and up to `MAX_PAIRS` = 16 pairs, each one way with a lowest price,
`minBuy` of the buy token per `perSell` of the sell token. The owner sets
the price; there is no oracle [V source].

**Rules of `judge`** [V source]:

- the order is exactly twelve ABI words, each in canonical form, so its
  digest covers all of it (`NotAnOrder`; `abi.decode` reverts on a
  non-canonical word [V `contracts/test/CowSwapDecoder.t.sol`
  `test_judge_refusesAnythingButTheTwelveCanonicalWords`]);
- the proceeds go to the account: `receiver` is zero or the account
  (`ProceedsLeaveTheAccount`);
- a sell order (`NotASellOrder`), filled whole or not at all
  (`PartiallyFillable`), both balances plain ERC-20 (`NotPlainErc20`);
- the pinned `appData` (`OtherAppData`); a non-zero `sellAmount`
  (`NothingToSell`); a zero `feeAmount` (`FeeNotZero`);
- the pair listed exactly once (`PairNotListed`, `PairListedTwice`), with
  two different tokens, neither at the zero address (#820), and a price, and
  `buyAmount · perSell ≥ sellAmount · minBuy` in 512 bits
  (`BelowTheLowestPrice`);
- a config of more than `MAX_PAIRS` pairs allows nothing (`InvalidConfig`).

It returns `mostSold = sellAmount`, `notBefore = validTo − maxLife` (zero if
`validTo` is not above `maxLife`) and the EIP-712 digest of the order under
the settlement's domain.

**Other functions.** `untouched(account, order)` reads the settlement's
`filledAmount` of the order's uid (digest ‖ owner ‖ `validTo`): zero means
neither filled nor cancelled now. After `validTo` an allowlisted solver may
reset that word (`freeFilledAmountStorage`), so a filled order can read as
untouched [V source]. `checkConfig(config)` (pure) returns true or reverts
`InvalidConfig`: one to `MAX_PAIRS` pairs, a non-zero `maxLife`, non-zero
and distinct tokens, a price in both terms, no pair twice; `judge` does not
rely on it having been asked.

**Base Sepolia.** `0x1b002dBb3E58f00de2de635B4A79D0B339F8495a`
(`cowSwapDecoder`), the address it has on Sepolia too, with other code: the
domain separator it keeps names the chain [V
`contracts/deployments/84532.json`, `docs/DEPLOYMENTS.md`]. Sepolia's
earlier decoder is `cowSwapDecoderV1` in
`contracts/deployments/11155111.json`.

## VenuePairs

`contracts/src/venues/VenuePairs.sol`. A library of internal functions: the
pairs an owner lets an agent trade, each one way with a lowest price, and
the two checks every decoder makes of them [V source]. The rules are those
of `CowSwapDecoder`, which keeps its own copy: its deployed code does not
change when a second venue arrives.

- `check(pairs, sellToken, buyToken, sellAmount, buyAmount)` reverts unless
  the pair is listed exactly once (`PairNotListed`, `PairListedTwice`), with
  two different tokens, neither at the zero address, and a price, and
  `buyAmount · perSell ≥ sellAmount · minBuy` in 512 bits
  (`BelowTheLowestPrice`). `judge` holds what `checkList` holds for the
  order's pair, without resting on `checkConfig` having been asked: a venue
  may count a call to an address without code as a transfer made, so a pair
  with a token at zero could give the sold token away (#820;
  `test_judge_aTokenAtTheZeroAddressIsNotAPair` for 1inch and CoW Swap,
  `test_decoder_aTokenAtTheZeroAddressIsNotAPair` for SwapRouter02,
  `test_aTokenAtTheZeroAddressIsNotAPair` for Seaport). A list of more than `MAX_PAIRS` = 16 allows
  nothing (`InvalidConfig`). It does not rest on `checkList`.
- `checkList(pairs)` reverts `InvalidConfig` unless the list has one to
  `MAX_PAIRS` pairs, non-zero and distinct tokens, a price in both terms and
  no pair twice.

## OneInchLimitOrderDecoder

`contracts/src/venues/OneInchLimitOrderDecoder.sol`. `IVenueDecoder` for a
plain order of 1inch's Limit Order Protocol v4, which is part of 1inch's
router, AggregationRouterV6, at `0x111111125421cA6dc452d289314280a0f8842A65`
[V source]. The CLI places such orders (`"kind": "1inch"` in a config's
`venues`, `order sell`), and the phone's core reads the venue's terms. It
is deployed on Sepolia and Base Sepolia since 2026-11-27, and the phone's
core names it there by address and code
([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md),
[`docs/AGENT_CONFIG.md`](AGENT_CONFIG.md)). An order was registered
through it on Sepolia on 2026-11-27, and the account vouched for it there;
it was sent to no order book and not filled ([`docs/DAPPS.md`](DAPPS.md#on-a-chain-the-runs-on-sepolia-of-2026-11-27)).

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. The router's address and its EIP-712 domain separator are
kept as immutables (`venue`, `spender`, `domainSeparator`). The router
pulls the sold token itself, so it is both the venue's contract and the
spender [V source].

**The constructor asks the router twice** [V source;
`test_constructor_refusesARouterItDoesNotHashLike`]:

- `eip712Domain()`: the domain must have a name, a version, this chain and
  this router, and no other field (`NotTheRoutersDomain`). The separator is
  built from the name and version the router gives.
- `hashOrder(probe)`: the router's own hash of an order with a different
  number in every word must be the one built here (`NotTheRoutersHash`). A
  decoder cannot be deployed for a router that hashes otherwise.

**Config.** `abi.encode(Config)`: `maxLife` (the most seconds between
registering an order and its expiration) and up to 16 pairs (`VenuePairs`).

**Rules of `judge`**, each with what it rests on in the router [V source;
V `contracts/test/OneInchTrading.t.sol` `OneInchRealRouterTest`, run against
the router's code from Ethereum, Base, Sepolia and Base Sepolia]:

| Rule | Error | Why |
|---|---|---|
| The order is exactly eight ABI words, read as numbers | `NotAnOrder` | the router hashes the eight words as the taker hands them over |
| The maker's word is the account's address, with nothing above it | `NotTheAccountsOrder` | the router reads an address from a word's low 160 bits and hashes the whole word: a word with high bits is the same maker under another hash (`test_real_aDirtyMakerWordIsTheSameMakerUnderAnotherHash`) |
| `receiver` is zero or the maker's word | `ProceedsLeaveTheAccount` | the router pays the receiver, and reads zero as the maker |
| Both token words are addresses | `NotAnAddress` | the pair is compared by address |
| No partial fills (bit 255 of `makerTraits`) | `PartiallyFillable` | of an order filled in parts the router asks the maker on the first fill only (`test_real_anOrderFilledInPartsIsAskedOnce`); an order filled whole fills once, by a bit per maker and nonce |
| Bits 160 to 254 of `makerTraits` are zero: no extension, no call before or after the fill, no Permit2, no unwrapping, no epoch, no several fills | `NotAPlainOrder` | without the extension flag the router refuses any extension, so no amount getter, predicate or transfer suffix runs; the two call flags would still call the maker itself (`test_real_theInteractionFlagsCallTheMaker`) |
| The expiration (bits 80 to 119) is not zero | `NeverExpires` | zero is "never" to the router (`test_real_anOrderWithoutAnExpirationNeverEnds`) |
| `makingAmount` is not zero; both amounts fit 128 bits | `NothingToSell`, `AmountTooLarge` | the range the router's own arithmetic is written for |
| The pair is listed, at no less than its lowest price | `VenuePairs` errors | as at every venue |

The agent picks the salt, the nonce (bits 120 to 159) and the one taker
allowed (bits 0 to 79) freely. It returns `mostSold = makingAmount` (the
router adds no fee to a plain order), `validTo` = the expiration,
`notBefore = expiration − maxLife` (zero if the expiration is not above
`maxLife`) and the EIP-712 digest of the eight words under the router's
domain. The digest is held to forge's EIP-712, and to the router's own
`hashOrder` on four chains [V `test_digest_agreesWithAnIndependentEip712`,
`test_digest_isTheOneTheRouterGave`].

**Other functions.**

- `untouched(account, order)` reads the order's one-fill bit at the router
  (`bitInvalidatorForOrder`). The bit belongs to the maker and the nonce:
  another order of the account with the same nonce sets it too, and a fill
  and a cancellation set it alike [V `test_untouched_readsTheOrdersBit`,
  `test_oneInch_ordersOfOneNonceFillOnce`].
- `checkConfig(config)` (a view) returns true or reverts `InvalidConfig`: a
  non-zero `maxLife`, a list `VenuePairs.checkList` accepts, and code at
  every token's address. The router takes a transfer at an address without
  code for done, so an order that buys such a "token" gives the sold amount
  away (`test_real_aTokenWithoutCodeIsTakenForPaid`). `judge` cannot ask
  for code inside validation, and nothing else on chain asks: the CLI calls
  `checkConfig` before a mandate is made, and a mandate built past it is
  not asked.

**What the owner accepts with this venue.**

- **The allowance is to the whole router.** Its other functions pull from
  their own caller only; the agent cannot call the router, which is a
  venue's place [V `test_oneInch_theRouterIsNotATarget`,
  `test_oneInch_theOwnerCancelsAtTheRouter`]. The router's code was read
  for the order path, not audited by us [I].
- **The router's owner can pause fills** [V source: `_fill` is
  `whenNotPaused`]. A paused router fills nothing; the charge of a
  registered order stays until the budget renews.
- **Who fills a plain order.** Any taker that has the order and its
  signature can fill it at the router. 1inch's own order book builds orders
  with a fee extension, which this decoder refuses; whether it lists a plain
  order was not tested [I]. Until a decoder reads that extension, a plain
  order is filled by a taker the agent's operator hands it to.

## VenueCalls

`contracts/src/venues/VenueCalls.sol`. A library of two internal functions:
how a call the account is to make is named between a decoder and the policy
[V source].

- `digest(value, data)` is `keccak256(abi.encode(value, keccak256(data)))`:
  what a decoder answers with for a call. The target is not in it: a
  decoder does not name one.
- `bound(place, callDigest)` is `keccak256(abi.encode(place, callDigest))`:
  what the policy keeps, with `place` the venue the mandate kept at install
  (what the decoder's `venue()` answered then), and compares
  with the same hash of the leg after the registration.

And of two constants, a decoder's answer for a call that names no amount and
takes what the same operation approved to the decoder's spender, as the mandate kept it at install (#674, #817):
`AS_APPROVED`, the largest `uint256`, as `mostSold`, and `AS_APPROVED_MARK`,
the largest `uint48`, as `notBefore`. It takes both. `CallRulesDecoder` passes
on an amount the agent wrote, and the agent can write the largest one: at a
contract that takes the token without an allowance, one unit approved would then
have paid for everything (`test_poolRules_theLargestAmountIsAnAmount`). The mark
is a word no decoder here takes from the agent for such a call. Each half alone
admits nothing: the amount is over every cap, and the time never comes.

Both are hashes of two words, so neither is an EIP-712 digest (66 bytes) nor
any venue's order; the policy keeps the bound hash in transient storage for
one operation and vouches for it to nobody.

## SwapRouter02Decoder

`contracts/src/venues/SwapRouter02Decoder.sol`. `IVenueDecoder` for one
call: a swap of an exact amount through one Uniswap v3 pool, at Uniswap's
SwapRouter02 (`exactInputSingle`, selector `0x04e45aaf`) [V source]. It
judges a call, not an order. The CLI swaps there (`"kind": "uniswap"` in a
config's `venues`, `order swap`), and the phone's core reads the venue's
terms. It is deployed on Sepolia and Base Sepolia since 2026-11-27, and the
phone's core names it there by address and code
([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md),
[`docs/AGENT_CONFIG.md`](AGENT_CONFIG.md)). The first swap through it on
a chain was made on Sepolia on 2026-11-27 ([`docs/DAPPS.md`](DAPPS.md#on-a-chain-the-runs-on-sepolia-of-2026-11-27)).

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. The router's address is kept as two immutables (`venue`,
`spender`): the router takes the sold token from its caller itself. The
constructor asks only for code at the router's address (`NotARouter`).

**Config.** `abi.encode(Config)`: up to 16 pairs (`VenuePairs`), each one
way with a lowest price.

**What the agent names, and what it does not.** The decoder's "order" is
`abi.encode(Swap)`, exactly five words: `tokenIn`, `tokenOut`, `fee` (the
pool's fee tier), `amountIn`, `amountOutMinimum`. From them the decoder
builds the router call itself (`swapCall(account, order)` returns it), with
the rest written in: the recipient is the account, the price limit is zero,
and the call's hash is of no native value. The agent's leg must be those
bytes, or the policy refuses the operation.

**Rules of `judge`**, each with what it rests on in the router [V source;
V `contracts/test/SwapRouter02.t.sol` `SwapRouter02ForkTest`, run against
the router `0x94cC0AaC535CCDB3C01d6787D6413C739ae12bc4` and the pool
`0x46880b404CD35c165EDdefF7421019F8dD25F4Ad` on a fork of Base Sepolia,
2026-11-26]:

| Rule | Error | Why |
|---|---|---|
| The swap is exactly five ABI words, each as wide as its type | `NotASwap`, or the decoding reverts | the call is built from the values judged, and nothing rides along |
| `amountIn` is not zero | `NothingToSell` | zero means "what the router holds" to the router: whoever calls first swaps it for themselves (`test_real_anAmountOfZeroIsTheRoutersBalance`) |
| The pair is listed, at no less than its lowest price | `VenuePairs` errors | the router then requires the pool to pay at least `amountOutMinimum`, or the swap reverts |
| The recipient is the account (written in) | none | `address(1)` and `address(2)` mean the caller and the router to the router, and what the router holds anyone sweeps (`test_real_aRecipientOfTwoLeavesTheOutputToAnyone`) |
| No price limit (written in) | none | the check of the least bought is then of the whole swap |
| No native value (written in) | none | value sent to the router is spent as wrapped ether, and what is left anyone refunds to themselves |

It returns `sellToken = tokenIn`, `mostSold = amountIn`, `notBefore` and
`validTo` zero, and `VenueCalls.digest(0, the call)`.

**What the owner accepts with this venue.**

- **A standing allowance to the router,** given by the owner like the one
  to CoW's relayer. The router takes the sold token from its own caller
  only, so nobody else's call can spend the account's allowance
  (`test_real_theRouterTakesFromItsCallerOnly`), and the account's calls
  reach the router through this decoder alone: each is charged the amount
  sold, against the token's cap per operation and its budget
  (`test_swap_heldToTheCapAndTheBudget`). The router's other functions
  (`multicall`, the sweeps and unwraps, `pull`, the position-manager calls,
  the permits) are not this call, so the agent cannot reach them
  (`test_swap_theRouterTakesNoOtherCall`,
  `test_fork_theRouterTakesNoOtherCall`). The router's code was read for
  this path, not audited by us [I].
- **A swap that reverts is still charged.** The charge is made when the
  swap is registered, in validation; if the market moved under the least
  bought, the operation runs, the swap reverts, nothing moves, and the
  budget is shorter by the amount until the period turns, a total for good
  (`test_swap_aSwapThatRevertsIsStillCharged`).
- **The pool is the agent's choice among the pair's pools.** The fee tier
  names it. Whatever pool it is, the account receives at least
  `amountOutMinimum` of the bought token or the swap reverts; the lowest
  price is the owner's, not the pool's.
- **One pool, exact input only.** Paths through several pools, exact-output
  swaps and the v2 functions are other functions of the router, not
  allowed here.

**Other functions.**

- `swapCall(account, order)`: the calldata the account must send to the
  router, with no value, in the leg after the registration.
- `untouched(account, order)`: always false. Nothing of a swap is left to
  be filled later, and the policy keeps no record of it to give back.
- `checkConfig(config)` (a view) returns true or reverts `InvalidConfig`: a
  list `VenuePairs.checkList` accepts, and code at every token's address.

## CallRulesDecoder

`contracts/src/venues/CallRulesDecoder.sol`. `IVenueDecoder` for calls at
one contract, its `venue`: the owner lists the functions the agent may call
there and, for each, a rule for every argument word [V source]. It judges a
call, not an order. One decoder is deployed for each contract it speaks for
(`contracts/script/DeployCallRules.s.sol`): the policy admits a decoder's
call at the decoder's own venue and nowhere else. The CLI calls there
(`"kind": "rules"` in a config's `venues`, `order call`), and the phone's
core shows each function with the rule for every argument. Two are
deployed on Sepolia and on Base Sepolia since 2026-11-27, one for Aave
V3's pool and one for CCTP's messenger, and the phone's core names them
there by address and code ([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md),
[`docs/AGENT_CONFIG.md`](AGENT_CONFIG.md)). Both were used on Sepolia on
2026-11-27: a supply and a withdrawal at Aave, a transfer by CCTP
([`docs/DAPPS.md`](DAPPS.md#on-a-chain-the-runs-on-sepolia-of-2026-11-27)).

**State.** None. The venue and the spender (the contract the account
approves there; the venue itself where it pulls tokens itself) are
immutables; the constructor asks for code at both (`NotAContract`).

**Config.** `abi.encode(Config)`: one to 8 functions, each a selector and a
rule for each of its argument words, in order, at most 16. A rule is a kind
and a value:

| Kind | The word must be | `value` |
|---|---|---|
| `IS_ACCOUNT` (0) | the account's address, as a whole word | zero |
| `IS_VALUE` (1) | exactly `value` | the value |
| `AT_MOST` (2) | at most `value`, as an unsigned number | the bound |
| `CHARGED` (3) | an amount; it is charged in the token `value` names. Zero is not refused, but the token must have a limit and no payee list whatever the amount (#282) | the token |
| `ANY` (4) | anything: the agent's choice | zero |

Every word has a rule: a word left to the agent is written down as `ANY`,
so the owner's screen can show it as such. At most one word is charged.
A function with no charged word charges nothing, and its calls count
against no budget: the owner's screen says so in bold under that function
("Charged: nothing") and the verdict carries a warning for the venue (#282;
`mobile/owner-core/tests/rules_charge.rs`).

**Rules of `judge`** [V source; V `contracts/test/CallRules.t.sol`, and
`PoolForkTest` there against Aave V3's pool
`0x8bAB6d1b75f19e9eD9fCe8b9BD338844fF79aE27` on a fork of Base Sepolia,
2026-11-26]. The "order" it is handed is the call's calldata.

| Rule | Error |
|---|---|
| The call has a selector | `NotACall` |
| Its function is listed, once | `FunctionNotListed`, `FunctionListedTwice` |
| It is exactly as long as its function's rules: the selector and one word a rule | `NotTheFunctionsLength` |
| Every word passes its rule | `WordRefused(index)` |
| The config holds: at most 8 functions and 16 words, known kinds, a value only where its kind reads one, one charged word in a token | `InvalidConfig` |

It returns the charged word's token and amount as `sellToken` and
`mostSold` (zero where the function charges nothing), `notBefore` and
`validTo` zero, and `VenueCalls.digest(0, the calldata)`: no native value
goes with the call. A config at both limits is judged in 70,135 gas of the
150,000 the policy gives a decoder
[V `test_rules_aConfigAtTheLimitsIsJudgedWithinTheGasBound`].

**What it does not know, and the owner has to.**

- **What the contract does with the words.** The decoder reads 32-byte
  words. Which word is a beneficiary, and what a value means to the
  protocol, is what the owner writes the rules from.
- **Dynamic arguments.** A `bytes` or an array has an offset and a length
  among the words. Held to the values of the one encoding meant (an empty
  `bytes` is its offset and a zero length), the call has that shape and no
  other; left as `ANY`, they are the agent's.
- **The charge is the word, as the contract will read it.** A contract that
  takes more than the word says, or takes from a balance it already holds,
  is outside what a word can bound.
- **A standing allowance to the spender,** where a function is charged
  here: it must be one only the account's own calls can spend. Aave's pool
  takes a supply from its caller only
  [V `test_real_thePoolTakesFromItsCallerOnly`].
- **A call that reverts is still charged,** as at every venue of calls.

**Other functions.** `untouched` is always false. `checkConfig(config)`
returns true or reverts `InvalidConfig`: the rules above for every function
whether or not it is called, and code at each charged token.

## SeaportBidDecoder

`contracts/src/venues/SeaportBidDecoder.sol`. `IVenueDecoder` for a bid at
Seaport 1.6 (`0x0000000000000068F116a894984e2DB1123eB395`, the same
address on every chain it is on): the account offers an amount of an
ERC-20 token for one ERC-721 item of a collection the owner listed [V
source]. It judges an order: the account vouches for it when Seaport asks
(ERC-1271), as for a CoW or a 1inch order. The contract and its tests are
here. The decoder is deployed on Sepolia and Base Sepolia since 2026-11-27
([`docs/DEPLOYMENTS.md`](DEPLOYMENTS.md)); the CLI makes and revokes a
mandate of bids, the phone shows it from its core 0.3.12 on (#341), and no
tool of ours builds a bid (#359).

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. Immutables: `venue` (Seaport), `conduitKey` (the conduit an
order must name; zero is Seaport itself), `spender` (that conduit, or
Seaport: the address the owner's allowance is given to) and
`domainSeparator`.

**The constructor asks Seaport three things** [V source;
`test_aSeparatorOfAnotherChain`, `test_aSeparatorOfAnotherVersion`,
`test_aSeparatorOfAnotherAddress`, `test_aKeyWithoutAConduit`,
`test_aSeaportThatHashesOtherwise`]:

- its domain separator (`information()`), which must be the one of the
  name `Seaport`, Seaport's own version, this chain and Seaport's address,
  or `NotSeaportsDomain`;
- the conduit behind the key, from Seaport's conduit controller, or
  `NoSuchConduit`;
- its hash of a probe order with a different value in every field
  (`getOrderHash`), which must be the hash built here, or
  `NotSeaportsHash`: the decoder writes the hash from Seaport's type
  strings, and cannot be deployed for a Seaport that hashes otherwise.

**The config** is `abi.encode(Config{maxLife, pairs})`. A pair is
`VenuePairs.Pair`: `sellToken` the token paid, `buyToken` the collection,
and its price reads "at least `minBuy` items for each `perSell` of the
token", so one item costs at most `perSell / minBuy`. **The order** is
`abi.encode` of Seaport's order components, as Seaport lays them out.

**`judge` allows an order only if** [V source; one test for each in
`SeaportBidDecoder.t.sol`]:

| Rule | Refused with |
|---|---|
| the account is the offerer | `NotTheAccountsOrder` |
| one thing is offered: an amount of an ERC-20 token, not zero, without an id | `NotABid` |
| every amount is the same at the order's start and at its end | `AmountChangesWithTime` |
| one to eight things are asked for | `NotTheConsiderationOfABid` |
| the first is one ERC-721 item to the account: a named item, or one by criteria | `NotAnItemForTheAccount` |
| every other is an amount of the offered token (a fee), and together they are no more than the offered amount | `NotAFeeInTheOfferedToken`, `FeesAboveTheOffer` |
| the order is filled whole: Seaport's type 0, or type 2 (which its zone may refuse) | `NotFilledWhole` |
| it has an end that fits 48 bits | `NeverEnds` |
| its conduit key is the decoder's | `NotThisConduit` |
| the token and the collection are a listed pair, and the price is no more than the pair's | `VenuePairs.PairNotListed`, `BelowTheLowestPrice` |

It answers: the offered token, the offered amount as the most the order
can take, the order's end, the end less `maxLife` as the earliest time it
may be registered, and Seaport's EIP-712 digest of the order. The zone, its
word, the salt, the start, the counter and the item's id or criteria are
the agent's to choose: each is in the digest, and none changes what the
account pays or receives.

**What the rules rest on in Seaport** [V the source of seaport-core
v1.6.6, read on 2026-11-27; each also run against Seaport's own code on a
fork of Base Sepolia, `SeaportRealTest`]:

- Whichever of Seaport's ways an order is filled, the offered amount leaves
  the offerer and no more. The standard routes send it whole to the filler,
  who pays the fees; the basic route pays the fees, and what the filler
  adds, out of it; matching splits it
  [V `test_real_everyWayOfFillingTakesThePriceAndGivesTheItem`,
  `test_real_feesComeOutOfThePriceInTheBasicRoute`].
- What the order asks for goes to the recipient the order names, in full,
  or the fill reverts. With criteria the filler picks the item
  [V `test_real_aBidForAnyItemOfTheCollection`].
- A part of a "full" order is refused, and it fills once
  [V `test_real_aPartOfABidIsRefused`].
- With unequal start and end amounts Seaport takes what the moment says
  [V `test_real_anOfferThatRisesTakesMoreLater`].
- A zone can make a fill revert and can cancel the order; it changes
  nothing of what moves [V `test_real_aZoneCanOnlyRefuse`].
- The order's conduit key says whose allowance is spent
  [V `test_real_theKeySaysWhichAllowanceIsSpent`].
- The digest is of the components with the offerer's counter at the time of
  the fill: a bid carries the current counter, or it is dead.

**What the decoder cannot hold:**

- **Seaport keeps a signature it has checked.** Anyone may have an order
  the account vouches for validated at Seaport (`validate`); from then on
  Seaport fills it without asking the account, until the order's end.
  Removing the mandate does not stop such an order. Cancelling at Seaport
  (`cancel`, or `incrementCounter` for every order of the account) does,
  and so does taking the allowance back. `permission revoke` takes it back
  with the mandate, for a venue of kind `seaport` as for every other: the
  allowance of each token a listed pair pays, to the decoder's `spender()`
  (the conduit of its `conduitKey`, or Seaport itself when the key is
  zero) [V `a_seaport_mandate_is_made_shown_and_revoked`, among the CLI's
  local-chain tests]. It does not call `incrementCounter`: that cancels
  every order of the account at Seaport, also those this mandate did not
  make, and is a separate act of the owner
  ([#322](https://github.com/postcryptum-research/agent-keys/issues/322)).
  The phone says so where it shows the mandate, in bold and as a warning.
  What a validated order can take is still its own price, once, before its
  end [V `test_seaport_aValidatedOrderIsNotAskedAgain`,
  `test_seaport_theOwnerCancelsAtSeaport`].
- **The allowance to a conduit** is an allowance to whoever the conduit's
  owner opens it to: an open channel can move any token approved to the
  conduit [V source, `Conduit.execute`]. It is bounded by what the owner
  approved: one budget.
- **Seaport does not check what a token is.** It moves an ERC-721 item and
  an ERC-20 amount by the same call: with a token listed as a collection,
  "the item 5" is five units of it [V
  `test_real_aTokenListedAsACollectionIsPaidInItsUnits`]. The collections
  are the owner's list, and `checkConfig` asks each whether it is an
  ERC-721. Neither `judge` nor the policy's install calls `checkConfig`:
  the CLI does, for a venue of kind `seaport`, before a mandate is made of
  the terms, and refuses a collection that does not say it is an ERC-721
  [V `a_seaport_mandate_is_made_shown_and_revoked`]. The phone cannot ask
  the chain; it reads the terms from the bytes the laptop sends
  [V `the_phone_reads_a_seaport_config_as_the_decoder_does`]. A mandate
  built by hand, past the CLI, with a token listed as a collection pays
  the price for "the item N" as N units of it: there the check is the
  owner's, before installing the terms.
- **Fees are the agent's to write.** Up to seven further recipients, any
  addresses, with any amounts that together stay within the offered amount
  (the table above): a fee may be the whole price, paid to anyone. That is
  no loss beyond the price, which the account pays once for the item; but
  who a fee is for, a marketplace, a creator or anyone else, is not
  something the decoder holds.

**Other functions.** `untouched(account, order)` is true when Seaport's
record of the order shows no fill and no cancellation; Seaport keeps that
record for good. `checkConfig(config)` returns true or reverts
`InvalidConfig`: a lifetime, one to sixteen pairs, none twice, a price for
each, code at each token, and at each collection a contract that answers
ERC-165 that it is an ERC-721 (one word, true).

## GatewayIntentDecoder

`contracts/src/venues/GatewayIntentDecoder.sol`. `IVenueDecoder` for a
transfer at Circle's Gateway: a burn intent of the account, which the
Gateway wallet of this chain debits and Gateway's minter on another chain
mints [V source]. It judges an order: the account vouches for the intent's
EIP-712 digest when Circle asks (ERC-1271), as for a CoW or a Seaport
order. It also judges one call, a deposit into the wallet. **Deployed on
Base Sepolia, Sepolia, Arc testnet and Arbitrum Sepolia,** at
`0xB203b623D276c6655d7EB472511956E80cdc4cf0` on each since 2027-01-01. The
instance before it, `0x3a125c17660468F6f9F6F5757865dF26899bCdf9`, of
2026-12-31 (on Arc testnet 2026-12-28), and the one before that,
`0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`, of 2026-12-19 (on Sepolia
2026-12-22), have one source: their `judge` takes a route without a minter
or a destination token under a config that lists one (#820)
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)).
`script/Deploy.s.sol` deploys it where the wallet is
(`0x0077777d7EBA4688BDeF3E311b846F25870A19B9` on each of the four), and records it as `gatewayIntentDecoder`. The CLI's `gateway`
commands use it ([`AGENT_CONFIG.md`](AGENT_CONFIG.md)); the phone's core
reads its config from 0.3.17 on and knows the deployed instances, each
by its code hash: today's from 0.4.6 on, the one of 2026-12-31 in cores 0.4.4
and 0.4.5, and the one before it, up to core
0.4.3, on Base Sepolia and Arc testnet from 0.3.18, on Arbitrum
Sepolia from 0.3.20 and on Sepolia from 0.3.24. Circle's service takes the account's
70-byte signature for an intent the policy registered, and attests exactly
that intent [V the live transfer from Base Sepolia into Arc testnet of
2026-12-19: Circle's attestation, the mint and Circle's burn of the
registered spec]. What Circle does with the account's answer, and that
run, are on
[`CIRCLE.md`](CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19).

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. Immutables: `venue` (the wallet, which is also `spender()`:
it takes a deposit itself) and `domain`, the wallet's Circle domain: 0 on
Sepolia, 6 on Base Sepolia, 26 on Arc testnet [V `domain()` read on each,
2026-12-19]. So the code hash differs by chain.

**The constructor** [V source; `test_constructor_*`]:

- refuses an address without code (`NotAContract`);
- asks the wallet its `domainSeparator()`, which must be Gateway's:
  the EIP-712 domain `{name: "GatewayWallet", version: "1"}`, with no chain
  id and no contract, so that an intent reads the same on every chain:
  `0x23a37920eca61226c76d13c4462857a362147e4b18da665dba894fa297ae4f34`
  (`NotGatewaysDomain`) [V the same on the three test networks, read on
  2026-12-19];
- reads `domain()`.

**The config** is `abi.encode(Config{maxLife, deposits, routes})`. A route
is `{sourceToken, destinationDomain, destinationContract,
destinationToken, recipient, maxFee}`: a token of this chain, the
destination's Circle domain (0 is Ethereum's, no sentinel), Gateway's
minter and the token there, the recipient (zero: the account itself, at
its own address on the destination; otherwise exactly that address), and
the most fee one intent may allow Circle. There is no route to "anyone".
`maxLife` is the most seconds the account vouches for an intent after the
operation that registers it, and at most `MAX_LIFE`, one hour: Circle asks
the account once, on a block up to about five minutes old, so a transfer
needs minutes, and a longer word only leaves a signed intent acceptable
for longer. A config above the hour allows nothing in `judge`, as well as
being refused by `checkConfig`, since the policy's install pins a config
without asking `checkConfig` [V source; `test_theLongestLifeIsAnHour`].
**The order** is `abi.encode(Intent)`, sixteen words: Gateway's burn
intent and transfer spec field by field (`maxBlockHeight`, `maxFee`,
`version`, the three domains and contracts, the tokens, the depositor, the
recipient, the signer, the destination caller, `value`, `salt`), without
`hookData`, which is always empty, and then `vouchUntil`, the decoder's
own: the last second the account vouches for the intent. Or a deposit: the
sixty-eight bytes of `deposit(token, value)`.

**`judge` allows an intent only if** [V source; one test for each in
`GatewayIntentDecoder.t.sol`]:

| Rule | Refused with |
|---|---|
| the config lists at most sixteen routes and a `maxLife` of at most an hour | `InvalidConfig` |
| it is sixteen words, each in canonical form | `NotAnIntent`, or the decoding's revert |
| its spec is version 1 | `OtherVersion` |
| it spends from this chain's wallet: `sourceDomain` is `domain`, `sourceContract` the wallet | `NotThisWallet` |
| it debits the account's balance and is signed by the account (`sourceDepositor`, `sourceSigner`): not a delegate's | `NotTheAccountsIntent` |
| its mint may be submitted by anyone or by the account only (`destinationCaller` zero or the account) | `MintHeldByAnother` |
| it sends something, and the account's word ends (`vouchUntil` above zero) | `NothingToMove`, `NeverEnds` |
| a route lists its source token, destination domain, minter and destination token; a route without a minter or without a destination token, which `checkConfig` refuses, matches nothing (#820, `test_judge_aRouteWithoutADestinationMatchesNothing`) | `RouteNotListed` |
| that route's recipient is its recipient, and only one route matches | `RecipientNotListed`, `RouteListedTwice` |
| its `maxFee` is at most the route's | `FeeAboveTheCap` |

It answers: the source token; `value + maxFee` as the most the intent can
take, since the wallet deducts the value and a fee of at most `maxFee`
[V Gateway's contract source, `Burns.sol`, as read on 2026-12-18];
`vouchUntil` as `validTo`; `vouchUntil` less `maxLife` as the earliest
time it may be registered; and the digest Gateway asks the account about:
the burn intent's EIP-712 hash in Gateway's domain, with `hookData` empty
[V equal to the one the deployed wallet on Arc testnet computes,
`test_theWalletOnArcHashesAsTheDecoder`, and to forge's EIP-712,
`test_digest_agreesWithAnIndependentEip712`]. `maxBlockHeight` and `salt`
are the agent's to choose: both are in the digest. `maxBlockHeight` is a
block number of this chain, which validation may not read (ERC-7562), so
the decoder holds no bound on it; Circle's service requires it to be at
least the wallet's withdrawal delay ahead [V Circle's technical guide for
Gateway, read on 2026-12-18], and the CLI sets it a fiftieth of the delay
above that.

**A deposit is allowed only if** it is exactly `deposit(token, value)` at
the wallet (`NotADeposit` for any other selector of its length: the
wallet's `addDelegate`, `removeDelegate`, `initiateWithdrawal`), the owner
allowed deposits (`DepositsNotAllowed`), its token is a route's source
token (`TokenNotListed`) and its value is above zero. It is answered as a
call (`VenueCalls`): the policy admits exactly that call at the wallet as
the next leg of the same operation and charges nothing; the token must
still have a limit and no payee list in the mandate. What bounds the
deposits is the owner's allowance to the wallet (one budget, as for every
venue's spender). Every other function of the wallet is out of the
agent's reach: the decoder answers none of them, and the wallet is a venue
place, which no mandate of the account may name [V
`test_gateway_theWalletsOtherCallsAreOutOfReach`,
`test_gateway_aMandateNamingTheWalletIsRefused`]. That holds `addDelegate`
in particular: a delegate signs intents over the whole balance, outside
the mandate.

**What the decoder cannot hold:**

- **Circle asks once.** Circle's service asks the account
  `isValidSignature` once, when the agent requests the transfer, on a
  block up to about five minutes old; then it signs the burn with its own
  key. A revoke or a pause of the mandate stops only the intents Circle has
  not accepted yet [V Circle's documentation of ERC-1271 for Gateway, read
  on 2026-12-18; `test_gateway_aPauseOrARevokeStopsOnlyWhatCircleHasNotAccepted`
  against the stand-in].
- **The charge is not given back.** The mint comes first, on the
  destination; the burn here may come up to `maxBlockHeight`. Whether an
  intent was used cannot be read for good from this chain, so its charge
  is not given back, as an order's is not: the budget is whole again with
  its next period, and a total counts it for good [I].
- **The deposited balance** is held in Circle's upgradeable wallet and
  comes back by a transfer or by the depositor's withdrawal, which waits
  about seven days.

**Other functions.** `untouched(account, order)` is true while the wallet
has not burned the intent's spec (`isTransferSpecHashUsed`, the hash of
the spec's byte encoding); an untouched intent may have been minted
already. For a deposit it is false. `checkConfig(config)` returns true or
reverts `InvalidConfig`: a lifetime of one second to an hour, one to
sixteen routes, none twice, a minter and a token on each destination, and
a source token the wallet supports (`isTokenSupported`, which `judge` may
not ask in validation).
`judge` reads all sixteen routes in 27,916 gas, of the 150,000 the policy
gives a decoder [V `test_theJudgmentAtTheLimits_isInsideTheGasBound`].

## JobEscrowDecoder

`contracts/src/venues/JobEscrowDecoder.sol`. `IVenueDecoder` and
`IVenueRefund` for work paid
through a job escrow of [ERC-8183](https://eips.ethereum.org/EIPS/eip-8183)
(a draft standard) [V source]. A client opens a job for a provider and names an
evaluator; the client's money waits in the escrow; the evaluator's word
releases it to the provider or sends it back. The account is the client, and
the decoder judges the calls it makes as one. **On Arc testnet**, at
`0x63C043e2C40E708a92277c080E86Bdd327fa5596`, and for test networks only;
three jobs were run through it there on 2026-12-28, in the trial that
deployed it
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#a-trial-of-the-source-after-v010-pre5-2026-12-28)). The CLI's `job` commands make these calls
([`JOB_ESCROW.md`](JOB_ESCROW.md)), and the phone's review reads the mandate
that allows them.
`script/Deploy.s.sol` deploys it on Arc testnet, for the escrow
`0x0747EEf0706327138c69792bF28Cd525089e4583`, and records it as
`jobEscrowDecoder`.

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. Immutables: `venue` (the escrow, which is also `spender()`:
it takes a job's budget itself) and `token`, what the escrow's
`paymentToken()` answered when the decoder was created. The constructor
refuses an escrow or a token without code (`NotAnEscrow`).

**The config** is `abi.encode(Config{maxLife, providers, evaluators})`: the
longest a job may run, in seconds, and up to sixteen addresses on each list.

**The order** is the call itself. `judge` allows three, each with no native
value, and answers each as a call (`VenueCalls`): the policy admits exactly
those bytes at the escrow as the next leg [V source; one test for each rule in
`contracts/test/JobEscrow.t.sol`]:

| Call | Rule | Refused with |
|---|---|---|
| any | it is the ABI's one encoding of its arguments: no other offset, nothing after the end or in the padding | `NotTheCall`, or the decoding's revert |
| `createJob(provider, evaluator, expiredAt, description, hook)` | the provider is on its list and not zero | `ProviderNotListed` |
| | the evaluator is on its list and not zero, and is neither the account nor this job's provider | `EvaluatorNotListed`, `EvaluatorIsAParty` |
| | no hook: a hook is code the mandate did not pin | `HookNamed` |
| | the job ends at most `maxLife` after the operation: the answer's `notBefore` is `expiredAt` less `maxLife`, since validation may not read the clock | the EntryPoint, or `NeverEnds` for an end that is no time |
| `fund(jobId, optParams)` | `optParams` is empty; the call names the escrow's token, which the mandate must limit and may not pay to a list; the operation approved some of it to the escrow before, for this call alone | `NotTheCall`; the policy |
| `claimRefund(jobId)` | none: it can only return a budget to the job's client. Asked for this way, by the account itself, it returns the tokens alone | |
| every other function | refused, `reject` and `setProvider` among them, which the escrow would take from a client | `FunctionRefused` |

**What a job costs, and where it is charged.** The deployed `fund` names no
amount: it takes the budget the provider set last, and the provider may
change it until the job is funded. The decoder cannot read the job in
validation (ERC-7562), so it answers that the call takes what the operation
approved (`VenueCalls.AS_APPROVED`), and the approval is what is charged. The
agent funds a job in one operation of four legs:

```text
token.approve(escrow, amount)     charged like a transfer: the cap per operation, the budget, the total
policy.orderRegister(...)         the decoder judges the next leg; the policy asks for that approval and uses it up
escrow.fund(jobId, "")            takes the job's budget, at most the allowance
token.approve(escrow, 0)          without it the policy refuses the operation
```

If the provider raised the budget after the agent read it, `fund` reverts,
nothing is paid, and the charge stays, as for every operation that reverts.
If it lowered it, less is taken, the rest of the allowance is withdrawn, and
the charge is the amount approved
(`test_job_aBudgetChangedAfterItWasRead`). Two jobs in one operation take an
approval each (`test_job_oneApprovalPaysOneJob`), and one operation's approval
pays nothing in another of the same bundle
(`test_job_anotherOperationsApprovalPaysNothing`).

**What the rules rest on in the escrow** [V the verified source of the
implementation `0xA316fd02827242D537F84730F8a37D0BA5fd351a`, 21,560 bytes, code
hash `0x7054f89cadf92af85003313db92e9b29ef670ee2c7a20b5295cdddf66ecaa4b3`, read
on 2026-12-27; V the tests of `JobEscrowTradingTest`, run a second time on that
code by `JobEscrowDeployedTest`]: only a job's client funds it; a provider named
at creation and the evaluator cannot be changed; only the evaluator completes a
job, once its work is submitted; its rejection, and anyone's `claimRefund` after the job's end,
return the whole budget to the client.

**What the owner accepts with this venue.**

- **No standing allowance to the escrow.** The other venues take their tokens
  through an allowance the owner leaves; this one needs none and should have
  none. No job is funded from it (`test_job_aStandingAllowanceFundsNothing`),
  and it would be the escrow's to take, whose administrator can replace its
  code, and with it the token it pays in: `token` is what the escrow answered
  when the decoder was made, and a new code need not keep it.
- **The evaluators are the ones who pay.** A provider is paid on the
  evaluator's word, whatever was delivered. The list of evaluators is the list
  of whom the owner trusts to judge.
- **A listed provider is as good as a listed payee.** What a job asks for is
  the agent's own text, which no rule here reads, and a job that asks for
  nothing is done at once. An agent that turned against its owner could pay any
  provider on the list that way, up to the token's budget, and nobody else.
- **A pause or a revoke stops the next job and not a funded one.** What is in
  escrow stays there until the evaluator decides or the job ends; then anyone
  can return it to the account
  (`test_job_aRevokeDoesNotReachWhatIsInEscrow`).
- **The lists hold when a job is opened.** At `fund` the job's provider and
  evaluator are those it was opened with. A job the owner's key opened, or the
  agent under an earlier mandate, is funded like any other until it ends, and is
  charged like any other. An owner who rotates to narrower lists has the open
  jobs of the wider ones to think of
  (`test_job_theOwnersOwnJobIsFundedWhoeverItNames`,
  `test_job_aJobOfAnEarlierMandateIsFundedUntilItEnds`).
- **A refund returns to the budget only when the policy asks for it.** The
  agent calls `venueReclaim` with the `fund` it paid by; the policy calls the
  escrow's `claimRefund` and gives back the charge of what the account
  received, never more than the mandate paid for that job
  (`test_job_anExpiredJobsRefundReturnsToTheBudget`,
  `test_job_aRefundOfLessThanWasApproved`). It can be spent again, on another
  job too. A refund the account asked for itself, one somebody else asked for
  first and one that came with an evaluator's rejection return the tokens, and
  their charge stays: in the budget until its period turns, in a total for good
  (`test_job_aRefundIsTokensAndNotBudget`,
  `test_job_aRefundThePolicyDidNotAskForStaysCharged`).
- **The escrow can change.** It is an upgradeable proxy, and its admin can
  replace every rule above. What is in escrow at that moment is at stake, and
  the budget has counted it.

**Other functions.** `refund(order)` takes a `fund` as `judge` passes it, byte
for byte, and answers with the token, the hash `judge` named that call by, and
`claimRefund` of the same job; anything else reverts
(`testFuzz_decoder_theRefundOfAJob`). `untouched` is always false: a call is
made in its operation or not at all. `checkConfig(config)` returns true or reverts: one to
sixteen addresses on each list, none zero and none twice in its list, a
`maxLife` above the five minutes in which the escrow opens no job
(`InvalidConfig`), and an escrow still paid in the decoder's token
(`AnotherToken`).
`judge` reads the longest lists, the names last on them, with four kilobytes of
description in 20,560 gas, of the 150,000 the policy gives a decoder [V
`test_decoder_theLongestListsFitTheGasBound`].

## X402ChannelDecoder

`contracts/src/venues/X402ChannelDecoder.sol`. `IVenueDecoder` and
`IVenueChannel` for the payment channels of x402's `batch-settlement` scheme
[V source]. The account pays an amount into the scheme's escrow for one seller
and pays each request with a voucher; the seller claims from the channel what
the vouchers allow. The decoder judges the deposit and the two calls of a
withdrawal. **On four test networks** since 2026-12-31, at an address of its own
on each, since it holds the chain's USDC
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The CLI's `channel` commands use it
([`X402_CHANNELS.md`](X402_CHANNELS.md)), and the phone's review reads the
mandate that allows it. `script/Deploy.s.sol` deploys it where the chain has the
escrow, its collector and a USDC that takes EIP-3009 signatures of any length
(Base Sepolia, Sepolia, Arbitrum Sepolia, Arc testnet), and records it as
`x402ChannelDecoder`.

**State.** None: no storage, no upgrade path, no `delegatecall`, no
`selfdestruct`. Immutables: `venue` (the escrow), `spender` (its collector,
which brings a deposit in) and `token`, with the two signing domains. The
constructor refuses a collector of another escrow, and an escrow that names a
channel or hashes a voucher in another way than the decoder (`NotTheEscrow`).

**The config** is `abi.encode(Config{maxLife, maxWithdrawDelay, receivers})`:
how long a deposit can be taken, the longest `withdrawDelay` of a channel, both
in seconds, and up to sixteen sellers.

**The order** is a deposit, or the call itself [V source; one test for each rule
in `contracts/test/X402Channel.t.sol`]:

| Order | Rule | Refused with |
|---|---|---|
| a deposit, `abi.encode(Deposit{channel, amount, validBefore, salt})` | ten words, and the one encoding of them | `NotAnOrder`, or the decoding's revert |
| | the account is the channel's payer | `PayerIsNotTheAccount` |
| | no other key may sign the channel's vouchers | `PayerAuthorizerNamed` |
| | the channel is in the decoder's token | `AnotherToken` |
| | the channel's receiver is on the list and not zero | `ReceiverNotListed` |
| | its `withdrawDelay` is at most `maxWithdrawDelay` | `WithdrawDelayTooLong` |
| | it can be taken for at most `maxLife` after the operation: the answer's `notBefore` is `validBefore` less `maxLife` | the EntryPoint, or `AlreadyOver` for an end that is no time |
| `initiateWithdraw(config, amount)`, `finalizeWithdraw(config)` | the account is the channel's payer | `PayerIsNotTheAccount` |
| every other function | refused | `NotAnOrder` |

A deposit's digest is the token's hash of an EIP-3009
`ReceiveWithAuthorization` from the account to the collector. Its nonce is the
hash of the channel's name and a salt, so whoever submits it, the money goes
into that channel. The policy charges `amount` when it is registered and answers
for the digest while the mandate is in force, as for an x402 payment.

**A voucher** is `voucher(account, channel, amount, deposits)`: its hash in the
escrow's domain, and the digest of each deposit listed, at most sixteen
(`MAX_DEPOSITS`). Each is 54 bytes: the amount (16), `validBefore` (6) and the
salt (32).

**What the rules rest on in the escrow** [V the verified source of
`0x4020074e9dF2ce1deE5A9C1b5c3f541D02a10003`, code hash
`0xbaeca2aab3b55b232145a81b38b687084b986131651ea91da9e2c9f78e976145` on Base
Sepolia, and of its collector `0x4020806089470a89826cB9fB1f4059150b550004`, code
hash `0x0c2cfe8840e964588598801e8d109593fdc57e16d85f214653139c79186d1f3b`, read on
2026-12-27; V the tests of `X402ChannelTradingTest`, run a second time on that
code by `X402ChannelDeployedTest`]: only the escrow may call the collector; a
claim is held to the voucher's amount, counted from the channel's first day, and
to the channel's balance, and pays the channel's receiver whoever makes it; a
withdrawal and a refund pay the payer. The escrow has no owner and no upgrade
path.

**What the owner accepts with this venue.**

- **A voucher names no price.** A listed seller can claim all that vouchers
  allow, for whatever it served, and an agent that was misled can sign for the
  whole deposit. The loss stops at what was paid in, which was charged to the
  budget before (`test_channel_aVoucherIsHeldToTheCharge`).
- **What came back stays spent.** Only the payer may finish a withdrawal, so the
  policy cannot make that call and measure it. A withdrawal, a seller's refund
  and a deposit never taken return no charge: the budget is whole again when its
  period turns, and a total counts the deposit for good
  (`test_channel_theAgentWithdraws`,
  `test_channel_theRecordOfADepositIsNotGivenBack`).
- **A revoke stops the vouchers already given**, which is the owner's protection
  and the seller's risk (`test_channel_aRevokeStopsVouchersAndTheOwnerWithdraws`).
  The money in the channel is then the owner's to withdraw.

**Other functions.** `untouched(account, order)` is true while the token has not
seen the deposit's nonce, and always false for a call. `checkConfig(config)`
returns true or reverts `InvalidConfig`: one to sixteen receivers, none zero and
none twice, a `maxLife` above zero, and a `maxWithdrawDelay` within the escrow's
15 minutes to 30 days.

## VoucherValidator

`contracts/src/VoucherValidator.sol`. An ERC-7579 validator that signs nothing
but vouchers ([#673](https://github.com/postcryptum-research/agent-keys/issues/673)).
A seller claims with a voucher the agent signed off chain, the escrow asks the
account about it by ERC-1271, and Kernel hands the question to this module, which
the signature names. **On the same four test networks** since 2026-12-31, and
since 2027-01-01 at `0xfd7dA8ce089d9Fb911690a491bA2C0DF55c685A6` on each: its
code names the policy it answers for, so a new policy comes with a new
instance, and the one of 2026-12-31,
`0x06ba489DDe06CAc102082aC6a769F3906AC4597a`, answers for that day's policy.
The owner installs it once an account
(`owner add-vouchers`), and `script/Deploy.s.sol` records it as
`voucherValidator`.

**Why a validator.** Kernel v3.3 gives a permission's policies the hash alone in
an ERC-1271 check, and refuses a signature that carries a policy's part [V
`_checkSignaturePolicy` of the submodule's source; reported as
[zerodevapp/kernel#157](https://github.com/zerodevapp/kernel/issues/157)]. A voucher's hash says nothing
without the channel and the amount behind it. A validator is handed the whole
signature.

**State.** None, and no owner and no upgrade path. Immutables: `POLICY` and
`SIGNER`, the `AgentPolicy` and the `P256Signer` it reads; the constructor
refuses an address without code (`NoCode`). A new policy or signer needs a new
instance and an install of it.

**When it says yes.** All of it is read when it is asked [V source; one test for
each in `contracts/test/X402Channel.t.sol`]:

- the permission the signature names is installed on the account and not
  invalidated since, with this policy and this signer;
- its mandate is in its window, and the decoder is a venue of it, with the code
  the owner pinned and paused by nobody;
- the hash asked about is the one that decoder arrives at for the channel and
  the amount, wrapped for this account on this chain. The form of a signature
  Kernel accepts on every chain is refused
  (`test_channel_noVoucherIsGoodOnEveryChain`);
- the deposits listed are registered under the mandate's current installation, in
  the channel's token, none twice, and add up to at least the amount;
- the permission's key signed that hash.

Otherwise it answers no, or the decoder reverts for data in no form it reads.
Everything in the signature but `r` and `s` is unsigned, and altering it gains
nothing: it says how to arrive at the hash the key signed and where its charge is
recorded.

**Who asked is not read.** The escrow asks at a claim, and before that the
seller's server or its facilitator asks by a plain call, before it serves. The
answer is the same to all of them, and the hash names the escrow and the chain.

**What it cannot do.** `validateUserOp` refuses every operation, so the module
gives nobody a way to act for the account (`test_vouchers_noOperation`). It is
asked in a seller's claim and not in an operation's validation, so it may read
the clock.

**Gas.** One answer costs 108,942 gas for a voucher that rests on one deposit and
294,320 for one that rests on sixteen [V `test_measure_gas_aVoucher` with
`--isolate`, 2026-12-28]; what a claim costs the seller is in
[`X402_CHANNELS.md`](X402_CHANNELS.md#for-a-seller).

## DemoCounter

`contracts/src/demo/DemoCounter.sol`. A demo target for the agent, after
the reference design's logger: it counts calls and records the caller, the
agent's smart account and not the bundler [V source].

**Who calls it, and when.** Anyone; in the demos and examples, the agent's
account calls `increment` [V `examples/agentkit/src/setup.ts`]. The tests
also send it plain value under a mandate's cap and budget [V
`contracts/test/AgentPermission.t.sol`].

**State.** `count`, the number of increments; no owner, no access control.
Value sent to it stays: it has no way to send it out [V source].

**Functions and events.** `increment()`: adds one and emits
`Incremented(by, count)`. `receive()`: accepts plain transfers. `count()`:
the getter.

**Base Sepolia.** `0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3`
(`demoCounter`) [V `contracts/deployments/84532.json`]. The one before it is
`demoCounterV2`. The first,
`demoCounterV1` (`0xD2Adc331B867435b82Ceba1D4f7f715eeF9FdbC1`), has code
that ends in the compiler metadata of an earlier build (solc 0.8.34), so it
is not byte-equal to what commit `175acbf3a3127e804a45a3e4dd097165f0a4c922`
compiles to; its source did not change from 2026-10-20 until `VERSION` was
added [V `cast code`, `git log`, 2026-11-24].
