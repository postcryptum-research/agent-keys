# The product's protocols: an inventory

## 1. Purpose and status

A protocol here is an exchange between two or more parties, where at least
one party can answer late, answer differently twice, answer wrongly, crash
between two steps, or be replaced by a newer instance while the older one
keeps working. The properties that matter in such an exchange are
properties of the exchange, not of any one party's code: each party can be
right on its own and the exchange still wrong.

This page lists the product's protocols. For each it names the parties,
the messages between them, what each party can get wrong, what the product
relies on today and which side holds it (the chain, the command-line tool,
the phone, a test, a proof, or nothing), where the exchange is written down
today, which defects were found in it outside the method (by a reading, by
a redeploy, by the auditing side's pass, not by a test, a proof or a rule),
and the properties a formal description would have to state.

It is the first step of [#834](https://github.com/postcryptum-research/agent-keys/issues/834):
an inventory before a register of invariants, so that the register states
properties of exchanges that exist, and the descriptions that follow know
what to describe. The language of the descriptions is not chosen here. The
one description of this kind in the tree is the accounting
([`ACCOUNTING_SPEC.md`](ACCOUNTING_SPEC.md), proved as a model in
[`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md)); it is a description of one
party's rules over every history, and nothing below has one.

Written from the code and the pages at master
`f1455ebf11833a6012d7a541436beeabe1d8a943` on 2027-01-02. `[V]` marks a
statement checked against the code or a page named beside it, `[I]` one
inferred.

## 2. The parties

| Party | What it is | What it can get wrong |
|---|---|---|
| the owner | a person with a key in a chip, a phone or an encrypted file | approves what was shown, not what was meant; loses or has stolen a device; errs: a wrong file, a wrong key, a step skipped (#644, #647, #653 were of this kind) |
| the agent | a process on a machine, with the agent key | anything: "hardware custody is not trusted intent", the chip signs what the host presents `[V ARCHITECTURE.md, "Threat model for an agent"]` |
| the agent framework | the model and its tool client, over the MCP server | asks for what the mandate forbids; is steered by its inputs |
| the command-line tool | `agent-signer`, our code on the agent's machine | is the agent's to alter; its checks hold only itself `[V X402_CHANNELS.md, "What is checked, and where"]` |
| the phone | the owner's app and `owner-core`, with a key in the phone's hardware | shows the laptop's facts where it has none of its own (v1) `[V MOBILE_OWNER_DESIGN.md, T21]` |
| the chip | a TPM, a Secure Enclave, a YubiKey, TROPIC01, the phone's key store | signs any 32-byte digest; makes the nonce itself, unseen |
| a node | an RPC endpoint, one or several behind a balancer | stale, inconsistent between reads, reorganised, dishonest |
| the bundler | ERC-4337 infrastructure | delays, drops, proposes gas figures; cannot forge `[V ARCHITECTURE.md, "Goals"]` |
| the EntryPoint | the ERC-4337 contract, v0.7 | trusted as written; its rules for validation (ERC-7562) bound what our code may read |
| Kernel | the account, ZeroDev Kernel v3.3, pinned | trusted as written; routes each check by the operation's nonce |
| our modules | validators, the policy and its parts, decoders, judges, the paymaster | ours to get wrong; pinned per account by address and code hash where a mandate names them |
| a venue | a third party's contract: a settlement, a router, an escrow, a registry | does what its own code says, not what our decoder believed; an escrow's administrator can change its rules `[V JOB_ESCROW.md]` |
| a seller | the other side of an x402 channel | claims what vouchers allow, whatever it served `[V X402_CHANNELS.md]` |
| time | `block.timestamp` and the phone's clock | moves only forward on the chain; drifts on a phone |
| the deployments record | `contracts/deployments/<chain>.json` in the repository, in the tool's build and in the phone's build | names as current what a newer file has superseded; three copies that can disagree; on the agent's host it is a file the agent can write, so "a node that lies" and "a file that lies" can be one party with the agent, where the phone carries its own table and takes no address from the tool |
| the state file | what the tool keeps between runs (channels, jobs, identity) | a run cut between two steps leaves it half written `[V #799, #783]` |

## 3. The inventory

Each entry has the same parts: parties; messages; what can go wrong; what
holds today, and where; where it is written; finds outside the method;
properties to state.

### P1. The tool and a node, with the chain deciding

**Parties.** The tool, a node, the chain (Kernel, the policy, the
EntryPoint as they stand in the block that includes the operation).

**Messages.** The tool reads: the account's root validator and installed
modules, a permission's config and its policy, nonces, balances and
allowances, the install block of a permission through logs, receipts,
`getUserOpHash` `[V abi.rs, chain.rs]`. From what it reads it builds an
operation, has the chip sign it, and sends it. The chain then validates the
operation against its own state, not against what the tool read.

**What can go wrong.** A node answers from different blocks in two reads,
or two nodes behind one address do; a node has not seen a block the other
had; a reorganisation; a transaction of the account lands between two
reads; a dishonest node. Anything the tool takes from a node and puts into
the operation, or decides by, is exposed.

**What holds today.** Where the chain decides, the node's lie is harmless:
a wrong validator in the nonce key makes the signature fail, a wrong nonce
makes the operation invalid. The tool checks its own `userOpHash` against
the EntryPoint's before signing (`user_op_hash_checked`) `[V chain.rs]`,
simulates `createAccount` before funding an address `[V chain.rs]`, asks a
second time for a receipt one node had and the next had not (#783), and
since #826 carries the validator of a recovery as one value chosen once
(`SignAs::Recovery(address)`) to the call, the nonce key and the key check
`[V chain.rs, recovery.rs]`. What the chain does not check, the tool's
reads decide alone: which of several valid modules to use, what to print,
what to keep in the state file.

**Where it is written.** Nowhere as an exchange. `ARCHITECTURE.md` names
the bundler and paymaster untrusted and says nothing of a node.
`WALKTHROUGH.md` follows one operation's bytes.

**Finds outside the method.** #816 (three reads of the current validator,
an operation naming one and signed through another: High); #783 (four
reads after inclusion, one node behind: a second registration); #799 (the
state file against a node's view of a deposit: a deposit charged twice).

**Properties to state.** Every value taken from a node that enters the
signed operation is either re-derived by the chain at validation or cannot
change the operation's effect. Every decision the tool makes from several
reads is made from one read, or the chain holds the decision's
consequence. A step that writes the state file and a step that sends are
ordered so that a crash between them is recovered on the next run without
a second charge.

### P2. The host and the chip

**Parties.** The tool or the phone as host; the chip; at key creation, the
chip's own rules for the key.

**Messages.** At creation, the attributes the host asks for (for a TPM:
`fixedTPM`, `sensitiveDataOrigin` `[V tpm.rs]`); at signing, a 32-byte
digest in, a signature out; the public key read back.

**What can go wrong.** The host presents a digest of something other than
the operation it sends (the chip cannot know). A chip's randomness or
nonce is bad (unseen by the host; `POST_QUANTUM.md`, "See what a chip
puts in its nonces"). A key created with weaker attributes than the host
meant.

**What holds today.** The digest is `userOpHash`, checked against the
EntryPoint's before signing (P1). The attributes are asked in code and
visible. The rest is the chip's property and not ours to prove; what the
project asks of a chip is in `KEY_POLICY.md` and `RESILIENCE.md` §1.

**Where it is written.** `KEY_POLICY.md`, `RESILIENCE.md` §1, the backend
pages (`SECURE_ENCLAVE.md`, `YUBIKEY.md`, `TROPIC01.md`, `WINDOWS.md`).

**Finds outside the method.** None.

**Properties to state.** The digest the chip signs is the hash of the
operation the tool sends, under the EntryPoint and chain the operation
names. A key is created with the attributes the page promises, or the
creation fails.

### P3. The owner's phone and the tool

**Parties.** The tool on the laptop; the phone's app and `owner-core`;
the phone's key store; the chain as the party that decides.

**Messages.** A sign request (JSON with the operation, the chain, the
EntryPoint, labels), committed to by a QR; the phone's answer with a MAC
under the QR's secret; at enrollment, the key and its attestation
`[V MOBILE_OWNER_DESIGN.md §3, §4, §5]`.

**What can go wrong.** The laptop is compromised and asks for a malicious
operation, or substitutes a key during a handover; the local network swaps
a message; the laptop's labels lie; the phone's clock drifts; in v1 the
phone has no view of the chain and takes every chain fact from the laptop
(which validator is root, balances, the current mandate) `[V §10, T1 to
T21]`.

**What holds today.** One parse: the display, the verdict and the digest
come from one `Review` object, so there is no second parser whose result
could differ from what is shown `[V §6.1, review.rs: digest_to_sign]`; the
phone recomputes `userOpHash` and refuses the laptop's number; the
commitment covers the request's bytes; addresses are shown in full and
labels marked as the laptop's; the phone signs for the root path only; the
facts of contracts come from the build, not the laptop. The phone's
review is fuzzed with the rest `[V FUZZING.md]`. Kani over the decoding
is proposed (#795). The design cites the inalienable
human-in-the-loop result and names the first handover as the gap `[V
§10]`.

**Where it is written.** `MOBILE_OWNER_DESIGN.md` §3 to §7 and §10: the
nearest thing in the tree to a protocol description, with a threat table.
Not formal; not held against the code except by tests.

**Finds outside the method.** None.

**Properties to state.** What the screen shows is a function of the same
bytes whose hash is signed, and nothing else. A request for an account not
enrolled, a non-root path, a non-empty `initCode`, or an unknown
EntryPoint is refused before any digest exists. The phone's answer cannot
be replayed across chain, EntryPoint or account.

### P4. Kernel, the validators and the policy

**Parties.** The EntryPoint; Kernel; the root validator; the other
validators installed (recovery, with and without a delay; a permission's
signer); the policy as a permission's policy; the judges and decoders it
calls.

**Messages.** `validateUserOp` with the operation; Kernel decodes the nonce
into a mode, a type and a validator id, uses the root validator when the
type is root, and otherwise the validator the nonce names, holding it to
its allowed selectors `[V Kernel.sol: decodeNonce, validationConfig,
allowedSelectors]`; the validator checks the signature; for a permission,
the policy judges the calls; `changeRootValidator` makes its argument the
root `[V Kernel.sol]`.

**What can go wrong.** A validator with a grant of a selector checks the
signature and not the call, so an operation it signs can name another
validator as the new root (#816); a validator is installed that should not
be; a grant outlives the key it was meant for; the policy reads something
the bundler's rules forbid in validation.

**What holds today.** Since #829 a recovery validator that is not the root
accepts only the takeover to itself, byte for byte, proved for every input
(`check_takeover`, `check_takeover_otherCall`); the delayed one did so
before `[V P256RecoveryValidator.sol, TimelockedP256RecoveryValidator.sol,
P256RecoveryProof.t.sol, TimelockProof.t.sol]`. The policy's reads are all
under keys with the account innermost, so validation reads only what
ERC-7562 allows `[V ARCHITECTURE.md, "Storage, and what validation may
read"]`. Each validator and the policy have single-function proofs and
fuzzing (`FUZZING.md`). Kernel's own routing is a third party's code,
pinned, read and not proved by us `[V RESILIENCE.md §3.0]`.

**Where it is written.** `ARCHITECTURE.md`, "Validation of one operation"
(a sequence diagram of the policy's part); `CONTRACTS.md` per contract;
`RESILIENCE.md` §3.0 for what Kernel provides. The routing by nonce and
the powers of a non-root validator are described nowhere of ours as a
whole.

**Finds outside the method.** #816 (the chain's half); RA-02, RA-04 and
RA-05 of the same reading (the policy's binding of a venue call to its
installed venue; a repeated judge; zero-address legs) `[V
audits/reading-2027-01-01]`.

**Properties to state.** No operation makes a validator the root unless
that validator's key signed it (per validator today; as a property of the
account, to be stated over Kernel's routing). A validator's grant lets it
do what the grant names and nothing that changes who the root is, unless
the grant is the takeover to itself. A permission's operation is judged by
the policy the permission was installed with, on the state of that account
alone.

### P5. The policy, a judge or decoder, and a venue

**Parties.** The policy; a shape judge (`SafeShapes`) or a venue decoder
(CowSwap, 1inch, Uniswap's router, Seaport, Circle's Gateway, the job
escrow, the x402 channel, call rules); the venue's own contracts; for an
escrow, its administrator; for Gateway and x402, a service off the chain.

**Messages.** The policy asks the judge where the calls inside a wallet
transaction lie and takes the positions, targets, values and kinds it
answers `[V ARCHITECTURE.md]`; it asks a decoder what an order sells, how
much at most, and when, and charges and records that; later the venue
settles the order, or the escrow pays, on its own rules.

**What can go wrong.** A judge reads the wallet's calldata other than the
wallet does; a decoder's reading of an order differs from what the venue
settles; the venue changes (an escrow's administrator replaces its rules;
a settlement contract is upgraded); a service off the chain attests
something else.

**What holds today.** The owner pins each judge and decoder by address and
code hash in the mandate; `SafeShapes` is held to the Safe's own decoding
by tests; a judge reads no storage; since #829 a venue call is bound to the
venue installed and refused for the account, the policy and the metered
contracts (RA-02); a paused venue's orders are vouched for by no one `[V
ARCHITECTURE.md, "Switching a module off"]`. What a venue does after the
order is registered is trusted as the venue's code: "what the policy
judges is what the wallet runs as far as the judge reads the wallet
honestly" `[V ARCHITECTURE.md]`. The pages say of each escrow what its
administrator can do `[V JOB_ESCROW.md, X402_CHANNELS.md]`.

**Where it is written.** `ARCHITECTURE.md` (the judge); `CONTRACTS.md`;
each venue's page (`DELEGATED_TRADING.md`, `JOB_ESCROW.md`,
`X402_CHANNELS.md`, `CIRCLE.md`, `DAPPS.md`).

**Finds outside the method.** RA-02, RA-04, RA-05 `[V
audits/reading-2027-01-01]`.

**Properties to state.** What the policy charges for an order is at least
what the venue can take for it, under the venue's code as pinned. A judge's
reading of a wallet transaction equals the wallet's. The trust in each
venue is stated as an assumption with the venue's code hash beside it, so
that a change of the venue is a change of the assumption.

### P6. The x402 channel

**Parties.** The agent and its tool; the seller; the scheme's escrow (a
contract of the x402 project without an owner or an upgrade path `[V
X402_CHANNELS.md]`); the policy's decoder; the chain; the tool's state
file.

**Messages.** The owner installs the mandate; the tool registers a deposit
through the policy, pays into the escrow, signs vouchers against deposits,
asks the chain whether a voucher is covered before sending it; the seller
claims; the state file records deposits and what was signed.

**What can go wrong.** A seller claims everything the vouchers allow; a run
is cut between keeping a deposit in the state file and sending its
registration (#799); the node and the state file disagree on a deposit; a
voucher rests on deposits not charged under the mandate in force.

**What holds today.** The table in `X402_CHANNELS.md`, "What is checked,
and where": the seller's listing, the payer, the withdrawal delay, what a
deposit and a period may cost, a voucher's cover and its sixteen deposits
are held on the chain; the price of one request and what the seller says
it charged are held by the tool alone. #799 made a deposit kept without
its transaction charged once.

**Where it is written.** `X402_CHANNELS.md` (the nearest to a protocol
description among the venue pages, with the two-column table of who
holds what).

**Finds outside the method.** #799 (AK10-01, Medium).

**Properties to state.** A voucher sent is covered by deposits charged
under the mandate in force, whatever the state file says. Every deposit
charged by the policy is paid in once and recorded once, across a crash
at any step. The loss of an account is bounded by what was paid in for
listed sellers.

### P7. The bundler, the EntryPoint, the paymaster and the account

**Parties.** The tool; a bundler or the gas wallet; the EntryPoint; the
paymaster (ours, or a build-known one for the phone); the account.

**Messages.** The tool asks the bundler for gas figures and sends the
operation; the bundler simulates under ERC-7562 and includes it; the
EntryPoint pays the bundler from the account's or the paymaster's deposit;
the paymaster checks its list and budget `[V WhitelistPaymaster.sol]`.

**What can go wrong.** A bundler proposes figures that drain the gas
deposit; a bundler drops or delays the operation; a paymaster charges in
`postOp` beyond what was shown (T20); validation touches storage the
bundler's rules forbid and the operation is never included.

**What holds today.** The tool takes a bundler's figures only up to twice
its own estimate and twice the node's `maxFeePerGas` (#148) `[V
ARCHITECTURE.md]`; the phone caps the cost per approved operation and in
v1 accepts only build-known paymasters that charge nothing `[V
MOBILE_OWNER_DESIGN.md §6.4, T20]`; the policy's storage layout is the
one ERC-7562 allows, by design `[V ARCHITECTURE.md]`; the paymaster has a
proof harness (`PaymasterProof.t.sol`).

**Where it is written.** `ARCHITECTURE.md` ("Goals", "Storage"),
`CONTRACTS.md` (the paymaster), `MOBILE_OWNER_DESIGN.md` §6.4.

**Finds outside the method.** None.

**Properties to state.** An included operation costs the account at most
the figures it signed. A sponsored operation costs the account nothing
beyond what the paymaster's terms show. Validation of our modules reads
only storage ERC-7562 allows, for every mandate.

### P8. Recovery with a delay

**Parties.** The recovery key's holder; `TimelockedP256RecoveryValidator`;
the account; time.

**Messages.** A start, signed by the recovery key; after the delay and
within the window, one operation that makes the validator the root; there
is no call that cancels a start alone, by design `[V
TimelockedP256RecoveryValidator.sol]`; the owner's answer to a start it did
not make is to move the account's root and recovery (`RESILIENCE.md`,
`RECOVERY_DRILL.md`).

**What can go wrong.** A thief with the recovery key starts and waits; the
owner does not see the start; the delay chosen is outside the bounds; a
start is used after the window; the takeover names another validator.

**What holds today.** The delay's bounds at install, the start, the
takeover after the delay and to itself alone are proved for every input
(`TimelockProof.t.sol`); a start is shown by `health` `[V recovery.rs:
health_text]`; the drill exercises the
failure modes `[V RECOVERY_DRILL.md §4]`.

**Where it is written.** `RESILIENCE.md` §3.2, `RECOVERY_DRILL.md`, the
contract's own comments.

**Finds outside the method.** None.

**Properties to state.** The validator becomes the root only after the
delay, within the window, and only itself. Between a start and the
takeover the owner's key can move the account's root, and the start is
then void. These hold over time, which a single-function proof takes as
an input and a protocol description must take as a party.

### P9. The lifecycle across deployments

**Parties.** The owner; the tool; the phone; the deployments record in its
three copies; every account and permission on the chain; the modules,
current and superseded.

**Messages.** A redeploy publishes new modules and names the old ones
`<name>V<n>`; each owner moves each account's root, recovery key and
permissions, one signed operation each (`REDEPLOY.md`, "After: the owner's
steps"); a superseded recovery validator keeps its grant of
`changeRootValidator` until the owner takes the key off it
(`owner remove-recovery --earlier`) `[V REDEPLOY.md, recovery.rs]`;
nothing on the chain is removed by a redeploy `[V REDEPLOY.md, "What
stays"]`.

**What can go wrong.** An account is left on an old module with a valid
key while the tool's notion of "current" comes from the file (#812: a
recovery key on an earlier validator was, to the tool, no key at all); two
validators with different keys are both installed and a read decides which
is meant (#816); the tool's and the phone's copies of the record differ;
a module superseded for the wrong reason keeps working for the accounts
still on it; a move is half done.

**What holds today.** The tool knows the superseded instances and what each
could do in the wrong hands (`superseded` in `agent.rs`, the list of what
each could do in `chain.rs`); `health` and
`owner status` name a recovery that runs from an earlier validator;
`owner recover` finds a key on an earlier one (#814); the phone reads a
mandate only on the current policy and refuses an install on a superseded
one outside expert mode `[V review.rs: module_known]`; the phone reads
rotations of the same kind as moves. The record's three copies are kept
in step by the release procedure, not by code.

**Where it is written.** `REDEPLOY.md`, as a procedure with the owner's
steps, and `DEPLOYMENTS.md` as the record. Not as a state machine of the
account across deployments.

**Finds outside the method.** #812; #816 (the state that made it
reachable).

**Properties to state.** At every point, the set of keys that can take
over an account is the set the owner is shown (#832 is the gap in `health`
today). A superseded validator holds no key of an account after the owner
moved it, and before the move the tool treats it as current for that
account. The tool and the phone agree on which instance of each module is
current for a chain, or refuse. A move is either complete or not started,
as the chain sees it.

### P10. The agent framework and the tool

**Parties.** The model and its tool client; the MCP server; the tool; the
chain.

**Messages.** Tool calls with arguments; the server's refusals under its
ceilings (`--max-wei`, `--max-payment`) and the tool's refusals before the chip
signs; the chain's refusals at validation `[V MCP_SERVER.md]`.

**What can go wrong.** The model asks for what the mandate forbids, or is
steered to; the server's ceilings are set above the mandate; the refusal's
text is taken as the rule when the chain's rule is stricter, or looser.

**What holds today.** The chain decides; the server's and the tool's
refusals are a bound below the mandate and hold only the honest tool `[V
X402_CHANNELS.md, ARCHITECTURE.md]`. `tests/mcp_ceilings.rs` holds the
server's ceilings.

**Where it is written.** `MCP_SERVER.md`, `FAQ.md` ("My agent's
computer was hacked. What can the attacker actually do?").

**Finds outside the method.** None.

**Properties to state.** No request through the server does what the
mandate forbids (a consequence of P4 and P5, to be stated as such). What
the server refuses is a subset of what the chain would refuse, or the
refusal says which side's rule it is.

### P11. The identity registries

**Parties.** The account; the ERC-8004 registries (a third party's
contracts); a counterparty that reads them; the tool's state file.

**Messages.** Register, set the URI, give feedback, each an operation of
the account; the counterparty reads the record and the registration file
`[V ERC8004.md]`.

**What can go wrong.** A registration read as failed when it succeeded
mints a second agent (#783); the URI points at a file that no longer
matches the mandate; the registry's owner changes its rules.

**What holds today.** #783's fixes for the reads after inclusion; the
pages say who can change what in a registry `[V ERC8004.md, "What the
registry holds, and who can change it"]`.

**Where it is written.** `ERC8004.md`.

**Finds outside the method.** #783.

**Properties to state.** One registration per account, across retries and
nodes. The record names the account and the file names the mandate in
force.

### P12. A run cut short: the tool, its files and the chain

**Parties.** The tool; its state file and the files it writes on record;
a node, possibly late; the chain.

**Messages.** A command's steps in order: keep a record, send an
operation, wait for its inclusion, read what the chain now holds, write
the result; on the next run, read the state file and the chain and
reconcile them.

**What can go wrong.** The command stops between two steps (a crash, a
timeout, a closed terminal); the node asked after inclusion has not seen
the block another had; the next run takes a half-written record as none,
or as done.

**What holds today.** #783's fixes: the reads after inclusion are ordered
and a step that succeeded is not reported as failed; #799: a deposit kept
without its transaction is charged once; the receipt asked again of a node
that has it (P1). Each was written for one command after a find.

**Where it is written.** Nowhere as one exchange; the commands' pages say
what each writes.

**Finds outside the method.** #783; #798 (fixed by #799). The first
reading of this page on the colleague's side put both here, and the first
draft of this page had no row for them.

**Properties to state.** A command stopped after any request and run
again reaches the state an uninterrupted run reaches, with nothing signed
or charged twice. The check that needs no author: stop the command after
each request, run it again, compare.

### P13. From the source to what a user runs

**Parties.** The repository; the compiler; CI; the deployer; the
deployments record; the registries (crates.io, the MCP registry, the
skills repository); the bundle and its attestation; the phone apps and
their stores; the phone's build.

**Messages.** A tag; a build; a deploy and its record; a publication to a
registry; an attestation of the bundle; an app's signing certificate; the
user's download and check.

**What can go wrong.** A party lies at each step: a build from another
source, a record naming another address, a registry serving another
package, an app signed by another certificate.

**What holds today.** `scripts/source-record.sh` and the deployed-code
check (`scripts/deployed-code.py`) hold the chain's code to the source;
the bundle's build-provenance attestation, signed through Sigstore and
verified as a user does before it is attached `[V RELEASES.md]`; the
Android attestation names our signing certificate `[V
MOBILE_OWNER_DESIGN.md, T6]`; release signing on Windows is not in place
`[V RELEASES.md]`. Parts, and nothing describes them as one protocol.

**Where it is written.** `RELEASES.md`, `DEPLOYMENTS.md`,
`MOBILE_OWNER_DESIGN.md` §5.

**Finds outside the method.** None.

**Properties to state.** What a user runs, on each platform, is built
from the commit the tag names, and the addresses it carries are the ones
the record of that commit names; where a step cannot be checked by the
user, the page says so.

### P14. A signature given off the chain and used on it later

**Parties.** The agent's key; the policy (`checkSignaturePolicy`,
`x402Authorize`, `orderRegister`) `[V AgentPolicy.sol]`; the venue that
presents the signature (a settlement, a facilitator, a seller); time (the
order's or authorization's validity); the chain.

**Messages.** The agent registers an order or an authorization through
the policy, which judges, charges and records it; the agent signs; the
venue presents the signature later; the account answers `isValidSignature`
for what was registered and nothing else.

**What can go wrong.** A signature honoured for something not registered;
honoured twice; honoured after its time; presented by another than the
venue it names; a general ERC-1271 that answers for any digest.

**What holds today.** The agent has no general ERC-1271 by design `[V
ERC1271.md, "Why the agent has no general ERC-1271"]`; each kind of
off-chain signature has its registration and its check; proofs of the
decoders' shapes and of the voucher (`VoucherProof.t.sol`).

**Where it is written.** `ERC1271.md`, as a page per kind; not as one
description of who may present what, when, and how often.

**Finds outside the method.** None.

**Properties to state.** A signature of the account is honoured only for
what was registered under the mandate in force, by the venue the record
names, within its time, and as many times as the record allows.

### P15. Text from a counterparty that reaches a reader

**Parties.** A seller, a token, a venue or a node as the source of text;
the tool; the phone; the agent's model.

**Messages.** A seller's answer, a token's name, a revert's words, a
node's error, shown to the owner on the phone or in the terminal, or
handed to the model as a tool's result.

**What can go wrong.** The text steers a reader: a name that looks like
another, bidirectional controls, a refusal's words taken as the rule, a
seller's answer that tells the model what to do next.

**What holds today.** The phone shows labels in printable ASCII only,
with no homoglyphs or bidirectional controls, and addresses in full `[V
review.rs, MOBILE_OWNER_DESIGN.md T16]`; the MCP server hands a command's
refusal to the model "word for word" `[V MCP_SERVER.md]`, which is the
exposure as much as the rule.

**Where it is written.** `MOBILE_OWNER_DESIGN.md` §6 for the phone; not
for the tool or the server.

**Finds outside the method.** None.

**Properties to state.** Text from a counterparty is marked as such
wherever it is shown and never decides a step of the tool by itself.

### P16. One address on several chains

**Parties.** The owner; the tool; the phone; each chain's deployments
record and its instances; each chain's state of the same account.

**Messages.** A command names a chain through its config; the phone pins
the chain, the EntryPoint and the account to an enrollment; each chain's
mandates and module instances differ while the address does not.

**What can go wrong.** A fact of one chain read as the other's; a mandate
rotated on one chain and believed rotated on both; a record of one chain
applied to another.

**What holds today.** The chain is inside `userOpHash` and the phone pins
it `[V MOBILE_OWNER_DESIGN.md, T12]`; the deployments record is per chain;
the tool's config names one chain.

**Where it is written.** `DEPLOYMENTS.md`, `AGENT_CONFIG.md`.

**Finds outside the method.** None.

**Properties to state.** Every decision about an account is made for one
chain, from that chain's state, and what is shown says which chain.

## 4. Where the light is, and where it is not

| Protocol | Written as an exchange | Held by the chain | Proved | Tested across parties | Finds outside the method |
|---|---|---|---|---|---|
| P1 the tool and a node | no | where the chain decides | no | `anvil_cli.rs`, the chain tests | #816, #783, #799 |
| P2 the host and the chip | no | the digest, through P1 | no | the backend tests | none |
| P3 the phone and the tool | `MOBILE_OWNER_DESIGN.md` §3 to §7, §10 | the signature | no (#795 proposed) | the review's fuzzing, `owner_app.rs` | none |
| P4 Kernel, validators, policy | the policy's part, as a diagram | yes | per validator; not over the routing | the contract tests | #816, RA-02, RA-04, RA-05 |
| P5 policy, judge, venue | per venue page | yes, under the venue's code | the budget and the decoders' shapes | the venue tests against the venues' code | RA-02, RA-04, RA-05 |
| P6 the x402 channel | `X402_CHANNELS.md`, the table | the cover and the limits | the decoder's shape | the channel tests | #799 |
| P7 bundler, EntryPoint, paymaster | no | the paymaster's terms | the paymaster | no | none |
| P8 recovery with a delay | the contract's comments, `RECOVERY_DRILL.md` | yes | yes, over one operation | the drill | none |
| P9 the lifecycle | as a procedure | no: it is the owner's steps | no | `the_recovery_key_moves_to_a_redeployed_validator` and a few | #812, #816 |
| P10 the framework and the tool | `MCP_SERVER.md` | by P4 and P5 | no | `mcp_ceilings.rs` | none |
| P11 the identity registries | `ERC8004.md` | the registry's rules | no | the identity tests | #783 |
| P12 a run cut short | no | no: the tool's own files | no | one case each, after a find | #783, #798 |
| P13 from the source to what a user runs | `RELEASES.md`, in parts | no | no | the deployed-code check, the attestation | none |
| P14 a signature used on the chain later | `ERC1271.md`, per kind | yes | the decoders' shapes, the voucher | the venue tests | none |
| P15 text from a counterparty | the phone's §6 | no | no | the phone's review | none |
| P16 one address on several chains | no | the hash | no | no | none |

The light falls on P4, P5, P6, P8 and P14: what the chain holds is proved
or fuzzed per function, and the pages say what is held where. The dark is
P1, P9 and P12: every find outside the method but the reading's RA-02 to
RA-05 sits in one of the three, all three have a party that answers
differently over time (a node between reads, the record across
deployments, a file across a crash), and none is written as an exchange
anywhere. All four finds are in the tool, and every proof in the tree is
of a contract: the light is on the chain and the dark is the client. P3
is written but not held against the code beyond tests; P2, P7 and P13
rest on third parties and are described as trust, in parts.

## 5. What a description of one protocol contains

For each protocol taken up after this inventory, one page or one model,
with:

1. the parties, and what each holds at the start;
2. the messages, with their fields, in order;
3. for each party, what it can do wrong: lie, answer stale, answer
   differently twice, crash between two steps, be replaced by a newer
   instance while the older works;
4. the properties: what never happens (safety), and what the owner can
   always do (the account can be recovered, a mandate revoked);
5. for each property, which side holds it and how: the chain's code and
   its proof, the tool's code and its test, the phone's code, or an
   assumption about a third party with its code hash beside it;
6. the language the description is written in and the tool that checks
   it, chosen in #834, so that the code follows the description and not
   the other way round;
7. the check that runs against it, without which the description is
   prose that follows the code: a model's histories replayed on the
   contract, a matrix the local-chain suite runs (two generations of
   modules deployed, every owner command against an account in each
   mix), a command's reads answered differently one at a time, a command
   stopped after each request and run again, a decoder held to the
   venue's own interface, a review that never reads the same for two
   operations with different effects.

A description is also a lamp: it shows what its author thought of. Beside
the descriptions stay the checks that need no author, which are the ones
above that change answers, cut runs short, break rules on purpose and
deploy two generations, and a reading of the whole tree by someone who
did not write it. For the code that exists the first descriptions are
written from the code, since there is no other way; the rule that the
code follows the description starts with the next change, whose pull
request changes the description first.

## 6. A find outside the method

When a defect is found by a reading, a redeploy, or the auditing side's
pass rather than by a test, a proof or a rule, its issue gets a paragraph
that answers three questions: which protocol of this page it sits in (or
that it sits in none, which adds an entry here); why that protocol had no
description, or why the description did not state the property; and what
the description would have said. The answers feed this page and the
register of invariants that follows it.

For the four finds to date: #816 and #812 sit in P9 with #816's chain half
in P4; #783 in P12 and P11; #798 in P12 and P6. None of the four protocols
had a description; P4 had proofs per validator, none over the routing. Why
the lifecycle had none is plain: a redeploy was written as the deployer's
procedure, and the state it leaves every account in was nobody's page.
