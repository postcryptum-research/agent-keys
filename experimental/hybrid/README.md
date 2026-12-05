# The hybrid test: P-256 and one more signature

**An experiment.** It is deployed nowhere by this project, it is in no
deployments file, and no command or app installs it. Nothing here is audited.
It is the first step of what [`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md)
promises: to begin with a hybrid, the present P-256 signature together with a
second one, and to find out whether that is fit to be the project's
transitional scheme.

It lives outside `contracts/src` on purpose. Every contract there is a
deployable one with a `VERSION`, a place in the release tags and in the scope
of an audit (house rules 3 and 9). The contracts here are none of that.

## What is here

| File | What |
|---|---|
| `src/ISecondCheck.sol` | the second scheme's signature check, behind one interface |
| `src/HybridCheck.sol` | what the three modules share: a pair of keys, "both signatures or nothing", and the proof a second key gives before it is installed |
| `src/HybridValidator.sol` | the owner's side: a Kernel validator |
| `src/HybridRecoveryValidator.sol` | the same under its own address, for a cold recovery pair with one right: to change the root |
| `src/HybridSigner.sol` | the agent's side: a permission's signer, beside the policy |
| `src/HybridMigration.sol` | the owner's one operation that moves an existing account to these modules, on to others, or back |
| [`MIGRATION.md`](MIGRATION.md) | **how an existing account is moved**: what the owner prepares, the operation, what must not be left behind |
| `test/StandInCheck.sol` | **a stand-in** for the second scheme, and a faulty check |
| `test/AccountSetup.sol` | the account as this project creates it today, for the tests |
| `test/HybridValidator.t.sol`, `test/HybridAccount.t.sol`, `test/HybridMigration.t.sol` | the tests |

## The mechanism

- **Both, or nothing.** A module accepts a hash only with two signatures of
  it: the P-256 key's, as the present modules check it, and a second key's,
  checked by the second scheme. Breaking one scheme, or holding one key, is
  not enough.
- **The second scheme is fixed per instance.** Another scheme is another
  instance of the module. An account moves to it as it moves to any module
  today: the owner's `changeRootValidator` for the owner's and the recovery
  key, the owner's rotation of the permission for the agent's. The address
  does not change.
- **The mandate is untouched.** `AgentPolicy` judges what is signed, not how.
  The hybrid signer stands where `P256Signer` stands.
- **ERC-7562.** Validation may read no storage but the account's own, and a
  post-quantum public key may be thousands of bytes. So the account stores the
  hash of the second key (three words in all, under the account's key), and
  each signature carries the key. The second check holds no state and is
  called by STATICCALL.
- **A second key signs before it is installed.** A pair goes in only with the
  second key's signature of a digest that names the chain, the module, the
  account (and the permission) and both keys. A second key that cannot sign
  would lock what it is installed for: two keys are two ways to lose access.
- **A bad signature is a refusal, not a revert.** The signature is taken
  apart by hand; a second check that reverts, or answers with anything but
  the one word `true`, refuses.

## The second scheme is a stand-in

**Nothing here is post-quantum yet.** `test/StandInCheck.sol` is ECDSA on
secp256k1, the one other scheme the test framework can sign with. It stands
where a post-quantum check will, behind the same interface, so that the
mechanism can be tested before a scheme is chosen. No third-party code is
used.

## What the tests show

`forge test` in this folder: 32 tests [V 2026-12-05].

- **The migration.** An account with an owner key, a recovery key and an
  agent under a mandate, all on P-256, is moved to the hybrid by one
  operation of its present owner key. The mandate starts from what it had
  spent. The same step moves the account on to another scheme, and back.
  Five things a plan must not leave are each shown as the hole they are.
  The page is [`MIGRATION.md`](MIGRATION.md).

- **The owner's side.** One account, through the EntryPoint and Kernel, is
  moved from `P256Validator` to the hybrid by one operation signed with the
  present key, and on to a second instance of the hybrid. The address is the
  same throughout, and the funds with it. Once the hybrid is root the P-256
  signature alone moves nothing. The present validator is then taken off the
  account: left installed, it is a door that needs the P-256 key alone.
- **The agent's side**, on an account set up as this repository's own tests
  set it up, with the real `AgentPolicy`. The owner's rotation moves the
  permission to the hybrid signer. The agent then needs both signatures, the
  policy charges the operation against the budget as before, and a call the
  mandate does not list is refused with both signatures.
- **The recovery.** A hybrid recovery pair, installed with the one right to
  change the root, makes itself root and hands the account to the pair of a
  new device. Neither half of the pair does it alone, the pair moves nothing
  else, and it vouches for no message.
- **The modules alone:** install and its refusals, each half alone refused,
  the two signatures of different hashes refused, malformed input and
  arbitrary bytes refused without a revert (fuzzed), a flipped bit refused
  (fuzzed), a faulty second check refused.

Each rule was broken once on purpose and a test caught it, twenty-one breaks
[V 2026-12-05]. Ten in the modules: the second signature not checked; the P-256
one not checked; any second key taken instead of the account's; a second key
installed without having signed; the validator's install digest not naming the
account; a faulty check's answer decoded as a bool; the signer's install
digest not naming the permission, or the account; the P-256 signature alone
taken; the recovery pair vouching for messages. Eleven in the migration, listed
in [`MIGRATION.md`](MIGRATION.md).

## The order on a real account

One operation moves all three keys ([`MIGRATION.md`](MIGRATION.md)). The
owner's key and the recovery key move together, and the recovery is not
optional: a hybrid root with a recovery validator that needs the P-256 key
alone is bypassed through the recovery, and a validator left installed still
signs messages for the account with the P-256 key alone. The agent's key is
bounded by the mandate; moving it alone protects only what the mandate
already bounds.

## Not built, not measured

- A real second scheme: ML-DSA, which some hardware key stores already offer
  [I, [`docs/POST_QUANTUM.md`](../../docs/POST_QUANTUM.md)], and a hash-based
  candidate beside it. Their cost in gas and in bytes is not measured.
- What the second key adds to every signature. It travels in each one, since
  only its hash is stored: 32 bytes with the stand-in, the key's full length
  with a real scheme, on every operation of the agent.
- An account created on the hybrid from its first moment: as built, an
  account is created as today and then moved ([`MIGRATION.md`](MIGRATION.md)).
- A validation trace checked under ERC-7562, and whether a bundler takes the
  operation.
- Messages signed under a permission (x402 authorizations, orders): they are
  checked inside other parties' transactions, so the cost of a second check
  falls on them.
- The tools: the CLI holds no second key and the phone's review does not know
  these modules, so it refuses them. No tool builds the migration.
