# Redeploying the contracts

A checklist for deploying every contract again from one commit and
recording it, made from the redeploy of commit
`60e773be7c7f071a4e5a69f84e7af3697092a4ef` to Base Sepolia (84532) and
Sepolia (11155111). What is deployed where, with every earlier instance:
[`DEPLOYMENTS.md`](DEPLOYMENTS.md).

## When

- **In development**, before the first external audit or mainnet
  deployment, a fix to a contract is carried by the next redeploy, which
  gathers what changed since the last one: a redeploy is not made for each
  fix. Until it is made, `DEPLOYMENTS.md` says what the deployed instances
  lack. Every contract keeps `VERSION` 0.1.0 (house rule 9 in
  `CLAUDE.md`), so the commit an instance was built from is what tells two
  instances apart, and `DEPLOYMENTS.md` names it (house rule 3). Only test
  networks are deployed to.
- **From the first tag on** (the commit given to the first external audit,
  or deployed first to a mainnet), a change to a contract's bytecode raises
  its `VERSION` (house rule 9), and only an audited release tag goes to a
  mainnet (house rule 3). How a deployment on a mainnet answers a finding
  is a matter of its own: [`PRODUCTION.md`](PRODUCTION.md).

## Before the broadcast

1. **Master merged.** The commit to deploy is on master, and the branch for
   the record is made from it (house rule 1).
2. **Every contract's bytecode as intended.** `scripts/source-record.sh
   <the commit the current instances were built from>` names each contract
   whose bytecode differs; nothing should differ that the redeploy is not
   for. Against the commit to deploy it says that master builds every
   contract as that commit does.
   `scripts/deployed-code.py --check` says that the deploy scripts carry the
   code the tests and the proofs ran. A run of the scripts holds it too: forge
   runs a script with the code of the tests' build where one lies beside the
   deployed code, after `forge test` and after `forge build` too, and the
   script then stops before it sends anything and names `forge clean` as the
   way on: clean, then the script, with no build between them [V a run
   after `forge build --skip test` and one after `forge clean`, 2026-12-30,
   forge 1.8.5; V `compiledThroughIR` in `contracts/script/Deploy.s.sol`;
   `test/DeploymentsRecord.t.sol`].
3. **CI green on that commit**: `ci` (forge tests, `source-record`, clippy,
   the Rust tests, the fuzz targets, the ERC-7562 check), `kontrol` and
   `gitleaks` (`.github/workflows/`).
4. **A fork dry run on each chain.** The same command as the broadcast,
   without `--broadcast`, runs the script against the chain's state and
   writes the deployments file the broadcast will write:

   ```sh
   cd contracts
   REDEPLOY=true forge script script/Deploy.s.sol --rpc-url <the chain's RPC> \
       --sender <the deployer's address>
   ```

   `--sender` is the deployer that will broadcast: the paymaster's owner is
   whoever runs the script, and its address follows from it
   [V `contracts/script/Deploy.s.sol`]. Keep the written
   `deployments/<chainId>.json` aside and restore the tracked one
   (`git checkout -- deployments/<chainId>.json`). The modules have the
   same address on every chain; the decoder is deployed only where CoW's
   settlement has code.
5. **Gas on the deployer** on each chain. The script sizes each
   deployment's gas limit by the chain itself: it asks the chain's
   `eth_estimateGas` for the call to the CREATE2 deployer and adds 30%,
   and prints the limit beside each address [V `_deploy` and `chainGas` in
   `contracts/script/Deploy.s.sol`; `test/DeployScript.t.sol`]. forge's own
   estimate simulates under the `evm_version` the contracts are compiled
   for (`cancun`), not under the chain's rules: on a chain with EIP-8037
   (Glamsterdam: Sepolia since 2026-10-06), where a deployed byte costs
   1,530 gas of state gas instead of 200, it came out five to seven times
   too low, and the first deployment ran out of gas while its code was
   stored (2026-11-25, before the script asked the chain). With the
   chain's figure, a dry run against Sepolia gives `AgentPolicy` a limit
   of 48,273,733 gas; EIP-7825's cap of 2^24 applies to regular gas only,
   so such a transaction is valid [V the dry run, 2026-11-25; EIP-8037].
   The redeploy of 2026-11-26 was the first broadcast sized this way: on
   Sepolia `AgentPolicy` went out with a limit of 48,354,777 gas and used
   36,901,943 [V transaction
   `0x2d32ef7b1ea810ff4de1a24c441a6c5e336d81ec4bf9717d0d278efcffd56ea8`].
   Without an RPC to ask (a run with no `--rpc-url`), forge estimates as
   before. The addresses do not change: only the compilation decides them.
   **The RPC must answer an estimate that large.** Up to 2026-12-18 the
   policy's constructor created its install code, so one transaction stored
   two contracts' code: about 50 million gas on Sepolia on 2026-11-28, and
   more as the code grew:
   on 2026-12-17 it used 61,929,513 gas, sent with a limit of 81,148,839,
   the chain's estimate plus 30% [V transaction
   `0x92e9cb1e42dab7581bf65737d9a467d92f0a21f1eb9d8c16918c13b6c2462824`],
   and on 2026-12-18 63,040,363 gas, sent with a limit of 82,604,406 [V
   transaction
   `0xc98f1953cae42abaedb96e418513525482a0f817838c148410e49ae213e84390`].
   On 2026-11-28 a public RPC that answers no estimate or
   call past about 50 million gas left the script without the chain's
   figure; it fell back to forge's 9,691,531 and the transaction ran out of
   gas and reverted, creating nothing [V transaction
   `0x977f903bb653ab13776d3e724525d790a6b3d656675bfdcab87b6e63bebb2c7f`].
   Sent through an RPC whose estimate answered (50,251,322), it went out
   with a limit of 65,326,718 and used 49,854,484 [V transaction
   `0x28c2467102fa5e7a7f277a18e8cadceefd480e801069aacd4cf531cbe0d95b0d`].
   Since then the script refuses to broadcast a deployment for which the
   chain gave no estimate, naming it (`gasLimitFor` in
   `contracts/script/Deploy.s.sol`; the test
   `test_aBroadcastWithoutTheChainsEstimateIsRefused`); a run without
   `--broadcast` still lets forge size it, and prints "gas limit from the
   chain's estimate" beside each deployment that has one.
   **The policy's parts go first, each in a transaction of its own**
   (`PolicyInstall`, `PolicyViews`, `PolicyRecords`, then `AgentPolicy`;
   #251). The policy's constructor refuses a part without code, and the
   script takes every estimate before it sends anything, so it asks for each
   one with the code of what the run deployed before it, as a state override
   (`estimateRequest`; the test
   `test_theEstimateIsAskedWithWhatTheRunDeployedBefore`). The RPC must take
   a state override in `eth_estimateGas`. Asked for `AgentPolicy` alone on
   2026-12-22, every node answered "execution reverted" without it and
   gave a figure with it: 24,729,264 gas on Sepolia (a public node), 3,504,896
   on Base Sepolia, Arc testnet and BNB Smart Chain testnet, 3,505,084 on
   Arbitrum Sepolia [V the five chains' public RPCs, 2026-12-22]. The largest
   transaction on Sepolia is now `PolicyInstall`'s: 30,235,623 gas on a fork
   of it, sent with a limit of 39,919,219.

## The broadcast, per chain

```sh
cd contracts
REDEPLOY=true forge script script/Deploy.s.sol --rpc-url <the chain's RPC> --broadcast --slow \
    --private-key "$(cat <the deployer's key file>)"
```

`--slow` sends one transaction at a time and waits for its receipt. A run
that fails part-way has already rewritten `deployments/<chainId>.json` with
addresses that hold no code: restore the file (`git checkout --
deployments/<chainId>.json`) before running again, or the next run files
those empty addresses as superseded.

The key is the deployer's, read from a file outside the repository; it is
never written into a command that lands in a file. The deployer becomes the
owner of the new `WhitelistPaymaster` (the sponsor); to hand it to another
address, the deployer sends `transferOwnership(<address>)` to it. Then:

1. **The file.** The script rewrites `deployments/<chainId>.json`: every
   contract at its new address, each replaced one under the next versioned
   name (`agentPolicy` becomes `agentPolicyV10`, …). It equals the dry
   run's file.
2. **Each instance against the build**, at the commit it was built from:

   ```sh
   forge inspect <Name> deployedBytecode
   cast code <address> --rpc-url <the chain's RPC>
   ```

   Equal outside the immutable slots: `AgentPolicy`'s hold the
   `SafeNonceAssert` address and the addresses of its three parts,
   `WhitelistPaymaster`'s the EntryPoint,
   `CowSwapDecoder`'s CoW's settlement, its domain separator and its vault
   relayer.
3. **The decoder's code hash**, `cast keccak $(cast code <decoder> --rpc-url
   <the chain's RPC>)`, equals the hash `mobile/owner-core/src/facts.rs`
   names for that chain (`VENUES`). The phone compares the code a trading
   mandate pins with it; the domain separator names the chain, so each
   chain has its own hash.
4. **The transactions**: `contracts/broadcast/Deploy.s.sol/<chainId>/run-latest.json`
   lists them. That directory is a build output and stays out of the
   repository (house rule 7); the hashes go on `DEPLOYMENTS.md`, in full.
5. **The phone's review against the bytecode deployed.** The differential
   test that holds the phone's review of a mandate to
   `AgentPolicy.onInstall` ([`FUZZING.md`](FUZZING.md)) runs on a local
   chain whose contracts are installed from
   `signer/crates/agent-signer/tests/fixtures/chain-code.json` [V
   `Chain::install` in `tests/anvil_cli.rs`, `anvil_setCode`], and that
   fixture holds the build's code (`scripts/test-fixtures.py`, below). To run
   it once against what was deployed, with the fixture's addresses already
   the new ones: write the code from the chain (`cast code <address>`) of
   each of this project's contracts the fixture holds as runtime code
   (`p256Validator`, `p256RecoveryValidator`,
   `timelockedP256RecoveryValidator`, `p256Signer`, `agentPolicy`,
   `safeNonceAssert`, `demoCounter`) into its `contracts.<key>.code`, in the
   working tree only; check that `scripts/test-fixtures.py` (a plain run)
   names no entry behind the build; run the test; and restore the file with
   `git checkout`:

   ```sh
   cd signer
   cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_phone_reads_a_mandate -- --nocapture
   MANDATE_DIFFERENTIAL_CASES=20000 cargo test -p agent-signer --features insecure-software-keys --test anvil_cli the_phone_reads_a_mandate
   ```

   The plain run of the script passing on the chain's code is step 2 again
   for those six: it fills `AgentPolicy`'s immutable in with the fixture's
   `safeNonceAssert` address, so the deployed code and the build's are then
   equal byte for byte [V 2026-11-25, Base Sepolia: the plain run passed
   with the six written from the chain].

## The record: one pull request

Built on fresh master (house rule 1), and naming the commit that was
deployed.

- **The deployments files**, `contracts/deployments/<chainId>.json`, as the
  broadcast wrote them, and the variant `84532.enclave.json`: the same
  current instances, each replaced one under the next versioned name within
  that file, and its own paymaster history.
- **`docs/DEPLOYMENTS.md`**: the current tables, built from the commit with
  every contract's `VERSION`; the date and the transactions in full; the
  replaced instances moved to the earlier lists with the commit each was
  built from. `contracts/test/DeploymentsRecord.t.sol` fails while an
  address of the files is missing from the page.
- **The phone's facts**, `mobile/owner-core/src/facts.rs`: the current
  `AgentPolicy` in the lists of what each policy instance enforces
  (`PAYEE_POLICIES`, `TRADING_POLICIES`, `ID_POLICIES`: without its entry
  there the phone refuses a mandate with limits per ERC-6909 id), in
  `CARRY_POLICIES` with its runtime code hash, and in `BRAKE_POLICIES`
  where its code carries a guardian and the pauses to a mandate that
  continues one (#846: the CLI and the phone take an instance as one that
  does from that list alone, and until it is there a rotation sets both by
  calls of its own), the decoder of each chain with its
  code hash (`VENUES`), and every name a redeploy keeps as `<name>V<n>`
  marked as versioned in `CONTRACTS` (the test
  `every_key_of_the_embedded_file_is_accounted_for` fails on a key it
  cannot name). The CLI reads every `<name>V<n>` of the file by itself
  (`Deployments::superseded` in `agent-signer`): the earlier validators,
  recovery validators and signers stay refused as targets, and their keys
  readable for the checks before a root operation; so does a replaced
  staker of the account factory (`kernelFactoryStakerV1` on Arc testnet)
  as a target.
- **The CLI's fixtures**, `chain-code.json` and `trading-code.json` in
  `signer/crates/agent-signer/tests/fixtures/`: each project contract's
  `address` in `chain-code.json` set to its new one, then
  `scripts/test-fixtures.py --write` writes the build's code into both files;
  a plain run checks them, as CI does. The script writes code and never an
  address, and it writes `AgentPolicy`'s immutable from the fixture's
  `safeNonceAssert` address [V the script on the branch of #171]. The
  addresses matter: the phone's development build takes the local chain's
  facts from `84532.json` [V `for_chain(31337)` in
  `mobile/owner-core/src/facts.rs`]. The CLI's local-chain tests
  (`anvil_cli`) and the ERC-7562 job run on these fixtures.
- **The example configs**, `signer/agent.*.base-sepolia.json`: allow-list
  entries on the demo counter and on the policy itself (its x402 and
  `orderRegister` entries) name the new instances. The test
  `repository_configs_target_no_superseded_instance` fails on a target the
  deployments file keeps as superseded.
- **The policy's differential vector.** `testFuzz_differential_*` in
  `contracts/test/PolicyFuzz.t.sol` compare the source with the runtime code
  in `contracts/test/vectors/agent-policy-<chainId>-<address, in full>.hex`:
  that file becomes the new `AgentPolicy`'s code from the chain
  (`cast code <address> | tr -d '\n'`), `setUp` reads it, and
  `NONCE_ASSERT` there becomes the new `SafeNonceAssert`, which the
  instance holds as its immutable (`setUp` checks it). Exceptions the test
  made for rules the earlier instance lacked go with it ([`FUZZING.md`](FUZZING.md)).
- **`contracts/test/DeployScript.t.sol`**: the next versioned names it
  expects from the file as recorded.
- **The docs that state current addresses.** For each replaced address,
  `git grep -il <address>` finds them. A statement of what is current (a
  table of contracts, "the policy is at …", a config example, a demo's
  default) takes the new address. A record of a past run stays as it was: a
  transcript, a dated run record, the audit report, the recorded ERC-7562
  traces, the patches under `examples/`, the fuzz seeds. Where a record
  stands next to current text and could mislead, a short note says that it
  names the instance then current.
- **The checks**: `forge test --evm-version osaka` (then `git checkout --
  benchmarks/gas.json`), `cargo test` and `cargo clippy` in `signer/` and
  `mobile/owner-core/`, `scripts/test-fixtures.py` and the `anvil_cli`
  tests on the renewed fixtures,
  `gitleaks git . --redact --log-opts="--all" --exit-code 1`, and
  `scripts/source-record.sh origin/master`, which finds no contract source
  changed by the record.

## After: the owner's steps

Each changes rights or moves funds on a chain: an agent session prepares the
command and explains it, and the owner signs with the owner key (house
rule 5).

- **The paymaster.** `paymaster deposit --wei …` funds its EntryPoint
  deposit from the gas wallet; `paymaster stake --wei …` (the paymaster's
  owner) for bundlers that ask for a stake; `paymaster sponsor --budget …
  --max-per-op …` (the owner) lists each test account. These move funds and
  wait for the owner's word.
- **Each test account's root**: `owner set-root --agent <config> --validator
  <the new P256Validator> --retire <the superseded P256Validator>`, with
  `--to-phone <label>` for a phone's key or `--not-a-phone --new-key '<the
  owner key as the config names it>'` (`AGENT_CONFIG.md`), signed with the
  current owner key. `owner status` afterwards shows the new validator.
- **Each test account's recovery key**, where one is installed. The owner's
  commands on a recovery key use the current `P256RecoveryValidator` and
  `TimelockedP256RecoveryValidator` only [V `recovery_installed` in
  `agent-signer/src/recovery.rs`]: `owner add-recovery` installs the config's
  recovery key on the one its `recoveryDelay` asks for. The superseded recovery
  validator stays installed, with its grant of `changeRootValidator`, until
  `owner remove-recovery --earlier <its address>` takes the key off it,
  after `add-recovery` has installed the key on the current one [V
  `RemoveRecovery` in `agent-signer/src/main.rs`; the test
  `the_recovery_key_moves_to_a_redeployed_validator`; the run below].
  Until the key is moved, a recovery runs from the earlier validator: where
  no current one holds a key of the account, `owner recover`, with and
  without `--start`, uses an earlier one that the deployments file names
  and says so, and `health` and `owner status` name it [V `recovery_in_use`
  in `agent-signer/src/recovery.rs`; the test
  `a_recovery_runs_from_an_earlier_validator_after_a_redeploy`; #812]. Where
  more than one earlier validator holds a key of the account, the command
  guesses none: it lists them, the newest first, each with its key's
  fingerprint and its delay, and takes `--validator <address>` [V the test
  `two_earlier_recovery_validators_with_a_key_are_listed_and_one_is_named`].
  A command chooses its recovery validator once: the call that makes it the
  root, the nonce key that tells Kernel which validator checks the signature,
  and the check of the key about to sign are all of that one. Kernel does not
  compare the validator that signs with the one the call names, so a second
  choice that a node answered otherwise would have the operation name one
  validator and be signed through another [V the test
  `a_recovery_names_and_signs_through_one_validator`; #816].
  Only a validator that can sign a recovery is chosen. One whose install is
  older than the account's nonce floor (`invalidateNonce` moves the floor and
  leaves the install), or that no longer holds the grant of
  `changeRootValidator`, is named with the reason and passed over; `health`
  and `owner status` say the same, `owner remove-recovery --earlier` does not
  count it as the key the account is left with, and `owner replace-recovery`
  installs the same key afresh [V `recovery_cannot_sign` in
  `agent-signer/src/recovery.rs`; the test
  `a_recovery_validator_that_can_sign_nothing_is_said_and_not_chosen`; #818].
  `health` reads an earlier validator that holds a key as it reads a current
  one: which key, its delay, and a recovery that has started there, with the
  command that ends one that is not the owner's, `owner remove-recovery
  --earlier <its address>` [V the test
  `a_recovery_runs_from_an_earlier_validator_after_a_redeploy`; #821].
  The deployments file has to keep the earlier validator under its versioned
  name (`p256RecoveryValidatorV<n>`, `timelockedP256RecoveryValidatorV<n>`):
  one that the file does not name is not looked at.
- **Each permission**: `permission rotate --agent <config> --old-id <its id>
  --guardian <address or none> --paused <modules or none>`
  moves it onto the new `P256Signer` and `AgentPolicy`, with the config's
  allow-list already on the new instances; `--old-config` when the config no
  longer holds the venue terms the permission was installed with.
  `permission show` afterwards: every field `ok`. The rotation carries what
  was spent where the old instance answers for an ended installation
  (#287): each count per period where the budget period stays the same,
  and each total over the mandate's life whatever the period, since a
  total has no window (#487). A rotation that changes the period therefore
  starts each budget per period from zero and carries the totals, where
  the old mandate kept them; its `spent amounts:` and `totals:` lines say
  which, before the owner signs
  ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#a-total-over-the-mandates-life)).
  The old mandate's guardian and its pauses of the modules the new one
  keeps move with it: carried by the policy, each pause as whose it was,
  where both instances hold that code (#846), and put into the rotation's
  batch by the tool from the two options otherwise, a pause as the owner's
  (#838). The rotation's `guardian:` and `paused:` lines say which.
- **The validator of vouchers**, where the account pays through payment
  channels ([`X402_CHANNELS.md`](X402_CHANNELS.md)). Its code names the
  policy and the signer it answers for, so a redeploy that replaces either
  comes with a new instance, and the deployments file keeps the earlier one
  as `voucherValidatorV<n>`. After the permission's rotation `owner
  remove-vouchers` takes the earlier instance off and `owner add-vouchers`
  installs the current one. Between the rotation and these two steps the
  account pays through no channel: `channel pay` finds that the mandate is
  of another policy than the module speaks for, before a deposit is charged
  [V the tests `the_validator_of_vouchers_comes_off_whatever_the_file_says_of_it`
  and `requests_paid_through_a_payment_channel`].
- **The phone apps**, rebuilt so that they embed the new facts, and
  installed in place (`adb install -r`, `mobile/ios/install-phone.sh`);
  never uninstalled, since the app holds key handles
  ([`MOBILE_DEV_MODE.md`](MOBILE_DEV_MODE.md)). The regular build, not the
  development variant that knows the local test chain.

### A run of these steps (2026-11-26, Base Sepolia)

Account `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628`, moved from the
instances of 2026-10-20 and 2026-11-21 to the current ones. The CLI was
built from master `93ccd9814adcc10afa501517af275e40b49eb496`. Each owner
step is one operation signed by the account's owner key, with gas paid by
the account and delivered through the CLI's own `handleOps`; every
transaction succeeded [V the receipts, and the reads named with each step].

| Step | Command | Transaction | Read afterwards |
|---|---|---|---|
| The root | `owner set-root --validator 0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63 --retire 0xdA4cd5c37a5B888826A7A9e09dF6A9033A1550c2 --not-a-phone --new-key …` | `0x13989b281aa8b6d4da69e57539b6121fe0fda2122244b9d8f4b387c90256a45f` | `owner status`: the new validator is root, with the same key; `isInitialized(account)` on the retired validator is false |
| The recovery key, installed | `owner add-recovery` | `0x06ec2e32205520bc6b14400702f123d821c58167b5c4eaf5d4b3007050c6ce96` | `owner status`: installed on `0xb7a06e6c7B5cC9852578EF89f38d161C31218047`, may take root |
| The recovery key, off the earlier validator | `owner remove-recovery --earlier 0x63dd80Fc5E109A44fd179F85050487E02c5e6958` | `0xfa3eed7277707e565a311772b8ec606a68ceedc922b3a58dc410e4162cd5ebb7` | `isInitialized(account)` on the earlier validator is false, its key for the account zero |
| The permission | `permission rotate --old-id 0x73653032` | `0x9b8425edabc571a5798b2c928af569de5b67478ef865de358a27c9a3ed4e9d69` | `permission show`: policy module `0x530DD3C000b3939294072409834c4c4dd160BCd9`, every field `ok` |
| An agent operation | `op send` to the demo counter, signed by the agent key | `0x5fdecc0add779cf9186078a72df6fecb1b8078f7f4dda06e169598db31bb4de0` | the counter goes from 0 to 1; the mandate's `spent` rises by the operation's gas |
| The paymaster, funded | `paymaster deposit --wei 3000000000000000` | `0xc6aa137510cf4dbd04951d7340835572d5387ecafc10e61f1b44a8f0a5dd55b7` | the paymaster's deposit at the EntryPoint |
| The paymaster, the account listed | `paymaster sponsor --budget 2000000000000000 --max-per-op 300000000000000` | `0x6069d2344965adf3b02c86798144e966c18d0b84bad4160ed0891e76977b2a2b` | `sponsorships(account)`: that budget and cap |
| A sponsored agent operation | `op send --sponsored` to the demo counter | `0xb99ecb6bebaa48d3f4fc536ff040e3472a207238b34fbd7df9fdc8792e2a3c73` | the counter goes to 2; the account's balance is unchanged, the sponsorship's budget falls |

- **The order matters for the recovery key:** it stays on the earlier
  validator until it is on the current one, so the account has a recovery
  path at every step.
- **The paymaster starts empty.** A redeployed `WhitelistPaymaster` is a new
  contract: no deposit at the EntryPoint and no account listed. Its two
  steps are sent by the paymaster's owner, not by the account's.
- **`add-recovery` needs the config's `recovery` entry** (the key file's
  place). It reads the public half only, and the key stays cold.

Not run here: a root held by a phone (`--to-phone`), and `--old-config` for
a permission with venue terms.

### Moving permissions to the divided policy (2026-11-28)

After the redeploy of that day only `AgentPolicy` was new, so each account
needed one step: `permission rotate`, which removes the permission on the
old instance, installs the new one, and, where the mandate has venues,
gives each venue's allowance again (`--old-config` names the config the
old permission was installed from). The CLI was built from
`7d90989ec964cffe17e10427d93e0dee5a6b2e02` (#265). Each batch was
simulated first as the EntryPoint runs it; each step is one operation
signed by the account's owner key, delivered through the CLI's own
`handleOps`; every transaction succeeded, and the new mandate and the
removal of the old one were read afterwards [V the receipts; `configs` on
both instances].

| Chain | Account | Permission | Signed | Transaction |
|---|---|---|---|---|
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726331` → `0x61726333`, payments, with one budget | the phone | `0x4b9c840065559d1158a50de27051ad03f0c68fcad8516b9a4b3598e1c0f72d21` |
| Arc testnet | the same | `0x61726332` → `0x61726334`, CCTP's rules, `--old-config` | the phone | `0xcaa56dc2331c33f11a267f6c21ff6beb3a3adbe5e8e8cc988717649c388ee04f` |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `0x72637031` → `0x72637032`, five venues, `--old-config` | the phone | `0xb841f315f7e346fb4bd2e554e005c5830788ec2b96692649d3d27b1ff9861c57` |
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726330` → `0x61726335` | its owner key there | `0xfec5ac5e095aa90daa49c7ef3fef06088690c0c1713e42371af5d45d4a80df69` |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `0x73653032` → `0x73653034` | its owner key | `0x4194b37a6d288cadceccb568baa50431703dd899456902d580474ae62c1e0c80` |

- **`--old-id` must be the permission the account holds now.** Kernel
  refuses to remove one that is not installed
  (`PermissionDataLengthMismatch`): read it before writing the config. The
  new permission may keep the old id (the run of 2026-11-26 did) or take a
  new one (these did, to tell them apart in the records).
- **On Arc the native limits had to grow with one budget.** A payment of
  the face counts against the native cap per operation, so a mandate whose
  cap was 0 refuses every payment once it names the face: the cap became
  1 USDC (the token's cap) and the budget 7 USDC (gas and payments).
- Not moved on that day: the main account on Base Sepolia,
  `0xEdB645B14e2f952C5784e34949b58F0826fBc9E9`, whose root is still on the
  validator of 2026-10-20 and whose permissions are on the instance of
  2026-11-21. Its owner key is not one this run held; its owner moves it
  with the steps above.

### Moving permissions to the policy of 2026-12-03 (2026-12-05)

After the redeploy of 2026-12-03 and 2026-12-04 (#311) only `AgentPolicy`
was new again, with its `PolicyInstall`, so each account needed the same
one step, `permission rotate`. The CLI was built from
`d1ecd4a34c720af9c3ec00b8e90f67257d520290`; the phone's steps used the
Android owner app 0.4.10 (core 0.3.11). Each old permission was read
first, installed and equal to its config; each step is one operation
signed by the account's owner key, delivered through the CLI's own
`handleOps`; every transaction succeeded, and the new mandate and the
removal of the old one were read afterwards [V the receipts;
`permission show` with the old and the new config of each].

| Chain | Account | Permission | Signed | Transaction |
|---|---|---|---|---|
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726333` → `0x61726337`, payments, with one budget | the phone | `0xb382ce076d04740288e09ae55333877c1c708c5b5e8993bb191515879e23548a` |
| Arc testnet | the same | `0x61726334` → `0x61726338`, CCTP's rules, its guardian named again | the phone | `0xda8bbf7f4331a84ab77a84b735a64c14456d9b415a5e76bd1458493a15ac2602` |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `0x72637033` → `0x72637034`, six venues, its guardian named again | the phone | `0xd07baeb600b5b5375ca3e840ddfbaaf9a7911ab5aacd5005ae53cfb96ccc8e9b` |
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726336` → `0x61726339`, the counter and a Safe through its judge, its guardian named again | its owner key there | `0x24dc58bd2e850b3866b2640e6baa030f2a508b45c4825a0386d13a202b29cce7` |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `0x73653034` → `0x73653035` | its owner key | `0xd2f67bb2da4c2a4eaf45a38495026b19db091a0f97999f97f1c57e98aa0a8b8f` |

- **The counts started from zero, this once.** The instance of 2026-11-28
  has no view to ask, so it cannot be a predecessor, and the CLI says so
  before the owner signs: "starts from zero: the policy … predates #287:
  it answers for no ended installation".
- **A guardian moves with its mandate.** Three of the five mandates had
  one. The rotation names it again in the same operation, and the phone
  shows that call in bold.
- **The review marks what the agent picks and what no budget counts.**
  The Sepolia mandate has withdrawals at three venues. Since #310 the
  review says under each "Charged: nothing — this call counts against no
  budget" and marks each argument the agent picks; the laptop printed that
  review before the QR. Because of the marked lines the phone asked the
  owner a second time before it signed, listing the marked arguments [the
  owner's report of the run].

**The carry on a live network (#287).** The five steps above could not
show it, since the instance they left cannot be asked. So one mandate was
rotated once more, on the new instance. On Base Sepolia the agent's two
operations under `0x61726339` had charged 12,100,000,000,000 wei to its
native budget. The owner then moved that mandate to `0x61726341` on the
same policy, the terms as they were. The CLI printed "spent amounts:
carried over from 0x61726339 (its installation 0 on
0xA093527dD217A4BA397D611F3c3F161358fEEC9c) to 0x61726341". Read right
after the rotation, `configs` answered a spent amount of
12,100,000,000,000 wei for the new permission, and 18,150,000,000,000
after the agent's next operation [V read on 2026-12-05].

| Step | Transaction |
|---|---|
| The rotation `0x61726339` → `0x61726341` on the same policy, signed by the account's owner key there | `0x982f210ee111c4f04cf246fc468681bc060de8ecf5b7723d6245fb4b558a499f` |
| The agent's next operation under `0x61726341`, the counter | `0x849cf42412b4481bed98b8c0675fcfa159214be1000742a1fa626fe29d3ad657` |

**The agent's operations under the new mandates**, on 2026-12-05, each
signed by the agent's key in the secure hardware of the machine it runs
on. Each receipt was read afterwards.

| Chain | What | Result |
|---|---|---|
| Arc testnet | 0.1 USDC to a listed payee under `0x61726337`, through a public bundler | `0x32e48e933a7e01f55ed5a3149d42b962703438b2ef846045a97a32383db4a623` |
| Arc testnet | 0.1 USDC to an address the payee list does not hold | refused in the bundler's simulation: `AA23` with Kernel's `PolicyFailed(0)`; nothing sent |
| Arc testnet | a transfer by CCTP to another recipient than the account, under `0x61726338` | refused by the venue's decoder, which the CLI asks before the operation is signed; nothing sent |
| Sepolia | 1 USDC supplied to the Compound v3 USDC market for the account under `0x72637034`, charged to the USDC budget | `0x682e13265e44c1888346579ecb1502ad044970f89c50a82e2d3b336fdff884c3` |
| Sepolia | 0.5 USDC withdrawn from it to the account: a call no budget counts | `0xb9c3980fb8df4a42a34c787f7749909d8bde83a067c85d91fce3ad09e4a547ec` |
| Sepolia | a supply for another address | refused by the venue's decoder before the operation is signed; nothing sent |
| Sepolia | a CoW Swap order registered: 0.0002 WETH for at least 4 USDC, for 20 minutes; given to no order book. Its digest: `0xf2ea5445326acd26f644da3cc51fa3ac79ba5958ac3e9e34187a849d7ed51a97` | `0xa8e58e856272d6000a3fee3ceba60c575fecf7d47fedeab60b5638e7dd25b24d` |
| Base Sepolia | the counter under `0x61726339` | `0xf8a958b512c5d9d4d42342de81ee90570982254b3ddaf028435914d9735e24e7` |
| Base Sepolia | the counter through the Safe `0x99Cf13c58e1338d3517c83ea3304DF81d31C6612`, which the mandate's judge reads | `0xe6573f964b93504eae6528eb5dd0ee3351a130897071e6abf7d716c9b79cfc88` |
| Base Sepolia | a new owner of that Safe, through it | refused at `handleOps`: `AA23` with `PolicyFailed(0)`; nothing included |
| Base Sepolia | the counter on `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` under `0x73653035` | `0xe23f696a3ab093266708729dd0d098aeb9e3c6c101b2c9e1ab25bbd19bbf0077` |

Not run: a transfer by CCTP out of Arc testnet under the moved bridge
mandate. That account's root key had changed since its creation, and for
such an account the bridge recipe was not offered then (what decides it:
[`DAPPS.md`](DAPPS.md#with-a-rule-for-each-argument-deployed-for-two-contracts-and-run-on-sepolia)).
So the owner removed that mandate the same day, by `permission revoke` on
the phone: one operation that removes permission `0x61726338` and sets the
allowance it had given CCTP's messenger back to zero,
`0x5dae3b4cb395c168e4bfd248f40372ef8f80e8d340e3adc34283fa648a2f212d`.
Read afterwards, the permission is not installed, the allowance is 0, and
the payments mandate `0x61726337` is as it was [V read on 2026-12-05].

### Moving permissions to the policy of 2026-12-17

After the redeploy of 2026-12-17 (#470) only `AgentPolicy` was new again,
with its `PolicyInstall`: `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa` in
place of `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`. So each account
needed the same one step, `permission rotate`, and its owner made it the
same day. The CLI was built from master
`18f0a53094fb1c71bbe71b4e1f62c99ced7d3d06`; the phone's steps used the
Android owner app 0.4.12 (core 0.3.13). Each step is one operation signed
by the account's owner key, delivered through the CLI's own `handleOps`:
it removes the old permission, installs the new one and allows it
`execute`, names the mandate's guardian again where it had one, and on
Sepolia gives the six venue allowances again. Every transaction
succeeded, and after each `permission show --check` with the new config
answered `ok` on every line, with exit 0 [V each receipt, its block and
the calls of its operation, read from the chain on 2026-12-17; the output
of `permission show --check` in the run].

| Chain | Account | Permission | Signed | Transaction | Block, time (UTC) |
|---|---|---|---|---|---|
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726341` → `0x61726343`, its guardian named again: four calls | the owner's key, in secure hardware | `0x596b3497b1670554da52461ffdebd9fc54adfe1deaf17a671e4dc97c5e6cc5c7` | 72859518, 07:49:32 |
| Base Sepolia | the same | `0x61726343` → `0x61726344` on the new policy, with a period and a total (below), its guardian named again: four calls | the same key | `0xae2139a7a3100b44340d26e3e23ac34db8bc5c8f11941dec2cb7f2c1fb278f4d` | 72861791, 07:57:07 |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `0x73653035` → `0x73653036`: three calls | the owner's key, in secure hardware | `0x6886c0aea7324042f1dc39fa7b229c30b7ed5b4ae3a1e1239a7431fbb07c80e0` | 72861911, 07:57:31 |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726337` → `0x61726342`, payments, with one budget: three calls | the phone | `0x61b37582f2ea9c359f5ef45fa8b9d5336cab64612300006781e70dd7c52b6704` | 77773423, 08:03:02 |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `0x72637034` → `0x72637035`, six venues, its guardian named again: ten calls | the phone | `0x6c11c6d140145d5a5aeb89183b9b7d30e1ee6e7171b6d4176daeb89e91ca9543` | 12354856, 08:03:48 |

- **The counts moved with each mandate (#287).** The instance these
  mandates left answers for an ended installation, so each install off it
  names its predecessor: the old permission, its installation, and the
  code hash of the policy that kept it. On Base Sepolia the first
  account's `0x61726343` started from the 18150000000000 wei that
  `0x61726341` had spent, and the second account's `0x73653036` from
  50534301200000 wei and from 1000 units of USDC
  `0x036CbD53842c5426634e7929541eC2318f3dCF7e` [V read on 2026-12-17:
  `configs` on the new policy at each rotation's block and `tokenLimit`
  there, `spentBefore` and `tokenSpentBefore` on the old one]. On Arc
  testnet the counts were carried from the old permission's installation
  1, on Sepolia from its installation 0. There the budgets renew each day
  and a count is carried with its day: the old mandates' last charges
  were of 2026-12-15 on Arc testnet and of 2026-12-05 on Sepolia, so the
  agent's first charge of 2026-12-17 began that day's count [V
  `spentBefore` on the old policy and `period` on the new one, read on
  2026-12-17].
- **A guardian moves with its mandate.** Three of the five rotations name
  one, `0x52370eE170c0E2767B32687166791973a0dE7966`, in the same operation
  [V the `setGuardian` call in each; `guardian` on the new policy].
- **The phone showed its two rotations as mandates that continue.** Its
  review named the new policy "AgentPolicy (verified in this build)",
  showed the "Continues" row with the instance left behind as superseded
  and with the code hash its build knows, and the row "At most in all"
  (#468). On Sepolia the laptop printed the warning that the agent picks
  some arguments at three venues and that some calls are charged to no
  budget. What the phone showed, row by row:
  [`mobile/android/README.md`](../mobile/android/README.md#the-policy-of-2026-12-17-version-0412-core-0313).

**The first mandate with a total on a test network (#470).** The first
account on Base Sepolia was then rotated once more, on the new instance:
`0x61726343` → `0x61726344`, which adds a period of 86400 s and a total of
2000000000000000000 wei over the mandate's life. The CLI of that day sent
no carry across a change of period, so the counts started from zero, and
it said so before the owner signed: its "spent amounts:" line said that
`0x61726344` "starts from zero", and its "totals:" line that "every total
of 0x61726344 counts from zero", each with the reason. Since #487 the CLI
names the old installation for the totals across a change of period; this
one kept no total, so the new total would have started from zero all the
same. Read after the
rotation, `total(account, id)` on the policy answered
(2000000000000000000, 0) [V read at the rotation's block].

**The agent's operations under the new mandates**, on 2026-12-17, each
signed by the agent's key in the secure hardware of the machine it runs on, and by no owner
key. Each receipt was read afterwards.

| Chain | What | Result | Block, time (UTC) |
|---|---|---|---|
| Base Sepolia | the counter under `0x61726344`: from 16 to 17 | `0x2272a64e80862d6f786a5f765c0d1d332975a6f9d47474b6bcb06bb0226e9f62` | 72865065, 08:08:01 |
| Base Sepolia | the counter on `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` under `0x73653036`: from 17 to 18 | `0x4cac91f5334fa800bd888ab99e1e1a404c24d2237ccd7da35422bb1b640db829` | 72865108, 08:08:10 |
| Arc testnet | 0.01 USDC (10000 units of `0x3600000000000000000000000000000000000000`) to the listed payee `0x52370eE170c0E2767B32687166791973a0dE7966` under `0x61726342`, through a bundler | `0xced766c7caa9208a5ce1dbaf8749d64d9311285c6ebc484bd53043364f158c88` | 77774057, 08:08:19 |
| Arc testnet | 1 unit of it to `0x000000000000000000000000000000000000dEaD`, which the payee list does not hold | refused in the bundler's simulation: `AA23 reverted 0x3e4983f60000000000000000000000000000000000000000000000000000000000000000`, Kernel's `PolicyFailed(0)`; nothing sent | none |
| Sepolia | `supplyTo` of 1000000 units of USDC `0x1c7D4B196Cb0C7B01d743Fbc6116a902379C7238` (1 USDC) to the Compound v3 USDC market `0xAec1F48e02Cfb822Be958B68C7957156EB3F0b6e` for the account under `0x72637035`, through its rules' decoder `0x467b0caE921ceEaf64D832eFD242A2260e057E60`, charged to the token's budget | `0xca8e0b86148e4bd246e76405b4f19bf0c3aac6a06bae0e1a39cef6834be45cb5` | 12354878, 08:08:36 |
| Sepolia | `withdrawTo` of the same amount to the account: a call no budget counts | `0xeebb7d1993a61c787bc7e2baa17fbfeea49dd63ecf1913619862d3e75929676f` | 12354880, 08:09:00 |
| Sepolia | a `withdrawTo` that names another address than the account | refused by the venue's rules before anything was sent: "the rules of the venue 0x467b0caE921ceEaf64D832eFD242A2260e057E60 refuse this call" | none |

After the counter's operation under `0x61726344`, `permission spent` read
the budget and the total, with "15 window(s) left until validUntil
2026-12-31 00:00 UTC":

```
native: spent 6050000000000 of 2000000000000000000 (<1%); at most 1999993950000000000 more
native total: spent 6050000000000 of 2000000000000000000 (<1%) over the mandate's life
```

**What the run found in the CLI.** The build of
`18f0a53094fb1c71bbe71b4e1f62c99ced7d3d06` did not give that reading on
the node it asked: `permission spent` ended with "error code 4444: pruned
history unavailable: requested 36432544, earliest available 59000000".
The reading above was made with the fix of #482. The command only reads,
so nothing on a chain depended on it.

Not shown by these runs:

- **A total refusing a charge.** The one total set is
  2000000000000000000 wei and the agent charged 6050000000000 to it. That
  refusal is covered by the tests and proofs of #473 and #478, and by no
  live run.
- **The iOS owner app** was not built or run with these facts.

Each rotation removed its predecessor, so these accounts have no mandate
left on `0xA093527dD217A4BA397D611F3c3F161358fEEC9c` [V
`usedIds(account)` there is 0 for each account on its chain, read on
2026-12-17].

### Moving permissions to the policy of 2026-12-18

The redeploy of 2026-12-18 (#495) replaced `AgentPolicy` alone once more,
with its `PolicyInstall`: `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4` in place
of `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`. So each account again needed
one step, `permission rotate`, and none for its root, its recovery key or
the paymaster, and its owner made it the same day, between 07:37 and 07:43
UTC. Eight mandates moved. Four are those moved on 2026-12-17, off the
instance of that day. Four had stayed on earlier instances: the first
mandates of the accounts on Arc testnet and on Sepolia, installed with
those accounts on 2026-11-27 and 2026-11-26 and moved by no round since [V
the `AgentPolicySet` event of each on its instance, read on 2026-12-17],
and the mandates of two accounts created on Base Sepolia on 2026-12-12, on
the instance of 2026-12-03 [V their first operations,
`0xed229edb1a4ba6f1053dbe9c247ece64c2eae635a4464d097b872b38af0f3f99` and
`0xe8a515047348130287edcc95de58a0dff7d006036a1b6dc14c10ed6e99da2388`, each
with the policy's `AgentPolicySet` event, read on 2026-12-18]. A ninth step
added a mandate, for transfers by CCTP into Arc testnet. Each new mandate
is valid until 2027-03-31 00:00 UTC (`validUntil` 1806451200), where seven
of the old ones ended on 2026-12-31 and one on 2027-02-19. The other terms
are the old ones, the budget period among them: a rotation that changes
the period carries no count per period (and, by the CLI of that day, no
total either, #487).

The CLI was built from the sources of commit
`f10a22b12744660948b4b98809a0f4247a852a6e`: `signer`, `mobile/owner-core`
and `contracts/deployments` as they are there. The phone's steps used the
Android owner app 0.4.14 (core 0.3.15), the first build whose facts name
the current policy. Each step is one operation signed by the account's
owner key, delivered through the CLI's own `handleOps`. A rotation removes
the old permission, installs the new one and allows it `execute`, names
the mandate's guardian again where it had one, and on Sepolia gives the
six venue allowances again; the added mandate is installed, allowed
`execute` and given its venue's allowance. Every transaction succeeded,
and `permission show --check` with each new config answers `ok` on every
line, with exit 0 [V each receipt, its block, the calls of its operation
and the policy's `AgentPolicySet` event, read from the chain on 2026-12-18
at 08:52 UTC; `permission show --check` of the nine, run at 08:59 UTC].

| Chain | Account | Permission | Signed | Transaction | Block, time (UTC) |
|---|---|---|---|---|---|
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726344` → `0x61726346`, with its period and its total, its guardian named again: four calls | the owner's key, in secure hardware | `0xdd7ae5263c347f0777f893569e22ea4c0a0e1e03133e759c6de51ff2218e714b` | 73287828, 07:37:14 |
| Base Sepolia | `0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` | `0x64656d32` → `0x64656d33`: three calls | its owner key, in secure hardware | `0x93c495d41e62f02f2e35759a9893ac0b6e4837a53f3a0f02a36d272fe30101cf` | 73287888, 07:37:26 |
| Base Sepolia | `0x2F8bcBc474d842B69b97f6E85e13a7Cf8E0A7CB6` | `0x6b6c7331` → `0x6b6c7332`: three calls | its owner key, in secure hardware | `0x9b1ac6883f13fce87d98f4a2109ad8ffd49dd7d1982f752871f16c85c4e44222` | 73287953, 07:37:39 |
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726348` added beside `0x61726346`: CCTP into Arc testnet by rules (below), with an allowance of one budget to CCTP's messenger: three calls | the owner's key, in secure hardware | `0x40c2e2713aa943adc6e42743a5889fae2ea7c981f95f8e3bfb3f9a3532ed3b92` | 73288004, 07:37:49 |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `0x73653036` → `0x73653037`: three calls | its owner key, in secure hardware | `0xcd2205bb1e0e93ea7a83738d4a58fde93b75c50d30fdbe17dcb18b15842bac60` | 73288308, 07:38:50 |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726342` → `0x61726345`, payments, with one budget: three calls | the phone (the Android owner app 0.4.14, core 0.3.15) | `0x04c7c8fd83834e250ad3214924b760205b7eb5b04fdfe04efd22d3cc6096940f` | 77943533, 07:41:05 |
| Arc testnet | the same | `0x61726330` → `0x61726347`, the first mandate: three calls | the phone, the same app | `0x2971ad5e9664efba756ed422ac60cdb5bfd6b61351ff2e9a32f3a960d3098a23` | 77943622, 07:41:50 |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `0x72637035` → `0x72637036`, six venues, its guardian named again: ten calls | the phone, the same app | `0x524f34cbc0feafd4c9f437e504b09ed8ed55ba776b2f67b147a07690907aa0f3` | 12361441, 07:42:36 |
| Sepolia | the same | `0x636f7730` → `0x636f7732`, the first mandate: three calls | the phone, the same app | `0x399e02a8c41d6ee8b3a6d9f75da0ba778e1d1302cb7e7c1de350a6ecfdb44d4e` | 12361443, 07:43:12 |

- **The counts moved with each mandate whose instance answers for them
  (#287).** The instances of 2026-12-17 and 2026-12-03 answer for an ended
  installation, so each of the six installs off them names its
  predecessor: the old permission, its installation 0, and the code hash of
  the policy that kept it. On Base Sepolia `0x61726346` started from the
  6050000000000 wei that `0x61726344` had spent, `0x64656d33` from
  8190200550000 wei, `0x6b6c7332` from 8190590100000 wei, and `0x73653037`
  from 74734301200000 wei and from 4000 units of USDC
  `0x036CbD53842c5426634e7929541eC2318f3dCF7e`. On Arc testnet
  `0x61726345` started from 63365349405668040 wei and from 10000 units of
  USDC, 10000 of EURC and 1000 of cirBTC; on Sepolia `0x72637036` from
  45735465522 wei, 200000000000000 units of WETH and 1000000 of USDC [V
  read on 2026-12-18 at each rotation's block: `configs` and `tokenLimit`
  on the new policy, `spentBefore` and `tokenSpentBefore` on the old one].
  Three of these mandates renew their budgets each day, and there a count
  is carried with its day: the native counts and the USDC counts were of
  2026-12-17, those of EURC and cirBTC of 2026-12-15, that of WETH of
  2026-12-05, so the agent's first charge of 2026-12-18 begins that day's
  count [V the window each count is of, in the same views; after the
  agent's three operations on Arc testnet that day, `configs` and `period`
  there read 65707476450000000 wei, for the window of 2026-12-18 alone].
- **A total moved with its mandate, the first from one instance to another
  (#470).** `0x61726344` had a total of 2000000000000000000 wei over its
  life, of which 6050000000000 were charged. Before the owner signed, the
  CLI said what the new mandate takes over: "totals: the native total of
  0x61726346 carries 6050000000000 of its 2000000000000000000 from
  0x61726344". At the rotation's block `total(account, id)` on the new
  policy answered (2000000000000000000, 6050000000000) for `0x61726346`,
  and `totalSpentBefore` on the instance of 2026-12-17 the same for the
  installation that ended [V read at block 73287828]. A total has no
  window: it arrived whole, though the count beside it was of the day
  before.
- **The two first mandates start from zero.** The instances they left,
  `0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6` on Arc testnet (2026-11-27)
  and `0x530DD3C000b3939294072409834c4c4dd160BCd9` on Sepolia (2026-11-26),
  are from before #287 and answer for no ended installation. The CLI said
  so before the phone was asked: "0x61726347 starts from zero: the policy
  0xdA16ba0d5C8aC6D5599A444c1e1e3bCD6c97c0C6 of 0x61726330 predates #287: it
  answers for no ended installation", and the same of `0x636f7732`. The
  67596507431250000 wei spent under `0x61726330` and the 1900060800000 wei
  under `0x636f7730` are not counted under their successors [V `permission
  show` of the two old permissions at 07:14 UTC, before the steps;
  `configs` on the new policy at each rotation's block: spent 0].
- **A guardian moves with its mandate.** Two of the eight rotations name
  one, `0x52370eE170c0E2767B32687166791973a0dE7966`, in the same operation:
  the first row's and the trading mandate's on Sepolia [V the
  `setGuardian` call in each; `guardian` on the new policy].
- **Each mandate installed under the target rule of #495.** The current
  instance refuses, at install, a mandate that names a validator of the
  account or a module's `onInstall` or `onUninstall`. None of the nine
  does, and each installed [V the nine `AgentPolicySet` events of the
  current policy].
- **The phone signed four rotations.** Before each, the CLI printed the
  review that core 0.3.15 gives for the operation: the new policy as
  "AgentPolicy (verified in this build)"; for the two that carry counts, a
  "Continues" row that names the instance of 2026-12-17 as superseded,
  with the code hash the build knows for it,
  `0xd71d4d32001a03d77cadbb3884419a03584b92666f6d0ff9182114665cd584a2`; the
  row "At most in all", at 104 periods until 2027-03-31; and on Sepolia
  the warning that the agent picks some arguments at three venues and that
  some calls are charged to no budget. The phone answered each with a
  signature, which the CLI checked against the account's owner key before
  it delivered the operation [V the run's output]. What the phone's screen
  showed was not captured in this run; the app takes its review from the
  same core [I]. An earlier build refuses, outside its expert mode, a
  mandate on a policy it does not know, as the current one is to it [V
  `module_known` in `mobile/owner-core/src/review.rs`].

**The mandate added for CCTP.** Permission `0x61726348` of the first
account on Base Sepolia, beside `0x61726346`, lets the agent do one thing:
burn USDC at CCTP's messenger for the account's own address on Arc
testnet. Its allow-list holds the policy's own `orderRegister` and no
function of the token; it sends no value; its gas is bounded by
500000000000000 wei a day and 1000000000000000 wei over its life; USDC
`0x036CbD53842c5426634e7929541eC2318f3dCF7e` by 1000000 units an
operation, 5000000 a day and 5000000 over its life. Its one venue is
CCTP's messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA` through the
rules' decoder `0xC5135aC6A911B692173F2626dD57ff1D80d16F62`:
`depositForBurn` with the amount charged, the destination exactly 26 (Arc
testnet), the recipient the account, the token exactly USDC, no caller
named for the other side, no fee, standard finality. The operation that
installed it approved the messenger for 5000000 units, one budget [V
`permission show --check` of its config; the token's `Approval` event in
the transaction]. Why this account may send to its own address on Arc
testnet, and the transfers with what each event says:
[`CIRCLE.md`](CIRCLE.md#cctp-into-arc-testnet-2026-12-18).

**The agent's operations under the new mandates**, on 2026-12-18, each
signed by the agent's key and by no owner key. Each receipt was read
afterwards.

| Chain | What | Result | Block, time (UTC) |
|---|---|---|---|
| Base Sepolia | 1000000 units of USDC (1 USDC) burned at CCTP's messenger for the account's own address on Arc testnet, under `0x61726348`, through the rules' decoder; charged to the token's budget and to its total | `0xa46866edc1950ec1adaa0330751101a50a392b0008fa9960efde5791d1563000` | 73289860, 07:44:00 |
| Arc testnet | its mint: the agent delivers Circle's attestation to CCTP's MessageTransmitterV2 `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275` under `0x61726345`, through a bundler, the account paying the gas in USDC; 1000000 units minted to the account | `0xb036259453ee71d63614a94a1f2292978e4f57176199cdc9daa98d1c37dc9cd8` | 77946136, 08:02:47 |
| Base Sepolia | the second burn, the same | `0xb4f0e5cd27467007800b205f2c837ce2b019cf74c2776a8cf1e7ddeae50cc5f4` | 73296678, 08:06:44 |
| Arc testnet | its mint, delivered the same way | `0x6eee329644ee62746d1e07deb910e5a2c5aba50b0fc55327d32ed13e8b3d0985` | 77949177, 08:28:07 |
| Base Sepolia | the third burn, the same | `0xfcf84b44b5df305230945dfc63d641fe8e28a176730a1774b763eedcd8755a7e` | 73303194, 08:28:27 |
| Arc testnet | its mint, delivered the same way | `0x80c0227b0e2a1a5769c243f9cec6c2f3e8aea59fe6eb63603e0b0e82b49fe2bf` | 77951749, 08:49:33 |
| Base Sepolia | the same burn for another recipient, `0x52370eE170c0E2767B32687166791973a0dE7966` | refused by the venue's rules before anything was signed: the decoder answered `0xd5de82780000000000000000000000000000000000000000000000000000000000000002`, its `WordRefused(2)`, the third argument not being the account | none |
| Base Sepolia | that call sent straight to the messenger, outside the rules | signed by the agent's key and refused in validation, at `handleOps`: `AA23 reverted`, inner revert `0x3e4983f60000000000000000000000000000000000000000000000000000000000000000`, Kernel's `PolicyFailed(0)`; nothing included | none |

After the three burns the mandate's count for USDC read 3000000 of its
budget of 5000000 and 3000000 of its total of 5000000, and CCTP's
messenger had 2000000 units of its allowance left [V `tokenLimit`,
`tokenTotal` and the token's `allowance`, read on 2026-12-18 at 08:58
UTC]. The second refusal is the allow-list's: the messenger is no target
of this mandate, whoever the recipient is. That the recipient's rule
refuses in validation too, when an operation carries such a call past the
CLI's question, is shown by the contracts' test of the recipe [V
`test_recipe_cctp_whatTheRulesRefuse` in
`contracts/test/ProtocolRecipes.t.sol`, on a fork of Base Sepolia:
[`DAPPS.md`](DAPPS.md)], and by no live run.

Not shown by these runs:

- **An operation under the other seven mandates since their move.** The
  agent ran under the bridge mandate and under the payments mandate on Arc
  testnet.
- **A total refusing a charge.** No total was reached: the bridge
  mandate's stands at 3000000 of 5000000 units of USDC, the first
  account's at 6050000000000 of 2000000000000000000 wei. That refusal is
  covered by the tests and proofs of #473 and #478, and by no live run.
- **The iOS owner app.** No run of it with these facts is recorded
  ([`mobile/ios/README.md`](../mobile/ios/README.md)).

Each rotation removed its predecessor, so these six accounts have no
mandate left on an earlier instance [V `usedIds(account)` is 0 on every
earlier instance the deployments files name, for each account on its
chain, and each new permission's policy is the current one by Kernel's
`permissionConfig`, read on 2026-12-18 at 08:58 UTC]. One test account is
left as it is, by its owner's decision:
`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9` on Base Sepolia keeps its
mandates on the instances of 2026-11-21 and 2026-10-20 [V the same read:
`0x74727334` and `0x78347031` on `agentPolicyV9`, `0x77696e31` on
`agentPolicyV5`]. The accounts of the experiment in `experimental/hybrid`
and the throwaway accounts of the bundler tests were not part of these
moves: the first have their mandates on the instance of 2026-12-03, and of
the second, `0x51BBfc4414ce38e41193362aC4eda37CD3FD6Aed` on Arc testnet
has one on the instance of 2026-12-17, valid until 2026-12-24 [V the same
read, and `configs` on that instance].

### Moving permissions to the policy of 2026-12-22

The redeploy of 2026-12-22 replaced `AgentPolicy` on the five test networks:
`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17` in place of
`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`. Each account again needed one
kind of step, `permission rotate`, and none for its root or its recovery
key. The owner made thirteen the same day, between 17:28 and 17:49 UTC, on
seven accounts. The CLI and the phone's app were built from
commit `ea5430eae296c0994000895b512a826a35fd182f` (#555): the Android owner
app 0.4.22 with core 0.3.24, the first build whose facts name the current
policy. Each step is one operation signed by the account's owner key and
delivered through the CLI's own `handleOps`. Every one succeeded, and after
each `permission show --check` found the installed mandate equal to its
config [V each receipt and its `UserOperationEvent`, and Kernel's
`permissionConfig` of the old and the new permission, read through other
nodes than the run used].

| Chain | Account | Permission | Signed | Transaction | Block, time (UTC) |
|---|---|---|---|---|---|
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726346` → `0x6172634b`, the counter and a Safe | the owner's key, in secure hardware | `0xe4b3247970fe9b3c39bcf7d3fa2b2b0e92a410627e1ec53be20d0a2ee9e3ae2d` | 75193087, 17:28:06 |
| Base Sepolia | the same | `0x61726348` → `0x6172634c`, CCTP into Arc testnet | the same key | `0xdff2b7d6767c0ea9788998010373456ec374726b9d020b33cecb93667047f834` | 75193169, 17:28:22 |
| Base Sepolia | the same | `0x67777031` → `0x67777032`, Gateway transfers | the same key | `0xa1101de12fe2ad42d995d0c03cf965cb9d4616ad7e2affa58b52b7569c9b2195` | 75193261, 17:28:41 |
| Base Sepolia | the same | `0x67776d31` → `0x67776d32`, Gateway's mint | the same key | `0xf09cbab5254992a57136218d83f8385ebd91a6ab17318c7216a3ef0545b47cf1` | 75193345, 17:28:57 |
| Base Sepolia | `0x2F8bcBc474d842B69b97f6E85e13a7Cf8E0A7CB6` | `0x6b6c7332` → `0x6b6c7333`, the counter | its owner key, in secure hardware | `0xf0e6f6fd3983ae7a21f2c95183e050c97e83c0fadb756532f71eddbbe632d976` | 75193411, 17:29:11 |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `0x73653038` → `0x73653039`, x402 payments to one seller | its owner key, in secure hardware | `0x3e5644d758b7796dbf3e3fe57a2439552d341ca92723da100a95bfa03b030522` | 75193987, 17:31:06 |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x61726345` → `0x61726349`, payments | the phone (the Android owner app 0.4.22, core 0.3.24) | `0x3354d260d683fc4fa2d1b4cb14d9c8ceae116c34dde143a1b4c525be808c999e` | 78707076, 17:44:23 |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `0x72637036` → `0x72637037`, six venues | the phone, the same app | `0xfef10c36d1a17031c1732d91f5b3ae70ec80b7fa18a724980f52737bde76f218` | 12391163, 17:45:12 |
| BNB Smart Chain testnet | `0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE` | `0x62736331` → `0x62736333`, a swap at PancakeSwap | the phone, the same app | `0x51b643333aa2b32972a0d61155ba73e2a94513fb7d81194359a6101e887e7bde` | 150002396, 17:45:47 |
| Arbitrum Sepolia | `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0` | `0x61726231` → `0x61726233`, a swap at Uniswap | the phone, the same app | `0x107615e9cda4d4f2cb2cb7405d0aa8a93af4a3209483f61ab8f411ed29052784` | 340001619, 17:46:28 |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x67777031` → `0x67777032`, Gateway transfers | the phone, the same app | `0x4f04130ba8c45ff633c0d209ffac4eebacc8ef3f9fdaeb52fcd14eb79635ea82` | 78707406, 17:47:08 |
| Arc testnet | the same | `0x67776d31` → `0x67776d32`, Gateway's mint | the phone, the same app | `0xe56064d7d1cadfcc1f166767162c825dcb49994094bb50e9077ef1b5133a3330` | 78707475, 17:47:42 |
| Arc testnet | the same | `0x75737963` → `0x75737964`, USYC | the phone, the same app | `0xb6c3ba7426eac96d85674030212df6d6e50b59f8d9ff4729653eab3deda784cd` | 78707533, 17:48:11 |

**What the current policy made the new mandates say.** The terms are the old
ones but for these, which the instance of 2026-12-18 did not hold:

- **Who a token is paid to (#514).** Eight token entries were open, `"anyone"`,
  which the current policy refuses to install. Seven became `"none"`: the
  agent never transfers those tokens, and only the venue the mandate names
  charges them. One, stETH `0x3e3FE7dBc6B4C189E7128855dD526361c49b40Af` on
  Sepolia, has `approve` on the allow-list and now names one address, wstETH
  `0xB82381A3fBD3FaFA77B3a7bE693342618240067b`, the contract that wraps it.
- **A ceiling on the price per gas (#514).** Each config states its own:
  200000000 wei on Base Sepolia, 2000000000 on Sepolia, 800000000000 on Arc
  testnet, 1000000000 on BNB Smart Chain testnet, 400000000 on Arbitrum
  Sepolia. On Sepolia the figure the CLI proposes by itself, ten times the
  chain's fee estimate, was 9877090 wei at that hour, when the estimate was
  987709; the base fee had reached 633930004 wei in the week before [V 60
  blocks spread over seven days, read on 2026-12-22]. Where the fee swings
  that far, a ceiling proposed in a quiet hour stops the agent in a busy
  one: state it.
- **The paymaster (#514).** The mandate on Arbitrum Sepolia has a native
  budget of 0, so it names Circle's paymaster
  `0x31BE08D380A21fc740883c0BC434FcFc88740b58`, at 5000 USDC per ETH at the
  most; the paymaster's own price was 3000 [V `fetchPrice()`].
- **The end.** The two swap mandates end on 2027-03-31 00:00 UTC like the
  others; they ended on 2026-12-31.

**The counts and the totals moved with each mandate** (#287, #470), off the
instance of 2026-12-18. The bridge mandate, for one, arrived with 4000000 of
its total of 5000000 units of USDC charged, and the one on Arbitrum Sepolia
with 1000000 of 2000000 [V `permission show --check`, right after each
move].

**The agent's operations under the new mandates**, the same day, each signed
by the agent's key and by no owner key. Every one of the thirteen mandates
has carried one.

| Chain | What | Result | Block, time (UTC) |
|---|---|---|---|
| Base Sepolia | the demo counter, under `0x6172634b` | `0x56a40fff8082408e4c56c3813a1696276b7a4829da6644c69162aa658af16e8e` | 75194567, 17:33:02 |
| Base Sepolia | the demo counter, under `0x6b6c7333` | `0x764de33f3895beb77980ad53fdbf5b97d7a43f48f95f46ca8f70322e25b28bed` | 75194934, 17:34:15 |
| Base Sepolia | an x402 payment of 1000 units of USDC under `0x73653039`, registered | `0x3a17ae53adefb5bd3b604a1080f6ccf236ef06389f621d21cba1e559addbf4f7` | 75194719, 17:33:32 |
| Base Sepolia | the same payment, settled by the seller's facilitator; the seller answered | `0x053e9b414f2273136f5aae8479058448b2be87d07d9b38c4fc763d314ea58ce3` | 75194737, 17:33:36 |
| Base Sepolia | 1000000 units of USDC burned at CCTP's messenger for the account's own address on Arc testnet, under `0x6172634c` | `0x84264014a9a44617c4cb8d4d294fa79bc3e7a20715592b95002f572984ece9ab` | 75194795, 17:33:47 |
| Arc testnet | its mint, delivered by the agent under `0x61726349` through a bundler, 18 minutes 54 seconds after the burn | `0xdb5b53b1616746216c7d6af707c818c1c16f70d54cb009ef78509ecad290477d` | 78708073, 17:52:41 |
| Base Sepolia | a Gateway transfer of 1000000 units of USDC to the account on Arc testnet, registered under `0x67777032` | `0x79fc7d0b5e8767a1f63bbde187aa5362bf8045929c58a84f4728060a47b8f79a` | 75199725, 17:50:13 |
| Arc testnet | its mint, under `0x67776d32`, through a bundler | `0x21107f5ff9629312848bdc6fe6b5b9976b6ce072aad739701d8c4e656d44ba49` | 78707828, 17:50:39 |
| Arc testnet | 1050000 units of USDC deposited in Circle's Gateway wallet, under `0x67777032` | `0xd6eca7d898a2edf59c802a46a8b5ce696d739c85ca67dcd0747767068cf2c43a` | 78707936, 17:51:33 |
| Arc testnet | a Gateway transfer of 1000000 units to the account on Base Sepolia, registered under `0x67777032` | `0x3c71ec1b1fd5e5eed47d647d13ea2a642f11097bde9e996513a7556ba2155a02` | 78707983, 17:51:56 |
| Base Sepolia | its mint, under `0x67776d32` | `0x8f5c5166d00d1b602351b5a0c0d6758217807ea1eb370bb09ec250fbcd66a29d` | 75200288, 17:52:06 |
| Arc testnet | 1000000 units of USDC deposited at USYC's Teller, under `0x75737964` | `0x56d1ade4893e3519c1c1381b5fbe87e4112ad5e6be35784b1f7856ba825e9304` | 78707676, 17:49:23 |
| Arc testnet | all the USYC redeemed, the USDC to the account | `0x7b011dd796cbfe316d462ad87ab6ea17f462372f9ede0bce75d6fa03504dce2c` | 78707698, 17:49:34 |
| Sepolia | 0.0002 WETH swapped at Uniswap for 9195311 units of USDC, under `0x72637037` | `0x751f8582991a8de84f5a4210c26401b4595dac3da91a922495ecbb4e7ad02dc0` | 12391174, 17:47:36 |
| Arbitrum Sepolia | 500000 units of USDC swapped at Uniswap for 9532350766965991 wei of WETH, under `0x61726233`, the gas paid in USDC through Circle's paymaster | `0x007cb602f2c9b85687cd147caca195f8231566edb634c8a0ecbea738318fe99a` | 340001948, 17:48:04 |
| BNB Smart Chain testnet | 0.0002 WBNB swapped at PancakeSwap for 2093018952479703557 units of BUSD, under `0x62736333`; the agent had wrapped it at 17:47:43 under the account's first mandate, `0xbc4b059890a04773735257351645c888e60da064d84315d623a6f43ffbc226da` | `0x969bff5758cb37c8d68a9f7bec647b6bfdd9c483880c69cd3ce269805741ec24` | 150002871, 17:49:21 |
| Base Sepolia | the CCTP burn for another recipient, `0x52370eE170c0E2767B32687166791973a0dE7966` | refused by the venue's rules before anything was signed: `WordRefused(2)`, `0xd5de82780000000000000000000000000000000000000000000000000000000000000002` | none |
| Base Sepolia | that call sent straight to the messenger, outside the rules | signed by the agent's key and refused in validation: `AA23`, Kernel's `PolicyFailed(0)`, `0x3e4983f60000000000000000000000000000000000000000000000000000000000000000`; nothing included | none |
| Base Sepolia | a second burn, of 1000 units, with the total of `0x6172634c` used up | the same `AA23` and `PolicyFailed(0)`; nothing included | none |
| BNB Smart Chain testnet | the swap at a price under the mandate's lowest, 10 BUSD for 0.001 WBNB | refused by the CLI before anything was signed | none |

- **A total refused a charge,** which the runs of 2026-12-18 had not shown.
  The bridge mandate's total read 5000000 of 5000000 units after the burn:
  4000000 carried from the instance of 2026-12-18, 1000000 charged on this
  one. The next burn was the same call for less, within the cap and with
  4000000 units of the day's budget left, so the total is what refused it [V
  `permission show` after it; I the reason, since the policy names none].
- **The paymaster's bill is charged to the token.** The swap on Arbitrum
  Sepolia charged 673294 units of USDC: the 500000 sold, and 173294 for the
  most the gas could cost at the mandate's price. The paymaster took 108177
  in validation and gave 76540 back, so the gas cost 31637 [V the token's
  `Transfer` events; `permission show`]. The old mandate counted no bill, so
  a sale of the whole cap of 1000000 units, which it allowed, no longer
  fits.
- **Not shown by these runs:** an operation refused for its price per gas or
  for a paymaster the mandate does not name, both held by the contracts'
  tests ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price));
  what the phone's screen showed; the iOS owner app.

**What stays on the instance of 2026-12-18** [V `usedIds(account)` on every
instance the deployments files name, read on 2026-12-22 at 17:53 UTC]: the
four first mandates, `0x61726347` on Arc testnet, `0x636f7732` on Sepolia,
`0x62736330` on BNB Smart Chain testnet and `0x61726230` on Arbitrum Sepolia,
one kind of call each, which end by themselves; and the mandates of
`0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` and
`0x1204128332071656eb2fc339200E5CeF42301Cda` on Base Sepolia. The accounts of
the experiment in `experimental/hybrid`, and
`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9` on Base Sepolia, were not part
of these moves.

### Moving accounts to the instances of 2026-12-24

The redeploy of 2026-12-24 replaced the modules that hold the keys as well
as the policy: `P256Validator` `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`
in place of `0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`,
`P256RecoveryValidator` `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4` in
place of `0xb7a06e6c7B5cC9852578EF89f38d161C31218047`, `P256Signer`
`0x45bEDc30Fa5096c71A989006aB96d3268974538F` in place of
`0xd88d25Ca3e042A28893781935756ee90Bc2d2769`, and `AgentPolicy`
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37` in place of
`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`. So an account needed every
kind of step this time: `owner set-root` for its root, `owner add-recovery`
and `owner remove-recovery --earlier` where it holds a recovery key, and
`permission rotate` for each permission. Thirty operations moved seven
accounts on the five test networks: seven handovers of a root, five
recovery keys each put on a current validator and taken off the earlier
one, and thirteen rotations. Eleven were made on Base Sepolia on
2026-12-24 between 18:25 and 18:31 UTC, and nineteen on the other four
networks on 2026-12-25 between 06:47 and 07:44 UTC, each of those signed
on the phone. The CLI and the phone's app were built from
commit `19224c7b074ecb940d0f2b39fd9ef50ecdc4cab6` (#600): the Android owner
app 0.4.25 with core 0.4.1, the first build whose facts name these
instances. Each step is one operation signed by the account's owner key
and delivered through the CLI's own `handleOps`. Every one succeeded; after
each handover `owner status` showed the new validator, and after each
rotation `permission show --check` found the installed mandate equal to its
config [V each receipt and its `UserOperationEvent`, read through other
nodes than the run used; each account's root, recovery key and permissions
read from the chain after the moves].

| Chain | Account | Step | Signed | Transaction | Block, time (UTC) |
|---|---|---|---|---|---|
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | the root | the owner's key, in secure hardware | `0x6503fac30f93ba023533449ac50ecbe178c970c842b9bffee8e75e2df334c7fa` | 76074314, 2026-12-24 18:25:31 |
| Base Sepolia | the same | `0x6172634b` → `0x6172634d`, the counter and a Safe | the same key | `0x09905e1e21250a2abd206ba07df56314b110554baf284a5d96ebe0ca0babd130` | 76074443, 18:25:57 |
| Base Sepolia | the same | `0x6172634c` → `0x6172634e`, CCTP into Arc testnet | the same key | `0x9282455ad1b6671abf9686ece43a2c512421a5411928e5ef5fed47b5f39b2a8a` | 76074573, 18:26:23 |
| Base Sepolia | the same | `0x67777032` → `0x67777033`, Gateway transfers | the same key | `0xe4b8fdc8cde94546f2e929f9a3174e98e40491d1676c6d8dc07cce83398f01e5` | 76074707, 18:26:50 |
| Base Sepolia | the same | `0x67776d32` → `0x67776d33`, Gateway's mint | the same key | `0x0d485f70745d89a5d051c55e0b8b2897b6f80f31a437e83379c65191c3251d90` | 76074835, 18:27:15 |
| Base Sepolia | `0x2F8bcBc474d842B69b97f6E85e13a7Cf8E0A7CB6` | the root | its owner key, in secure hardware | `0x536f823be7ec62cbe71484849068b30a5f2045bfa803b3e4eae3680c6ad96da7` | 76074891, 18:27:27 |
| Base Sepolia | the same | `0x6b6c7333` → `0x6b6c7334`, the counter | the same key | `0xfaa4c4c6f856b58a2de20e268c75a710b90b3b9d42d976292aa00810a27c1c07` | 76074998, 18:27:48 |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | the root | its owner key, in secure hardware | `0xf9a8392a44a6335394ef5b755f28de015669004412360b5956459e121e990a73` | 76075395, 18:29:07 |
| Base Sepolia | the same | the recovery key onto the current `P256RecoveryValidator`, no delay | the same key | `0x0635bf5edc26df9ddbb5e0f2d17b72327d715e870dd565dd5a4605f8819515aa` | 76075466, 18:29:22 |
| Base Sepolia | the same | the recovery key off the earlier validator | the same key | `0xe3968cd2c19081ca4eab38f63186767b6942afe10b7d6fab33fce86f95c0890c` | 76075555, 18:29:39 |
| Base Sepolia | the same | `0x73653039` → `0x73653130`, x402 payments to one seller | the same key | `0x81635b3c3e5b3f11c1d06748afa117a2d780bee02cb4b547f6c2a07c2f7db357` | 76075720, 18:30:12 |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | the root | the phone | `0xda9cedb5fea8ae98a8daa08d063b9f4fc0f1420e8a43347c8bd87f3b6af8e095` | 79144074, 2026-12-25 06:47:13 |
| Arc testnet | the same | the recovery key onto `TimelockedP256RecoveryValidator`, a delay of ten minutes | the phone | `0x87f7bccbe21effeb9a8190e2159a10b6784e1ca7b092330d129ea32f77f80a78` | 79144126, 06:47:39 |
| Arc testnet | the same | the recovery key off the earlier validator | the phone | `0xe9754d0d43c956a80ee128c1affc2dbb9d335b351e1a325d5476cc30ddee7902` | 79144188, 06:48:10 |
| Arc testnet | the same | `0x61726349` → `0x6172634f`, payments in USDC, EURC and cirBTC | the phone | `0x0d324b8f480101ce265a496be644f44e54f8e86483a97302384303f4257b1f16` | 79144283, 06:48:57 |
| Arc testnet | the same | `0x67777032` → `0x67777033`, Gateway transfers | the phone | `0xbdb97bc46cf84a7bc800e1191b808f2da3e866df10e7d7e686fdde360a2a4c97` | 79144395, 06:49:53 |
| Arc testnet | the same | `0x67776d32` → `0x67776d33`, Gateway's mint | the phone | `0x7c80f2f83ade4f2af78125762031e2460874e3c5fa7ef271ecffd37b29edfc69` | 79144493, 06:50:42 |
| Arc testnet | the same | `0x75737964` → `0x75737965`, USYC's Teller | the phone | `0xced85b4a814cc06b133825b91987a20d56dd22ca7913889a16770aa23736e455` | 79144594, 06:51:33 |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | the root | the phone | `0xfbb4cbded723300244d777590be90f2758d8eb85b8a1926b4431d3442da4868a` | 12408155, 07:06:48 |
| Sepolia | the same | the recovery key onto `TimelockedP256RecoveryValidator`, a delay of ten minutes | the phone | `0x29cf710a27a35123dffb60715d48b613289d3ea20624ca666364e78e52bb23d3` | 12408159, 07:07:36 |
| Sepolia | the same | the recovery key off the earlier validator | the phone | `0x678db7e8698223c706c9bad254954db9dd21b75063d1a269f672392b35e6ccd3` | 12408163, 07:08:24 |
| Sepolia | the same | `0x72637037` → `0x72637038`, six venues: CoW Swap, Uniswap, Aave, CCTP, Compound and a Uniswap position | the phone | `0x1d791fe77409036d2a5e5a596657217b05a6955d8344ae3ea6d9c623e9a71166` | 12408296, 07:37:00 |
| BNB Smart Chain testnet | `0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE` | the root | the phone | `0x680c5537bed966ab8196e0e1a007d861f1c3b3a2dee99be6862e3920816fc6fd` | 150496563, 07:38:27 |
| BNB Smart Chain testnet | the same | the recovery key onto `TimelockedP256RecoveryValidator`, a delay of ten minutes | the phone | `0x00bdedd9d3d182b913cb8254a54765f1c9136150c361a828755c14bc56f20a3a` | 150496646, 07:39:05 |
| BNB Smart Chain testnet | the same | the recovery key off the earlier validator | the phone | `0xe9cc84b858adf93e09068765922563ed49cae45e7d27f6bd3479e1a511800fa3` | 150496749, 07:39:51 |
| BNB Smart Chain testnet | the same | `0x62736333` → `0x62736334`, swaps at PancakeSwap | the phone | `0xd3e6ef8a4848c41d1a52585401d2c974c914ff74c751529e599e977fd22469a7` | 150496906, 07:41:02 |
| Arbitrum Sepolia | `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0` | the root | the phone | `0x00c5f7195e8a0a95572805c155c6ffcdd6990b7e421da8aceb58268ad7ac5025` | 340829744, 07:41:40 |
| Arbitrum Sepolia | the same | the recovery key onto `TimelockedP256RecoveryValidator`, a delay of ten minutes | the phone | `0xfd72192a0c14b59f243c7056146344d7f6437d2ebab2788fd546f1881fa75fcf` | 340829854, 07:42:11 |
| Arbitrum Sepolia | the same | the recovery key off the earlier validator | the phone | `0xb7ca54f21361139ab41fe851fd4829d0ef48e93742788b9d2b82d7542bf9a8d1` | 340829992, 07:42:47 |
| Arbitrum Sepolia | the same | `0x61726233` → `0x61726234`, swaps at Uniswap with the gas in USDC through Circle's paymaster; its USDC total raised | the phone | `0x619374f3378bcf3dc3e069749e67f82db6ccfc3c66f8dc76f0be3c326c2e3bef` | 340830256, 07:43:54 |

Two starts on Sepolia stopped before a QR was shown, one on the public
node's time limit and one on its internal error. Nothing had been signed;
the steps were run again, the rotation through another node.

On BNB Smart Chain testnet and Arbitrum Sepolia the CLI's print of the
review did not compare the rotation with the mandate it replaces. The
public node no longer served the earlier state that the print's search
for the install's block reads, and the print does not take the command's
`--from-block` (#611). The rotation itself read the install from the
policy's logs with that flag, and the phone compares with its own record,
not with the print.

**What is different from the mandates and keys as they were.**

- **The recovery key of the phone's accounts waits.** On the four of
  them, on Arc testnet, Sepolia, BNB Smart Chain testnet and Arbitrum
  Sepolia, it is on `TimelockedP256RecoveryValidator`
  `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860` with a delay of ten minutes,
  the least a test network's instance takes, where it took the account
  over at once; the review says so in a bold row, "Short recovery delay".
  The account `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` keeps a recovery
  key without a delay (`"recoveryDelay": "none"`), and
  `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` on Base Sepolia holds none,
  as before.
- **One total was raised:** the USDC total of the swap mandate on Arbitrum
  Sepolia, from 2000000 to 4000000 units. 1948210 of the 2000000 were
  used, so the mandate as it was would have refused the agent's next
  swap; the one made after the move brought the count to 2226663 [V
  `permission show`]. It is the one term of these moves that loosens.
- **The phone had no record of the mandates it replaced.** Its seven
  rotations ended the mandates it had signed on 2026-12-22 from the
  owner app 0.4.22 (the moves of that day, above), and an app keeps what
  it signs from 0.4.24 on (#514). An app updated from before the records
  starts with none: at the first rotation of each mandate it compares
  nothing, reads "Not one this phone signed" in bold, shows the new
  mandate whole and asks a second confirmation
  ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)) [I from the two
  builds; the phone's screen was not recorded]. So the raised total was
  before the owner as a term of the new mandate, 4 USDC, and not as a
  raise. The comparison that names a raise was the CLI's print, which
  reads the replaced mandate from the chain, and on Arbitrum Sepolia
  that print could not read it (#611). The mandates signed in these
  moves, from the app 0.4.25, are kept, and the next rotation of each is
  compared with the phone's own record [V for one of them, next; I for
  the others, the same way].
- **The comparison was then seen on the phone, on a fork.** At 08:24 UTC
  on 2026-12-25 a rotation of `0x61726234`, the swap mandate on Arbitrum
  Sepolia that the phone had signed forty minutes before, was prepared
  against a local fork of that chain: the same mandate under another id,
  its USDC total raised from 4000000 to 5000000 units. On the fork the
  account's owner nonce was moved far ahead first, so that a signature
  made there fits no real chain. Under "Against the mandate it replaces"
  the phone named the installation it compared with, showed one row in
  bold with a warning sign, "USDC (verified in this build) total raised:
  from 4 USDC to 5 USDC" after the token's address, and under it
  "Unchanged: 18 term(s); the rows in bold above let the agent do more
  than before". On Sign it asked "Are you sure?", repeated that row and
  offered Refuse and "Yes, sign". The owner refused: nothing was signed
  and nothing was sent [V the phone's screen as the owner saw it, the
  owner app 0.4.25 with core 0.4.1, and the CLI's "the phone refused";
  the CLI's print of the review carried the same row].
- **One total arrived used up.** The bridge mandate on Base Sepolia,
  `0x6172634e`, carries 5000000 of its 5000000 units of USDC: it is
  installed and refuses every charge to that token until a later rotation
  raises the total, which `permission rotate` said before the owner signed.
  The owner raised it on 2026-12-25 (below).
- **Every other term is as it was:** each limit, token, venue, payee and
  end. The rotations read the transaction that installed the mandate they
  end, since the paymasters it names are in no other place (AK8-07).

**The counts and the totals moved with each mandate** (#287, #470), off the
instance of 2026-12-22. The Gateway mandate on Base Sepolia, for one,
arrived with 4044000 of its total of 20000000 units of USDC charged [V
`permission rotate`'s `totals:` line before the owner signed, and
`permission show --check` after].

**The agent's operations under the new mandates**, each signed by the
agent's key and by no owner key.

| Chain | What | Result | Block, time (UTC) |
|---|---|---|---|
| Base Sepolia | the demo counter, under `0x6172634d` | `0x00d3d7d31ed938e89ac02949efcc9820582d9665b22d1069abdcdf14db5cde0d` | 76078207, 2026-12-24 18:38:30 |
| Base Sepolia | the demo counter, under `0x6b6c7334` | `0x229f45e5b50945d6ac46d91d5745e8da402198245c5e4dca4678c797c21e66d1` | 76078425, 18:39:13 |
| Base Sepolia | an x402 payment of 1000 units of USDC under `0x73653130`, registered; the seller offered twenty-two options, and the CLI took the cheapest within the mandate's cap | `0x106af4b2a4bd70ac69548e7943325aa2c4895ba3b254b7d0120f38b4b30d584c` | 76078351, 18:38:59 |
| Base Sepolia | the same payment, settled by the seller's facilitator; the seller answered | `0xcd9f3eeb9868be64fc4c4b9bd2946c13d915f588efdf692233b268af17bd64f5` | 76078368, 18:39:02 |
| Base Sepolia | the same payment asked with `--max-amount 0` | refused by the CLI before anything was registered or signed | none |
| Base Sepolia | a CCTP burn for another recipient, `0x52370eE170c0E2767B32687166791973a0dE7966`, under `0x6172634e` | refused by the venue's rules before anything was signed: `WordRefused(2)`, `0xd5de82780000000000000000000000000000000000000000000000000000000000000002` | none |
| Base Sepolia | that call sent straight to the messenger, outside the rules | signed by the agent's key and refused in validation: `AA23`, Kernel's `PolicyFailed(0)`, `0x3e4983f60000000000000000000000000000000000000000000000000000000000000000`; nothing included | none |
| Base Sepolia | a burn of 1000 units, with the total of `0x6172634e` used up | the same `AA23` and `PolicyFailed(0)`; nothing included | none |
| Arc testnet | a deposit of 1000000 units of USDC at USYC's Teller under `0x75737965`, charged to the token's budget; it gave the account 870627 units of USYC | `0x271e1e4c76961f9c0d336ac776decc05d79b266ce2502865c01f57c602ee9573` | 79146028, 2026-12-25 07:03:30 |
| Arc testnet | the redemption of those 870627 units, charged to no budget, which the phone's review of the mandate says of that call in bold | `0x567b270c6f9a84ceb6d84c13a4d875c9ffd9d5a95167e743bad778da032cc26e` | 79146055, 07:03:43 |
| Arc testnet | a payment of 1000 units of USDC under `0x6172634f` to `0x52370eE170c0E2767B32687166791973a0dE7966`, one of the two payees the mandate lists for that token | `0x93db37aecc17b2c922f789befc41498b299faf5477ffbc506d2ef22e657d9507` | 79148729, 07:26:00 |
| Arc testnet | Gateway, out of Arc testnet: a deposit of 1050000 units of USDC into Circle's Gateway wallet under `0x67777033`, not charged | `0xcefebad4d1ccc55d99b910d7660be04a5d6926afd01ba47294ec30be3e627d3b` | 79146465, 07:07:08 |
| Arc testnet | a transfer of 1000000 units to the account itself on Base Sepolia, registered; the policy charged 1003850 units, the amount and Circle's fee at the most it may be | `0xef50b96df24dd105ad2a5e5b1b1cbf2a1fe20381e8ec9690c95e6bf600628ef4` | 79146508, 07:07:30 |
| Base Sepolia | that transfer, attested by Circle and minted by the agent under `0x67776d33` | `0x7611bc908cd9b9f2906ef381c22657dc3905f40516e2956202293b6801aae615` | 76302961, 07:07:41 |
| Base Sepolia | Gateway, into Arc testnet: a deposit of 100000 units under `0x67777033`, not charged; Circle counted it about eighteen minutes later | `0x22f36cd35fbaa9ad0f8772fd949f712773f19d98188a013a5f16e6f4778f6877` | 76302516, 07:06:12 |
| Base Sepolia | a transfer of 1000000 units to the account itself on Arc testnet, registered; the policy charged 1011000 units | `0x3a1b94983297722e375c4eb013bcc47d50cac067eb4741b4d73cadff321e7884` | 76308059, 07:24:40 |
| Arc testnet | that transfer, attested by Circle and minted by the agent under `0x67776d33` | `0xf7e9a8db2a26185947c10d6d13ea2c346d98aadb7a0b0e306f60b13c43557d21` | 79148618, 07:25:05 |
| Sepolia | a sale of 200000000000000 wei of WETH for 8891414 units of USDC at Uniswap under `0x72637038`; the agent asked at least 8846956, and the mandate's least for that amount is 4000000 | `0x9f89894cc1402011a16fa1bd8aac1f0219cc10d46c5f39769a6a417d652e269f` | 12408364, 07:50:48 |
| Arbitrum Sepolia | a sale of 100000 units of USDC for 690074461959559 wei of WETH at Uniswap under `0x61726234`, the gas paid in USDC through Circle's paymaster `0x31BE08D380A21fc740883c0BC434FcFc88740b58` | `0x2b9c2e6e48b05f9352f15a3ace41388b9439ca340f0639a6ced101b3e0f7e21f` | 340831874, 07:51:14 |
| Arbitrum Sepolia | the same sale after the recovery drill below, under the same `0x61726234`: 100000 units of USDC for 33435633537875 wei of WETH; the agent asked at least 33268455370185, and the mandate's least for that amount is 19000000000000 | `0x891afdf62dacf5de34ee9e36e38991bf4249c0989d410723ae4d06dacc4eef43` | 340866670, 10:19:54 |
| BNB Smart Chain testnet | a wrap of 200000000000000 wei under the first mandate `0x62736330`, then on the policy of 2026-12-18; its one budget of 1500000000000000 wei counted 1445000000000000 | refused in validation by that policy: `AA23`, Kernel's `PolicyFailed(0)`; nothing included | none |
| BNB Smart Chain testnet | the same wrap under `0x62736335`, the wrap mandate the owner rotated that first one to (below) | `0xa754b11e9d97992178dbc7b358db597befd286623df6904b0ac8909c279f277a` | 150506751, 08:54:57 |
| BNB Smart Chain testnet | a sale of those 200000000000000 wei of WBNB at PancakeSwap under `0x62736334`, sent through a public node that names 1000000000 wei as the gas price: at that price the operation's largest gas cost, 628169000000000 wei, is above the mandate's native budget of 300000000000000 wei a period | refused in validation: `AA23`, Kernel's `PolicyFailed(0)`; nothing included | none |
| BNB Smart Chain testnet | the same sale through a node that names 100000000 wei, the price the chain's blocks include at: 200000000000000 wei of WBNB for 2020509280568916351 units of BUSD `0xeD24FC36d5Ee211Ea25A80239Fb8C4Cfd80f12Ee` in the pair's pool of the 1% fee, the one whose quote was above the mandate's least; the agent asked at least 2010406734166071769, and the mandate's least for that amount is 2000000000000000000 | `0xf8779e59a99de13ec164b5bc1b153eaadfe7bd74087a807d75ed638c2cb62c71` | 150507025, 08:57:00 |

One operation of that day ran under a mandate not yet moved: at 19:25:01
UTC the agent sold 100000 units of USDC at Uniswap on Arbitrum Sepolia for
1590514111931250 wei of WETH under `0x61726233`, on the policy of
2026-12-22, the gas paid in USDC through Circle's paymaster
(`0x4dc36452067184606a8e20282943faa628a624beb468bf22e1ecb3500d5df162`,
block 340663562). The policy it is installed with judged it, as it does
until the owner rotates the mandate; the CLI of that hour asked the current
policy for the mandate's gas ceiling and its paymasters, which is #602,
fixed in #606.

The agent's operations of 2026-12-25 were sent by the CLI built from
commit `4febcc3871e2c56c3f6a6acbeac393fc1aac08fe`, which holds that fix.

**One more rotation, after the moves.** The refused wrap left the
account on BNB Smart Chain testnet without WBNB to sell, so at 08:23:40
UTC on 2026-12-25 its owner rotated the first mandate there, `0x62736330`
on the policy of 2026-12-18 with the earlier `P256Signer`, to `0x62736335`
on the current ones: WBNB's `deposit` and nothing else, at most
1000000000000000 wei an operation and 3000000000000000 wei in all, until
2027-01-31, with the 1445000000000000 wei the first one had counted
carried over
(`0x297716242882f01ebfe30c6af80e8b063eaaea28c509a3150f00b525b5e2fa62`,
block 150502584, 517246 gas; signed on the phone, with the CLI and the
app of the moves). It raises that budget from 1500000000000000 wei, which
the CLI's print put in bold, "Budget raised", beside the two modules
changed; the phone had no record of that mandate either [I, as above].
After it `permission show --check` found the mandate
equal to its config, and after the agent's wrap it counted
2195000000000000 wei: the amount carried, the 200000000000000 wrapped,
and the wrap's gas at the most it could cost, 550000000000000 [V the
receipt and its `UserOperationEvent` through another node; `permission
show`]. The swap mandate `0x62736334` counted 1400000000000000 of its
total of 2000000000000000 wei of WBNB after the sale.

**The bridge mandate's total raised, and a CCTP transfer under it.** At
09:23:38 UTC on 2026-12-25 the owner of the account on Base Sepolia rotated
`0x6172634e` to `0x61726350`: every term as it was but the total of USDC,
6000000 units in place of 5000000, with the 5000000 counted carried over,
which `permission rotate` said before the owner signed
(`0x69472ef3e57e9ee906b4478a1472e4c56cc6f33bcfdf9b2e4f4b5f4c007f0455`,
block 76343748, 750606 gas; the owner's key, in secure hardware, with the
CLI of the moves). After it `permission show --check` found the mandate
equal to its config. The agent then moved 100000 units of USDC to the
account's own address on Arc testnet, each step signed by its key alone:

| Chain | What | Transaction | Block, time (UTC) |
|---|---|---|---|
| Base Sepolia | 100000 units of USDC burned at CCTP's messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA` for the account's own address on Arc testnet, under `0x61726350` | `0xdcff15f83f137a8f21390c2a2c7151e49d0b552bf1beadb0e3e6e123bc09cd22` | 76345673, 2026-12-25 09:30:03 |
| Arc testnet | that transfer, attested by Circle some twenty-one minutes after the burn and delivered by the agent to CCTP's `MessageTransmitterV2` `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275` under `0x6172634f`, through a bundler: 100000 units of USDC minted to the account | `0xa5528a55292e15133d93e73e1a9c4fbb3ac767668d3aceda7d286faf33585e82` | 79166162, 09:51:17 |

After the burn the mandate counts 5100000 of its 6000000 units [V the
three receipts and their `UserOperationEvent`s through other nodes than
the runs used, the burn's and the mint's transfers of 100000 units in
them, and Circle's attestation, which names the amount, the recipient and
a fee of 0; `permission show`].

**A recovery through the delayed validator, on Arbitrum Sepolia.** The
account `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0` has kept its recovery
key on `TimelockedP256RecoveryValidator` with a delay of ten minutes since
the moves. On 2026-12-25 its owner ran the drill of
[`RECOVERY_DRILL.md`](RECOVERY_DRILL.md) there, with the CLI of the moves:
the recovery key took the account over after the delay and handed the root
back to the phone's key.

| Step | What | Transaction | Block, time (UTC) |
|---|---|---|---|
| before | `key check --phone`: the phone showed that it holds the root key, by signing a fresh digest | none, nothing is sent | 2026-12-25, before the start |
| the start | `owner recover --start`, signed by the recovery key: the validator's `RecoveryStarted`, with the takeover possible from 10:16:28 and until 2027-01-01 10:16:28; `owner status` then said `STARTED`, with both times to the minute | `0x2c90a66242abc93c3766673d84e9e97ca7c6136ee0ea29ec0e606223f5cad350` | 340863565, 10:06:28 |
| the takeover | `owner recover`, 59 seconds after the delay had passed: the recovery key made its validator the root, the one call the account allows it | `0x12c45213af28c3567e409371936862c9faa1fa70e391bed7def25d93c222cc20` | 340866096, 10:17:27 |
| the handover | `owner set-root --as-recovery --to-phone`: the phone showed again that it holds its key, and the recovery key, as root, put the root back on `P256Validator` `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e` with the phone's key | `0x57c91ea7d0734e6a0172868deda066cb2dfe7f05760b3b9a522027f008a4eed4` | 340866190, 10:17:50 |

The recovery key was root for 23 seconds. After the handover, read
through another node than the drill used:

```
root validator: 0xcF7EC314c43E801c358e6e9F23Af183740aDF26e (type 0x01)
root key:       fingerprint WGRJR-3IBFA-D2S5L-ND5YJ
recovery:       0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860 (installed = true, may take root = true, is root now = false)
recovery key:   fingerprint CJZ2R-4FSTX-6YGXU-2XT4S
recovery delay: 10 minutes
recovery start: none on record
```

The key that validator holds for the account is the phone's, the one it
held before the drill, and the recovery key stays where it was, able to
start again. The agent's mandate `0x61726234` went through the drill
untouched: `permission show --check` found it equal to its config, and
two minutes later the agent sold under it (the last row of the agent's
table above) [V the three receipts through another node, the start's
`RecoveryStarted` and the two operations' `UserOperationEvent`s in them;
`owner status`, `publicKeys(account)` on the validator and `permission
show --check` after].

The phone's two sessions of the drill went through the USB debugging link
and not over a local network: the CLI listened on the laptop's loopback
address, the port was linked with `adb reverse`, and the code the phone
scanned was the CLI's own URI with the host replaced by a private address
of the phone's own, drawn by a script that is not in the repository. The
commitment and the session's secret were the CLI's (#616).

- **Not shown by these runs:** the other venues of the Sepolia mandate and
  the payments in EURC and cirBTC on Arc testnet; in the recovery drill,
  the alarm of `health` on a start, a takeover tried before its time, and
  a start ended by `owner replace-recovery`, which the contracts' tests
  and the CLI's on a local chain hold, and a handover to another key than
  the one the account had, with the root operation refused for the key
  left behind; what the phone's screen showed at the moves themselves; the
  iOS owner app.

**What stays on the earlier instances** [V `usedIds(account)` on every
instance the deployments files name, read on 2026-12-25 at 07:54 UTC, and
for the account on BNB Smart Chain testnet again at 08:57 UTC]. The
instance of 2026-12-22 holds no mandate of these accounts. The instance of
2026-12-18 holds three first mandates, `0x61726347` on Arc testnet,
`0x636f7732` on Sepolia and `0x61726230` on Arbitrum Sepolia, each with
the earlier `P256Signer`, which end by themselves, and none of the account
on BNB Smart Chain testnet since the rotation above; and the mandates of
`0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` and
`0x1204128332071656eb2fc339200E5CeF42301Cda` on Base Sepolia, two accounts
that were not part of these moves and keep their roots on the earlier
`P256Validator`; they were moved on 2026-12-26
([below](#moving-two-accounts-on-base-sepolia-2026-12-26)). The accounts of
the experiment in `experimental/hybrid`, and
`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9` on Base Sepolia, were not part
of them either.

### Moving two accounts on Base Sepolia, 2026-12-26

Two accounts on Base Sepolia had stayed where they were through the moves
of 2026-12-22 and of 2026-12-24:
`0x1204128332071656eb2fc339200E5CeF42301Cda` and
`0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B`, each with its root on the
earlier `P256Validator` and one mandate on the policy instance of
2026-12-18. The first was in the middle of a run: its agent sent one
operation every two hours for seven days and paid the gas of each in USDC
([`CIRCLE.md`](CIRCLE.md#gas-only-in-usdc-for-seven-days-on-base-sepolia-2026-12-19-to-2026-12-26)),
and a move would have changed the mandate under it. The run ended on
2026-12-26 at 07:09 UTC, and that day their owner moved both accounts in
four operations: each root to the current `P256Validator`
`0xcF7EC314c43E801c358e6e9F23Af183740aDF26e` with `owner set-root`, and
each mandate to the current `P256Signer`
`0x45bEDc30Fa5096c71A989006aB96d3268974538F` and `AgentPolicy`
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37` with `permission rotate`. The
CLI was the released 0.1.0-pre.5, built from commit
`b32a7b6356d26db4629881d1c08b6a23624866d9`. Each operation was signed by the
account's owner key, delivered through the CLI's own `handleOps`, and paid
in ETH by the account. Every one succeeded; after each handover
`owner status` showed the new validator, and after each rotation
`permission show --check` found the installed mandate equal to its config
[V each receipt and its `UserOperationEvent`, which names the account as
the sender, no paymaster and success, with the operation's hash as the CLI
printed it, read through another node than the moves used, on 2026-12-26
at 13:29 UTC; each account's root and its key on the current validator
read from the chain after the moves].

| Account | Step | Signed | Transaction | Block, time (UTC) |
|---|---|---|---|---|
| `0x1204128332071656eb2fc339200E5CeF42301Cda` | the root | its owner key, in secure hardware | `0x02b886a8fb9d8d1186199cc5e1c1d0ae707b373b030f03c671895721f707b707` | 76846745, 2026-12-26 13:20:17 |
| the same | the mandate, `0x74706d31` → `0x74706d32` | the same key | `0x52a10ca850b5ffc0b4b17fd9089505f8a57810b14c9bb101df0f9fdc0a549561` | 76846866, 13:20:42 |
| `0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` | the root | its owner key, in secure hardware | `0x6d41bf504dbddf78cab787ee2bfd893337acd9b9a59178694af48f587d709b4e` | 76846992, 13:21:07 |
| the same | the mandate, `0x64656d33` → `0x64656d34`, on the same terms | the same key | `0x84c9725dca1fe08be2934c3f5eb074ef0aa8d0590a9937a419917f9aa8943375` | 76847148, 13:21:38 |

The moves were rehearsed first on a local fork of the chain, with keys made
for the rehearsal, and each rotation's batch was built against the chain
itself without being sent [V the rehearsal's record of 2026-12-26, 07:57
UTC: for both accounts the root on the current validator, the earlier one
emptied, the mandate equal to its config, the earlier permission gone, the
allowance at one day's budget, and `health` with exit 0].

**What is different from the mandates as they were.** Both allow the one
call they allowed before, `increment()` of the counter
`0x29da894F3E456CAC92b3EC76710524E74411E99f`, with no value, until
2027-03-31 00:00 UTC. What changed is who may be paid for the gas, and how
much. The earlier mandates had a native budget of 0.005 ETH and could name
no paymaster, since the instance of 2026-12-18 is from before a mandate
could ([#531](https://github.com/postcryptum-research/agent-keys/pull/531)):
in the seven days the owner's allowance was all that bounded what Circle's
paymaster took. The new ones are the other way round:

- **No ETH for the agent.** The native budget and the value per operation
  are 0.
- **One paymaster, named.** Circle's paymaster
  `0x31BE08D380A21fc740883c0BC434FcFc88740b58`, billing USDC
  (`0x036CbD53842c5426634e7929541eC2318f3dCF7e`), with at most 5000 USDC
  billed for one ETH of gas. An operation of the agent's through any other
  paymaster is refused
  ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)).
- **Its bill inside the mandate's limits.** USDC is limited to 1 USDC an
  operation, 1 USDC a day and 5 USDC over the mandate's life, and the
  paymaster's bill is charged to all three.
- **A ceiling on the price of gas.** 0.2 gwei: an operation that offers more
  per gas is refused.
- **The allowance.** Each rotation set the owner's allowance to the
  paymaster to 1 USDC, one day's budget; on the first account it had stood
  at 1962246 units after the run.

[V `permission show --check` after each rotation, every term the chain's
and the config's; `allowance(account, paymaster)` is 1000000 for each
account; the earlier permissions are gone from both accounts and the
earlier validator holds no key of either; `health` exits 0 for both; read
on 2026-12-26 between 13:22 and 13:29 UTC]

**The counts started from zero.** The earlier mandates had no period and
the new ones renew each day, and the policy carries a count only within
its window; and the earlier mandates kept no total of USDC, so the new
total counts from the rotation on [V the CLI's print at each rotation;
`permission show --check` after it: 0 spent of the native budget, of the
day's USDC and of the USDC total].

**One operation under the new mandate.** About an hour after the moves
the agent of `0x1204128332071656eb2fc339200E5CeF42301Cda` sent one operation
under `0x74706d32`: the counter's `increment()`, signed by its key in a
TPM 2.0, delivered by a public bundler, with the gas billed in USDC by
Circle's paymaster. The CLI was the released 0.1.0-pre.5, installed from
crates.io with `--features tpm`. The policy charged the operation 22989
units of USDC, the most its gas limits could cost at the price it offered
and at the mandate's 5000 USDC for one ETH
([`AGENT_CONFIG.md`](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)); the
paymaster billed 6215.

| | |
|---|---|
| Transaction | `0xccd5d77a59c38ab597ad49e60d9aef425d9fc350c946b38dfd06c4c53dcc0fd0`, block 76864645, 2026-12-26 14:19:57 UTC |
| Operation | `0x2287306335207c20cb546e82c97ecf2ffbd8466a8139822775aeb444961d7c27`: 317510 gas, 1920935500000 wei |
| The paymaster's bill | 6215 units of USDC (0.006215 USDC): 14565 taken, 8350 returned |
| Charged to the mandate | 22989 units, of the day's 1000000 and of the total of 5000000: gas limits of 625535 in all, at the 7350000 wei per gas the operation offered, at 5000 USDC for one ETH, rounded up |
| The allowance after it | 985435 units of 1000000 |
| The counter | 109 → 110 |

[V the receipt and its `UserOperationEvent`, which names the account as the
sender, Circle's paymaster and success, with the operation's hash as the
CLI printed it, and the two USDC transfers between the account and the
paymaster, read through two public nodes; `allowance(account, paymaster)`;
`permission show --check`, every term the chain's and the config's, with
22989 spent of the day's USDC and of the total and 0 of the native budget;
the account's ETH the same before and after; `health` exits 0; read on
2026-12-26 between 14:20 and 14:26 UTC; the charge recomputed from the
operation's five gas limits and its `maxFeePerGas`, as its transaction
carries them]. The operation was rehearsed first
on a local fork of the chain, with a key made for the rehearsal in the
agent's place [V the rehearsal's record of 2026-12-26, 14:17 UTC: the
operation included, the mandate equal to its config after it].

- **Not shown:** an operation of the second account's agent; more than one
  operation under these limits; an operation refused at one of them, which
  the tests show on a local chain and which was not tried on a real one.

**What stays on the earlier instances** [V `usedIds(account)` for both
accounts on each of the nineteen policy instances that
`contracts/deployments/84532.json` names, read on 2026-12-26 at 13:32
UTC]: nothing of these two accounts. Each has one permission, on the
current instance. The instance of 2026-12-18 still holds the three first
mandates on Arc testnet, Sepolia and Arbitrum Sepolia named above, which
were not read again that day. The accounts of the experiment in
`experimental/hybrid`, and
`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9` on Base Sepolia, were not
part of this move either.

### Moving permissions to the instances of 2026-12-31

The redeploy of 2026-12-31 put every contract at a new address, and of the
contracts an account is installed with only the policy had a changed
source: the modules that hold keys are built from the source of those of
2026-12-24 ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). So the owner of the test
accounts moved the permissions and nothing else, with `permission rotate`.
Each of the nine accounts of the two sections above keeps its root on
`P256Validator` `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e` and, where it
holds a recovery key, that key on the recovery validator of 2026-12-24 it
was on. Fifteen rotations moved their mandates to `P256Signer`
`0xDe183670683619450b54123e5E922a8A59750493` in place of
`0x45bEDc30Fa5096c71A989006aB96d3268974538F`, and to `AgentPolicy`
`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3` in place of
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`. All were made on 2026-12-31:
eight on Base Sepolia between 15:48 and 15:52 UTC, signed by owner keys in
secure hardware, and seven on the other four networks between 15:54 and
16:12 UTC, each of those signed on the phone. The phone's app was the
Android owner app 0.4.28 with core 0.4.4, the first build whose facts name
these instances, built from the tree of commit
`4032b6c8880f641c756e99b05bca82b784cc1f1d` (#804). The CLI was built from
commit `4f608cd8eeb52f84671d4c1648e93f3a981e44a5`, the one the contracts
were deployed from, for the first nine rotations, and from
`4032b6c8880f641c756e99b05bca82b784cc1f1d` for the last six (below). Each
step is one operation signed by the account's owner key, delivered through
the CLI's own `handleOps` and paid by the account. Every one succeeded, and
after each `permission show --check` found the installed mandate equal to
its config [V each receipt and its `UserOperationEvent`, which names the
account as the sender, no paymaster and success, with the operation's hash
as the CLI printed it, and each block's time, read through public nodes,
other than the ones the moves used, on 2026-12-31 at 16:20 UTC; each
account's root, recovery validator and permissions read from the chain at
16:21 UTC].

| Chain | Account | Step | Signed | Transaction | Block, time (UTC), gas |
|---|---|---|---|---|---|
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x6172634d` → `0x61726351`, the counter and a Safe | the owner's key, in secure hardware | `0xd421dd9923d34287615cc525c0e5da1a1c9c4aac7e674d304f0de9a168848213` | 79051318, 2026-12-31 15:48:52, 742203 gas |
| Base Sepolia | the same | `0x61726350` → `0x61726352`, CCTP into Arc testnet | the same key | `0x3263670d1763d5340e7ecf73a44d4df450542df1107fab0cb5706b3073b9b6a9` | 79051398, 15:49:08, 783034 gas |
| Base Sepolia | the same | `0x67777033` → `0x67777034`, Gateway transfers | the same key | `0x265d70c419f78b155ca137c645a99db12bb3e6cc2c39df6047bf9b68eca7a49f` | 79051478, 15:49:24, 783159 gas |
| Base Sepolia | the same | `0x67776d33` → `0x67776d34`, Gateway's mint | the same key | `0xc0638fd25ca31de60759278f62929cdf5b8648ebebcb4f5d8555819cd772df48` | 79051558, 15:49:40, 541592 gas |
| Base Sepolia | `0x2F8bcBc474d842B69b97f6E85e13a7Cf8E0A7CB6` | `0x6b6c7334` → `0x6b6c7335`, the counter | its owner key, in secure hardware | `0x60c9d50b5425f52652e8afae17a2fabca018a4d10afdc7ca76ea3dd1d186a56c` | 79051625, 15:49:53, 559370 gas |
| Base Sepolia | `0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B` | `0x64656d34` → `0x64656d35`, the counter, with the gas in USDC through Circle's paymaster | its owner key, in secure hardware | `0x1c564f1191c731315773c4253f6dc73d6d1405ffcab88e4628ec8ebedf1c02c8` | 79051699, 15:50:08, 679496 gas |
| Base Sepolia | `0x1204128332071656eb2fc339200E5CeF42301Cda` | `0x74706d32` → `0x74706d33`, the counter, with the gas in USDC through Circle's paymaster | its owner key, in secure hardware | `0x5ba2b357e46ce8414ce491cf73f5aef51e485fa9c5862e0a7dcf9e9193911efe` | 79051780, 15:50:24, 682552 gas |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `0x73653130` → `0x73653131`, x402 payments to one seller | its owner key, in secure hardware | `0xe08f233ee16dc556dd3496aba82fcd9f90b58524a728c1ec5079b70711f85cf2` | 79052251, 15:51:59, 746240 gas |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `0x6172634f` → `0x61726351`, payments in USDC, EURC and cirBTC | the phone | `0x4498fbc7bdf0c7cf5b1e6c67097f3d11996c44c90a30b9d264dc6f9c9dfd19f3` | 80246055, 15:54:25, 1137051 gas |
| Arc testnet | the same | `0x67777033` → `0x67777034`, Gateway transfers | the phone | `0x2a0cbbc28cdd737c34d10efa4d5cfbc126a9e4005b2e7331b9ee8e298e2a722a` | 80247565, 16:07:00, 782524 gas |
| Arc testnet | the same | `0x67776d33` → `0x67776d34`, Gateway's mint | the phone | `0x625d0547b03f04d6f2675db3792afae215c19927660e884e0e8b4e56d0bfdd34` | 80247642, 16:07:39, 559963 gas |
| Arc testnet | the same | `0x75737965` → `0x75737966`, USYC's Teller | the phone | `0x69433c91eaf737ace3aef568f797f5b1b9bb5dd49b3dc03e5293def2f6997d4f` | 80247719, 16:08:17, 794093 gas |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `0x72637038` → `0x72637039`, six venues: CoW Swap, Uniswap, Aave, CCTP, Compound and a Uniswap position | the phone | `0x3daf4ce2af7b13488854a3cb372188b264c446d014ce95cf648e8695e0639d0b` | 12450045, 16:09:24, 6576618 gas |
| BNB Smart Chain testnet | `0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE` | `0x62736334` → `0x62736336`, swaps at PancakeSwap | the phone | `0x8b8455cb16e7baaa797f82736103980ce52b3f0eef50ae8a583f781938cbf028` | 151714456, 16:10:33, 799186 gas |
| Arbitrum Sepolia | `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0` | `0x61726234` → `0x61726235`, swaps at Uniswap with the gas in USDC through Circle's paymaster | the phone | `0x5590c164a57fdd80f8f1bf0ce4e80dcbf5f670f6a9ae5b6a9f83f24e1b54d00f` | 342864365, 16:11:22, 800334 gas |

A new id is the next one its account has not used. On BNB Smart Chain
testnet that is `0x62736336`: `0x62736335` is the wrap mandate there, which
was not moved (below).

**The phone's first two starts.** The first of the phone's steps, on Arc
testnet, was sent with the CLI built from
`4f608cd8eeb52f84671d4c1648e93f3a981e44a5`. That build carries core 0.4.3:
the facts of the new instances came with the redeploy's record (#804),
after the commit the contracts were deployed from. The CLI prints the
phone's review with the core it carries, so its print said "the phone will
REFUSE this operation (default settings)", the policy module being unknown
to that build. The phone, on core 0.4.4, signed, and the CLI verified the
signature against the owner key [V the CLI's output; I that the phone
showed the mandate as one on a policy it knows: its screen was not
recorded]. The next start, with the same CLI, ended at the CLI's limit of
300 seconds with no answer from the phone: nothing had arrived at the
laptop's port over the session's link, the USB debugging link of the
recovery drill above. Nothing had been signed. The CLI was then built from
`4032b6c8880f641c756e99b05bca82b784cc1f1d`, which carries core 0.4.4; the
step and the five after it went through, and each print showed the review
whole.

The moves were rehearsed first. On 2026-12-30 each of the fifteen was run
on a local fork of its chain, with the redeploy's transactions put on the
fork before it: the CLI's dry run printed the owner's batch, the fork ran
the batch as the EntryPoint would, with no owner key, and `permission show
--check` then found the new mandate equal to its config and the old
permission gone. On 2026-12-31 at 14:02 UTC, after the broadcast, each
batch was built against the chain itself with `--dry-run` and not sent [V
the rehearsals' records]. No owner's signature was rehearsed.

**What is different from the mandates as they were.**

- **The two modules** each permission is installed with, `P256Signer` and
  `AgentPolicy`, as above.
- **The contracts of ours that a mandate names are the redeploy's.** Where
  a mandate lets the agent register an order or a payment with the policy,
  the policy it names is the current one. The demo counter is
  `0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3` in place of
  `0x29da894F3E456CAC92b3EC76710524E74411E99f`, in the six mandates that
  name it. A venue's decoder is the current one, with its code hash pinned:
  `GatewayIntentDecoder` `0x3a125c17660468F6f9F6F5757865dF26899bCdf9` in
  place of `0x2404898Ca32b6c05EB3F0f33cA6a034F69661099` on Base Sepolia and
  Arc testnet; on Sepolia `CowSwapDecoder`
  `0xAEF952C21B998D595e49Fc2ee8b3835405076DA0` in place of
  `0x42F62bF7134F5eF6d46d4BC07d806E77D1Df641a` and `SwapRouter02Decoder`
  `0x6502D364f90Ab18D4b5F00429e2Ca803A87DE80e` in place of
  `0x6D7e83461cd295AEf006F9A76009b662d6b06b6b`; `SwapRouter02Decoder`
  `0xF63f9A3E26227E1E5831E39E8fd035ab966bc99D` in place of
  `0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F` on BNB Smart Chain testnet,
  and `0x7f22516F20a69d2Dece842427589A595F41B07DF` in place of
  `0xEE9f07eB167602C2538E5d47091d6fE7C4fcDb52` on Arbitrum Sepolia. The
  `CallRulesDecoder`s, for CCTP's messenger, Aave's pool, Compound,
  Uniswap's positions and USYC's Teller, have a deploy script of their own
  and were not deployed again: the mandates name the ones they named.
- **Every other term is as it was:** each limit, token, payee, paymaster,
  guardian, venue's terms and end [V the new configs against the ones the
  mandates were installed with, field by field: they differ in the id, in
  those addresses and in the code hash a venue pins for its decoder;
  `permission show --check` after each rotation].
- **The review names each of those addresses.** The seven mandates that
  the phone's rotations ended were signed on that phone on 2026-12-25, from
  the owner app 0.4.25, which keeps what it signs: this time the phone had
  its own record to compare with [I from the builds; the phone's screen
  was not recorded]. The CLI's print of the review, which reads the
  replaced mandate from the chain, showed the comparison from the second
  step on, under "Against the mandate it replaces": "Policy module
  changed" and "Signer module changed" in each; in the five mandates that
  name the policy or a decoder of ours, "Allow added" for the current
  policy's `orderRegister` and "Venue added" for each current decoder,
  each beside the row that removes the earlier address, ending "Unchanged:
  15 term(s); the rows in bold above let the agent do more than before",
  with 14 to 16 terms by mandate; and for Gateway's mint, which names
  neither, "Nothing loosens: the agent may do no more than under the
  mandate this one replaces; 16 term(s) unchanged". The review does not
  pair an address with the one it stands in for: an address the mandate
  did not name before reads as more than before [V the CLI's prints].

**The counts and the totals moved with each mandate** (#287, #470), off the
instance of 2026-12-24. The bridge mandate on Base Sepolia arrived with
5100000 of its total of 6000000 units of USDC charged, the Gateway mandate
there with 5055000 of 20000000 and the one on Arc testnet with 4015400 of
6000000, USYC's with 3000000 of 5000000, the swap mandate on BNB Smart
Chain testnet with 1400000000000000 of 2000000000000000 wei of WBNB, and
the one on Arbitrum Sepolia with 2504831 of 4000000 units of USDC. The
mandate of `0x1204128332071656eb2fc339200E5CeF42301Cda` carries the 22989
units its one operation was charged (above) [V `permission rotate`'s
`totals:` lines before the owner signed, and `permission show --check`
after].

- **Not shown by these runs:** an operation of an agent under any of the
  fifteen mandates, of which none is part of this record; what the phone's
  screen showed; the iOS owner app; a root or a recovery key on the
  validators of 2026-12-31, which none of these accounts holds.

**What stays on the earlier instances** [V `usedIds(account)` for each of
the nine accounts on every `AgentPolicy` and every `P256Signer` instance
its chain's deployments file names, Kernel's `rootValidator()`, and
`isInitialized(account)` on every recovery validator the file names, read
through public nodes on 2026-12-31 at 16:21 UTC; the four permissions
named next read with Kernel's `permissionConfig` at 16:26 UTC].

- **Every root and every recovery key.** The nine roots are on
  `P256Validator` `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`. The recovery
  key of `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` is on
  `P256RecoveryValidator` `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`, and
  those of the phone's four accounts are on
  `TimelockedP256RecoveryValidator`
  `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`; the other four accounts hold
  none. The CLI of that day looked for a recovery key on the current
  recovery validators only, so with the current deployments file its
  `owner recover` found none for these five accounts [V for
  `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` on a local fork of Base
  Sepolia, with a stand-in recovery key, on 2026-12-31; the CLI built from
  commit `0eb3456ff45e152adb70eef794950c2eb41eacae`]. Since #812 a recovery
  runs from an earlier validator that still holds the key
  (["After: the owner's steps"](#after-the-owners-steps)).
  Their owner moved the five keys later that day
  ([below](#moving-the-recovery-keys-to-the-validators-of-2026-12-31)).
- **One mandate on the instance of 2026-12-24:** `0x62736335` on BNB Smart
  Chain testnet, the wrap mandate of 2026-12-25, with the `P256Signer` of
  2026-12-24; it ends on 2027-01-31.
- **Three on the instance of 2026-12-18,** as before: the first mandates
  `0x61726347` on Arc testnet, `0x636f7732` on Sepolia and `0x61726230` on
  Arbitrum Sepolia, each with the earlier `P256Signer`
  `0xd88d25Ca3e042A28893781935756ee90Bc2d2769`.

No other instance holds a permission of these accounts. The accounts of the
experiment in `experimental/hybrid`, and
`0xEdB645B14e2f952C5784e34949b58F0826fBc9E9` on Base Sepolia, were not part
of these moves either.

### Moving the recovery keys to the validators of 2026-12-31

The five test accounts that hold a recovery key had kept it on the recovery
validator of 2026-12-24 it was on (above). On 2026-12-31, between 20:07 and
20:16 UTC, their owner moved each key to the current validator of its kind,
in the two steps of ["After: the owner's steps"](#after-the-owners-steps):
`owner add-recovery`, which installs the config's recovery key on the
current validator and allows it `changeRootValidator`, and then `owner
remove-recovery --earlier`, which takes the key off the earlier one. In that
order an account has a recovery key at every moment. The key of
`0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` takes the account over at once,
as it did, and went to `P256RecoveryValidator`
`0x0fe27896f355Ff1116e0D4861C6fB94746AA14C4` in place of
`0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`. The keys of the phone's four
accounts wait ten minutes, as they did, and went to
`TimelockedP256RecoveryValidator`
`0x197D696d5f8001ECFFA033B6c90f5Df5398290Be` in place of
`0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`. Each of the ten steps is one
operation signed by the account's owner key, two by a key in secure
hardware and eight on the phone, delivered through the CLI's own
`handleOps` and paid by the account. The CLI was built from commit
`4032b6c8880f641c756e99b05bca82b784cc1f1d`, as for the last six moves
above, and the phone's app was the Android owner app 0.4.28 with core
0.4.4 [I: the build of those moves; it was not read again in these runs].
Every one succeeded [V each receipt and its `UserOperationEvent`, which
names the account as the sender, no paymaster and success, and each block's
time, read through public nodes, other than the ones the moves used, on
2026-12-31 at 20:19 UTC].

| Chain | Account | Step | Signed | Transaction | Block, time (UTC), gas |
|---|---|---|---|---|---|
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628` | `owner add-recovery`: the key on the current `P256RecoveryValidator`, with no delay | its owner key, in secure hardware | `0x51a39c3c387669a5717fc79351ac413aa2d8dd797f131f83a4d84032702bf432` | 79128904, 2026-12-31 20:07:29, 230078 gas |
| Base Sepolia | the same | `owner remove-recovery --earlier 0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4`: the key off the earlier validator | the same key | `0x5ea26fb8422299a329b50be486b66903f73ea5b98def4ff6a77965b63a88f037` | 79128989, 20:07:46, 141484 gas |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8` | `owner add-recovery`: the key on the current `TimelockedP256RecoveryValidator`, behind ten minutes | on the phone | `0x1edd8a63142f16f10af1f4ee4dc90648dce65f17b1bdcb6fefa115f3dd0fbf69` | 80276612, 20:09:04, 253172 gas |
| Arc testnet | the same | `owner remove-recovery --earlier 0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`: the key off the earlier validator | on the phone | `0x4f72d5d417466da045a9a11f74d5940bdf010bb6edccd5017e6d5c0b8b4b4555` | 80276675, 20:09:35, 150510 gas |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd` | `owner add-recovery`, as on Arc testnet | on the phone | `0xabb4c00ed287666d3fbe9135a156409ca50b83bb8847ef04798cf4d8d7912f70` | 12451094, 20:10:36, 793544 gas |
| Sepolia | the same | `owner remove-recovery --earlier`, as on Arc testnet | on the phone | `0x5315f42a108c7c84527cd0e932907d6d632390a2ea61f2ddccf11dc9e8838127` | 12451097, 20:11:12, 250707 gas |
| BNB Smart Chain testnet | `0xB6fB5D2C5645b01192C6B4FF9b7c9173c5D581AE` | `owner add-recovery`, as on Arc testnet | on the phone | `0xba86db49cddd5ab4ba19723671f0e5e5392250360210f447487405c4d0007ff8` | 151746766, 20:13:14, 253091 gas |
| BNB Smart Chain testnet | the same | `owner remove-recovery --earlier`, as on Arc testnet | on the phone | `0xeca8fa021cb92eeacb3029221d372f42f292224c4ee69c80b55ba3da84b5f990` | 151746905, 20:14:18, 141718 gas |
| Arbitrum Sepolia | `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0` | `owner add-recovery`, as on Arc testnet | on the phone | `0xee22db3cdea5aedf4df76007854d86a5510b2b61e7b4ff548cce8d060ba6aa4c` | 342920463, 20:15:19, 253100 gas |
| Arbitrum Sepolia | the same | `owner remove-recovery --earlier`, as on Arc testnet | on the phone | `0x9f69851d10059a47192677197842f89c48202dcd5a04badca1ad576739d101e0` | 342920598, 20:15:54, 141751 gas |

**After the ten** [V `isInitialized(account)` and `publicKeys(account)` on
the two current and the two earlier recovery validators, `recovery(account)`
on the current one with a delay and Kernel's `rootValidator()`, for each of
the five accounts, read through public nodes on 2026-12-31 at 20:19 UTC]:

- **Each key is on the current validator of its kind, and on no other.**
  The earlier validators hold no key of these accounts: `isInitialized` is
  false and the key they give is zero.
- **It is the key it was.** In the block before each second step the
  current validator and the earlier one gave the same key for the account
  [V `publicKeys(account)` on both at that block, read through the same
  public nodes at 20:21 UTC].
- **The delay is as it was:** 600 seconds on the four, with no start on
  record.
- **The roots did not move:** each is on `P256Validator`
  `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`.
- **The CLI finds the keys.** `owner status` gives the current validator as
  installed and allowed to take root, and `health` reads the recovery key as
  the one expected and raises no alarm [V the CLI's output after each
  second step]. Before the move its `owner recover` found none for these
  accounts (#812).

**What the phone was shown.** The CLI's print of the phone's review named,
for the first step, "Install a recovery key", able "to take over this account
10 minutes after a start that is seen on chain", with the warning "Short
recovery delay"; and for the second, "Remove the recovery key" with the
earlier validator's address and "TimelockedP256RecoveryValidator v1
(superseded) (verified in this build)". Each of the eight was signed on the
phone, and the CLI verified the signature against the owner key [V the
CLI's prints; the phone's screen was not recorded].

**The moves were rehearsed first.** Earlier that day each was run on a local
fork of its chain, with stand-in keys in place of the owner's and of the
recovery key: the two steps, and after them a recovery through the current
validator, at once on the fork of Base Sepolia and, on the other four, with
its start, a refusal before the ten minutes were over and the takeover
after them [V the rehearsals' records]. No owner's signature was
rehearsed.

- **Not shown by these runs:** a recovery through a validator of 2026-12-31
  on a real network; what the phone's screen showed; the iOS owner app.

## Withdrawing a module

A redeploy replaces an instance and leaves the old one in use until each
owner moves. Where the old one is faulty, it is also marked as withdrawn,
so that the tools stop installing on it and stop the agent's use of it
([`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules), #316). In one pull
request:

1. **The file.** In `contracts/deployments/<chainId>.json`, under
   `withdrawn`, the module's address and the reason in one line, naming
   the finding by its number. On every chain where that instance is
   recorded.
2. **The page.** The same address and the same words on
   `DEPLOYMENTS.md`, in that chain's table; `forge test` fails until they
   are there.
3. **The release.** The phone's core version goes up and the apps are
   built and installed in place: the apps embed the files, so a mark
   reaches a phone only with a new build. The CLI takes the mark from the
   file its config names and from its own build.
4. **The owners.** Each rotates off the module (`permission rotate`), as
   after any redeploy. Until then `permission show` marks the mandate and
   the agent's operations under it are refused by the CLI. A validator of
   vouchers belongs to no mandate: the owner takes it off with
   `owner remove-vouchers`, and `owner add-vouchers` installs the current
   one.

A mark is not removed when the instance is superseded: the deploy script
carries every mark into the file it writes, under the same address.

## What stays

- **Superseded instances keep working** for every account and permission
  that still uses them, until the owner moves them: a permission keeps its
  policy and signer, an account its root validator. Nothing on chain is
  removed by a redeploy.
- They stay recorded: under `<name>V<n>` in the deployments files, on
  `DEPLOYMENTS.md` with the commit they were built from, named as
  superseded by the phone's build, and known to the CLI.
- The phone reads a mandate only on the current policy: an install on a
  superseded one is refused outside expert mode, and a rotation onto the
  current one is what it shows [V `module_known` in
  `mobile/owner-core/src/review.rs`].
