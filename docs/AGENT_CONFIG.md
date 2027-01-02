# The agent config file

`agent-signer` reads one JSON file per agent permission — for example
`signer/agent.base-sepolia.json`, `signer/agent.tropic01.base-sepolia.json`,
`signer/agent.window-demo.base-sepolia.json`. Those are the project's own
accounts; `signer/agent.quickstart.base-sepolia.json` is the one to start an
account of your own from
([`GETTING_STARTED.md`](GETTING_STARTED.md#run-an-agent-account-on-base-sepolia)).
This document lists every
field, its syntax and allowed values, and — just as important — how the file
relates to what the smart contracts enforce.

## The one rule: the file is intent, the chain is state

**Editing the file changes nothing on-chain.** The account enforces only what
was written into the contracts by an operation signed with the **owner** key
(or, after a recovery, the recovery key). The file is read:

- by the **owner**, as the description of what to install — the next
  `permission rotate` / `permission add` / `owner add-recovery` writes it
  on-chain, and only then;
- by the **agent**, to know which key to sign with, which permission it acts
  under (`permissionId`) and which account it acts for (`account`).

So a file edited on the agent's machine — by mistake or by malware — cannot
widen the agent's rights: raise `budget` to 1,000 ETH or add a target to
`allow`, and every operation outside the installed mandate is still refused
on-chain. What a wrong file *can* do is break the agent's own operations
(a wrong key or permission id makes them fail), or, on the owner's machine,
get installed by the next owner operation — check with `permission show`
and, for `permission rotate`, `permission add` and `permission revoke` (the
three commands that have it), `--dry-run` before signing one.

To see what the chain actually enforces for a file's permission, field by
field next to the file:

```sh
agent-signer permission show --agent my-agent.json --env-file .env
```

```
  ok agent key       chain and config: fingerprint BPQBJ-WZ7L7-7AHTA-QCCMZ
                  x = 0x2f23ebb1c38db28363df39984086922a0585f3fa7fd315d8925ebd1663548c9f
                  y = 0x689bdaa9d3c18660d3666e2e507f0bb1a485d2c002b1129f5a0c1a20d6ef51c9
policy module:  0x3f590A5879B5f28466b6DAeF69FfA9777f84b424
  ok validUntil      chain 1795046400 / config 1795046400
DIFF budget          chain 3000000000000000 wei / config 999000000000000000000 wei
DIFF allow           0x000000000000000000000000000000000000dEaD 0x00000000  — in the config, NOT allowed on chain
```

A token's line says which number is which, and whether x402 is on for the
token, on chain and in the config:

```
  ok token           0x036CbD53842c5426634e7929541eC2318f3dCF7e chain 1000000 per operation, 2000000 budget (spent 0), x402 on / config 1000000 per operation, 2000000 budget, x402 on
      units           a token's amounts are in its smallest units (for a token of 6 decimals, 1000000 is one)
```

The line `installation` is the permission's number on its policy: how many
times this id was uninstalled there before. The review of a rotation names
the mandate it replaces by it.

Native amounts are in wei. With `--check` the command exits with 2 when the
chain and the config differ (a `DIFF` line, or a permission that is not
installed), for a script that reads the exit code; without it the exit code
says only that the chain was read. An error, the chain not read among them,
is 1 either way, and 3 says that the node gave no one block to read at
([One block behind every decision](#one-block-behind-every-decision)). A paused module is a state the owner or the guardian set,
and is not counted as a difference.

The terms are worth what holds the agent to them, so the command looks at the
permission itself first, and each of these is a `DIFF`: a signer module the
deployments file does not name; a permission with no policy, under which the
account checks the agent's signature and nothing else; a policy whose entry
tells the account to pass over it; a policy the deployments file names
neither as `agentPolicy` nor as an earlier instance (`agentPolicyV<n>`),
whose answers are its own. So is a token the config says is paid to nobody
(`"payees": "none"`) and the chain pays to anyone. A view the RPC does not
answer for is an error, never a line left out.

**What the chain allows and the file does not name.** The lines above start
from the file: each of its entries is looked up on chain. The chain keeps no
list of a mandate's entries, so an entry that is on chain and absent from
the file is not among them. `--installed` adds that list, from the one place
that holds it, the transaction that installed the permission:

```sh
agent-signer permission show --agent my-agent.json --env-file .env --installed
```

```
installed:      by the transaction 0x6280514b1345518837097c7c4019b0a7dedb518291e7b2d0655dc2ccc9860965 (block 5); each entry of it is read back from the chain
DIFF allow           0x29da894F3E456CAC92b3EC76710524E74411E99f 0xa9059cbb  — on chain, NOT in the config
DIFF token           0x29da894F3E456CAC92b3EC76710524E74411E99f 1 per operation, 2 budget, x402 off  — on chain, NOT in the config
DIFF payee           0x29da894F3E456CAC92b3EC76710524E74411E99f -> 0x00000000000000000000000000000000000000D1  — on chain, NOT in the config
(every entry of that install is listed, and the policy adds none after an install. That it is the permission's last install rests on the RPC: the policy's state at earlier blocks, which puts the install in block 5, and that block's logs)
```

(From a local-chain test: a mandate of one call, one token limit and one
payee, read with a file that names none of the three.)

- **Where it reads.** The policy emits one event at an install and none for
  the entries. The command finds the permission's last such event, takes its
  transaction, and reads the entries from the account's own call in it: an
  operation of the owner's (`permission add`, `permission rotate`), the first
  operation's `initCode`, or `account create`'s call of the factory. An
  operation is read from the transaction's own call of the EntryPoint,
  `handleOps` or `handleAggregatedOps`: a bundler may deliver an operation
  either way `[V an_operation_through_handle_aggregated_ops_is_read]`.
- **Each entry is read back from the chain** before it is printed: every
  allow-list entry, token limit, payee, venue, limit per token id and the
  native token's ERC-20 face. A line is `ok` when the chain holds the entry
  now and the file names it. It is a `DIFF` when the file does not name it,
  or when the chain does not confirm it. "Names it" is the entry itself: the
  call, the token, the payee, the venue's decoder. Whether the file gives a
  token the same limits, or a venue the same terms, is said in the lines
  above the list, where a different one is a `DIFF`. A shape judge is listed
  from the install and marked as not read back: the policy has no view of a
  judge's pin.
- **How it finds the install.** From the chain's earlier state: the policy
  keeps, for each permission, a count of its uninstalls and whether it is
  installed, so the first block where it holds the installation of now is
  found by stepping back from the latest block in steps that double, then
  halving: some thirty reads for an install a day old, all of blocks from
  shortly before the install on. Many public RPCs keep only recent state
  (Sepolia's kept about a day and a half of it on 2026-12-12), which is
  enough for a recent install. For an older one, or an RPC that keeps no earlier state,
  `--from-block` reads the policy's logs from that block on: the block of
  the transaction that installed the permission, or an earlier one. Public
  RPCs serve logs a few blocks a request, so a start far back takes many
  requests.
- **When it lists nothing.** A permission whose install is not found, or
  was made another way than the three above (through
  another EntryPoint, or by a contract that calls the account), is an error
  with that reason. Nothing is printed in part, since a list that may not be
  whole would read as whole.
- **A token installed without a payee list** is `none`, paid to nobody,
  where no transfer of it and no x402 in it are allowed, and `OPEN`
  otherwise: anyone the agent picks may be paid. The `OPEN` line, printed
  from the chain without `--installed` too, names the two ways to close it
  ([who a token may be paid to](#who-a-token-may-be-paid-to)); it is not a
  difference from the config, and `--check` does not count it.
- With `--check`, the `DIFF` lines of the list count with the others.

(`DIFF` lines here come from a deliberately edited copy: the chain kept its
values; the key is the software key of the local-chain tests.) A key that
differs is shown twice, `chain:` and `config:`, each whole. `account status`
and `owner status` show the account, its balances and its root / recovery
keys the same way. `account status` names the chain by its id and, for the
chains in `contracts/deployments/` and the local test chain (31337), by name;
and the kind of each key in the config (`agent key:`, `owner key:`,
`recovery key:`, as the config names it: `tpm`, `secure-enclave`, `phone`,
`software` and so on), so that an agent that never opens the config still
sees a test key, or the owner's key on its own machine. `owner status`
writes the root validator checksummed, as the deployments file does.
`account status` also names the node that answered
(`node:`, the RPC's `web3_clientVersion`): a fork of a public network has
that network's chain id, so when the RPC is on this machine (`localhost`,
a loopback address or `0.0.0.0`) the line says so, with the host and port and never
the URL. Under `ep deposit` it says where gas comes from: an operation the
account pays for takes its gas from the deposit at the EntryPoint, and the
balance is drawn on only to refill a deposit that is short. Of the recovery module `owner status` says three things:
`installed` (the module is on the account), `may take root` (the account
allows it the one call that makes it the root, which is how the recovery key
replaces a lost owner key) and `is root now` (it has made that call). Under the
recovery key it says the key's delay, and of a recovery that was started from
when until when it can take the account over.

**Every command shows a public key the same way**: its fingerprint, then
`x` and `y` in full, never cut
([#115](https://github.com/postcryptum-research/agent-keys/issues/115)).
That holds for `permission show` (the agent key), `owner status` (`root
key:` and, when one is installed, `recovery key:`), `key show` (a
`fingerprint` field beside `x` and `y`), `key check`, and the refusals that
name a key that does not match. So any two of them can be compared: the
root key with `key show` of the owner's device, the recovery key with `key
show --keyfile` of the recovery file, and either with the fingerprint a
phone shows before a key is deleted there
([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md) §5.4).

## Reading a mandate without the file

Everything above starts from the file, and the file is with the owner and
the agent. Whoever stands on the other side of an agent has neither: a
seller it pays, a service that takes its orders, a person deciding whether
to give its account a task. They have the account's address and the
permission's id, and the mandate is on chain for anyone to read. `permission
read` reads it there, with no config and no key:

```sh
agent-signer permission read --account 0xb651199322b367Db18cBcFB13C3543bAF9348a0b --permission 0x74726431 --rpc <the chain's RPC>
```

```
account:        0xb651199322b367Db18cBcFB13C3543bAF9348a0b on chain 31337
  ok code            Kernel's account proxy (code hash 0xaaa52c8cc8a0e3fd27ce756cc6b4e70c51423e9b597b11f32d3e49f8b1fc890d), running 0xd6CEDDe84be40893d153Be9d467CD6aD37875b28: `kernel` in this build's deployments
permission:     0x74726431
  ok signer          0x45bEDc30Fa5096c71A989006aB96d3268974538F code hash 0x7f682a53a4b298fbd456ec96af213e6e35631f945ade526a1ffe3a96177a8fce: `p256Signer` in this build's deployments for chain 31337
  ok policy          0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37 code hash 0xc272c8f29659e782f17b8491e1f755b7000351073831ccd0ca7c68c7d6d05c54: `agentPolicy` in this build's deployments for chain 31337
installed:      by the transaction 0x67d5c2f42074bb8d3faa3a9ecb15524771a962296758f5dae7c47156e7bd099d (block 10); each entry of it is read back from the chain
  ok agent key       fingerprint BPQBJ-WZ7L7-7AHTA-QCCMZ
                      x = 0x2f23ebb1c38db28363df39984086922a0585f3fa7fd315d8925ebd1663548c9f
                      y = 0x689bdaa9d3c18660d3666e2e507f0bb1a485d2c002b1129f5a0c1a20d6ef51c9
      installation    0 of this id on this policy
  ok validAfter      0 (no bound)
  ok validUntil      1829881866 (2027-12-27 04:31 UTC)
  ok maxValuePerOp   1000 wei of the native token in one operation
  ok budget          1000000000000000000 wei in each period of 2592000 s: native value, and the gas of the operations the account pays for itself
  ok allow           0x29da894F3E456CAC92b3EC76710524E74411E99f 0xd09de08a
  ok allow           0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37 0x27ddae76
  ok token           0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F 200000000 per operation, 300000000 budget, x402 off
      payees          0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F: none, paid to nobody: the install lists no transfer of it and no x402 in it
  ok period          2592000 s
 NOT venue           0x59F2f1fCfE2474fD5F0b9BA1E73ca90b143Eb8d0 code 0xd6d0eedf39b969d34dc551dbaf8c3f212a358100bfe1df23eaaa9af73fa99655 config 0xcb33fdafb6978fc4355cc53c7e77840ebbe73f4deb8850f2a382712933aaec6d: UNKNOWN code, in no deployments file of this build for chain 31337
  ok maxFeePerGas    100000000000 wei
  ok token total     0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F 900000000
      continues       the permission 0x74657331 on the policy 0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37 (its installation 0): its spent amounts where the budget period is the same, its totals whatever the period. That policy is `agentPolicy` in this build's deployments for chain 31337
      guardian        none
(every entry of that install is listed, and the policy adds none after an install. That it is the permission's last install rests on the RPC: the policy's state at earlier blocks, which puts the install in block 10, and that block's logs)
NOT ESTABLISHED (2):
  - what the venue decoder 0x59F2f1fCfE2474fD5F0b9BA1E73ca90b143Eb8d0 (code hash 0xd6d0eedf39b969d34dc551dbaf8c3f212a358100bfe1df23eaaa9af73fa99655 pinned) reads is not known here: this build's deployments record no such venue decoder
  - what the agent may do at the venue 0x59F2f1fCfE2474fD5F0b9BA1E73ca90b143Eb8d0: its terms (tokens, prices, amounts, recipients) are on chain only as the hash 0xcb33fdafb6978fc4355cc53c7e77840ebbe73f4deb8850f2a382712933aaec6d. The account's owner has them in the config, and `permission show` with that config holds them to this hash
This is what the agent's key may do under this permission. The account's owner can change or end it at any time, and the owner's own key and any other permission of the account are not bound by it.
```

(From a local-chain test of 2026-12-27, so with the instances then current: a
trading mandate with one token and one venue, installed by a rotation; the venue's decoder is the test's own deployment,
and the key is the software key of the local-chain tests
`[V a_trading_mandate_is_read_with_its_venue_named_and_its_terms_said_to_be_off_chain]`.)

Where the agent is registered in an ERC-8004 identity registry, its id there
is enough: `permission read --agent-id <n> --registry <address>` takes the
account from the registry and the permission's id from the agent's
registration file, holds the file to the registry's wallet, and then reads
as above ([`ERC8004.md`](ERC8004.md#how-a-counterparty-reads-it)).

A limit is worth the code that enforces it, so the command looks at the code
first, and reads the mandate only where that code is known:

- **The account's own code.** A Kernel account is a small proxy, the same
  bytes for every account (code hash
  `0xaaa52c8cc8a0e3fd27ce756cc6b4e70c51423e9b597b11f32d3e49f8b1fc890d`),
  with the Kernel implementation's address in its storage. The command reads
  the code and that address, and goes on only when the implementation is the
  `kernel` of the build's deployments for the chain. Any other address is an
  error and is asked nothing: an address without code, other code, the same
  proxy with other code behind it, or a key's own address running Kernel's
  code under EIP-7702, where the key signs whatever a mandate says. What
  such an address would answer about a permission is its own word.
- **Each module by its address and the hash of the code there now**, with its
  key in the build's deployments (`agentPolicy`, `p256Signer`, a venue's
  decoder, `safeShapes`), or `UNKNOWN code`. "The build's deployments" are
  the files of [`contracts/deployments/`](../contracts/deployments/) as they
  were when the binary was built: Base Sepolia, Sepolia, Arc testnet, BNB
  testnet and Arbitrum Sepolia. A chain without a file there is an error. An
  instance deployed after the build is unknown to it, and an earlier one
  (`agentPolicyV<n>`) is named by its key and not read as the current one: a
  newer build reads the first, and
  [`DEPLOYMENTS.md`](DEPLOYMENTS.md) says what the second lacks. A module
  marked withdrawn in the file is said to be.
- **The permission as the account holds it.** A permission with no policy
  checks the agent's signature and nothing else, and a policy whose entry
  tells the account to pass over it is not asked: either is said, and the
  install's terms are then not shown at all, since the account does not hold
  the agent's key to them. A flag on the permission itself, under which the
  account refuses it for operations or for signatures, is said too.
- **Whether the permission is in force.** The account's owner can end a
  permission and leave its record where it was: by moving the account's nonce
  past it (`invalidateNonce`), or by taking back its right to `execute`. The
  terms are then shown as what the permission held, with a `NOT in force`
  line, and so where the mandate's window is over by the time of the chain's
  last block. And where the agent's key is also the key of the account's
  root, or the permission is itself the root, that is said: no mandate binds
  the root `[V a_mandate_that_has_ended_or_that_binds_nobody_is_said_to]`.
- **The mandate** is read as `permission show --installed` reads it (above):
  from the transaction that installed the permission, each entry read back
  from the chain as it stands now. The install is taken only from a call that
  is known to have run: one of an operation that succeeded, or of the
  account's creation by the factory of the build's deployments. A transaction
  that carries a second one beside it is an error, since an owner could put a
  narrower mandate next to the one in force for a reader to find
  `[V a_decoy_installation_hides_no_part_of_a_mandate]`. A line is `ok` when the chain confirms
  the install's entry, and `NOT` when it does not. The agent's key is the
  one the signer holds, compared with the one the install gave it. A signer
  module the build's deployments do not record is not asked for a key,
  since its answer would be whatever its code says: the key is then not
  shown, and the policy's terms still are. `--from-block` works as it does
  there, and costs what it costs there: the policy's logs are then read
  from that block to the chain's head, so that no later install is missed.
  Through a node that answers for 200 blocks of logs at a time that is a
  request for every 200 blocks since the install; where the node serves the
  chain's earlier state, the command without `--from-block` reads one
  block's logs. A node that has pruned the install's block serves neither.
- **The token an x402 payment moves.** The policy signs a payment under the
  signing domain the mandate holds for the token, so it is the domain that
  decides which token moves. The command holds it to the one the build has for
  the token, or to the one the token's `name()`, `version()` and address give,
  and marks the token's line `NOT` where neither is it: a worthless token
  listed with USDC's domain would let the agent spend USDC under the limits
  shown for the other
  `[V a_token_with_another_tokens_signing_domain_is_not_confirmed]`.
- **A shape judge's pin.** The policy has no view of the judges it holds, so
  their lines rest on the install and on the code at their addresses now, and
  the closing lines say so.
- **What is not on chain.** A venue's terms (which tokens, at what price,
  to whom, how much) are in the owner's config, and the mandate pins them as
  a hash. The command names the decoder, the code hash the mandate pins for
  it and the hash of the terms, and says that the terms themselves are not
  established. The owner can hand the venue's entry of the config over;
  `permission show` with a config that has it holds it to that hash.
  Likewise the document behind a CoW Swap venue's `appData` is in the config
  and not on chain.
- **An open payee list** (`OPEN`) is the mandate, read whole: the agent
  picks who is paid in that token. It is `"anyone"` in the JSON.
- **A pause** is said with who set it. A paused module's calls are refused,
  so a pause narrows what the lines above it allow.

**The exit code.** 0 when every line is `ok`: the mandate shown is the whole
of what the permission allows, the chain confirms each entry now, and the
account, the policy and the signer are code of the build's deployments. 2
when something is not established; the list of what closes the output, and
the mandate is still printed. 1 for an error, the chain not read among them:
then nothing is printed, since a mandate read in part would read as whole.
3 when the node gave no one block to read at, or that block did not stay
part of the chain ([One block behind every
decision](#one-block-behind-every-decision)): nothing is printed then
either.

**`--json`** prints one object in place of the text: `chainId`, `account`,
`permissionId`, `install` (the transaction, its block, the installation's
number), `modules` (the account's implementation, the policy, the signer,
each venue with its decoder, its pinned `codeHash` and the `configHash` of
its terms, each shape judge; `recordedAs` is the key in the build's
deployments, or `null`), `agentPublicKey`, `x402Domains` (each token with
x402 on, the signing domain the mandate holds for it, and in `tokensOwn`
whether that is the token's own), `guardian`, `paused`,
`notEstablished` (below), with `--agent-id` an `agent` object (the registry,
whether its code is the code read, the agent's id, its owner and wallet, the
URI where it carries no file, the file's size and hash, and the permission
and policy the file names), and under `policy` the mandate in the form of this file's
[`policy`](#policy--the-mandate), amounts as decimal strings and addresses
checksummed. Put into a config in place of its `policy`, it describes the
mandate on chain: `permission show --installed --check` with that config
finds no difference
`[V a_mandate_is_read_from_the_chain_with_no_config_and_goes_back_into_one]`.
It has no `venues`, for the reason above; with the venues' entries from the
owner added, the same check holds them to their hashes.

Each item of `notEstablished` is the sentence the text gives (`what`) and
its `kind`, so that a script need not read the sentence:

| `kind` | What is open |
|---|---|
| `offChain` | a venue's terms, which the chain holds as a hash |
| `unknownCode` | the policy, the signer, a venue's decoder or a shape judge is not what the build's deployments record: another address, a withdrawn module, other code than recorded, than pinned, or than on chain now |
| `notConfirmed` | an entry or a number of the install that the chain does not confirm now, the agent's key among them; or a signing domain that is not established to be its token's |
| `flag` | a flag on the permission or on its policy's entry |
| `noPolicy` | the permission holds no policy |
| `notInForce` | the account takes no operation under the permission: its owner ended it or took back its right to `execute`, or its window is over |
| `root` | the agent's key is the account's root key too, or the permission is the account's root: no mandate binds it |
| `registryCode` | with `--agent-id`: the identity registry runs code the build has not read, or stands at another address than the one it was read at, so the agent's wallet and URI are that code's word |
| `registrationFile` | with `--agent-id`: the agent's registration file came from the caller (`--registration`), and the chain holds its URI and no hash of it |

A script that has a venue's terms from the owner and holds them to the
`configHash` itself can so require that every item is `offChain`. The exit
code is 2 with any item, of any kind.

What the command does not say: how much of a budget is spent (`permission
spent`, with the config), whether the account holds what the mandate lets
the agent spend, and anything about the owner, whose key the mandate does
not bind and who can change or end the mandate at any time. It takes the
permission's id as given and does not look for an account's permissions.
And all of it is the RPC's word: a node can answer what it likes, so it is
worth a node you run or trust. A node that answers otherwise than the
install says shows as `NOT` lines, where the two disagree.

**On the test networks.** Seven mandates of the accounts recorded in
[`REDEPLOY.md`](REDEPLOY.md#moving-accounts-to-the-instances-of-2026-12-24)
(the first below in
[its section of 2026-12-26](REDEPLOY.md#moving-two-accounts-on-base-sepolia-2026-12-26))
were read with nothing but the address, the id and a public node. Each
came out with the transaction and the block its record names, and with
every entry confirmed:

| Chain | Account, permission | What the command said |
|---|---|---|
| Base Sepolia | `0x6bB73920bA44155C76ff9c11bA53c54968b1BF6B`, `0x64656d34` | exit 0: the counter's one call, USDC limited per operation, per day and in all, one paymaster, a ceiling on the price of gas; it continues `0x64656d33` on `agentPolicyV17` |
| Base Sepolia | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8`, `0x6172634d` | exit 0: the judge named `safeShapes`, a guardian |
| Base Sepolia | the same, `0x67777033` | exit 2: the venue named `gatewayIntentDecoder`, its terms a hash |
| Base Sepolia | `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628`, `0x73653130` | exit 0: x402 payments to one seller |
| Sepolia | `0xeAb60Ce78Af6e62E268dfF4af9186b7C61c2bcEd`, `0x72637038` | exit 2: six venues, each decoder named by its key (`cowSwapDecoder`, `swapRouter02Decoder`, four sets of call rules), six sets of terms as hashes, a guardian |
| Arc testnet | `0xae7b1a3f214d27C55129896CD92B742C311C8BC8`, `0x6172634f` | exit 0: three tokens, four payees, x402 on for one |
| Arbitrum Sepolia | `0x7aB9A3CCB9DA40483454f1E38e1454A618715dA0`, `0x61726234` | exit 2: the venue named `swapRouter02Decoder`, one paymaster, a total |

Two ids those records show replaced, `0x64656d33` (by `0x64656d34`) and
`0x6172634e` (by `0x61726350`), came out as not installed, exit 1. The public
nodes differed more than the mandates: one answers for 200 blocks of logs,
two had pruned the install's block, others limit the rate of requests; the
reads above are the ones a node answered whole, and BNB Smart Chain
testnet's mandate was read through none `[V the command's output for each,
2026-12-27 05:00 to 05:10 UTC, a build of this change]`. On 2026-12-31 the
seven were rotated to the current instances, each under a new id
([`REDEPLOY.md`](REDEPLOY.md#moving-permissions-to-the-instances-of-2026-12-31)).

## Example

```json
{
  "deployments": "../contracts/deployments/84532.json",
  "owner": { "tpm": "0x81010010" },
  "ownerPublicKey": { "x": "0xa6167e4e202449fb153735e02464f56b136e8e86d60c9ef083e7d3441387dc09", "y": "0xebe5715052910fe678f525cd3420b7e1abeb0c7bc2b6a11a89b1c48f2f5bfa45" },
  "agent": { "tropic01": { "port": "/dev/ttyACM0", "slot": 1 } },
  "recovery": { "keyfile": "/media/me/USB/recovery.json" },
  "recoveryDelay": "none",
  "permissionId": "0x74727334",
  "salt": "0x0",
  "account": "0xEdB645B14e2f952C5784e34949b58F0826fBc9E9",
  "policy": {
    "allow": [
      { "target": "0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3", "selector": "0xd09de08a" },
      { "target": "0x8BD66c1d311Dd290565D20f4e99d7CFD6B7E70F3", "selector": "0x00000000" }
    ],
    "maxValuePerOp": "1000000000000000",
    "budget": "3000000000000000",
    "validAfter": 0,
    "validUntil": 1795046400,
    "tokens": [
      { "token": "0x036CbD53842c5426634e7929541eC2318f3dCF7e", "maxPerOp": "20000000", "budget": "100000000", "payees": "none" }
    ]
  }
}
```

(The `tokens` entry is illustrative.) Unknown fields are an **error** at the
top level, in `policy`, `allow`, `tokens` and public keys (a misspelled
`validAfter` must not silently become 0); inside a key spec an unknown field
is ignored. Field names are case-sensitive. Every value is written with its
name: a list where the config has an object, such as a token's entry
written as
`["0x036CbD53842c5426634e7929541eC2318f3dCF7e", "100000", "1000000"]`,
is an error that names the place, `policy.tokens[0]`, since nobody reading
such a file could tell the cap from the budget in it. A token listed twice in
`tokens`, or a decoder listed twice in `venues`, is an error when the config
is read: the phone's review and the policy both refuse such a mandate, and
the CLI says so before anything is sent.

A mandate for a common case does not have to be put together from the
fields below. [`examples/mandates/`](../examples/mandates/README.md) holds
six complete configs, one mandate each: pay listed x402 sellers, the same
with the gas billed in the token, the same with feedback about a seller in
ERC-8004's reputation registry, send one token to one address, sell one pair
at CoW Swap, call listed functions. Each leaves the values that are the owner's choice as
placeholders between angle brackets, such as `"<VALID_UNTIL>"`. A string
value of that form is an error when a config is read, in any field, and the
error names each place where one is left, so a starter config cannot be
used half filled `[V agent.rs:
a_placeholder_left_in_a_starter_config_is_refused_with_its_place; anvil_cli:
a_starter_config_with_a_placeholder_left_is_refused_and_nothing_is_sent]`.

## Fields

### Top level

| Field | Required | Type and syntax | Meaning |
|---|---|---|---|
| `deployments` | yes | path, relative to this file's directory (or absolute) | the module addresses for the chain: `contracts/deployments/<chainId>.json`. Where the mandate allows a Safe transaction or a batch (`execTransaction`, `multiSend`), the CLI pins the shape judge the file names as `safeShapes`, at the code the chain holds, and refuses the config where the file names none: the policy installs such a mandate only with its judge ([#251](https://github.com/postcryptum-research/agent-keys/issues/251)). A module the file marks as `withdrawn`, or this build of the CLI does for the chain, is named at every command; no mandate is installed with it and the agent's operations under a mandate that has it are refused, while `permission rotate` off it runs ([`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules)) |
| `owner` | yes | key spec (below) | where the owner (root) key lives; opened **only** to sign an owner operation |
| `agent` | yes | key spec | where the agent key lives; opened to sign the agent's operations |
| `permissionId` | yes | `0x` + exactly 8 hex digits (4 bytes) | which permission of the account this file describes; unique per account — a schedule uses one id per window |
| `account` | no | address | **pins** the deployed account. Without it the address is *derived* from the file (owner key, first permission, salt) — which changes as soon as the mandate changes, so pin it once the account exists. With `ownerKeyOnly` the derived address does not depend on the mandate, and no pin is needed |
| `ownerPublicKey` | no | `{"x": "0x…64 hex", "y": "0x…64 hex"}` | the owner's public key, as `key show` prints it. Lets the agent derive and deploy the account without the owner key being reachable. Needed when `account` is not pinned, and for the first operation that deploys the account. Checked to be a point of P-256 when the file is read, with the field named in the refusal (#644): a digit wrong in a pasted key is a key nobody holds, and an account created with it could never be rotated, revoked or recovered. Refused where it is the agent's key (#647), at the read where `agentPublicKey` is written and where the account is derived otherwise: the agent's key would be the account's root key |
| `agentPublicKey` | no | same | the agent's public key, checked as `ownerPublicKey` is. Without it every command that opens a chain session opens the agent key for its public half, so it is needed on any machine that cannot reach the agent's chip: status, revoke and recovery commands included, not only install and rotate |
| `secondKey` | no | `{"scheme": "mldsa65", "secureEnclave": label}` (the default), `{"scheme": "leansphincs", "sealed": path}`, on Arc `{"scheme": "slhdsa", "sealed": path}`, or for tests `{"scheme": "leansphincs", "software": 32-byte hex}` | **an experiment, refused by every regular build** ([`experimental/hybrid`](../experimental/hybrid/README.md#in-the-cli-an-agent-with-two-keys), [`POST_QUANTUM.md`](POST_QUANTUM.md)): a second key the agent signs with beside its P-256 key, under a permission whose signer takes both signatures or nothing. Read only by a build with the feature `hybrid-experimental`, which is in no release. `secureEnclave` names an ML-DSA-65 key the Secure Enclave made and holds (`key second --label <label>`, macOS 26): the default since 2026-12-12, so that the second key is in the chip as the first is. `sealed` is the file `key second --scheme leansphincs --out <file>` writes: a hash-based key's seed sealed to this Mac's Secure Enclave, to its P-256 key and its ML-KEM-768 key together, which alone open it while the Mac is unlocked (macOS 26; a file sealed before 2026-12-12 rests on the P-256 key alone, and the CLI warns each time it opens one). `software` is a seed in the clear, which the test builds alone allow. Exactly one place. A `leansphincs` key signs at most 2^30 messages and nothing counts them. An `slhdsa` key (SLH-DSA, `key second --scheme slhdsa --out <file>`, sealed as `leansphincs` is) is for Arc only, where Arc's own precompile checks it, and may sign up to 2^64 messages. The signer module is `hybridSignerMlDsa65`, `hybridSignerLeanSphincs` or `hybridSignerSlhDsaArc` of the deployments file, which no network's file of the project names; the experiment's own record names them (`experimental/hybrid/deployments/`) |
| `ownerSecondKey`, `recoverySecondKey` | no | `{"scheme": "mldsa65", "secureEnclave": label}`, or as `secondKey` | **an experiment, refused by every regular build** ([`experimental/hybrid`](../experimental/hybrid/README.md#the-owners-side-the-account-moved-to-pairs)): the owner's and the recovery key's second keys. `owner hybrid` moves the account's root to the deployments file's `hybridValidator<Scheme>` and the recovery to its `hybridRecoveryValidator<Scheme>` in one owner operation; from then on every owner operation is signed by both keys. An `mldsa65` key is made and held by this Mac's Secure Enclave (`key second --scheme mldsa65 --label <label>`, macOS 26) |
| `recovery` | no | key spec (`keyfile` or a hardware key) | the cold recovery key (`owner add-recovery`, `owner recover`, `owner set-root --as-recovery`) |
| `recoveryDelay` | for `owner add-recovery` and `owner replace-recovery` | seconds, from 600 (10 minutes) to 2592000 (30 days), or `"none"` | how long the recovery key waits between a start, which everybody can see on chain, and the takeover ([#557](https://github.com/postcryptum-research/agent-keys/issues/557)). A number puts the key on `TimelockedP256RecoveryValidator` (the deployments file has to name it, `timelockedP256RecoveryValidator`), `"none"` on `P256RecoveryValidator`, where it takes over at once. The two commands refuse a config without the field, since which of the two you get is yours to say; the others read the chain. How to choose: [`RESILIENCE.md`](RESILIENCE.md) §3.4. The two commands ask the chain's validator for its least delay and refuse a shorter one before anything is signed, naming the least: 86400 (one day), and 600 on a test network's instance, which a rehearsal needs ([#588](https://github.com/postcryptum-research/agent-keys/issues/588)). On a network that is no test network they refuse under one day whatever the instance answers (AK8-17 of the eighth audit, [#566](https://github.com/postcryptum-research/agent-keys/issues/566)) |
| `ownerKeyOnly` | no | `true` or `false`, default `false` | `true`: the account is created from the owner's key alone, and its first mandate is the owner's first operation. Its address then follows from the owner's key, the salt and the deployed contracts only, the same on every chain where those are at the same addresses, whatever its mandates ([#251](https://github.com/postcryptum-research/agent-keys/issues/251), decision 3). Such an account is created with `account create`, a plain call of the factory from the gas wallet; then the owner installs the first mandate (`permission add`), from the phone too. Until both are done, the agent's operations and the owner's are refused with those two steps named. `false` keeps the earlier form, in which the account is created with this file's mandate already in it, by the agent's first operation: a file written before keeps deriving the same address |
| `salt` | no | hex number, default `0x0` | the factory salt; only affects the address of an account not deployed yet. The address does not depend on whether the account is created through the staked factory (`kernelFactoryStaker` in the deployments file, [#102](https://github.com/postcryptum-research/agent-keys/issues/102)) or through Kernel's factory itself |
| `bundlerPreVerificationFactor` | no | whole number from 1 to 64, default 1 | widens the CLI's ceiling on a bundler's `preVerificationGas` by this factor, for the agent's operations and nothing else: the owner's and the recovery key's operations keep the ordinary ceiling, since no mandate bounds them. For a chain whose bundlers fold the L1 data fee into that figure, where an honest one can exceed the ordinary ceiling and every operation would be refused. It is not part of the mandate and changes nothing on chain: a bundler may then be paid up to that many times more for an agent operation's bytes, from the mandate's budget, or from the paymaster's deposit when the operation is sponsored, which the budget does not bound. Leave it out unless the CLI refuses an honest bundler's figure on that chain ([FAQ](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)) |
| `bundlerFeeFloorWei` | no | whole number of wei per gas from 1 to 1000000000000 (1000 gwei), no floor when absent | lets a bundler's fees, for the agent's operations and nothing else, go up to this figure where twice the node's `maxFeePerGas` is lower (the CLI's estimate from the node, never under the node's `eth_gasPrice`: [FAQ](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)) ([#239](https://github.com/postcryptum-research/agent-keys/issues/239)). For a chain whose base fee has fallen far under a bundler's fixed floor: on Sepolia on 2026-11-27 the node's `maxFeePerGas` was 50000032 wei and Pimlico asked 1155000003, so the CLI refused every operation through it. It never lowers the node's bound, it is not part of the mandate and changes nothing on chain; the owner's and the recovery key's operations keep the node's bound. A bundler may then be paid that fee for an agent operation's gas, from the mandate's budget. It does not apply to an operation a paymaster pays for, sponsored or in a token: there the paymaster's deposit pays, which the budget does not bound, and the node's bound holds. With it above the node's bound the CLI prints the ceiling it applies on every operation that takes it, a repriced one included. Set the smallest figure the chain's honest bundlers ask ([FAQ](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)) |
| `policy` | yes | object (below) | the mandate this permission should have |

### Key specs

Exactly one of:

| JSON | Backend | Notes |
|---|---|---|
| `{"tpm": "0x81010011"}` | TPM 2.0 (Linux), persistent handle | build with `--features tpm` |
| `{"tpm": {"handle": "0x81010012", "pcrs": [0, 2, 4, 7]}}` | TPM key sealed to those PCRs | signs only while the boot state matches |
| `{"tpm": {"handle": "0x81010013", "authFile": "/etc/tpm_sign/owner.auth"}}` | TPM key protected by a secret (created with `key create --auth-file`) | for an owner key on the agent's chip; the file root-only, mode 0600 ([`KEY_POLICY.md`](KEY_POLICY.md) rule 3): one that group or others may access is refused. `authFile` does not combine with `pcrs`: a TPM key with both, or with any other field, is refused |
| `{"secure-enclave": "label"}` | Apple Secure Enclave | `--features secure-enclave`, macOS |
| `{"windows-tpm": "name"}` | Windows TPM through CNG | `--features windows-tpm`, Windows |
| `{"tropic01": {"port": "/dev/ttyACM0", "slot": 1}}` | TROPIC01 USB devkit, ECC slot 0–31 | `--features tropic01` |
| `{"yubikey": {"slot": "9c", "serial": 12345678}}` | YubiKey 5 PIV slot (`9a`, `9c`, `9d`, `9e`, `82`–`95`); `serial` is optional and picks one of several YubiKeys | `--features yubikey`; the PIN is asked at use. As the agent key only a slot with PIN policy never and touch policy never is accepted. Keys are generated with ykman, not `key create` ([`YUBIKEY.md`](YUBIKEY.md)) |
| `{"keyfile": "/media/…/owner.json"}` | encrypted key file | **owner or recovery only**, refused for the agent; asks the passphrase at use |
| `{"phone": {"label": "owner-phone", "publicKey": {"x": "0x…", "y": "0x…"}, "fingerprint": "ABCDE-FGHIJ-KLMNO-PQRST"}}` | the owner's phone ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)) | **owner only**. `key create --phone <label> --agent <cfg>` enrolls the key and prints this snippet, with five records of the enrollment that the CLI does not act on: `"platform"`, `"attestation"` (`strongbox` or `tee` as the verified attestation says, `none` without evidence), `"revocation"` (`checked` or `not checked` against Google's list at that time), `"bootState"` (`verified`, `self-signed` or `unverified` as the phone's verified boot reported its operating system, `none` without evidence; `unverified` is refused unless the enrollment passed `--allow-unverified-boot`) and `"deviceCredential"`. `key show --phone` prints `attestation`, `revocation` and `bootState` (not `platform` or `deviceCredential`). The phone's answer is authenticated by a secret in the QR, and the CLI also asks for the fingerprint on the phone's screen (`--phone-skip-fingerprint` to rely on the secret alone, `--phone-fingerprint` for scripts); `fingerprint` is what the phone showed, and the key is refused before any session when it is not its `publicKey`'s. Every owner operation opens a one-shot LAN session behind a QR (`--listen`, `--phone-timeout`) |
| `{"software": "0x…64 hex"}` | plaintext scalar | **tests only**: refused in every role unless built with `--features insecure-software-keys` (the integration tests' build; never a release) |

### `policy` — the mandate

| Field | Required | Type and syntax | Meaning |
|---|---|---|---|
| `allow` | yes, non-empty | list of `{"target": address, "selector": "0x" + 8 hex}` | the calls the agent may make. `selector` `0x00000000` = a plain value transfer: empty calldata only (a body of 1–3 bytes is refused, and so is a longer one that starts with four zero bytes, [#76](https://github.com/postcryptum-research/agent-keys/issues/76)). One entry admits its call directly, through an owned Safe and as a Safe batch leg alike |
| `maxValuePerOp` | yes | decimal string, wei (≤ 2¹²⁸−1) | most native value one operation may move (including value moved inside a Safe transaction) |
| `budget` | yes | decimal string, wei | total native value over the permission's life, or in each window when `period` is set, **plus** the maximum gas cost of each operation the account pays for itself ([choosing it](#choosing-the-window-and-the-budget)) |
| `total` | no | decimal string, wei | the most the native budget may give over the mandate's whole life, across its periods ([#470](https://github.com/postcryptum-research/agent-keys/issues/470); [a total](#a-total-over-the-mandates-life)). Needs a `period`, is not `"0"` and is at least `budget`: the CLI refuses the file otherwise when it reads it, as `AgentPolicy` refuses the mandate at install |
| `validUntil` | yes | integer, Unix seconds, > 0 | end of the window: after it the EntryPoint refuses the agent's operations |
| `validAfter` | no, default 0 | integer, Unix seconds, < `validUntil` | start of the window (0 = at once); several permissions with their own windows make a schedule |
| `tokens` | no | list of `{"token": address, "maxPerOp": decimal string, "budget": decimal string, "total": decimal string, "x402": bool, "payees": [address, …] or "none"}` | per-token limits in the token's base units (USDC: 6 decimals, so `"20000000"` = 20 USDC). `total` (optional): the most of the token over the mandate's whole life, with the rules of `policy.total`. `maxPerOp` is the most one operation may move of the token, summed over its calls: transfers, approvals and x402 registrations, in a batch and inside a Safe batch alike ([#76](https://github.com/postcryptum-research/agent-keys/issues/76); an `AgentPolicy` instance from before 2026-11-20 checks each call on its own). An approval the agent makes must be withdrawn (`approve(spender, 0)`) later in the same operation: approve, use, withdraw, in one batch. An operation that leaves one standing is refused, so that no allowance of the agent's outlives a revoke; the same holds for an operator grant (`setApprovalForAll(operator, true)` of ERC-721 and ERC-1155, withdrawn with `false`; the same for ERC-6909's `setOperator`, and for its `approve(spender, id, amount)`, withdrawn with amount 0). ERC-777's `authorizeOperator` (`0x959b8c3f`) cannot be listed in `allow`: the CLI refuses the config, as `AgentPolicy` refuses the mandate. `allow` lists `transfer`, `transferFrom`, `approve` or `increaseAllowance` only on a token that has its entry here: on any other target the CLI refuses the config, as `AgentPolicy` refuses the mandate at install. Required for every token whose `transfer` / `transferFrom` / `approve` / `increaseAllowance` is in `allow` — without one the call is refused. A token with an entry here is callable through those four functions only: a mandate with any other `allow` entry on it (`permit`, a `mint`, a vault's `withdraw`) is refused whole, by the CLI before anything is signed and by `AgentPolicy` at install (`InvalidConfig`), because through such a function the token would move past its limits (an `AgentPolicy` instance from before 2026-11-20 lets such an entry through unmetered, [#79](https://github.com/postcryptum-research/agent-keys/issues/79): rotate a mandate that sits on one). One entry per token. `x402` (default `false`): the agent may also pay x402 in this token (EIP-3009, e.g. USDC) from the same budget; the CLI reads the token's `DOMAIN_SEPARATOR()` and installs it with the limit ([`ERC1271.md`](ERC1271.md)). `payees` says who the token may go to, and every entry must say it before a mandate is installed from the config (`permission add`, `rotate`, the account's first operation refuse otherwise; a config without it still loads for status, show and revoke), as a list or as `"none"` ([who a token may be paid to](#who-a-token-may-be-paid-to), [#514](https://github.com/postcryptum-research/agent-keys/issues/514)). `"none"`: paid to nobody, a token a venue may charge and the agent can neither transfer nor pay x402 in. A list: the only addresses the token may go to — the recipient of `transfer` and `transferFrom`, the spender of `approve` and `increaseAllowance`, the payee of an x402 payment. A listed spender can move its allowance wherever it likes, so list a spender only if you would list everyone it pays. A list binds the agent's calls to the token contract and nothing else, which leaves two things to the owner. Allowances that already exist stay valid: installing a list revokes none, and the agent cannot clear one either (`approve(spender, 0)` to an unlisted spender is refused like any other), so before moving a token to a list, read the account's allowances for it and zero the unwanted ones with a root operation. And another contract in `allow` that holds an allowance from the account (a router, a vault) is not the token, so what it moves is not checked against the list. Permit2 is the plain case (the token's allowance goes to Permit2 once, and `Permit2.approve(token, spender, …)` then names who may pull it), which is why Permit2 is never a valid `allow` target, see below; the same holds for any other such contract, and those cannot be enumerated. Lists need the `AgentPolicy` deployed to Base Sepolia on 2026-11-20 (`0x2E6F47B2F3d0F3E6071eCdBc0b445a2B26d23D95`, [#66](https://github.com/postcryptum-research/agent-keys/issues/66)) or a later one: an earlier instance would ignore them, so the CLI refuses a config with a list rather than install its mandate there, and the phone shows payees for this instance only |
| `tokenIds` | no | list of `{"token": address, "id": decimal string or 0x hex, "maxPerOp": decimal string, "budget": decimal string, "total": decimal string, "payees": list of addresses or "none"}` | limits per token id of an ERC-6909 contract, in the id's base units ([#186](https://github.com/postcryptum-research/agent-keys/issues/186)). `total` (optional): the most of the id over the mandate's whole life, with the rules of `policy.total`. ERC-6909's `transfer` (`0x095bcdb6`), `transferFrom` (`0xfe99049a`) and `approve` (`0x426a8493`) in `allow` need a limit here for their target, and each call is held to the limit of the id it names: `maxPerOp` summed over the operation's calls, `budget` over the mandate's life or per `period`. An id without an entry cannot be moved. A contract with entries here may have only these three functions in `allow` (not `setOperator`: an operator could move every id), and no entry in `tokens`. An allowance the agent gives for an id must be withdrawn in the same operation, as for a token. `payees` says who the id may be paid to, as a token's does ([below](#who-a-token-may-be-paid-to); #514): a list, the only addresses its `transfer` and `transferFrom` may pay and its `approve` may name, or `"none"`, with neither `transfer` nor `transferFrom` of its contract in `allow`; an entry without it, or with `"anyone"`, installs nothing. There is no x402 for an id. Needs an `AgentPolicy` that has these limits: the CLI asks the deployed one (`idAsset`) before anything is signed, and `status` shows each id's limit and what it has spent |
| `period` | no | seconds | every budget of the mandate (native and per token) starts afresh each `period` seconds, counted from 1970-01-01 00:00 UTC: `86400` is a budget per UTC day. `0` or absent: a budget is for the mandate's whole life. `1` is refused where a mandate is installed (`permission add`, `permission rotate`, the creation of an account with it; the phone's review refuses the install too): the policy takes an operation only in a window of two seconds or more, so a mandate of that period would install and never validate ([#568](https://github.com/postcryptum-research/agent-keys/issues/568); `trading_orders_under_a_mandate`, `a_period_of_one_second_is_refused_at_install`). Across a renewal the agent can spend one period's budget just before it and the next one's just after, so up to twice a budget in a short time, and no more; that is the number the phone shows. It holds for what the agent registers as for what it transfers: under a period an x402 authorization or an order must end with the period it is charged in (`validBefore` no later than the next period's first second, an order's `validTo` no later than the period's last one), and the policy refuses one that would still be usable in a later period, beside that period's own budget. The CLI shortens an order or an authorization to the period's end and refuses to make one in the period's last minute (with or without a period, it signs an x402 authorization for an hour at most, whatever the server allows); an operation built in a period's last 20 seconds waits for the next period, by the chain's clock: the time of the latest block, which is what the policy and the EntryPoint judge by, and not the machine's (`chain_time` in `signer/crates/agent-signer/src/chain.rs`; the test `an_operation_at_a_periods_end_waits_for_the_chains_next_period`, #499). Validation may not read the clock (ERC-7562), so each agent operation names its period in the signature and is valid in that period only; the CLI does this. Needs an `AgentPolicy` that knows periods: the CLI refuses the config where `deployments.agentPolicy` does not answer `period`, and the phone refuses such a mandate for a module its build does not know to enforce it. The instances on Sepolia, Base Sepolia and Arc testnet know periods since 2026-11-27, and every one deployed since does (`contracts/deployments/<chainId>.json`) |
| `maxFeePerGas` | no | decimal string, wei per gas | the most an operation of the agent's may offer per gas, its `maxFeePerGas` ([#514](https://github.com/postcryptum-research/agent-keys/issues/514); [the gas](#the-gas-a-ceiling-on-its-price)). From 1 to 2^64 - 1. On a policy that takes it every new mandate has one: absent, `permission add` and `permission rotate` propose ten times the chain's fee estimate, never under the node's own price, and say so; an account created with its first mandate needs it stated |
| `paymasters` | no | list of `{"paymaster": address, "token": address, "price": decimal string}` | the paymasters the mandate accepts ([#514](https://github.com/postcryptum-research/agent-keys/issues/514); [the gas](#the-gas-a-ceiling-on-its-price)): an operation of the agent's through any other is refused. A sponsor gives neither `token` nor `price`; one that bills the account a token gives the token, one of `tokens`, and `price`, the most of the token, in its smallest units, it may bill for one native coin (10^18 wei) of gas, from 1 to 2^88 - 1. At most four; where the token has a payee list, the paymaster is on it. Absent: no paymaster, the account pays its own gas. Needs a policy that takes the gas price ceiling |
| `nativeFace` | no | `{"token": address, "decimals": number}` | on a chain whose gas token is also an ERC-20 (Arc: USDC at `0x3600000000000000000000000000000000000000`, 6 decimals): what that token's limit charges counts against `maxValuePerOp` and `budget` too, one budget for both. Must be one of `tokens`, and the chain's own face (on Arc testnet that token with 6 decimals; on a chain without one, leave it out), as the owner's phone requires; needs an `AgentPolicy` that takes it, else what would install the mandate is refused; `permission show` prints it ([#251](https://github.com/postcryptum-research/agent-keys/issues/251)) |
| `venues` | no | list of `{"kind": "cowswap", "1inch", "uniswap", "rules", "seaport", "gateway", "jobs" or "channels", "decoder": address, "codeHash": bytes32 (optional; required for rules), "appData": bytes32 (cowswap only), "appDataDocument": string (cowswap only, optional), "maxLife": seconds (cowswap, 1inch, seaport, gateway, jobs and channels), "functions": […] (rules only, see below), "deposits": bool and "routes": […] (gateway only, see below), "providers": [address, …] and "evaluators": [address, …] (jobs only, see below), "receivers": [address, …] and "maxWithdrawDelay": seconds (channels only, see below), "pairs": [{"sellToken": address, "buyToken": address, "minBuy": decimal string, "perSell": decimal string}, …]}` | where the agent may place orders, and on what terms ([#80](https://github.com/postcryptum-research/agent-keys/issues/80)). The agent never calls the venue: it registers an order with the policy (`orderRegister`, which must be in `allow`), the policy asks the venue's `decoder` contract whether the order is within these terms and charges the sold amount to the token's `maxPerOp` and budget, and from then on the account vouches for exactly that order when the venue asks (ERC-1271). The terms, for `cowswap` (`CowSwapDecoder`): sell orders only, filled whole or not at all, no fee, the proceeds to the account itself, `appData` exactly as given, a lifetime of at most `maxLife`, and one of `pairs` at no less than its lowest price: at least `minBuy` of the buy token for each `perSell` of the sell token, both in base units (`"minBuy": "200000000000000", "perSell": "1000000"`: never under 0.0002 WETH for 1 USDC). `appData` is the hash of a document that tells CoW's order book what to do with an order beyond its signed fields: which application placed it, a partner fee and who receives it, calls made around the order ([#670](https://github.com/postcryptum-research/agent-keys/issues/670)). The mandate pins the hash, all zeros for no document, and `"appDataDocument"` gives the document itself; `order app-data` prints the two that belong together. A document that does not hash to `appData` is refused with the config. With the document the owner's review shows the application and the fee with its recipient, `permission show` says the same in a line `order data` under the venue's, and `order sell` prints the document with the order; with the hash alone both say that what the hash stands for was not shown. The documents travel in the request to the owner's phone, and the owner app reads a request of at most 64 KiB: one that would be longer is refused when the owner signs, with the sizes ([`TRADING_WALKTHROUGH.md`](TRADING_WALKTHROUGH.md#what-an-orders-appdata-commits-to)). The terms, for `1inch` (`OneInchLimitOrderDecoder`): a plain limit order of the account at 1inch's router, filled whole and once or not at all, with an expiration within `maxLife`, no extension and no call before or after the fill, the proceeds to the account itself, and one of `pairs` at no less than its lowest price; it has no `appData`. Such an order is filled by whoever holds it and its signature. The terms, for `uniswap` (`SwapRouter02Decoder`): not an order but a swap the account makes itself at Uniswap's SwapRouter02, at once, through one pool of the pair (`order swap`); the agent picks the pool's fee tier, the amount sold and the least bought, the bought token goes to the account itself, and the swap is one of `pairs` at no less than its lowest price. It has no `appData` and no `maxLife`: nothing of a swap is left to be filled later. The router call is reached only through the swap's registration, in the same operation. The terms, for `rules` (`CallRulesDecoder`): calls the account makes itself at one contract, the decoder's venue (`order call`). There are no `pairs`: `"functions"` lists the functions the agent may call there, each `{"selector": "0x" + 8 hex, "words": […]}` with a rule for **every** 32-byte argument word, in order: `"account"` (the word is the account's address: a beneficiary held to the account), `{"is": value}` (exactly this value: a token, a market, a zero; decimal or `0x` hex), `{"atMost": bound}`, `{"charged": token}` (the word is an amount, charged to that token's `maxPerOp` and budget; at most one a function) or `"any"` (the agent's choice; the phone shows it in bold and warns). A call passes only if its selector is listed, it is exactly as long as its rules and every word passes; no native value goes with it. Aave's `supply(asset, amount, onBehalfOf, referralCode)` for one asset and the account only is `{"selector": "0x617ba037", "words": [{"is": asset}, {"charged": asset}, "account", {"is": "0"}]}`. One such decoder is deployed for each contract (`contracts/script/DeployCallRules.s.sol`), so the deployments file names none by kind and `codeHash` is always stated. The decoder reads words, not the protocol: which word is a beneficiary, and what an offset or a length among the words has to be, is the owner's reading of that protocol ([`DAPPS.md`](DAPPS.md)). The terms, for `seaport` (`SeaportBidDecoder`, [#322](https://github.com/postcryptum-research/agent-keys/issues/322)): bids of the account at Seaport, each an amount of one token offered for one item of a collection, to the account itself. Here a pair is a bid the agent may make: its `sellToken` is the token paid, its `buyToken` the collection, and its price reads "at least `minBuy` items for each `perSell` of the token", so one item costs at most `perSell / minBuy`, rounded down (`"minBuy": "1", "perSell": "25000000"`: at most 25 USDC for an item). A bid is filled whole and once or not at all, lives at most `maxLife`, and whatever else it asks for (fees) is in the token paid and within its price; it has no `appData`. Whoever holds an item of the collection may fill it, and where the bid names no item that filler picks which. The tokens are taken by a conduit, not by Seaport. **A bid can outlive its mandate:** once Seaport has validated a bid it fills it without asking the account again, until the bid's end, so removing the mandate does not stop it; taking the allowance back does, and `permission revoke` does that. **The CLI builds no bid** (stage 1): the mandate is made, reviewed and revoked here, and an agent builds a bid with its own tooling and registers it (`orderRegister`); `order vouch --order <the registered bytes>` then gives the account's signature for it, once the policy holds it registered and the account vouches for it. The terms, for `gateway` (`GatewayIntentDecoder`): transfers at Circle's Gateway out of the account's balance in this chain's Gateway wallet, each a burn intent the account vouches for once ([`CIRCLE.md`](CIRCLE.md#gateway-both-ways-between-base-sepolia-and-arc-testnet-2026-12-19)). There are no `pairs`: `"routes"` lists the transfers the agent may make, 1 to 16, each once, each `{"sourceToken": address, "destinationDomain": Circle's domain (0 Sepolia, 3 Arbitrum Sepolia, 6 Base Sepolia, 26 Arc testnet), "destinationContract": Gateway's minter there, "destinationToken": address, "recipient": "account" or an address, "maxFee": decimal string}`: the token spent here, where it goes and as what, to whom (`"account"` is the account's own address on the destination, which has to be this account there with the owner's key as its root, as for CCTP; an address is exactly that one; no route is open to anyone), and the most fee one transfer may allow Circle, in the token's units. `maxLife`, at most 3600, is the longest the account vouches for one transfer after its registration; `"deposits": true` lets the agent put a route's token into the wallet (`gateway deposit`), uncharged, bounded by the owner's allowance to the wallet. A transfer (`gateway transfer`) is charged its amount and its fee cap when it is registered, so a route's `maxFee` and the amount together fit the token's `maxPerOp`; the charge is not given back: the budget is whole again with its next period, and a token's `total` counts it for good. **Circle asks the account once**, when the agent requests the transfer, on a block up to about five minutes old: a revoke or a pause stops only the transfers Circle has not accepted. The wallet is both the venue and its spender; Gateway's minter on the destination is a plain `allow` entry there, `(minter, 0x9fb01cc5)`, for the agent's own mint (`gateway mint`). The terms, for `jobs` (`JobEscrowDecoder`, [#674](https://github.com/postcryptum-research/agent-keys/issues/674)): the calls the account makes as the client of a job at an ERC-8183 escrow (`job open`, `job fund`, `job refund`), a job being work a provider does and an evaluator accepts or rejects. There are no `pairs` and no `appData`: `"providers"` lists who may be given a job and be paid for it, `"evaluators"` who may decide that it is done, 1 to 16 of each, and `maxLife`, more than 300, is the longest a job may run. The decoder is deployed on no chain yet, and the phone does not know it. The mandate this venue needs, and what it does and does not hold, are in [`JOB_ESCROW.md`](JOB_ESCROW.md). The terms, for `channels` (`X402ChannelDecoder`, [#673](https://github.com/postcryptum-research/agent-keys/issues/673)): deposits into payment channels of x402's `batch-settlement` scheme, from which requests are then paid by signatures (`channel pay`, `channel withdraw`). There are no `pairs` and no `appData`: `"receivers"` lists the sellers who may be paid that way, 1 to 16; `maxWithdrawDelay`, 900 to 2592000, is the longest the account may wait for money no seller claimed; and `maxLife` is how long after its registration a deposit can still be taken in. The account also needs the validator of vouchers, once (`owner add-vouchers`). The decoder is deployed on no chain yet. The mandate this venue needs, and what it does and does not hold, are in [`X402_CHANNELS.md`](X402_CHANNELS.md). The CLI puts the terms of every kind to the decoder's own `checkConfig` before a mandate is made of them; for `1inch`, `uniswap`, `seaport` and a charged token of `rules` it refuses a token address without code: the router takes a transfer there for done, so an order or a swap that buys such a "token" would give the sold amount away. For `seaport` it also refuses a collection that does not say it is an ERC-721: Seaport moves an item and an amount by the same call, so a token listed as a collection would be paid for by the unit. A pair is one direction; at most 16 pairs, each once. Every sold token, every token a venue of rules charges and the token a job escrow or a payment channel is paid in needs an entry in `tokens` and no payee list there (what is sold goes to whoever fills the order, and what is charged goes to the venue). **A mandate with venues needs a `period`**, and the policy refuses one without: an order is charged to the budget when it is registered, filled or not, and the charge is not given back; the budget is whole again when its period turns, and a token's `total` counts an unfilled order for good. (Whether a venue filled an order cannot be read from the venue for good after the order's end, so there is no refund.) The mandate pins the decoder's code hash and the hash of these terms. `codeHash` may be left out only for the decoder the deployments file names for the chain and the kind (`cowSwapDecoder`, `oneInchLimitOrderDecoder`, `swapRouter02Decoder`, `seaportBidDecoder`, `gatewayIntentDecoder`, `jobEscrowDecoder`, `x402ChannelDecoder`), and then the code at that address when the mandate is installed is pinned; any other decoder is refused until its `codeHash` is stated, because the owner approves a budget to whatever spender that code names; a decoder whose code changed judges nothing. The venue's own contract, the decoder and the venue's spender (CoW's vault relayer, Seaport's conduit, or 1inch's router or Uniswap's, each of which is both the venue and the spender; it holds the owner's allowance) are never valid `allow` targets, in this mandate or in any other of the account, installed before or after, and they stay so when the trading mandate is revoked (`AgentPolicy.venuePlace(account, address)`; the spender since [#149](https://github.com/postcryptum-research/agent-keys/issues/149)). Nothing clears that: these addresses stay out of reach as targets for every mandate of the account on this policy instance, and only a mandate under a new instance of the policy could name them again. The owner's operation that installs the mandate (`permission add`, `rotate`) also approves the venue's spender for each sold token (a venue of kind `jobs` has none: a job paid from an allowance the owner left would be charged to nothing, so the agent gives one itself, for one operation; one of kind `channels` has none either, since a deposit is an authorization of its own): one budget of it and no more, with or without a `period`, because what the spender takes through the allowance does not pass through the mandate, so the allowance is what a fault at the venue could cost. Under a mandate with a period the owner gives the next one with `permission allowance` when it is used up. An allowance does not outlive its mandate: `permission revoke` and `permission rotate` set to zero the allowances of the permission they remove that the new mandate does not take over. The chain keeps only the hash of a venue's terms, so the sold tokens are read from the config whose terms have that hash; when this config no longer holds them, `permission rotate` refuses until the config the permission was installed from is passed with `--old-config`. `permission revoke` never waits for it: revoking is the owner's move when the agent's machine is lost, made from wherever the owner is. It removes the permission in any case; without the terms it reads the allowance to the venue's spender on the chain for every token the configs at hand name and zeroes those it finds, and prints the spender and the tokens it looked at, so that an allowance of any other token can be cleared with the owner key (`approve(spender, 0)`). The phone shows the allowance of a trading install as "Allowance to the venue" and refuses the operation when a token the mandate sells is approved to anyone but the venue's spender, or for more than one budget. A config with venues therefore pins `account`. The phone shows a venue only when its build knows the decoder by address and code. Today, from the phone's core 0.4.4 on, on Sepolia (11155111) and on Base Sepolia (84532), on the policy `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`: CoW Swap (decoder `0x1b002dBb3E58f00de2de635B4A79D0B339F8495a`), 1inch's limit orders (`0x9bDa51b71b09422521973d2cddaa1502871E4cFf`), a swap at Uniswap's router (`0x6fcc3076ae3A61fD5861a286f922B2b44407eE98` on Base Sepolia, `0xB8dfb83c6d218E01479A6e85AC4476E2127F2da7` on Sepolia), rules for Aave V3's pool (`0x14b82e2cBF35926B6221d008e5A89DB1BD5D4887` on Base Sepolia, `0x112b620C87A7C4b9f53566dD422f20704140dbfe` on Sepolia), rules for CCTP's messenger (`0xC5135aC6A911B692173F2626dD57ff1D80d16F62`), on Sepolia rules for Compound v3's USDC market (`0x467b0caE921ceEaf64D832eFD242A2260e057E60`) and for Uniswap v3's position manager (`0x1CC3c09765f4867e440Dd9b7F61c227E2338e254`), and bids at Seaport (`0xD15ebf123367FCa1fdb97034d2f18E3DA5108DD7`); on Arc testnet (5042002), rules for CCTP's messenger (the same decoder), rules for USYC's Teller (`0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438`) and jobs at the ERC-8183 escrow (`0x63C043e2C40E708a92277c080E86Bdd327fa5596`); on Sepolia, Base Sepolia and Arc testnet, transfers at Circle's Gateway (decoder `0xB203b623D276c6655d7EB472511956E80cdc4cf0`, whose venue and spender is Circle's Gateway wallet `0x0077777d7EBA4688BDeF3E311b846F25870A19B9`); on BNB Smart Chain testnet (97) a swap at PancakeSwap's router (kind `uniswap`, decoder `0xA9325C70934886AE64dFc564F71B83B590d005b9`) and bids at Seaport, and on Arbitrum Sepolia (421614) a swap at Uniswap's router (`0x8C2cc6b7E88D6C5c878A50D52fC3a76E1fc100dB`), bids at Seaport and transfers at Circle's Gateway (the same decoder address); deposits into x402's payment channels (`0x7e20036d0fA06E975AF51a729f2C7370f61029e3` on Base Sepolia, `0x83e9DB23711e90A011eB02730953523b187c4e6E` on Sepolia, `0x868dF070c2BC1a4B5597402eD7934f89c0Ae0bf0` on Arc testnet, `0x4BccdFaFcb0BFdAD715883E20A60Ab992dD247ed` on Arbitrum Sepolia); each the decoder of that chain's deployments file with that chain's code; USDC in its units (`0x1c7D4B196Cb0C7B01d743Fbc6116a902379C7238` on Sepolia, `0x036CbD53842c5426634e7929541eC2318f3dCF7e` on Base Sepolia, `0x75faf114eafb1BDbe2F0316DF893fd58CE46AA4d` on Arbitrum Sepolia) and WETH `0xfFf9976782d46CC05630D1f6eBAb18b2324d6B14` on Sepolia; any other token is shown by its address, in its smallest units. A phone app with an earlier core knows the instances of its own build and refuses a mandate that names one it does not know. From the phone's core 0.3.17 on, the review reads a venue of kind `gateway`: each route with the chain it goes to by name, its recipient (in bold where it is not the account itself) and Circle's fee cap; how long the account vouches; the deposits with their allowance to the wallet; and, in bold, that Circle asks the account once, so that a transfer it has accepted completes after a revoke or a pause, and that money in Gateway comes back by a transfer or by a withdrawal that waits about seven days. It refuses a route to a minter or a chain it does not know (Gateway's minter and Sepolia, Arbitrum Sepolia, Base Sepolia and Arc testnet on the test networks; Arbitrum Sepolia from core 0.3.20 on) and a fee cap above the token's `maxPerOp`. A build knows the Gateway decoder the deployments file records (`gatewayIntentDecoder`, on Base Sepolia, Sepolia, Arc testnet and Arbitrum Sepolia). A mandate on an earlier policy instance is refused too: the build names such an instance as superseded and reads no mandate on it. A phone app built before 2026-11-24 does not know Sepolia, and one built from an earlier record of the deployments knows only the decoder and policy then current; both refuse |

**`transferFrom` on the allow-list reaches what others approved.** For a
token with a limit the policy holds `transferFrom(from, to, amount)` by
its amount (the token's `maxPerOp` and `budget`) and its recipient (the
token's `payees`). It does not hold `from`. Listing it lets the agent move
tokens that any address approved to the account, and inside a Safe
transaction tokens that any address approved to the Safe, to the payees
and within the limits. Paying out of the account's own balance needs
`transfer` only: list `transferFrom` where collecting from those who
approved the account is what the agent is for, and not otherwise
([`CONTRACTS.md`](CONTRACTS.md), #247). The same holds for ERC-6909's
`transferFrom` on a contract with `tokenIds`.

**A venue and a payee list do not share a token.** A venue takes what it
charges for itself: a bridge burns it, a pool holds it. That is not a
payment to a listed payee, so the owner's phone refuses a mandate where a
venue charges a token whose `payees` are a list (`rules` with a `charged`
word, or a trading venue that sells it). Give the venue a mandate of its
own, a second permission of the same account: there the token has a limit,
`"payees": "none"` and no transfer of it on the allow-list, so that the
agent cannot pay it to anyone and the limit bounds what the venue takes.
The first account on Arc testnet is set up so ([`CIRCLE.md`](CIRCLE.md)):
one mandate for payments, one for the bridge.

### Who a token may be paid to

Every entry of `tokens` says who the token may be paid to, in one of two
forms, and a mandate cannot say "pay anyone", as it cannot say "call
anyone" ([#514](https://github.com/postcryptum-research/agent-keys/issues/514);
[`ARCHITECTURE.md`](ARCHITECTURE.md#the-policy-is-the-attack-surface)):

- **A list**, `"payees": ["0xDf52800CfeBc64951816F958c4E12fD68E4dCC22"]`:
  the only addresses the token may be transferred to, approved for or paid
  by x402. An agent that pays x402 sellers has each seller on it.
- **`"none"`**: paid to nobody. The agent names no recipient of the token:
  no `transfer` or `transferFrom` of it is on the allow-list and no x402 is
  paid in it, and the CLI refuses the config otherwise, naming the token
  and the entry. A venue may still charge it, within the limit, and so may
  a paymaster the mandate names with this token and a price
  ([below](#the-gas-a-ceiling-on-its-price)): that is a payment to an
  address the owner named, not one the agent chose, and the phone's review
  shows the paymaster's row beside "none — paid to nobody" `[V
  each_paymaster_is_shown_with_what_it_bills]`. Its `approve` may stay on
  the allow-list: the policy has the agent withdraw an allowance in the
  operation that gives it, so only what that operation calls can take the
  token, and the cap bounds it.

`"none"` is installed as the policy's own form of a token without a payee
list, the one a venue's mandate always had: the token has its limit and no
list (`payeesOnly` false), and nothing of the agent's names a recipient.
The policy holds it so without a change of its own `[V AgentPolicy.sol]`:
a call to the token passes only as an allow-list entry, and on a token with
a limit only as one of its four metered functions (`_chargeToken`), so with
no `transfer` and no `transferFrom` listed no call of the agent's pays it
to an address; an x402 registration needs the token's signing domain,
which the install writes only for `"x402": true` (`PolicyRecords.registerX402`); and the
account vouches (ERC-1271) for nothing else but a registered x402 payment
or a registered order, whose decoder the mandate pins. An empty list is no
encoding of it: the policy refuses one, and a token with a list cannot be
sold at a venue. `a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents`
installs one and has the agent's transfer of it and its x402 registration
refused by the policy `[V anvil_cli]`. The policy refuses the open form
itself as well: its install takes no token without a list beside a
`transfer` or `transferFrom` of it or x402 in it, so a mandate built by
hand, past the CLI and the phone, cannot say "pay anyone" either `[V
PolicyInstall.sol; test_payees_anOpenListIsRefusedAtInstall]`. An instance
deployed before that rule still installs one; `docs/DEPLOYMENTS.md` says
which.

**A token id** of an ERC-6909 contract (`tokenIds`) is paid to a list or
to nobody in the same two forms, under its own `payees`: its list binds
the receiver of its contract's `transfer` and `transferFrom` and the
spender of its `approve`, and `"none"` holds while neither transfer of the
contract is on the allow-list. The policy keeps the list as a token's,
under the id's `idAsset`, and refuses at install an id without one beside
either transfer `[V PolicyInstall.sol, _idsListed; AgentPolicy.sol,
_chargeId; test_ids_aPayeeListBindsTheReceiverAndTheSpender,
test_ids_anOpenIdIsRefusedAtInstall]`. The CLI refuses an id without
`payees`, `"anyone"`, and `"none"` beside a transfer; it installs a list
only on a policy the build knows to take one, and `permission show` names
an id installed open on an earlier instance `OPEN` `[V anvil_cli:
an_id_is_paid_to_a_list_or_to_nobody]`. The phone shows each id's list and
refuses an id without one beside a transfer
(`mobile/owner-core/tests/id_payees.rs`).

**`"anyone"` and a token without `payees` are refused** for a new install
and a rotation (`permission add`, `rotate`, the account's first
operation), with a message that names the token, the two forms above and
how a mandate installed open is closed. A token without the field was open
before #514 and is not read as `"none"`. Either still loads, so that
`account status`, `permission show`, `permission review` and `permission
revoke` work from the config of a mandate installed open, and the agent
works under it: such a mandate keeps working on chain until it is rotated.

**A URL that is not `https`.** `x402 fetch`, `x402 quote`, `channel pay`
and the MCP tool `pay_x402` refuse a URL over `http` before anything is
sent, and do not follow a redirect that leads to one; `http` is taken only
for an address of this machine, as a local seller under test is reached
(#836). The terms of a payment come in the answer to the first request,
and on an unencrypted connection to another machine nothing says that the
seller wrote them: a party on the path can name its own payee and raise
the price up to what the mandate allows, and it reads the paid request and
its answer.

**A seller the owner has not approved.** `x402 fetch` and the MCP tool
`pay_x402` pass over an option whose payee is off the token's list, and
name the seller and the owner's command that adds it (here for Base
Sepolia's USDC and an illustrative seller):

```
x402:           passed over option 0: the seller 0x000000000000000000000000000000000000b0B0 is not on the mandate's payee list for 0x036CbD53842c5426634e7929541eC2318f3dCF7e; the owner adds it with `agent-signer permission rotate --agent my-agent.json --old-id 0x78347031 --guardian <address or none> --paused <modules or none> --add-payee 0x036CbD53842c5426634e7929541eC2318f3dCF7e 0x000000000000000000000000000000000000b0B0`
```

With no option left, the command and the tool refuse with the same words,
and nothing is registered or signed.

**What a URL asks, before paying it.** An agent that buys from several
sellers would otherwise learn a price, and whom it pays, only by trying to
pay. `x402 quote` sends the first request alone and says of each option
the seller lists whether this mandate could pay it
([#668](https://github.com/postcryptum-research/agent-keys/issues/668)):

```sh
agent-signer x402 quote --agent my-agent.json <url> [--method <M>] [--data <json> | --data-file <file>] [--max-amount <units>] [--json]
```

```
quote:          GET https://seller.example/report answered 402: 2 payment option(s)
option 0:       payable: 10000 of 0x036CbD53842c5426634e7929541eC2318f3dCF7e to 0xDf52800CfeBc64951816F958c4E12fD68E4dCC22, to settle within 60 s
option 1:       not payable: the seller 0x000000000000000000000000000000000000b0B0 is not on the mandate's payee list for 0x036CbD53842c5426634e7929541eC2318f3dCF7e; the owner adds it with `agent-signer permission rotate --agent my-agent.json --old-id 0x78347031 --guardian <address or none> --paused <modules or none> --add-payee 0x036CbD53842c5426634e7929541eC2318f3dCF7e 0x000000000000000000000000000000000000b0B0`
quote:          `x402 fetch` would pay option 0, the cheapest this account can pay within the limits given
quote:          nothing was registered, signed or paid. The budget is judged when a payment is registered: `permission spent` shows what is left
```

- **It judges as `x402 fetch` does**, by the same code: the scheme and
  the network, the token and its signing domain, the payee list and
  `maxPerOp` of this config, `--max-amount`, and the end of the option's
  own signed offer, which is named under the option with its signer. The
  last line but one names the option `x402 fetch` would pay with the same
  arguments, or says that there is none.
- **It does not look at the budget**, the total or the account's balance:
  those are judged on chain when a payment is registered, and `permission
  spent` shows what is left of them.
- **It goes by the config, as `x402 fetch` does, and not by the chain.** A
  payee written into the config by hand and not rotated to is quoted
  payable, and its registration is refused by the policy; `permission show
  --check` says where a config and the chain differ.
- **The seller gets the one request**, without a payment. From the chain
  the command reads what `x402 fetch` reads before it pays (each x402
  token's signing domain); it sends no operation and signs nothing, and
  the agent key is not opened (a config whose key cannot be opened is
  quoted the same).
- **An answer that is not a `402`** is one line, `no price is asked`, and
  says so where an offer came beside it. A redirect of the request is
  followed, as `x402 fetch` follows it for its first request, and the URL
  that answered is named.
- **The command exits with 0 whenever the answer was read**, payable or
  not. For a program, `--json` prints one object: `status`, `answered`,
  `options` (each with `listed`, the seller's entry as it came, `payable`,
  and its `terms` or `why`) and `wouldPay`, the index or `null`.
- **A seller's words are its own.** A reason that repeats them (a
  transfer method, an amount) has them in quotes with line breaks and
  escape sequences escaped, in the quote and in `x402 fetch` alike, so a
  seller writes no line of its own into either `[V
  a_sellers_words_in_a_reason_are_quoted_and_escaped]`.

`[V x402_quote_asks_a_price_and_pays_nothing_and_one_rotation_adds_several_sellers]`

**The owner's step**, for one seller or for several in one rotation:

```sh
agent-signer permission rotate --agent my-agent.json --old-id 0x78347031 --guardian <address or none> --paused <modules or none> --add-payee <token> <seller> [--add-payee <token> <seller> ...] [--add-payees <file>] [--dry-run]
```

It adds the address to the token's list in the config, rotates the
permission in place to it, carrying what was spent as `permission rotate`
does, and writes the widened config over the file once the rotation is
included, in one piece and with the file's mode kept. `--guardian` and
`--paused` are the owner's word on the old permission's guardian and
pauses, as for every rotation ([from file to
contracts](#from-file-to-contracts)). A file that was edited
while the owner signed is left as it is, and the command ends with an error
that says so and names the payees to add by hand (#785) `[V anvil_cli:
a_rotation_writes_the_config_over_no_edit_and_in_one_piece]`. `--dry-run`
prints the batch and writes nothing. The phone
reviews the rotation like any mandate, the new payee among the listed
ones. Refused for a token the mandate does not limit, for an address on
the list already, for the zero address, and for a token paid to nobody,
where a payee would need a transfer or x402 beside it: new terms, written
in the config `[V x402_pays_the_option_chosen_with_the_request_asked]`.

`--add-payee` may be given several times, and `--add-payees` takes a file
of them, so that ten sellers are one rotation and one approval of the
owner's rather than ten (#668). The file is a JSON list:

```json
[
  { "token": "0x036CbD53842c5426634e7929541eC2318f3dCF7e", "payee": "0x000000000000000000000000000000000000b0B0", "name": "weather reports" },
  { "token": "0x036CbD53842c5426634e7929541eC2318f3dCF7e", "payee": "0x000000000000000000000000000000000000c0c0" }
]
```

Before anything is signed the command prints a line `adds:` for each
address, the flags' first and then the file's, which is the order they
take in the lists. A `name` is the file's word for the seller: it is
printed beside the address, in quotes, and checked against nothing, so
what the owner approves is the address. One entry at fault refuses the
whole list, before anything is sent or written: each refusal above, a
token and an address named twice among the entries, a file that is not
such a list or is an empty one, and an entry with a field the command
does not know or written as a bare list `[V x402_quote_asks_a_price_and_pays_nothing_and_one_rotation_adds_several_sellers]`.

**A mandate installed open**, before #514 or by any other means, is named
by `permission show`, from the chain and, with `--installed`, from the
install, on a line `OPEN` with the two ways to close it: `permission
review --out <file> --close-payees` writes the config with the addresses
the agent paid as the token's list (`"none"` where it paid nobody, its
`x402` off), which `permission rotate --agent <file> --old-id <id>`
installs in place; or `permission rotate --add-payee <token> <address>`
closes it to that one address. Each command the line prints carries the
two options every rotation is given, `--guardian` and `--paused`, for the
owner to fill in. `permission review --out` without
`--close-payees` refuses a config with an open list, since the proposal
could not be rotated to. A token without a list and with nothing of the
agent's naming a recipient reads `none` there `[V
a_review_narrows_a_mandate_to_what_the_agent_did]`.

An id installed open is read the same way
([#605](https://github.com/postcryptum-research/agent-keys/issues/605)).
The review names it `OPEN` with the addresses it went to, by a transfer or
an approval, and counts it among the open lists; `--out` refuses it without
`--close-payees`, and with it closes the id to those addresses, or to
`"none"` where the allow-list as narrowed keeps neither transfer of its
contract, which is what such an id is on chain. One case has no answer the
review can give: an id that went to nobody while a transfer of its contract
stays on the allow-list, used for another id. A list of nobody would open
it and `"none"` beside a transfer is refused, so the proposal leaves that
id as it was and the review names it (`LEFT OPEN`): its `payees` are the
owner's to state in the proposal, and `permission rotate` refuses it until
they are `[V a_review_closes_an_ids_open_payee_list]`.

**The owner's phone** refuses an install whose token has no payee list
beside a `transfer` or `transferFrom` of it on the allow-list or x402 in
it, naming the function or the x402 payment, and shows a token without a
list as "none — paid to nobody" (with an approval, what that reaches)
`[V mobile/owner-core/tests/payees.rs]`.

Never valid `allow` targets, refused by the CLI before anything is signed and
by `AgentPolicy` at install (`ForbiddenTarget`): the **account itself**
(Kernel's `grantAccess`, `installValidations`, `changeRootValidator`,
`execute`: the mandate would widen or replace itself), its **EntryPoint**
(`withdrawTo` on the deposit), **a validator the account has installed**
(its root and recovery validators, read from the account by `AgentPolicy`
at install, whatever the function: they hold the account's keys), the
project's **validators, signer, Kernel implementation and factory** (the
CLI and the phone, by the deployments file: they could replace the owner,
recovery or agent key), **a module's `onInstall` and `onUninstall` on any
target** (`AgentPolicy`, the CLI and the phone: a module keys them on the
calling account, so through them the account's own modules would take a
new key or lose theirs), the **policy itself** except its two x402 entry
points, its order entry point and its refund entry point (`x402Authorize`,
`x402Reclaim`, `orderRegister`, `venueReclaim`), a **venue's own contract and its decoder** (there the
agent could sign any order, past the terms) and **its spender** (it holds
the owner's allowance of the sold tokens, which through it would leave past
their limits and payee lists), and **Permit2** (`0x000000000022D473030F116dDEE9F6B43aC78BA3`: its
own `approve` would hand a token's allowance to any address, a call the
policy does not read; refused by `AgentPolicy`, the CLI and the phone;
metering it is part of
[#80](https://github.com/postcryptum-research/agent-keys/issues/80)).
`AgentPolicy` refuses the account, the policy, a venue's places, Permit2
and the module hooks again at validation (the EntryPoint and the account's
validators at install only, where reading the account costs a call). The Circle Agent Wallets case is why
(`related/INCIDENTS.md`).

Special `allow` entries:

| Entry | Effect |
|---|---|
| `(safe, 0x6a761202)` — `Safe.execTransaction` | the account may drive that Safe (which it owns); the call *inside* each Safe transaction is judged against the same `allow`, value cap, budget and token limits; refunds and nested Safes are refused outright; the Safe's own administration (`addOwnerWithThreshold` and the like) is refused because the Safe's own functions are not in `allow` — an owner who allow-lists one admits it; each Safe transaction must come with an on-chain nonce assertion (`op send --safe-nonce`) |
| `(multiSendCallOnly, 0x8d80ff0a)` — `multiSend` | Safe transactions may delegatecall this batcher; every leg must be a CALL that passes the mandate |
| `(agentPolicy, 0x4993d616)` — `x402Authorize` | the agent may register x402 payments in its `x402` tokens; each is held to the token's `maxPerOp` and budget, and only registered ones get an ERC-1271 yes |
| `(agentPolicy, 0xf3ea183e)` — `x402Reclaim` | the agent may return expired, unused registrations to the budget (`x402 reclaim`) |
| `(agentPolicy, 0x27ddae76)` — `orderRegister` | the agent may register orders at the mandate's `venues` (`order sell`), and swaps and calls at a venue of kind `uniswap` or `rules` (`order swap`, `order call`: the registration and the one call it admits, in one operation), and deposits into payment channels at a venue of kind `channels` (`channel pay`); each is held to the venue's terms and to the sold token's `maxPerOp` and budget, and only registered ones get an ERC-1271 yes, until their `validTo`. An order's charge is not given back: the budget is whole again with its next period, and a token's `total` counts it for good |
| `(agentPolicy, 0x9278fcc9)` — `venueReclaim` | the agent may have the policy ask a venue for a refund, at a venue of kind `jobs` (`job refund`): what the account receives in that call returns to the token's total, and to its budget where it was paid in the current period; never more than the mandate paid there. The phone takes this entry with a policy that holds venues, and shows what it does to the budget |

### The gas: a ceiling on its price

A mandate holds the price the agent's operations may offer per gas
([#514](https://github.com/postcryptum-research/agent-keys/issues/514)): a
fixed `maxFeePerGas`, which validation compares with the operation's own
`gasFees`, the one price ERC-7562 lets it read (the block's base fee is
`BASEFEE`, an opcode validation may not use). An operation offering more
is refused. The priority fee is not held apart: the EntryPoint never
charges more per gas than `maxFeePerGas`, so that one figure bounds what
an operation can cost, and what is counted against the native budget for
the gas the account pays itself, at the operation's own price, at most the
ceiling `[V AgentPolicy.sol, _pastTheCeiling and _maxGasCost;
test_gas_aPriceAboveTheCeilingIsRefused,
test_gas_theAccountsGasIsCountedAtTheOperationsPrice]`.

The figure is the owner's, per chain, and is raised by a rotation when the
chain's fees rise. Where the config states none, `permission add` and
`permission rotate` propose ten times the chain's fee estimate (at least
`bundlerFeeFloorWei`) and print it. The estimate is the one the agent's
operations are priced with, never under the node's own price
(`eth_gasPrice`): on a chain without a base fee and with blocks that pay
no tip, the fee history alone gives 1 wei, and a ceiling of ten times that
would hold every operation of the agent's under what the chain mines
(AK8-12 of the eighth audit) `[V
without_a_base_fee_or_tips_the_cli_pays_the_nodes_price]`:

```
gas ceiling:    20000000 wei per gas, proposed: ten times the chain's fee estimate of 2000000 wei (policy.maxFeePerGas in the config sets it). An operation of the agent's that offers more is refused; a rotation raises it
```

An account created with its first mandate needs `maxFeePerGas` stated,
since its address follows from that mandate. The CLI offers at most the
mandate's ceiling for each operation of the agent's, cutting a higher
fee to it, and refuses a bundler's floor above it before the repriced
operation is signed. For the operation that creates the account the
ceiling is the config's: that operation installs it, and the policy holds
it to it
([#604](https://github.com/postcryptum-research/agent-keys/issues/604)).
From then on the CLI reads it from the chain, and asks the policy the
permission is installed with. After a redeploy that is the earlier
instance until the owner rotates: the policy the deployments file names
holds nothing of the account, and would answer that the mandate has no
ceiling and names no paymaster
([#602](https://github.com/postcryptum-research/agent-keys/issues/602)).
`permission show` reads
the ceiling back from the chain and from the install; the phone shows it
in gwei and in wei. A mandate on a policy from before the ceiling, or in
a shorter install form, has none: the native budget alone bounds the gas
the account pays, as before `[V anvil_cli:
a_mandate_holds_a_ceiling_on_the_price_per_gas,
the_operation_that_creates_the_account_offers_its_mandates_ceiling,
a_mandate_on_an_earlier_policy_keeps_its_ceiling_and_its_paymasters;
mobile/owner-core/tests/gas.rs]`.

**What the native budget has to cover.** For an operation whose gas the
account pays, the policy charges the native budget, and the native total
where the mandate has one, the most that gas can cost: the operation's
three gas limits together, at the price it offers, with the value its
calls send. That is charged whatever the gas then costs, and an operation
past either limit is refused in validation, where the refusal names no
limit. So a budget has to hold, per period, as many times that figure as
the agent is to make operations, at a price up to `maxFeePerGas`. The
price offered is the chain's fee estimate and never under the node's own
(`eth_gasPrice`), so a node that names more than the chain's blocks pay
uses the budget up faster, or refuses an operation that the chain's own
price would let through
([#615](https://github.com/postcryptum-research/agent-keys/issues/615)).
The CLI says both before the agent's key signs. Where the node names more
than twice what the last blocks paid, it prints the two figures. And
where the budget or the total has less left than the operation is
charged, it signs nothing and gives the figures: the gas and the price,
what the budget has left in this period, and what the total has left.
The policy's check stays what decides; a node with a lower price, a
paymaster the mandate names, or a larger budget by a rotation is the way
on `[V anvil_cli:
an_operation_the_native_budget_does_not_cover_is_refused_with_its_figures]`.

**Paymasters.** A mandate names the paymasters it accepts in
`policy.paymasters`, and an operation of the agent's through any other is
refused by the policy; with none named, the account pays its own gas. It
pays out of the native budget, so a `budget` of `"0"` needs a paymaster
here: without one the policy refuses every operation of the agent's that
offers a price above 0 per gas, and the phone's review says so
`[V test_gas_aZeroBudgetPaysForNoGas]`. A sponsor (our
`WhitelistPaymaster`) is named alone, and the mandate charges nothing for
it. A paymaster that bills a
token, as Circle's bills USDC, names the token and a price:

```json
"tokens": [{"token": "0x036CbD53842c5426634e7929541eC2318f3dCF7e", "maxPerOp": "2000000", "budget": "10000000", "payees": "none"}],
"paymasters": [{"paymaster": "0x31BE08D380A21fc740883c0BC434FcFc88740b58", "token": "0x036CbD53842c5426634e7929541eC2318f3dCF7e", "price": "5000000000"}]
```

Each operation through it is charged, to that token's cap per operation,
budget and total, the most it can cost, as the EntryPoint prefunds it with
a paymaster (its three gas limits and the paymaster's two, at its own price
per gas, at most the ceiling), at `price` per native coin, rounded up: 5,000
USDC per ether above. What the paymaster actually takes is its own code's
reckoning, which the account's validation cannot read (its storage and its
price oracle are outside what ERC-7562 lets that validation touch): the
charge is the most it takes where its price, fee included, is at most the
mandate's, so set `price` above the paymaster's price with a margin.

What bounds it in any case is the account's allowance to it, which it can
draw on with no operation at all (#561). `permission add` and `permission
rotate` give it with the mandate, one budget of the token, as they do for a
venue; `permission allowance` gives it again when it is used up; and a
rotation away or a revoke takes it back, the old mandate's paymasters read
from the transaction that installed it. So a paymaster that turns on the
account takes one budget at most, beside what the agent itself spends. A
sponsor is to hold no allowance, since nothing would count what it takes:
one it has of a token the mandate limits is set to zero in the same
operation. The phone refuses an operation that installs a mandate and gives
its paymaster more, another token, or a sponsor anything `[V anvil_cli:
a_paymasters_allowance_comes_and_goes_with_its_mandate;
mobile/owner-core/tests/paymasters.rs]`. An allowance the owner gives by
hand (`op send --root` with an `approve`) is not held to this. The bill is a payment to the paymaster: a token with a
payee list has it on the list; a token paid to nobody, `"none"`, may be
billed by the paymaster the owner names, as a venue the owner names may
charge it `[V test_paymaster_*; anvil_cli:
a_token_paymaster_takes_the_gas_in_its_token]`. `GAS_TOKEN_PAYMASTER` and
`--sponsored` use a paymaster for the agent's operations; the CLI refuses
one the installed mandate does not name before anything is signed, on the
word of the policy the mandate is installed with (#602).

An account created with its first mandate holds no allowance to a
paymaster that mandate names (AK8-13 of the eighth audit,
[#566](https://github.com/postcryptum-research/agent-keys/issues/566)).
Its creation cannot give one. When an operation creates the account,
`initialize` runs in that operation's validation, and an `approve` there
would write the token's `allowance[account][spender]`. By ERC-7562 that
slot is the spender's and not the account's, so a bundler that enforces the
rules refuses the creation, with the factory staked too `[V
scripts/erc7562/test.mjs]`. `account create` is a plain call of the factory
and runs under no such rule, but it carries the same init data, from which
the account's address follows: an approve there alone would give one config
two addresses. The allowance stays what it is everywhere else, the owner's
step. So the CLI says what is owed where the account is
created: `account init-data`, `account create` and the agent's operation
that creates it print each spender, its token and the one budget
`permission allowance` sets. And `health` holds an allowance of zero
against the mandate as a line that needs the owner, a venue's like a
paymaster's, for an account that began so and for one whose budget is used
up. It asks where the mandate is on chain as the config says; of a
mandate that is revoked or differs it says that, and nothing of allowances
`[V anvil_cli:
an_account_created_with_its_mandate_is_told_the_allowances_it_lacks]`. Two
kinds of account have no such gap at their creation. One made from the
owner's key alone (`ownerKeyOnly`) gets its first mandate by `permission
add`, which gives the allowances. And a config with venues is taken only
with its `account` pinned, so a venue's allowance comes with `permission
add` or `permission rotate`.

Taking the allowance back depends on reading that transaction. The policy
keeps a paymaster under the hash of its address and answers for one it is
asked about, so the chain cannot list a mandate's paymasters: they are in
the install's calldata and nowhere else. Where the RPC does not show it,
nothing says whose allowance is to be taken back, and a config at hand
names the paymasters of its own mandate, which need not be the installed
one's. So the rotation or the revoke is refused there, and nothing is sent
(AK8-07 of the eighth audit,
[#566](https://github.com/postcryptum-research/agent-keys/issues/566)).
Two options take it on. `--from-block <block>` finds the install in the
policy's logs from that block, for an RPC that does not serve the chain's
earlier state, as it does for `permission show --installed`; the print of
a rotation's review, before the QR, reads the mandate it replaces the same
way (#611) `[V anvil_cli:
a_rotation_is_compared_with_the_mandate_it_replaces]`. And
`--leave-unread-allowances` is the owner's word to go on without the
install: the allowances to the paymasters this config and `--old-config`
name are taken back, and one to any other paymaster is left standing, to be
cleared by hand (`op send --root` with an `approve` of 0) `[V anvil_cli:
a_paymasters_allowance_comes_and_goes_with_its_mandate]`. When the agent's
key is to be stopped now, the second is the one to add: the revoke goes at
once, and the allowance is cleared afterwards.

The mandate's venues are read from the same transaction, for the same
reason: the policy answers for a decoder it is asked about and lists none
(#579). So a venue is found whatever names its decoder, one of rules that
the owner deployed and no deployments file holds included, and its
spender's allowance goes with the mandate. Where the transaction is not
read and the owner says to go on, the venues are looked for under the
decoders that this config, `--old-config` and the deployments file name,
and an allowance to the spender of a venue under another decoder is left
standing, which the command says `[V anvil_cli:
calls_with_rules_under_a_mandate]`. The option's earlier name,
`--leave-paymaster-allowances`, is still taken.

Which tokens a venue takes is in its terms, and the chain has their hash. A
revoke with a config that does not hold the terms sets to zero the venue's
allowance of every token the installed mandate limits, since a venue can
take no other; a rotation asks for the terms (`--old-config`), but
for a venue of kind `jobs` or `channels`, which comes with no allowance: its
terms name none, and there a leftover is looked for on the chain, by a
rotation as by a revoke (#785) `[V anvil_cli:
jobs_paid_through_an_escrow_under_a_mandate]`. A
read that fails ends either with nothing sent: a node that did not answer
whether a venue is there, or how much is left where a leftover is looked
for, has not said that there is none.

Nor does one answer of the node leave an allowance standing (#841). An
allowance that came with the mandate is set to zero without asking the
node whether it is there: a venue's, and that of a paymaster that bills a
token. Where the answer would have been right the call changes nothing,
and where it would have been wrong the allowance would have outlived the
mandate. Three more answers are held against a second source. A node that
says the permission is installed and names no policy for it is refused, by
a rotation and by a revoke, and `--leave-unread-allowances` goes on with
the venues and the paymasters the configs at hand name. A venue that a
config at hand names for the mandate being removed (`--old-config`, or
this config at a revoke of its own permission) has its allowances set to
zero whatever the policy answers about its pin. And the spender a decoder
names is held against the policy's record: the policy wrote the venue's
spender among the account's venue places when the mandate was installed,
and a spender it does not hold refuses the removal, since an allowance set
to zero for another address would leave the venue's standing `[V
anvil_cli: trading_orders_under_a_mandate,
a_paymasters_allowance_comes_and_goes_with_its_mandate]`. And terms that the venue's decoder no longer takes (a job
escrow's admin can bring that about by changing its token) are said on every
command and refused where they would be installed; the mandate still comes off
(#780) `[V anvil_cli: trading_orders_under_a_mandate]`.

### Choosing the window and the budget

A cap per operation bounds one operation, not an incident. An agent reached
through what it reads (a poisoned page, a tool's answer) rather than through
its key makes many permitted operations in a row, each under the cap. What
binds then is the budget, the payee lists and how long the owner takes to
notice:

- **The window is about the time it takes you to notice.** With `period`,
  each budget starts afresh every `period` seconds; an incident runs until
  the owner revokes the agent (`permission revoke`, one owner operation). A
  day suits an agent someone looks at daily; one that pays every few minutes
  unattended wants a shorter window and a smaller budget.
- **A budget is at most half of what you would accept losing in that
  time.** The windows are fixed, counted from 1970-01-01 00:00 UTC, not
  rolling: across a window's turn up to two budgets can go in a short time,
  and no more. The phone says so when the owner approves the mandate `[V
  owner-core review: "up to twice a budget can be spent in a short time"]`.
  Without `period` a budget is for the mandate's whole life, and
  `validUntil` ends it.
- **`validUntil` bounds the whole.** With a window, the most a mandate can
  give from now is a budget in each window left until `validUntil`, the
  current one included: a mandate of a day in windows of an hour, 24
  budgets (25 if it starts mid-window). To lower that total, shorten the
  mandate and install it again in place (`permission rotate --old-id <the
  same id>`). `permission spent` and `permission review` print the number
  for each budget `[V a_review_narrows_a_mandate_to_what_the_agent_did,
  trading_orders_under_a_mandate]`, and the phone shows it before the owner
  approves, as "At most in all", counted from the approval (or from
  `validAfter` where that is later) `[V owner-core review:
  a_trading_mandate_is_shown_in_what_it_allows]`. A total sets the bound
  itself, without shortening the mandate ([below](#a-total-over-the-mandates-life)).
- **Every token names who may be paid.** With a list, a run of small
  transfers can only go to addresses you named; a token only a venue
  charges is `"none"`. An agent that meets a new x402 seller asks for it
  (`x402 quote` prints the price and the owner's command without paying),
  and the owner adds it, or several at once, with `permission rotate
  --add-payee`
  ([who a token may be paid to](#who-a-token-may-be-paid-to)).
- **Be told.** `permission spent --alert-at <percent>` exits with 2 when a
  budget's share of the current window, or a total's share of the
  mandate's life, is at or over the line: run it from
  a scheduler and have that tell you `[V
  a_review_narrows_a_mandate_to_what_the_agent_did]`.
- **A window the node's logs reach.** Under a period `permission spent`
  reads the agent's operations of the current window from the node's logs,
  back to the window's first block, and a public node may keep only the
  last hours of them. On BNB Smart Chain testnet a block comes about every
  0.45 s, so a day's window can begin some 192,000 blocks back, while
  `https://bsc-testnet-rpc.publicnode.com` served logs about 10,000 blocks
  back `[V eth_getLogs on 2026-12-20: 9,000 blocks back answered, 12,000
  "error code 4444: pruned history unavailable"]`: through it a day's
  window cannot be read after its first hour or so, and an hour's can. The
  first run there therefore used windows of an hour
  ([`DAPPS.md`](DAPPS.md#on-a-chain-the-first-run-on-bnb-smart-chain-testnet-2026-12-20)).
  A node that keeps more history reads any window. To find the window's
  first block the command asks the node for older ones on the way; a block
  the node refuses, in whatever words, counts as before the window, and
  where the node does not reach back to the window at all the command says
  so and gives the node's words
  `[V https://base-sepolia-rpc.publicnode.com on 2026-12-30: a block 13,398,437
  back answered, one 13,625,000 back "Archive requests require a personal
  token"; the command's answer there was the same as through
  https://sepolia.base.org, which served every block asked]`.
- **What it goes by, and what it does with an operation it cannot read.**
  Every count `permission spent` prints is the policy's own. The native
  count and the totals need nothing more. A token's count does not say which
  window it is of, so under a period the command reads the agent's
  operations of the current window, each from its transaction's own call of
  the EntryPoint, `handleOps` or `handleAggregatedOps`: a token one of them
  charged is shown with the policy's count, and a token none of them charged
  with nothing spent, unless the permission was installed in this window
  (the next point) `[V an_operation_through_handle_aggregated_ops_is_read]`.
  An operation is read only where it hashes to the hash in the EntryPoint's
  event for it. One that reached the EntryPoint through another contract,
  or whose calldata is not an `execute` the command reads, is not read, and
  what it charged is then not known. It is never taken for no charge
  ([#492](https://github.com/postcryptum-research/agent-keys/issues/492)):
  a token that no read operation charged is written `spent up to` with the
  policy's count as it stands, this window's or an earlier one's, so never
  less than what the window spent; its `at most … more` takes nothing off
  for that count; and a `not read:` line names the operations by their
  transactions. `--alert-at` goes by the counts as written: it may alert
  early, and it does not stay silent for a charge the command could not
  read `[V an_operation_not_read_is_never_taken_for_no_charge]`:

  ```
    token 0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F: spent up to 300000 of 2000000 (15%); at most 17518000000 more
    token 0x712516e61C8B383dF4A63CFe83d7701Bce54B03e: spent up to 400000 of 2000000 (20%); at most 17518000000 more
  not read:       1 operation(s) of this window, in the transaction(s) 0x09e7fb3ce17f9d872b2eed5bd352279ceade5e452cff04d8b7a07a836e580e41: not read from a call of the EntryPoint (`handleOps`, `handleAggregatedOps`), or their calldata is not an `execute` this reads. What they charged a token is not known, so a count written "up to" is the policy's own, which may be an earlier window's: never less than what this window spent. The native count and the totals are the policy's own
  ```

  (From a local-chain test: the first token was paid in this window by an
  operation delivered through another contract, 300000; the second token's
  400000 is the count of the window before.)
- **A count the permission started from.** A rotation starts the new
  permission from what the old one spent (#287), each count with the window
  it is of. So right after `permission rotate` a token can hold a count that
  no operation of the new permission made, and `permission spent` shows it
  in the window it is of
  ([#497](https://github.com/postcryptum-research/agent-keys/issues/497)).
  The policy keeps no time of an install, so the command asks the policy's
  state in the block before the window whether the installation was there
  already. Where it was not, or the node keeps no state that old (or says
  the same of the chain's first block, and so does not read the block it is
  asked for), it looks for the install in the policy's logs of the window's
  blocks, reads from the install's transaction which ended installation it
  continues, and asks that one which window each count is of. A count
  carried inside its window is shown, and `--alert-at` goes by it; one
  carried from an earlier window is nothing spent in this one, as the
  policy counts it: the next charge starts the token afresh. A rotation
  that changes the native token's face
  carries the tokens' counts and not the native one, and is read the same
  way. `--no-carry` and `permission add` start from 0. Where the install
  cannot be read, or the node's logs do not show an install its state puts
  in this window, the count is written `spent up to` and a `carried:` line
  says why: never 0. A log read that fails is an error (exit 1), not a
  figure `[V a_carried_count_is_shown_in_the_window_it_is_of]`. All of this
  is asked only where a token's count is not 0 and no operation of the
  window charged it; on a node that keeps no state of the block before the
  window it is then one more read of the window's logs.
- **Keep the mandate no wider than what the agent does.** A mandate is
  public on chain: what it allows and the agent never does is readable by
  whoever probes the agent, and of no use to you. `permission review` marks
  each entry used or `UNUSED` over the operations since the mandate's
  install; `--out` writes the config without the unused ones, to install in
  place with `permission rotate --old-id <the same id>`, which keeps what was
  spent `[V a_review_narrows_a_mandate_to_what_the_agent_did]`. Read it over
  a span the agent's whole cycle fits in: a monthly payment looks unused
  after three weeks, and the review says so under thirty days. It reads the
  operations as `permission spent` does. One it cannot read is named by its
  transaction in a `not read:` line: what it used may show as `UNUSED`, and
  what it moved is not in the amounts, so `--out` writes no proposal while
  there is one `[V an_operation_not_read_is_never_taken_for_no_charge]`.

### A total over the mandate's life

A budget per period bounds a period, not an incident: until `validUntil`
the agent may spend a budget in every window. A total bounds the whole
([#470](https://github.com/postcryptum-research/agent-keys/issues/470)).
`policy.total`, a token's `total` and an id's `total` give the most the
native budget, the token or the id may give over the mandate's whole life,
across its windows. Every charge that counts against a budget counts against
its total too, and past the total the policy refuses it, as past the budget
([`CONTRACTS.md`](CONTRACTS.md)) `[V
a_total_bounds_a_mandate_over_its_periods]`.

- **Rules.** A total needs a `period`: without one a budget is for the
  mandate's whole life, a total already. It is not `"0"`, and it is at
  least its budget, since a smaller budget is the way to say less. The CLI
  refuses a file that breaks one when it reads it, as the policy refuses the
  mandate at install. A token's or an id's total is a field of its limit's
  entry, so it never lacks its limit.
- **The form.** With a total the CLI writes the twenty-one-word install
  form (`owner_core::kernel::permission_data_totaled`); without one the
  bytes are those of before, so a file without totals installs the same
  mandate and derives the same account. An `AgentPolicy` instance from
  before totals refuses the form: the CLI asks the instance the deployments
  file names for its `total` view, and where it does not answer, refuses
  what would install the mandate before anything is signed ("does not
  answer `total`: it predates totals (#470)"). The file's other commands
  run. The instance current on the five test networks since 2027-01-01,
  `0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`, takes the form, as
  those of 2026-12-31, 2026-12-24, 2026-12-22, 2026-12-18 and 2026-12-17
  before it did, and the owner's phone shows a mandate with totals for it
  from its core 0.4.6 on; the instances from before 2026-12-17 do not
  ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)).
- **`permission show`** lists each total beside the file's, with what was
  charged to it, and a total the two state otherwise is a `DIFF`, as a
  budget is. A line appears where the chain or the file has a total.
  `--installed` lists the totals of the install, each read back:

  ```
    ok total           chain 5000000000000000000 wei (spent 0 wei) / config 5000000000000000000 wei
    ok token total     0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F chain 2500000 (spent 0) / config 2500000
    ok token id total  0x0000000000000000000000000000000000006909 id 7 chain 20 (spent 0) / config 20
  ```

- **`permission spent`** gives each total's share over the mandate's life
  after its budget's line, and the budget's "at most … more" is the
  smaller of what the windows left allow and what the total has left. A
  total's share counts for `--alert-at`:

  ```
    token 0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F: spent 900000 of 1000000 (90%); at most 0 more
    token 0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F total: spent 2500000 of 2500000 (100%) over the mandate's life
  ```

- **`permission review`** bounds each budget with a total the same way in
  its `bound:` lines, and says which of the two binds: `token
  0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F up to 0: what its total of
  2500000 has left, 2500000 spent`, or, where the windows bind first, the
  number they allow and then what the total has left. An id's total gets a
  line too, though the review does not count an id's budget. `--out` keeps
  the totals in the proposal as they are.
- **Rotation and add.** A total starts from what the installation the new
  one continues charged to the same total (`permission rotate`, which
  carries the counts, #287), cut to the new total; from zero where that one
  kept none, where nothing is carried (`--no-carry`, a policy from before
  #287), and for `permission add`, which continues no installation. The
  command says which before the owner signs, with `--dry-run` too:

  ```
  totals:         0x746f7431 counts the native total, the total of the token 0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F, the total of 0x0000000000000000000000000000000000006909 id 7 from zero: 0x74657331 kept no such total, so what the agent spent under it is not counted
  ```

  A total is carried under another budget period too
  ([#487](https://github.com/postcryptum-research/agent-keys/issues/487)):
  it is of the mandate's life, not of a window, so what the old
  installation charged to it means the same whatever the new period. The
  counts per period are not carried then, since each is of a window of
  the old period: each budget per period starts from zero. So a rotation
  that changes the period names the old installation where the new
  mandate sets a total, and the `spent amounts:` line says which count
  starts from zero and which is carried, before the `totals:` lines
  `[V a_total_is_carried_across_a_change_of_period]`:

  ```
  spent amounts:  0x64617931 starts each budget per period from zero: the budgets renew otherwise than before (3600 s, now 86400 s), and the policy carries a count only within its window; its totals continue from 0x686f7531 (its installation 0 on 0x1fCc37F0227046d939cccb04D7Fb89C1774603B4), a total being over the mandate's life
  totals:         the native total of 0x64617931 carries 5191948996900000 of its 5000000000000000000 from 0x686f7531
  totals:         the total of the token 0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F of 0x64617931 carries 400000 of its 2500000 from 0x686f7531
  ```

  Where the new mandate sets no total, nothing is carried under another
  period, and the rotation names no installation: its line says that the
  new permission starts from zero, with the reason.

  A total the carried count already reaches installs a mandate that
  refuses every charge to it until the owner rotates again: the way to stop
  a budget in place and keep the permission id. The line says so:

  ```
  totals:         the total of the token 0x948B3c65b89DF0B4894ABE91E6D02FE579834F8F of 0x746f7431 carries 2500000 from 0x746f7431, which reaches its 2500000: the mandate installs and refuses every charge to it until the owner rotates again
  ```

  The count is read when the command runs, from the installation still in
  force; what the agent spends before the rotation is included adds to it.
  (Addresses from a local-chain test.)

## From file to contracts

Where each field ends up, and which signed operation puts it there:

| Field | On-chain state | Written by |
|---|---|---|
| `owner` / `ownerPublicKey` | the root validator's key for the account: `P256Validator.publicKeys(account)` (Kernel's `rootValidator()`) | account creation (its first operation's `initCode`), or `owner set-root` (signed by the current root) |
| `agent` / `agentPublicKey` | `P256Signer.publicKeys(permissionId, account)` | `permission rotate` / `permission add` (owner) — and account creation for the first permission |
| `permissionId` | the Kernel permission `0x02 ‖ id`, with its signer and policy (`permissionConfig(id)`) and its EntryPoint nonce space | same |
| `policy.allow` | `AgentPolicy.isAllowed(account, id, target, selector)` | same |
| `policy.maxValuePerOp`, `budget`, `validUntil`, `validAfter` | `AgentPolicy.configs(account, id)` (with `spent`, which the chain updates) | same |
| `policy.tokens` | `AgentPolicy.tokenLimit(account, id, token)` (with its `spent`; for `x402` tokens also the token's EIP-712 domain); a payee list: `AgentPolicy.payeeAllowed(account, id, token, payee)` | same |
| `policy.period`, `policy.venues` | `AgentPolicy.period(account, id)`; `AgentPolicy.venue(account, id, decoder)` (the pinned code hash and the hash of the terms) | same |
| `policy.total`, `tokens[].total`, `tokenIds[].total` | `AgentPolicy.total(account, id)`, `tokenTotal(account, id, token)`, `idTotal(account, id, token, tokenId)`: each `(total, what was charged to it)` | same |
| `recovery`, `recoveryDelay` | `publicKeys(account)` of `P256RecoveryValidator` or `TimelockedP256RecoveryValidator`, and of the second also `recovery(account)`: `(delay, readyAt, expiresAt)`; Kernel's `isAllowedSelector(recovery, changeRootValidator)` | `owner add-recovery`, `owner replace-recovery`, `owner remove-recovery` (owner) |
| `account`, `salt` | the account's address (`salt` only before deployment) | — (identifies the account) |
| `deployments` | — | — (which module addresses the CLI uses for *new* installs) |
| key locations (`tpm` handle, `pcrs`, `authFile`, `port`/`slot`, `keyfile` path, labels) | nothing | — (how this machine reaches its key) |

An installed mandate is fixed: to change it, install a new one —
`permission rotate --old-id <old>` (replace) or `permission add` (alongside,
e.g. a schedule window) — and remove ones you no longer want with
`permission revoke`. The config's own id as `--old-id` replaces the
permission in place: a new agent key under the same id, the old key
refused from then on `[V agent_lifecycle]` (in the hybrid experiment,
likewise a new second key: `experimental/hybrid/MIGRATION.md`). The policy module a permission was installed with stays
its module until then; `permission show` names it.

A rotation keeps the spent amounts (#287). `permission rotate` starts the
new permission from what the old one spent, so it does not refill a budget
within its period. It prints `spent amounts:  carried over from <old> (its
installation <n> on <policy>) to <new>`, and the owner's phone shows the
same as a "Continues" row. This takes both policies to answer for an
ended installation: the old permission's, and the one the deployments file
names for the new one. The current instances do (deployed on 2027-01-01),
and so do the six before them (deployed on 2026-12-31 at
`0x21DD7663E60edbf40d8EE6C7c0f77F821F8174f3`, on 2026-12-24 at
`0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`, on 2026-12-22 at
`0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`, on 2026-12-18 at
`0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, on 2026-12-17 at
`0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`, and on 2026-12-03, on Arc
testnet 2026-12-04, at `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`): a
rotation off one of those to the current instance carries the spent
amounts, and the phone shows it from its core 0.4.6 on. The instances of 2026-11-28 and
earlier do not, and a rotation off one of them is refused until the owner
adds `--no-carry`: the new permission then starts from zero, and the line
says so.

Whether the new permission counts on is not left to the node (#837). The
install that names the old installation is what makes the policy carry its
counts, and the policy cannot know that an install without that name should
have had one. So where the node's answers do not show the old installation,
or either policy answering for an ended one, the rotation is refused with
nothing sent: sent without the name, it would refill every budget within
its period and start a total over the mandate's life again. `--no-carry` is
the owner's word for a start from zero, of budgets and totals alike, and
the one way to it; it asks nothing. A failure to ask the node (a dropped
connection, a rate limit) stops the rotation the same way, before anything
is signed `[V anvil_cli:
one_wrong_answer_about_the_old_mandate_changes_no_rotation,
a_failure_to_ask_the_predecessor_stops_the_rotation]`.

The policy carries a count only under the same budget period, and the
native count only with the same native face; where the period changes,
every budget per period starts from zero, and a total over the mandate's
life is carried all the same. The policy tells the two apart by its own
record of both periods, so the install names the old installation under
another period too, and the `spent amounts:` line says that the budgets
start from zero and why `[V anvil_cli:
a_rotation_carries_the_spent_amounts,
a_total_is_carried_across_a_change_of_period]`. A `totals:` line says which
count each total starts from ([a total](#a-total-over-the-mandates-life)).

A rotation also says what the new permission keeps of the old one's
guardian and pauses, and that is the owner's word each time (#838):
`--guardian <address>` or `--guardian none`, and `--paused
<module>[,<module>]` or `--paused none`. The rotation is refused without
both options, and the refusal prints what the node shows of the old
permission, to be checked and passed. Where the owner's word and the
node's differ, a guardian with another address or another list of paused
modules, the rotation is refused with both, and nothing is sent. A pause
is not dropped by a rotation: the owner lifts it first (`permission pause
--lift`).

Who carries them depends on the policy. One that holds the code for it
(#846) carries both itself: the install of the new mandate reads the old
installation's own record. So the rotation sends no call for them, a pause
stays whose it was (the guardian's is still the guardian's to lift), and a
guardian or a pause that a node hid from the tool goes on all the same:
the words are what the owner expects the new permission to have, and the
chain's record is what it gets. The rotation's `guardian:` and `paused:`
lines say so: what is carried is the old installation's, and the owner's
word is named as what this node shows. `--guardian none` against a guardian the
node shows is the owner's word to drop it, and the batch unsets it after
the install. From a policy that has no answer for them, and after
`--no-carry`, which names no old installation, the new mandate starts with
no guardian and nothing paused: the batch sets the guardian the owner
named and pauses the modules the owner named, as the owner's pause, and
what a node hid from both is not carried. Which of the two a policy is
comes from the build's own list of the deployments, never from a node;
the instances on the test networks today are of the second kind
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)) `[V anvil_cli: safe_guarded,
one_wrong_answer_about_the_old_mandate_changes_no_rotation]`.

## One block behind every decision

The file is intent and the chain is state, and the tool decides on state it
reads through a node: whether an operation fits the mandate, what a payment
may still spend, whether a report finds the chain as the file says. A node
asked for "the latest" state answers each request for itself. Two answers to
one command can be of two blocks, and through an address that stands for
several machines they can be of two forks, so a decision taken on them can
rest on a state the chain never held. The tool therefore reads everything
behind one decision at one block, and decides only if that block stayed part
of the chain
([#834](https://github.com/postcryptum-research/agent-keys/issues/834)):

- **One block, named by its hash.** The first read of a command takes the
  node's latest block. Every read of state after it (a contract's view, code,
  storage, a balance, an account's nonce) names that block by its hash and
  asks for the canonical chain (`{"blockHash": "0x…", "requireCanonical":
  true}`, EIP-1898). The chain's head and its clock are that block's number
  and timestamp. A machine on another fork does not have the hash and
  refuses, where it would answer for a number.
- **Held against the chain before the key signs, and again before anything
  is handed over.** The node is asked for the block of that number: its hash
  is the one read at, or nothing is signed. The same is asked once more
  before an operation goes to the bundler or the EntryPoint, a transaction
  to the node, or a signed message to its receiver (an x402 payment, a
  channel's voucher, a Gateway transfer). A report (`health`, `account
  status`, `owner status`, `permission show`, `permission read`, `permission
  spent`, `channel show`, `job show`) asks it before it prints what it read,
  and every command asks it once more when it ends.
- **After an inclusion or a hand-over, a block at or after it.** Once an
  operation of the command is in a block, what is read next is of a new block
  and never of one before the inclusion: a node whose latest block is before
  it is waited for, about fifteen seconds, and then refused. The same holds
  for a transaction the account's own records name, such as the registration
  of a channel's deposit: a block before it is decided on by nobody. Once a
  signed message was handed to its receiver, what is read next (whether a
  deposit was taken, say) is of a new block too, since what the receiver
  makes of it is in blocks to come.

When the block did not stay, or the node refused a read that named it, the
command decides nothing and says `indeterminate`. Nodes word an unknown
block each in their own way, so any error the node answers to such a read
counts, whatever its text; a contract's own revert is an answer and does
not. The read is asked again for about fifteen seconds first, since a
machine behind the address may not have the block yet. While nothing was
signed or sent, the tool then makes the whole command once more by itself,
from a fresh block, and says so on the standard error. A second
`indeterminate` stands, and the command exits with 3. After a signature the
tool does not go on by itself: it says that the chain changed since the
operation was prepared and that nothing was sent, and the command is given
again by whoever gave it. A command that had printed its result before the
block left the chain says that what it printed is not to be relied on, and
exits with 3 as well. The same is said, with the same exit code, when
the chain refuses at the send an operation's nonce that was free at the
block read at: a block after it holds an operation the decision did not
see.

A node that takes no hash where a block is named cannot be used, and the
refusal says so. A read by the block's number does not stand in for it:
two such reads can come from two forks and a third machine can confirm the
number's hash. The public nodes of the five test networks of the deployments
took the hash when asked on 2027-01-02 [V: the table in #834]. Another public
node of Arbitrum Sepolia (`arbitrum-sepolia.drpc.org`) did not on that day:
it answered `Unknown state` to every read that named a block taken from it a
moment before by its hash, and `permission read` through it ended
`indeterminate` twice and exited with 3, naming that [V: the command through
that node, 2027-01-02 12:16 UTC].

A node keeps the state of a block for a time of its own, and a command reads
at its block until its last read. Asked on 2027-01-02 for the balance of one
address at older and older blocks, by their hashes, the public nodes of Base
Sepolia, Sepolia and Arc's test network answered for blocks hours old, and
Arbitrum Sepolia's for one 26 minutes old (not for one 94 minutes old). The
BNB test network's own nodes (`data-seed-prebsc-1-s1.bnbchain.org`, and
`-2-`) answered for a block 80 back, 37 seconds old, and refused one 96
back, 44 seconds old, by hash and by number alike; two other public nodes of
that network answered for older ones [V: `eth_getBalance` with `{blockHash,
requireCanonical}` through each node, 2027-01-02 11:52 to 11:55 UTC]. A
command that reads for longer than its node keeps state, such as a report
behind a long walk of the history, ends `indeterminate` there, and the
refusal says how old the block was: the answer is a node that keeps state
longer, named in `RPC_URL`. `permission read` of an account of the
deployments' tests read whole under this rule on each of the five test
networks through a provider's nodes, in 9 to 11 seconds, with no read
refused and no second run [V: the command on each network, 2027-01-02
12:19 UTC].

Some of what the tool asks is not of the decision's block, by its nature:

- a fee, a gas estimate, and what a bundler or a paymaster answers: words on
  the block the operation will land in, which the config bounds;
- the walks of the history (`eth_getLogs`, and the state at the block of an
  install or of an inclusion), which name their blocks by number;
- the gas wallet's count of its own transactions, which includes those not
  yet in a block;
- the wait at the edge of a budget period and the wait for an operation's
  inclusion, which watch the chain move, and the look at a token after an
  x402 payment was handed over, which reports a settlement and decides
  nothing.

## Which commands read what, and what they change

| Command | Reads from the file | Changes on-chain | Signed by |
|---|---|---|---|
| `op send`, `demo` | `agent`, `permissionId`, `account` (or derivation fields) | executes the call — **only within the installed mandate** | agent key |
| `op batch` | same | several calls as one operation, each judged by the mandate, executed together or not at all. `--allow <token>:<spender>:<amount>` wraps them in an allowance that is taken back in the same operation, which is how the agent uses a protocol that pulls tokens ([`DAPPS.md`](DAPPS.md)) | agent key |
| `op send --root` | `owner`, `account` | executes the call on the root path — no mandate applies | owner key |
| `x402 fetch`, `x402 reclaim` | same, + `policy.tokens` (which are `x402`, their `maxPerOp` and their payee lists) | registers / reclaims an x402 payment — within the mandate. `x402 fetch` sends a GET, or `--method` (GET, POST, PUT, PATCH or DELETE; POST when a body is given) with a JSON body from `--data` or `--data-file`, and on 402 sends the same request again with the payment, to the URL that answered 402 and following no redirect. It pays the cheapest of the server's options the account can pay within the token's `maxPerOp` and `--max-amount`, or the one `--option <index>` names (counted from 0 in the server's list) or nothing; each option passed over is said with its index and its reason (another scheme, network or signing domain, a token the mandate does not pay x402 in, a payee off the token's payee list, no amount, a price above the token's `maxPerOp` as this config gives it or above `--max-amount`); a seller off the list is named with the owner's command that adds it, `permission rotate --add-payee` ([who a token may be paid to](#who-a-token-may-be-paid-to)). The authorization lives as long as the option's `maxTimeoutSeconds`, within a minute and an hour ([`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)). Each request of `x402 fetch` ends after `--timeout` seconds (120 by default) | agent key |
| `x402 quote` (`--method`, `--data` or `--data-file`, `--max-amount <units>`, `--json`) | `permissionId`, `account` (or derivation fields), `policy.tokens` (which are `x402`, their `maxPerOp` and their payee lists) | nothing: sends the first request of `x402 fetch` and no other, and says of each option the seller lists whether this mandate could pay it and why not, judged as `x402 fetch` judges before it registers anything; the budget is not looked at ([who a token may be paid to](#who-a-token-may-be-paid-to)) | none |
| `x402 payments` (`--from-block <N>`, `--json` or `--csv`, `--record <file>`) | `permissionId`, `account` (or derivation fields) | nothing: lists the account's x402 registrations at the installed policy from the chain, whichever of its permissions made each, with what became of it (`settled`, `cancelled`, `reclaimed`, `booked`, `expired`, `not booked`), the transaction of that state, the sums by token and state and the blocks looked at; a registration whose operation failed in execution is charged and listed with the rest, and `x402 reclaim` returns it too (a policy from before #702 announced it with no event, and it is read from that operation); with `--record`, each joined with its line of the file `x402 fetch --record` wrote ([`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6)) | — |
| `order sell` | same, + `policy.venues` | registers an order under the mandate and prints it signed, in the form the venue takes (it is sent nowhere: an order is live once an order book or a taker has it). CoW Swap: the body of `POST /api/v1/orders`; where the venue's entry has an `appDataDocument`, the body's `appData` is that document and `appDataHash` its hash, so an order book that has not seen the document can act on the order, and otherwise `appData` is the hash alone. 1inch: the order's hash, the signature and its eight fields as 1inch's order book takes them, and the same eight words encoded (`order`) for a taker that fills at the router itself; each 1inch order gets a nonce of its own from the system's random source. The order is charged to the budget at once, filled or not, until the period turns. A venue of kind `seaport` takes no order from this verb: the CLI builds no bid | agent key |
| `order swap` | same, + a venue of kind `uniswap` | swaps at the venue's router in one operation of two calls: the swap's registration with the policy, and the router call the venue's decoder builds (`--sell`, `--buy`, `--sell-amount`, `--buy-amount` the least to receive, `--fee` the pool's fee tier, 3000 by default). What is bought comes to the account; the router reverts if the pool pays less than `--buy-amount`. Prints the transaction, the amount sold and the amount bought. The calls are run before anything is sent, so a swap the pool would not honour now costs nothing; a swap that is included and then reverts was charged to the budget all the same, until the period turns | agent key |
| `order call` | same, + a venue of kind `rules` | makes a call at the venue's contract in one operation of two calls: the call's registration with the policy, and the call (`--data` its calldata, `0x` hex: the selector and the arguments). The venue's decoder is asked first, so a call the rules refuse costs nothing; the policy asks it again. Prints, as JSON, the transaction, what was charged, the operation's `nonce` and its `userOpHash`. `--nonce <n>` takes the nonce an earlier attempt printed (`nonce:` before it sends, `nonce` in its JSON), as `op send --nonce` does: a retry after a timeout is then the same operation, included once at most, and refused as `already used` once it was. A failure after the operation went out (a bundler took it, or `handleOps` was sent) without its inclusion seen is not "not made": the error says it may still be included, with its user operation hash, its nonce and the `--nonce` a retry passes, as every command that sends an operation says it. A bundler that gave no answer of its own to it (a timeout, a dropped connection, a gateway's 429 or 502 in its place) may have taken it, and is said in the same words. The bundler's own error, in JSON-RPC, is its refusal, and the CLI holds it against the chain, since the bundler was given the signed operation: where the chain has the operation the call is reported as made, and where it has none the call was not made and the error names the `--nonce` a retry passes. A bundler's report of an inclusion is held against the chain the same way: the outcome is the EntryPoint's event in the chain's receipt of the transaction it names, and without that event the error says the operation may still be included `[V calls_with_rules_under_a_mandate]`. A call that is included and then reverts was charged to the budget all the same, until the period turns. For a function that pulls a token its rules do not charge (a position's second token), `--allow <token>:<spender>:<amount>` opens that allowance before the registration and takes it back after the call, in the same operation; the mandate must limit the token and list its `approve`, and charges the amount under that token's limit. Repeatable | agent key |
| `order vouch` | same, + `policy.venues` | nothing: prints the digest and the account's 70-byte signature (`0x02 ‖ permissionId ‖ 0xff ‖ r ‖ s`) for an order registered earlier (`--order`, the bytes `orderRegister` carried: a bid at Seaport, a Gateway intent), only when the venue's decoder takes it, the policy holds it registered and not yet ended, and the account answers `isValidSignature` with yes | agent key |
| `order app-data` (`--app-code`, `--partner-fee-bps` with `--partner-fee-recipient`, `--register <order book URL>`, `--timeout`) | nothing: it takes no `--agent` | nothing: builds the document a CoW Swap venue's `appData` is the hash of, for an application's code and, where given, a partner fee (1 to 9999 basis points of each order's volume, to an address that is not zero), in the one form CoW's own library writes (its keys in order, no spacing, its schema 1.16.0). Standard output is one line of JSON, `{"appData", "appDataDocument"}`: the two values the venue's entry takes. A mandate pins the hash, so an installed one is rotated to it. With `--register` it hands the document to the CoW order book at that address (`PUT /api/v1/app_data/{hash}` under it, for instance `https://api.cow.fi/sepolia`), reads it back, and holds both answers to its own: the hash the order book names and the bytes it returns. The document is public from then on. An order book is asked over https, or on this machine | nobody |
| `gateway deposit <amount>` | same, + a venue of kind `gateway` with `deposits` | deposits a route's token (`--token` where the routes spend several) into Circle's Gateway wallet, in one operation of two calls: the deposit's registration with the policy, and `deposit(token, amount)` at the wallet. Charged nothing: the funds stay the account's, in Circle's wallet, and the owner's allowance to the wallet (given at install, renewed by `permission allowance`) bounds them. Circle counts a deposit once the chain has finalized it: about half a second on Arc testnet, 13 to 19 minutes on Base Sepolia and Sepolia | agent key |
| `gateway transfer` | same, + a venue of kind `gateway` | a transfer along one of the venue's routes: `--to-domain` (Circle's domain), `--amount`, `--to` (a route's recipient; the account itself by default), `--token` where the routes to that domain spend several. It builds the burn intent itself: a random salt, the account as depositor and signer, anyone as the mint's caller, `maxBlockHeight` the wallet's withdrawal delay past the chain's head and a fiftieth of that delay more (Circle's least, read from the chain, and a margin), `maxFee` from `--max-fee` or Circle's estimate (`/v1/estimate`), `vouchUntil` `--vouch-for` seconds ahead (900 by default, at most the venue's `maxLife`, and 15 minutes before the budget period ends). Before anything is signed it refuses a recipient no route names, a fee above the route's cap, a vouching time above `maxLife`, a balance in the wallet short of the amount and the fee cap, and whatever the decoder refuses. Then the account's signature, the registration (charged the amount and the fee cap), the account's yes to `isValidSignature`, and the request to Circle's API (`--api`, the test networks' by default; no key): `[{burnIntent, signature, contractSigner: true}]`, asked again every 15 s for up to six minutes while Circle answers 400 about the signature, since it reads a block up to five minutes old. Circle's attestation must carry exactly the spec registered, or the command fails and nothing is minted. Prints the attestation, Circle's signature and the transfer spec hash for `gateway mint`; `--dry-run` prints the request and registers, signs and sends nothing. A failure after the registration leaves the charge until the period turns, and says which of two things happened ([#603](https://github.com/postcryptum-research/agent-keys/issues/603)). "Booked, not delivered" is Circle's own refusal, an answer in the 400s. "Booked, and whether Circle took the transfer is not known" is every answer that does not say: none within `--timeout`, one cut short, a 500 or a front end's 502, a success that cannot be read. Either prints the transfer's `order` bytes, its `transferSpecHash` and the signed request. A second `gateway transfer` would register a second transfer and charge it again; the printed request can be put to `/v1/transfer` again as it is, `order vouch --order` says whether the account still vouches for it, and the minter mints one spec hash once, so the attestation it brings is minted by `gateway mint --spec-hash` once at most `[V anvil_cli: gateway_transfers_under_a_mandate, against a stand-in of Circle's API]`. How Circle's API answers a request it has taken before was not run `[I]` | agent key |
| `gateway mint` | the destination's config: a mandate there with `(minter, 0x9fb01cc5)` in `allow` | mints on the destination what an attestation carries (`--attestation`, `--signature`), as the agent's own operation there, only for the spec `--spec-hash` names (the one `gateway transfer` printed), at a minter of this chain's Circle domain, for a caller this account may be, before the attestation's block height, and once | agent key |
| `gateway balance`, `gateway status --id <transfer>` | same, + a venue of kind `gateway` | nothing: the account's balance in the wallet on this chain, for each token the venue's routes spend, whether or not the agent may deposit it, as the wallet holds it and as Circle's API counts it (`/v1/balances`); Circle's record of a transfer (`/v1/transfer/{id}`) and whether this chain's wallet has burned its intents | none |
| `job open` (`--provider`, `--evaluator`, `--valid-for <seconds>`, `--description <text>`) | same, + a venue of kind `jobs` | opens a job at the venue's escrow with the account as its client, in one operation of two calls: the call's registration with the policy, and `createJob`. Pays nothing and charges no token. Refused before anything is sent: a provider or an evaluator the venue does not list, an evaluator that is the provider or the account, an end past `maxLife` or less than 360 s ahead (the escrow wants more than 300 s left in the block the operation lands in). Prints the job's number, its end, the transaction and the operation's `nonce`, which `--nonce` takes for a retry, as for `order call`: a nonce already used says that the attempt before opened the job. The description is public ([`JOB_ESCROW.md`](JOB_ESCROW.md)) | agent key |
| `job fund <number> --amount <base units>` | same, + `(the escrow's token, 0x095ea7b3)` in `allow` and a limit for that token with `"payees": "none"` | pays the price of an open job of this account into the escrow, in one operation of four calls: an allowance of exactly `--amount`, the registration, `fund`, and the allowance taken back. `--amount` is charged to the token's `maxPerOp` and budget. Refused before anything is sent: another client's job, one that is not open or has ended, one whose provider or evaluator the venue does not list, one with a hook, and one whose price is not exactly `--amount`. A price the provider raises in between reverts the operation: nothing is paid, and the charge stays until the period turns. Prints what was paid and charged, and the `nonce`, as `job open` | agent key |
| `job refund <number>` | same, + a venue of kind `jobs` | takes back what the account paid in for a job that has ended without its evaluator's word. With `(agentPolicy, 0x9278fcc9)` in `allow`, and for a job this mandate paid, it is one call of the policy's `venueReclaim`: the policy asks the escrow, and the charge of what came back returns to the token's total, and to its budget where the job was paid in the current period. Otherwise, and under a policy from before refunds, the account asks the escrow itself (`claimRefund`, in one operation of two calls), and the tokens return alone. Prints `returned` (the tokens), `uncharged` (the charge given back) and `why` it is nothing, where it is | agent key |
| `job show <number>` | same, + a venue of kind `jobs` | nothing: prints a job as the escrow holds it (state, price, client, provider, evaluator, end, description), whether it is this account's, whether the venue lists its two parties, and whether it can be taken back. A character of the description that is not plain text is printed as its code | none |
| `channel pay <url>` (`--deposit <base units>`, `--max-amount <base units>`, `--option <n>`, `--method`, `--data` or `--data-file`, `--timeout`) | same, + a venue of kind `channels`, a limit for its token with `"payees": "none"`, and the validator of vouchers on the account | requests the URL and, where the server asks a price it takes through a payment channel, pays from the channel with that seller and sends the request again; the body goes to standard output. Where the channel has no room, or there is none, it pays in what `--deposit` names: one operation that registers the deposit, charged whole to the token's `maxPerOp` and budget; without the option it refuses and names what is missing. Each voucher is asked about on chain before it is sent. Refused before anything is registered: a seller, a token or a withdrawal delay the venue does not take, a price above `--max-amount`, a deposit below the server's least or above the balance, an account without the validator, an agent with a second key. What was signed and charged is kept in `<config>.channels.json` beside the config ([`X402_CHANNELS.md`](X402_CHANNELS.md)) | agent key |
| `channel show` (`--from-block <n>`) | same, + a venue of kind `channels` | nothing: prints each channel of the account, as the escrow holds it (balance, claimed, a withdrawal that waits) and as this side counts it (charged, signed); `--from-block` also finds those the state file does not have, from the chain | none |
| `channel withdraw` (`--channel <id>`, `--amount <base units>`, `--from-block <n>`, `--as-owner`) | same, + a venue of kind `channels` | takes back what no seller claimed, in two runs: the first asks the escrow for it, less what vouchers already given still allow unless `--amount` names another sum, and the second brings it once the channel's delay is over (an `--amount` that differs from what was asked is refused then). The tokens return to the account and nothing returns to the budget. `--as-owner` makes the calls with the owner key, for a channel whose mandate is gone | agent key, or owner key with `--as-owner` |
| `mcp` | everything, read once when the server starts | serves the agent's own commands to an AI agent's framework as five MCP tools, on standard input and output with no listening port: `account status`, `permission show`, `op send` on the agent's path, `x402 fetch` and `x402 reclaim` ([`MCP_SERVER.md`](MCP_SERVER.md)). No owner tool is served. The config and the env file are read once when the server starts and kept (a change to either needs a restart), and no tool takes a path. `--max-wei` caps a call's value, in wei; `--max-payment <token>:<amount>` caps a payment in that token, in its smallest units, one per token, and refuses a payment in a token none names. Without the flag, each is read from `AGENT_SIGNER_MCP_MAX_WEI` or `AGENT_SIGNER_MCP_MAX_PAYMENT` (entries comma-separated), an empty variable being unset ([`MCP_SERVER.md`](MCP_SERVER.md#what-it-is)). A payment's URL reaches globally routable unicast addresses only, whatever its method and body, follows no redirect, and has its body cut at 64 KiB; each request ends after `--fetch-timeout` seconds (30 by default); `--allow-private-urls` lifts the refusal of addresses | agent key |
| `account status`, `owner status`, `permission show`, `account init-data` | everything | nothing (`init-data` prints the account's `initialize` calldata and initCode, for debugging, and the allowances its mandate comes with that the creation does not give) | — |
| `permission review` (`--out <file>`, `--close-payees`, `--from-block <n>`) | everything | nothing: reads the agent's operations under the permission since its last install, each from its transaction's call of the EntryPoint, `handleOps` or `handleAggregatedOps` (the calls inside a Safe transaction as the mandate's pinned judge reads them), and marks each allow entry, token, payee and venue `used`, with how often and when last, or `UNUSED`, a token or an ERC-6909 id without a payee list `OPEN` with who it went to, and one without a list that nothing of the agent's pays `none`. `--out` writes the config without what was unused, to a new file only (mode 0600), and only from a config that is the mandate on chain; `--close-payees` also closes an open payee list to the addresses paid, or to `"none"` where nobody was, and a config with an open list is refused without it (#514); an id's open list too, to the addresses it went to or to `"none"` where no transfer of its contract stays on the allow-list (#605, [a mandate installed open](#who-a-token-may-be-paid-to)). Caps, budgets, totals and the window are kept, and limits per ERC-6909 id are not counted and kept ([choosing the window](#choosing-the-window-and-the-budget)); the bound of a budget with a total is the smaller of the two ([a total](#a-total-over-the-mandates-life)). An operation it cannot read is named by its transaction (`not read:`), and `--out` then writes no proposal | — |
| `permission read` (`--account <address>` with `--permission <id>`, or `--agent-id <n>` with `--registry <address>` and `--registration <file>`; `--rpc <url>` or `--env-file`, `--from-block <n>`, `--json`) | nothing: it takes no `--agent` and opens no key | nothing: reads the mandate of any account's permission from the chain, for someone who has the address and not the file ([reading a mandate without the file](#reading-a-mandate-without-the-file)). With `--agent-id` the account is the wallet an ERC-8004 identity registry holds for the agent and the permission is the one the agent's registration file names, taken only where the file names that wallet on the chain ([`ERC8004.md`](ERC8004.md#how-a-counterparty-reads-it)). The account's code and each module are held to the build's deployments for the chain; the mandate comes from the transaction that installed the permission, each entry read back. Exits with 2 where something is not established (unknown code, an entry the chain does not confirm, a venue's terms, which are on chain as a hash), 1 for an error. `--rpc` names the chain's RPC; without it `BASE_SEPOLIA_RPC_URL` or `RPC_URL` of the environment or of `--env-file`, where a URL that carries a key is better kept | none |
| `identity register` (`--registry <address>`, `--uri <uri>`), `identity uri --agent-id <n>` (`--uri <uri>` or `--file <registration file>`) | `owner`, `account`, `deployments` | the owner's operations in an ERC-8004 identity registry ([`ERC8004.md`](ERC8004.md)): the account registers itself, which makes it the owner of its agent's token and the agent's wallet, and sets the agent's URI, an address or the registration file itself as a `data:` URI. Each is tried as the account's call first and read back after; `--dry-run` prints the account and the call. An owner's key on a phone cannot sign either: the owner app does not read a registry's calls | sign the operation |
| `identity file` (`--name`, `--description`, `--image`, `--service <JSON>`, `--registry` with `--agent-id`, `--out <file>`) | `permissionId`, `policy` (whether a token is for x402), `account`, `deployments` | nothing: writes the agent's registration file, the standard's fields with the mandate as the `agent-keys-mandate` entry of `services` (the chain, the account, the permission's id, the policy the permission is installed on), which is what `permission read` takes. JSON that gives a name twice in one object is refused, here and by `permission read --agent-id` | none |
| `identity wallet --agent-id <n>` (`--registry <address>`, `--deadline <unix time>`) | `owner` (a key this machine holds, not a phone), `account`, `deployments` | nothing is sent: for an agent whose token another address holds, shows and signs the binding that names this account as the agent's wallet, asks the account whether it vouches, and prints the signature and the call for the token's owner to send | **signs a message**: the binding, built from what is shown |
| `identity feedback --agent-id <n> --payment <nonce> --value <n>` (`--decimals`, `--tag1`, `--tag2`, `--endpoint`, `--registry`, `--reputation`, `--from-block <N>`, `--uri <uri>` with `--out <file>`) | everything | the agent's operation in ERC-8004's reputation registry ([`ERC8004.md`](ERC8004.md#feedback-about-an-agent-that-was-paid)): says what one of the account's x402 payments was worth to the agent it paid. The payment has to be settled at the token and to the address the identity registry holds as that agent's wallet; the feedback file names its transaction as the proof of payment, and the call carries the file, or its URI, and the file's hash. A file that is there is not written over. Tried as the account's call first and read back after; `--dry-run` prints the payment, the hash and the call | sign the operation: the mandate has to allow `giveFeedback` (`0x3c036a7e`) at the reputation registry |
| `permission spent` (`--alert-at <percent>`) | everything | nothing: each budget's share spent in the current window (the native budget and each token's), and each total's share over the mandate's life, by the latest block's time, in whole per cent and `<1%` for a share above none and below one; with `--alert-at`, exits with 2 when a share, a total's among them, is at or over that percentage, for a scheduler that tells the owner. Every count is the policy's own; under a period the agent's operations of the current window, read from their transactions' calls of the EntryPoint (`handleOps` or `handleAggregatedOps`), say which tokens were charged in it, and where one cannot be read a token's count is written `spent up to` and the operation named, never taken for no charge; a count the permission started from at a rotation is shown in the window it is of ([choosing the window](#choosing-the-window-and-the-budget)). Under a period it finds the block where the current window began by the blocks' times: a node that has dropped its old blocks (EIP-4444, error 4444) is fine as long as it reaches back to that block, and one that does not is refused with the reason `[V spent_is_read_from_a_node_that_dropped_old_blocks]` | — |
| `permission rotate` / `add` | `agent`, `permissionId`, `policy`, `account`, `deployments` | installs this file's permission, refused where a token's `payees` say `"anyone"` or nothing ([who a token may be paid to](#who-a-token-may-be-paid-to)) (rotate: and removes `--old-id`, starts the new permission from what the old one spent, and is refused where the node's answers do not show that or a policy does not take it, until the owner says `--no-carry` for a start from zero (#287, #837), says of each total which count it starts from (#470), takes `--guardian <address or none>` and `--paused <modules or none>`, the owner's word on the old permission's guardian and pauses, names that guardian for the new one and pauses there, as the owner's pause, each module named, where the node shows the same, and is refused without the two options or where the node shows otherwise (#838); refused where the new permission's policy has no guardian, until the owner says `--guardian none` and the pauses are lifted; `--add-payee <token> <address>`, given once or several times, and `--add-payees <file>` rotate to the config with those addresses added to their tokens' payee lists and write it over the file once included, #514 and #668; the old permission's venues and paymasters, whose allowances it takes back, are read from the transaction that installed it, and where the RPC does not show that the rotation is refused: `--from-block <block>` finds the install in the policy's logs, `--leave-unread-allowances` goes on with the venues and the paymasters the configs at hand and the deployments file name, AK8-07 and #579, [the gas](#the-gas-a-ceiling-on-its-price)). A config that allows a Safe transaction or a batch pins the `safeShapes` judge only where the policy takes judges; where it does and the deployments file names none, only the commands that would install the mandate are refused | owner key |
| `permission revoke --id` | `account` | removes a permission and takes back the allowances it came with, its venues' and its paymasters', each set to zero without asking the node whether it is there (#841) (`--dry-run` prints the account and the call, and sends nothing). Both are read from the transaction that installed it; where the RPC does not show that, the revoke is refused, and `--from-block <block>` or `--leave-unread-allowances` takes it on (AK8-07 and #579, [the gas](#the-gas-a-ceiling-on-its-price)) | owner key |
| `permission guardian --guardian <address or none>` | `permissionId` (or `--id`), `account` | names the guardian of the permission's mandate, or removes it ([#251](https://github.com/postcryptum-research/agent-keys/issues/251)): the guardian may pause a shape judge or a venue of that mandate and lift the pause; it cannot widen the mandate, move funds or lift a pause the owner set. `permission rotate --guardian <address>` carries the old permission's guardian over to the new one, in the same operation, where the node shows that address as its guardian, and `--guardian none` rotates without it (#838); `permission add` starts with none. The call is tried from the account first, so a policy from before the guardian (the instances before 2026-11-28) is refused before the owner signs. `permission show` names the guardian | owner key |
| `permission pause --module <address>` (`--lift` to lift it) | `permissionId` (or `--id`), `account` | pauses one module of the mandate, a shape judge or a venue decoder: the policy refuses its calls and the rest of the mandate runs. The owner's lift clears the guardian's pause too; the guardian's lift clears only its own. A venue's pause also reaches its orders registered before it: the account vouches for none of them until the pause is lifted. An address that is none of the mandate's modules is refused before the owner signs. `permission show` lists what is paused, and who paused it: the owner, the guardian, or both ([#264](https://github.com/postcryptum-research/agent-keys/issues/264); a policy deployed before it says only that the module is paused). The guardian sends the same call from its own address: `cast send <agentPolicy> "pause(address,bytes32,address,bool)" <account> <permission id, right-padded to 32 bytes> <module> true` | owner key (the guardian from its own address) |
| `owner hybrid` | `ownerSecondKey`, `recoverySecondKey`, `recovery`, `account` | **an experiment** (a build with `hybrid-experimental`): moves the owner's and the recovery key to pairs in one operation of the present owner key, as `experimental/hybrid/MIGRATION.md` orders it, and in it takes off every other validator the account's events show (`ModuleInstalled` and `SelectorSet` from the block the account was created in, each confirmed against the chain), named in the deployments file or not, with every grant of `changeRootValidator` but the recovery pair's, installed or not; it refuses, with nothing sent, when the RPC does not serve those events or its logs do not show what the chain does, and while an executor or a fallback handler is installed; a fallback handler's selector is read from the trace of the transaction that installed it, so an account with one in its history needs an RPC that serves tracing (`debug_traceTransaction` or `trace_transaction`, [#385](https://github.com/postcryptum-research/agent-keys/issues/385)), and one without needs none (`--as-recovery` likewise); then `permission rotate` with the agent's `secondKey`, signed by the owner's pair, moves the agent. `--as-recovery`: after `owner recover`, the recovery pair, as root, moves the account to the config's owner key and owner second key (a new device's pair). `--back`: the owner's pair moves the owner's and the recovery key back to the P-256 validators; `permission add` from a config without `secondKey` brings the agent back to one key. `owner status` shows a root that is a pair, and the recovery pair | owner key; `--as-recovery`: the recovery pair; `--back`: the owner's pair |
| `owner add-recovery` | `recovery`, `recoveryDelay`, `account` | installs the recovery key; refused when it is the account's root key or the agent's key | owner key |
| `owner replace-recovery` | `recovery` (the new key), `recoveryDelay`, `account` | replaces the installed recovery key in one operation: the old key can sign nothing afterwards, and a recovery it started is gone. It also changes the delay, or moves the same key between a delay and none, and ends a start of the same key that was a false alarm. The new key is opened here and signs a fresh digest before anything is sent (a key file asks for its passphrase), so a key that cannot sign is found now and not when it is needed; `--skip-key-check` leaves it unopened, and then only its public half is read. A recovery key equal to the account's root key or to the agent's key is refused, here and in `owner add-recovery`. Refused while the recovery key is root (after `owner recover`: finish the handover first) | owner key |
| `owner remove-recovery --leave-no-recovery` | `account` | removes the recovery key, with any recovery it started, and installs none: losing the owner key then loses the account, and the root validator's key cannot be replaced in place until a recovery key is installed again | owner key |
| `owner remove-recovery --earlier <address>` | `account`, `recovery` (on the current validator) | after a redeploy: removes the recovery key from an earlier recovery validator the deployments file keeps (`p256RecoveryValidatorV<n>`, `timelockedP256RecoveryValidatorV<n>`), which could otherwise still take root. Refused for any other address, and while the current recovery validator holds no key (`owner add-recovery` first) unless `--leave-no-recovery` ([`REDEPLOY.md`](REDEPLOY.md)) | owner key |
| `owner add-vouchers`, `owner remove-vouchers` | `account` | installs the validator that answers for the agent's vouchers on x402's payment channels (`voucherValidator` of the deployments file), once an account, or takes it off again: every voucher given before is then worth nothing until it is back. The removal takes off every instance the account has of those the file names, an earlier one (`voucherValidatorV<n>`) and one marked `withdrawn` included, in one operation. After an `invalidateNonce`, which ends the module without removing it, `owner add-vouchers` installs it again. It holds no key and lets no operation through ([`X402_CHANNELS.md`](X402_CHANNELS.md)) | owner key |
| `owner recover --start` | `recovery`, `account` | for a recovery key with a delay: puts the recovery on record, from which moment everybody can see it and the delay runs. A plain transaction, sent by the gas wallet; without one the command prints the call, for any wallet to send. Refused while one that can still be used is on record | recovery key (and a wallet that pays) |
| `owner recover` | `recovery`, `account` | makes the recovery key root: at once, or, for a key with a delay, from the end of the delay and for seven days after it. Before and after that the command says when, and sends nothing. Where no current recovery validator holds a key of the account and an earlier one that the deployments file keeps does (after a redeploy, before `owner add-recovery`), the recovery runs from that one, here and with `--start`, and the command names it. Where more than one earlier validator holds a key, none is guessed: the command lists them, each with its key's fingerprint and its delay, and takes `--validator <address>`, which also names a current one (#812). The validator is chosen once for the whole command: the call, the nonce key and the check of the key are of that one (#816). Only one that can sign a recovery is chosen: a validator installed before the account's nonce floor (`invalidateNonce`) or without its grant of `changeRootValidator` is named with the reason and passed over (#818) | recovery key |
| `owner set-root` | `account` (+ arguments; `--validator <P256Validator>`, required, names the validator instance the new key is installed on; `--expect-fingerprint` refuses a `--public-key` that is not the one the owner saw; one of `--to-phone <label>`, which makes a handover to a phone key wait until the phone has shown that it holds it, and `--not-a-phone` is required. With `--not-a-phone` the new key also shows that it can sign before anything is sent: `--new-key '<its key spec>'` for a key on this machine, or else the command prints a challenge for `key prove` on the key's machine and waits for the proof. `--no-proof-of-possession` skips that and says what it risks) | hands root to a new key on `--validator`; with `--retire <validator>` (required after `recover`) uninstalls the old one | current root (owner, or recovery after `recover`) |
| `key prove --key '<key spec>' --challenge <line>` | nothing (no config) | nothing on-chain: the key signs the challenge that `owner set-root --not-a-phone` printed on another machine, and prints the proof to paste there | the key being proven |
| `key create --phone` | `account`, `deployments` | nothing on-chain: enrolls a new key on the phone for the account and prints the `phone` key spec | — (the phone's user confirms) |
| `key show --phone <label> --agent <cfg>` | the `phone` key spec with that label | nothing: prints the enrolled key from the file, no session | — |
| `key check --phone <label> --agent <cfg>` | the `phone` key spec, `account`, `deployments` | nothing on-chain: the phone signs a fresh digest, which shows that it still holds the key | — (the phone's user confirms) |
| `account create` | the keys, `salt`, `deployments` (and `ownerKeyOnly`) | creates the account with a plain call of the factory, from the gas wallet; for an account made from the owner's key alone, the owner then installs the first mandate (`permission add`). For one created with its mandate it names the allowances the mandate comes with, which a creation does not give: the owner's `permission allowance` does (AK8-13, [the gas](#the-gas-a-ceiling-on-its-price)) | gas wallet |
| `health` (`--owner-key <fingerprint>`, `--recovery-key <fingerprint>`, `--from-block <n>`) | everything; `agentPublicKey` is required | nothing: reads the chain and says what needs the owner. That is a recovery that was started, a recovery key that is root, a root or recovery key that is not the expected one (the options; without `--owner-key`, a phone's key from the config), a delay that is not the config's, a delay under one day where the chain is not a test network (installed before the CLI refused one, or by another tool: `owner replace-recovery` with a day or more; [#584](https://github.com/postcryptum-research/agent-keys/issues/584)), a recovery key left on an earlier validator, a mandate that is not as the config says (every `DIFF` of `permission show`), that holds an entry the config does not name, that has a module paused, or that has ended, and an allowance of zero where the mandate comes with one, a venue's or a token paymaster's (the agent is refused there until `permission allowance`; AK8-13). For the entries beyond the config it reads the transaction that installed the permission, as `permission show --installed` does, and `--from-block` is that command's: for an RPC that does not answer for the chain's earlier state. Exits with 0 when nothing does, 2 when something does, 1 when the check could not be made: the node was not reached, or an install cannot be read, so that "nothing beyond the config" is not known, and with 3 when the node refused a read or gave no one block to make the check at ([One block behind every decision](#one-block-behind-every-decision)). It opens no key, reads no gas wallet and needs the RPC alone, so it can run on a timer ([FAQ](FAQ.md#how-do-i-notice-that-somebody-is-recovering-my-account)). Whether a key still signs is `key check` | — |
| `permission allowance` | `venues`, `tokens`, `account` | sets the allowance of each venue in the config back to one budget of the token it sells, and of each paymaster that bills a token to one budget of it; a sponsor's is set to zero. The owner renews a used allowance this way | owner key |
| `account fund`, `paymaster deposit` / `sponsor` / `stake` | `account`, `deployments` | ETH transfers / paymaster settings; each fails, naming the transaction, when it was included and reverted | gas wallet / paymaster owner |

Every command that takes `--agent` parses the whole file and reads
`deployments`. `permission rotate` / `add`, `key create --phone` and
`key check --phone` refuse a file that does not pin `account`. The `key`
commands for chip keys and key files (`create`, `show`, `evict`, `check`,
`attest`), `vector` and `verify` take no config.

**Exit codes.** 0 says the command did what it was asked, and 1 is an
error, with its reason on the standard error. Four commands also exit with 2, to say that their check was
made and found something: `health` (a line needs the owner), `permission
read` (something is not established), `permission show --installed --check`
(the chain is not as the file says) and `permission spent --alert-at` (a
budget is at or over the share). A command line the CLI does not take (a
mistyped flag, a missing value, arguments that do not go together) is an
error and exits with 1, with nothing on the standard output, so that a
timer or a script never reads a line that was not run as a finding (#698).
Any command exits with 3 when it decided nothing because the node gave it
no one block to decide on ([One block behind every
decision](#one-block-behind-every-decision)): the check was neither passed
nor failed. A timer asks again on 3, and takes a 3 that keeps coming as a
fault of the node.

The agent's own key can only ever do the first row. Every row that changes
the account's rights needs the owner (or recovery) key — which, by the key
policy, is not on the agent's machine.
