# Architecture: hardware-held P-256 keys + ERC-4337 smart accounts

One operation followed step by step, from the chip to the chain, with the
bytes of a real run: [`WALKTHROUGH.md`](WALKTHROUGH.md).

## Why the project pivoted

TPM 2.0, Apple Secure Enclave, Windows Platform Crypto Provider and WebAuthn
passkeys all expose hardware-protected ECDSA keys on **NIST P-256
(secp256r1)**. None of them support secp256k1, and an Ethereum EOA is
secp256k1 + `ecrecover`. There is no recovery id `v` for a P-256 signature,
so a hardware key can never own an EOA. The original prototype hit exactly
this wall (`git log`: `f6e2874 "my laptop don't have a secp256k1 in TPM
2.0"`; `legacy/src/sign.py: compute_eth_v` tried secp256k1 recovery over a
P-256 signature).

So we stop trying to make the chip own an EOA. **The chip stays a P-256
signer; the account becomes a smart account** whose `validateUserOp` verifies
P-256 against the enrolled `(Qx, Qy)`. The bundler signs the outer transaction
with its own secp256k1 key — the chip never touches that curve.

What made this viable now: the RIP-7212 precompile brings on-chain P-256
verification from ~300k gas (pure Solidity) to 3,450 (6,900 at
EIP-7951's price). It is live on Base,
Optimism and other OP-Stack chains, Polygon, zkSync, Scroll and Linea, and
reaches mainnet via EIP-7951 (Osaka).

Reference design: Y. Madhwal, *Integrating Secure Elements with Account
Abstraction for Autonomous IoT Blockchain Agents* (Skoltech research seminar,
October 2026). It uses an ATECC608A on a Raspberry Pi with a P256 smart
account, a whitelist paymaster and a telemetry logger. We generalize it in two
directions: the secure element is the TPM / Secure Enclave already present in
general-purpose machines, and the "device" is an AI agent.

## Goals

- The agent's signing key never exists as a file. It is generated inside the
  hardware and never exported. A TPM key is persisted at a handle inside the
  chip; the only key blobs on disk are the Secure Enclave's per-label files,
  wrapped by the enclave and useless outside it (the `key.priv` blobs were
  the legacy prototype's).
- No third party holds signing authority. The sole on-chain owner of the
  account is the owner's public key — a hardware key, or, for the owner and
  the recovery key only, an encrypted key file on removable media
  (`docs/KEY_POLICY.md`). No MPC, no custodial gateway. The
  bundler and paymaster are untrusted infrastructure: they can delay or drop
  a request, they cannot forge one or move funds. A bundler does propose the
  gas figures the hardware signs, and is paid from them; the CLI takes them
  only up to twice its own estimate and twice the node's `maxFeePerGas`, and
  refuses anything beyond before signing ([#148](https://github.com/postcryptum-research/agent-keys/issues/148)).
- Cross-platform. One account, one trait, one backend per platform.

## Threat model for an agent

Hardware custody is not trusted intent. The chip signs any 32-byte digest the
host presents, so a compromised or misbehaving agent process can ask it to
sign a malicious operation and the chip will comply. For a sensor that means a
forged reading; for an agent with funds it means a drained account.

Therefore the **smart account's policy is the containment boundary**:

| Control | Enforced by | Protects against |
|---|---|---|
| Key cannot be copied or extracted | TPM / Secure Enclave | key theft, impersonating the agent from another machine |
| Per-operation value cap, a budget per permission for each period and a total over its life (time-windowed permissions make a schedule) | account policy module | a compromised host draining the account |
| Target contract / selector allow-list | account policy module | the agent acting outside its mandate |
| Session keys with TTL and budget | Kernel permission (`P256Signer` + `AgentPolicy`) | the agent holding root authority at all times |
| Rotation / revocation under a separate factor | account root path | losing control when a host is retired or breached |

Chip and policy answer different questions. The chip guarantees nobody else
can be this agent. The policy guarantees that even this agent, compromised,
cannot exceed what it was allowed to do. Together they provide what MPC
providers sell as a service, without the provider.

### The policy is the attack surface

The account's funds are protected by nothing but the policy: the validators
on chain and the mandate's rules. So the policy's own soundness is what an
attacker tests, and a rule that is unsound protects nothing, however well the
chip holds the key. A policy is sound when it has five properties; the one
test that covers them is: *state the policy, then exhibit the operation that
satisfies it and drains the account*. Where such an operation exists, the
policy is vacuous, incomplete, inconsistent or unenforced on that path. This
is how the five stand for agent-keys, with the mechanism each rests on, what
is still not met in full, and what closed the rest. What a sound policy
keeps is this claim: *nothing leaves the account but to a destination the
owner's key named, and no more than the owner's limits.* Whoever holds the
agent's machine can still spend within those limits to those destinations,
for answers worth nothing; the claim is about where value can go and how
much, not that the agent's machine is trusted.

1. **Non-vacuity: no rule permits effectively any spend to any address.**
   Native value and calls go to the `(target, selector)` allow-list only, the
   zero selector standing for a plain transfer; a target is a listed address,
   never "any" `[V AgentPolicy.sol, PolicyRules.targetAllowed]`. A token with
   a payee list pays listed addresses only, by `transfer`, `transferFrom` and
   a registered x402 authorization alike `[V PolicyRecords.sol, `registerX402`,
   the `payeesOnly` check]`. A new mandate cannot say "pay anyone", as it
   cannot say "call anyone" ([#514](https://github.com/postcryptum-research/agent-keys/issues/514)):
   a token's `payees` are a list or `"none"`, paid to nobody
   ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#who-a-token-may-be-paid-to)). The
   CLI refuses `"anyone"` and a token without `payees` at every install and
   rotation, and `"none"` beside a transfer of the token or x402 in it; the
   owner's phone refuses an install with a token without a list beside
   either `[V anvil_cli: agent_lifecycle,
   a_token_paid_to_nobody_is_moved_by_no_call_of_the_agents;
   mobile/owner-core/tests/payees.rs]`. The two uses the open form had keep
   their place: a venue's token is `"none"`, the venue-only install of
   before; an x402 seller comes from the server's 402 answer, so the owner
   approves each by a reviewed rotation, `permission rotate --add-payee`,
   which `x402 fetch` and `pay_x402` name, with the seller's address, for
   an option they pass over `[V x402_pays_the_option_chosen_with_the_request_asked]`.
   `x402 quote` reads a seller's price and that command without paying,
   and one rotation takes several sellers, so the owner's step is one
   approval for a list of them `[V
   x402_quote_asks_a_price_and_pays_nothing_and_one_rotation_adds_several_sellers]`.
   The destination is chosen by the owner's key, never by the agent's
   machine; the cost is an owner's step before a new seller's first
   payment. The policy holds the grammar too: its install refuses a token
   without a list beside a `transfer` or `transferFrom` of it or x402 in
   it, in every form, so a hand-built mandate cannot say it either `[V
   PolicyInstall.sol, onInstall; test_payees_anOpenListIsRefusedAtInstall]`.
   **Not fully met:** a mandate installed open on an instance from before
   that rule keeps working until it is rotated, bounded by `maxPerOp`, the
   budget and the total, and ends with a revoke. `permission show` names
   such a token as `OPEN` with the two ways to close it, `permission review
   --close-payees` and `--add-payee` `[V
   a_review_narrows_a_mandate_to_what_the_agent_did]`. An ERC-6909 id is
   paid to a list or to nobody as a token is, its list kept under its
   `idAsset`, and install refuses an id without one beside its contract's
   `transfer` or `transferFrom` `[V test_ids_anOpenIdIsRefusedAtInstall;
   mobile/owner-core/tests/id_payees.rs]`; an id installed open on an
   earlier instance is named `OPEN` by `permission show` until it is
   rotated `[V an_id_is_paid_to_a_list_or_to_nobody]`.
2. **Completeness: every spend path runs through the policy.** The paths an
   account's value can leave by, and where each is held: a native transfer or
   a call, by the allow-list, the value cap and the budget; an ERC-20 or
   ERC-6909 transfer, by the token's limits and its payee list; the agent's
   own `approve`, `increaseAllowance` and Permit2, refused, since an
   allowance would let a spender move the token wherever it likes; an order
   at a venue, by the venue's decoder and the charge of what it sells to the
   token's limits; an x402 payment, by registration against the token's
   budget and payee list, the one ERC-1271 answer the account gives for the
   agent's key; any other off-chain signature (permits, orders, logins),
   refused ([`ERC1271.md`](ERC1271.md)); the gas of an operation the account
   pays for itself, counted against the native budget at the operation's own
   price per gas, at most the mandate's ceiling on that price. Gas through a
   paymaster: the mandate names the paymasters it accepts, and an
   operation through any other is refused; for a sponsor nothing is charged,
   and one that bills a token is charged, to that token's cap, budget and total,
   the most the operation can cost (its five gas limits at its own price,
   held to the ceiling) at the mandate's price per native coin `[V
   AgentPolicy.sol, _billedByAPaymaster and _pastTheCeiling;
   test_paymaster_aTokenPaymastersBillIsChargedToItsToken]`
   ([#514](https://github.com/postcryptum-research/agent-keys/issues/514);
   [`AGENT_CONFIG.md`](AGENT_CONFIG.md#the-gas-a-ceiling-on-its-price)).
   What a token paymaster takes is its own code's reckoning, which
   validation cannot read (ERC-7562 keeps its storage and its price oracle
   out of the account's validation), and it can take with no operation at
   all, by the token's `transferFrom`. So the charge bounds what the agent
   spends on gas, and the account's allowance to the paymaster bounds what
   the paymaster takes, as at a venue. That allowance follows the mandate
   ([#561](https://github.com/postcryptum-research/agent-keys/issues/561)):
   the CLI gives one budget of the billed token with it, takes it back with
   it, and leaves a sponsor none; the phone refuses a mandate that comes
   with a larger one, with one of another token, or with any to a sponsor
   `[V test_paymaster_theAllowanceBoundsWhatItTakesNotTheCharge;
   test_paymaster_aSponsorTakesWhatAnAllowanceLetsIt; anvil_cli:
   a_paymasters_allowance_comes_and_goes_with_its_mandate;
   mobile/owner-core/tests/paymasters.rs]`. A paymaster is named by the
   owner's key, as a venue is.
   A total over the
   mandate's life bounds the native budget, each token and each id across
   every period ([`AGENT_CONFIG.md`](AGENT_CONFIG.md#a-total-over-the-mandates-life)),
   and a venue's charge and an x402 payment are charged to the token they
   spend, so the total covers them. An unlisted path is a silent hole:
   `scripts/erc7562/` holds the validation's reads, and the review of a
   mandate on the phone reads every rule from the install data, not from the
   config ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)).
3. **Consistency: two rules together permit no more than either, and a
   change of mandate cannot loosen it silently.** Two permissions of one
   account are two mandates, and their budgets add: the design uses that on
   purpose (one mandate for payments with payee lists, one for a venue with
   `"none"` and no transfer of the token on its allow-list), and
   the owner's phone refuses a mandate where a venue charges a token whose
   payees are a list, so that the two rules cannot be mixed in one
   ([`AGENT_CONFIG.md`](AGENT_CONFIG.md)). Across a renewal the agent can
   spend one period's budget just before it and the next one's just after,
   twice a budget in a short time, which the phone states. A rotation
   carries what was spent, so that a new mandate does not refill a budget
   within its period, and carries a total across a change of period
   (#287, #487). On a rotation the phone's review compares the new mandate
   with the one it replaces, from the phone's own record of what it signed
   and nothing from the laptop, and names each term that loosens in a row
   that asks the second confirmation, another agent key, another
   installation than the one carried and a dropped carry among them
   ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md#63-decoding-the-calldata),
   `mobile/owner-core/tests/rotation.rs`). The CLI prints the same section
   before the QR, compared with the mandate as the chain holds it. An owner
   key on a chip has no screen and gets no comparison.
4. **Enforceability: enforced on chain, on every operation, fail-closed.**
   The policy runs in the EntryPoint's validation of every operation of the
   agent's key, reads the account's own storage only and no clock but the
   block's (ERC-7562, [storage](#storage-and-what-validation-may-read)), and
   refuses on any doubt: a malformed install reverts with `InvalidConfig`, a
   call it cannot judge is refused, a judge or a decoder is pinned by its
   code hash. Nothing of it runs on the agent's machine, so nothing of it is
   reached by whoever holds that machine ([`FAQ.md`](FAQ.md#my-agents-computer-was-hacked-what-can-the-attacker-actually-do)).
5. **Authority: only the account's own keys change who signs and what the
   mandate allows.** `P256Validator` has no owner and no admin function; a
   mandate is installed, rotated or revoked by a root operation the owner
   key signs, after the phone's review of the install data; the recovery key
   is granted one selector, `changeRootValidator`, and signs no message
   (`P256RecoveryValidator.sol`); on `TimelockedP256RecoveryValidator.sol` it
   has to announce the takeover on chain and wait the delay the owner chose
   ([`RESILIENCE.md`](RESILIENCE.md) §3.4). No backend, no admin key, no pause of ours
   stands above the account: an installed mandate holds whatever happens to
   this project. This is the property the design rests on, and it is met.

The table above says what each control protects against; this list says
whether the controls, together, leave an operation that passes them and
drains the account. For a mandate installed on a policy with the rules of
#514 (the test networks' current instance and those of 2026-12-24 and
2026-12-22 before it, [`DEPLOYMENTS.md`](DEPLOYMENTS.md)), none is known: a token and a token id
are paid to a list or to nobody, gas is held to the mandate's ceiling, and
a paymaster is one the owner named, whose bill in a token is charged to
that token's limits at the owner's price. What stands beside the policy
there is the account's allowances: a venue's spender or a token paymaster
that turns on the account can take the one budget of its token the owner
gave it, whatever the policy counted, once, until the owner gives it again;
an allowance the owner gives by hand is bounded by what the owner gave. On the instances deployed before those
rules, gas billed by a token paymaster at a price and to a beneficiary of
the attacker's choosing is bounded by that allowance alone, and a mandate
installed open adds a second path until it is rotated: a transfer of a
token whose payees were `"anyone"`, to an address of the attacker's
choosing, for `maxPerOp` at a time, until the budget, the total or the
owner's revoke stops it; `permission show` names it. Enforceability and
authority hold as stated; non-vacuity and completeness hold for mandates on
a policy with the rules of #514, and consistency since the owner's review
names what a rotation loosens, from the phone's own record (#559, #562; the
eighth audit's four findings on that review, AK8-01, AK8-03, AK8-04 and
AK8-09, fixed in #569 and #570).

## System

```
 host (Linux / macOS / Windows)                  chain (Base Sepolia → L2s)
 ┌────────────────────────────────┐              ┌───────────────────────────────┐
 │ agent (LLM or workflow)        │              │ EntryPoint (ERC-4337)         │
 │   │ intent → UserOperation     │   bundler    │   │                           │
 │   ▼                            │ ───────────▶ │   ▼ validateUserOp            │
 │ agent-signer (Rust)            │              │ P256 smart account            │
 │   │ userOpHash                 │              │   • P256 validator (RIP-7212) │
 │   ▼                            │              │   • policy / session keys     │
 │ HardwareSigner trait           │              │   ▼ execute                   │
 │   ├ tpm            (Linux)     │              │ target contract               │
 │   ├ secure-enclave (macOS)     │              │                               │
 │   ├ windows-tpm    (Windows)   │              │ Paymaster (sponsors gas)      │
 │   └ software       (dev/CI)    │              └───────────────────────────────┘
 └────────────────────────────────┘
```

The diagram shows the first backends; the table below lists them all. The
device need not hold the native token: a paymaster sponsors eligible
operations, following the reference design. An account may also pay its own
gas (`account fund`); the policy then counts each operation's maximum gas
cost against the budget.

## The policy on chain, in parts

`AgentPolicy` grew past what one contract may hold (24,576 bytes; #224),
so it was divided (#251), step by step, each step measured. The goal:
one policy at one address for good, and every part that may change, or be
switched off, outside it. This section describes the division as it
stands in the source, which is what the test networks run: the instance
they have now was deployed on 2027-01-01 from
commit `3b9ce1a843149b4bc276110018a649c45d702728`
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The first instance of the division, of
2026-11-28, had the install alone in a part of its own, created by the
policy's constructor. The one of 2026-12-22 went two steps further, and the
current one keeps them: the
policy's views, and `setGuardian` and `pause`, are reached through its
fallback in fixed parts, and the registration of an x402 authorization and
of a venue's order runs in a fixed `PolicyRecords`, which validation reaches
by DELEGATECALL, and so does the reclaim of an authorization, through the
fallback. Each part is deployed on its own, before the policy. Contract by
contract: [`CONTRACTS.md`](CONTRACTS.md).

### The parts and who calls them

```mermaid
flowchart LR
    EP["EntryPoint v0.7"] -->|"validateUserOp"| K["Kernel v3.3 account"]
    K -->|"checkUserOpPolicy<br/>checkSignaturePolicy<br/>(validation)"| AP["AgentPolicy<br/>the fixed address"]
    K -->|"onInstall / onUninstall<br/>(the owner's operation)"| AP
    AP -->|"DELEGATECALL<br/>onInstall; setGuardian, pause<br/>through the fallback"| PI["PolicyInstall<br/>deployed on its own"]
    AP -->|"fallback, DELEGATECALL<br/>the views"| PV["PolicyViews<br/>deployed on its own"]
    AP -->|"DELEGATECALL, in validation<br/>registerX402, registerOrder;<br/>x402Reclaim, venueReclaim<br/>through the fallback"| PR["PolicyRecords<br/>deployed on its own"]
    AP -. "STATICCALL read()<br/>the pin of the mandate" .-> SJ["shape judges<br/>SafeShapes"]
    PR -. "STATICCALL judge(), and refund()<br/>outside validation<br/>the pin of the mandate" .-> VD["venue decoders<br/>CoW, 1inch, SwapRouter02,<br/>Seaport, call rules, Gateway,<br/>job escrow"]
    PI -. "shapes(), at install" .-> SJ
    AP --- ST[("PolicyStorage<br/>one layout")]
    PI --- ST
    PV --- ST
    PR --- ST
    G["the mandate's guardian<br/>named by the owner"] -->|"pause(account, id, module)"| AP
    R["a reader: eth_call, a contract's<br/>static call, a successor's carry"] -->|"configs, tokenLimit, …"| AP
```

| Part | What it is | Called | Changes how |
|---|---|---|---|
| `AgentPolicy` | the policy Kernel knows: validation, the ERC-1271 answer, the ERC-20 and ERC-6909 rules, the native budget, periods, the per-operation sums, the leg a venue's decoder admits; the records of x402 and orders as events; a fallback whose table, in its code, sends each of its other functions to the part that holds it | by the account; anyone, for a view | a new policy at a new address, which every owner rotates to; the part kept small and stable for that reason |
| `PolicyInstall` | the install of a mandate: its forms, the judges' pins, the allow-list and its kinds, the limits; naming a guardian and pausing a module | by `AgentPolicy`, by DELEGATECALL, in the owner's or the guardian's call | deployed on its own, before the policy, whose constructor holds it to the code hash the deployment pins: a new one means a new policy |
| `PolicyViews` | the twenty-five views of a mandate: its limits and counters, allow-list, payee lists, venues, registrations, guardian and pauses, and what an ended installation spent, who its guardian was and what it had paused | by `AgentPolicy`'s fallback, by DELEGATECALL, for anyone who asks the policy; never in validation | as `PolicyInstall` |
| `PolicyRecords` | the registration of an x402 authorization and of a venue's order or call, each judged like a transfer of its token and charged to its cap per operation, budget and total, its digest recorded for the ERC-1271 answer; the reclaim of an authorization that expired unused; a refund asked of a venue, measured and given back to the budget | by `AgentPolicy`, by DELEGATECALL: in validation, for a leg that calls `x402Authorize` or `orderRegister`; through the fallback, for `x402Reclaim` and `venueReclaim` | as `PolicyInstall` |
| `PolicyStorage`, `PolicyRules`, `PolicyLedger` | one storage layout, the keys and rules the above apply, and the per-operation sums, notes and charges validation and the records share; libraries and an abstract contract, compiled into each | — | with them |
| `IAgentPolicy` | the whole interface at the policy's address, its own functions and the parts' (interface) | by whoever binds to the policy: the tests, a successor's carry | with them |
| shape judges (`IShapeJudge`; `SafeShapes`) | where the calls inside a wallet transaction or a batch lie | by `AgentPolicy`, static call, in validation | a new judge is a new contract; a mandate pins it; the policy does not change |
| venue decoders (`IVenueDecoder`) | what an order or a call at a venue costs and its digest | by `AgentPolicy`, static call, in validation | the same |

No part is reached through an address in storage that someone could
change: the policy's own parts are fixed in its code, each held at its
construction to the code hash the deployment pins, and every judge is
pinned by the owner in the mandate, by address and code hash. The fallback's
table is code too: two selectors to `PolicyInstall`, the two reclaims to
`PolicyRecords`, the twenty-five views to `PolicyViews`, any other a revert,
and no entry point of validation or of install among them: `PolicyRecords`'
two registrations run only from the policy's own validation. Validation
never reaches the fallback, and of the parts it runs `PolicyRecords` alone,
by DELEGATECALL, for a leg that registers an x402 authorization or an
order: on the policy's storage and transient storage, with the account as
the caller, so that a registration is charged with the operation's
transfers, ids and paymaster bill against one cap per operation, one budget
and one total, as when its code was the policy's own [V
`testFuzz_parts_validationReachesTheRecordsOnly`, `PolicyFuzzRecords`,
`PolicyFuzzTotalsRecords` and `TradingFuzzRecords` against the build of
#534; the CLI's local-chain tests traced and gated by
`scripts/erc7562/check-run.mjs --gate`, 2026-12-20, traces 16 and 17 of
[`scripts/erc7562`](../scripts/erc7562/README.md)]. The other place a
part's code runs in a bundle's validation is an install in Kernel's enable
mode, as before: `PolicyInstall` for the install, and, where the new
installation carries counts over, the predecessor's views, asked by
STATICCALL, through its fallback when the predecessor is of this shape
(trace 11).

### Validation of one operation

```mermaid
sequenceDiagram
    participant EP as EntryPoint
    participant K as Kernel
    participant AP as AgentPolicy
    participant J as the mandate's shape judge
    participant PR as PolicyRecords
    EP->>K: validateUserOp(op)
    K->>AP: checkUserOpPolicy(id, op)
    AP->>AP: installed, the window, the period, who pays gas
    loop each call of the account's batch
        AP->>AP: the call's allow-list entry: its kind
        alt kind 1: a plain call
            AP->>AP: the target's rules: ERC-20 or ERC-6909 limits, payees
        else kind 2: a wallet transaction, only right after its guard
            AP->>J: read(execTransaction, data)
            J-->>AP: the inner call, as positions in the calldata
            AP->>AP: the inner call judged as the wallet makes it
            opt a DELEGATECALL into a batch of kind 3
                AP->>J: read(multiSend, inner data)
                J-->>AP: the legs
                AP->>AP: each leg judged, as the wallet makes it
            end
        else a call of the policy's x402Authorize or orderRegister
            AP->>PR: DELEGATECALL registerX402 or registerOrder
            PR->>PR: a venue's decoder asked by STATICCALL (an order)
            PR-->>AP: judged like a transfer, charged and recorded in AgentPolicy's storage
        else kind 3 alone, or not on the list
            AP->>AP: refused
        end
    end
    AP->>AP: the native budget, no allowance left open
    AP-->>K: the window, or a failure
```

A judge answers positions, and the policy slices its own calldata at
them, only within it, and judges what it slices. The judge also names each
call's target, value and kind (a call or a DELEGATECALL), and those the
policy takes from it as they are: what the policy judges is what the wallet
runs as far as the judge reads the wallet honestly. That trust is part of
the mandate, which is why the owner pins the judge by address and code
hash, and why `SafeShapes` is held to the Safe's own decoding by tests. A
judge reads no storage. One that reverts makes the operation's validation
revert, a refusal for the mandate that pinned it and no other. A wallet
transaction is paired with the Safe's nonce guard (`SafeNonceAssert`); a
judge for another kind of wallet would need a guard of its own, which is
not built.

### Install of a mandate

```mermaid
sequenceDiagram
    participant O as the owner: phone or owner key
    participant K as Kernel
    participant AP as AgentPolicy
    participant PI as PolicyInstall
    participant J as each pinned shape judge
    O->>K: a root operation: installValidations
    K->>AP: onInstall(id ‖ mandate)
    AP->>PI: DELEGATECALL onInstall
    PI->>J: shapes(), its code hash checked against the pin
    J-->>PI: the selectors it reads, each with its role
    PI->>PI: each selector pinned to one judge, never one the policy owns (no data, the token functions it meters, its own entry points), eight at most, and the judge's selectors recorded for pause
    PI->>PI: the allow-list with each entry's kind, a Safe transaction or a batch without its judge refused
    PI->>PI: token limits, payee lists, period and venues, id limits
    PI-->>AP: all of it written in AgentPolicy's storage
```

The owner's phone reads the same mandate before signing and refuses what
the policy would refuse: it names each judge as verified in its build, by
address and code hash, and refuses one it does not know
([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)).

### Switching a module off

```mermaid
sequenceDiagram
    participant O as the owner, through the account
    participant G as the mandate's guardian
    participant AP as AgentPolicy
    participant PI as PolicyInstall
    O->>AP: setGuardian(id, guardian), in the install's operation or later
    AP->>PI: fallback, DELEGATECALL: the guardian kept for this mandate
    G->>AP: pause(account, id, module, true)
    AP->>PI: fallback, DELEGATECALL: the guardian or the account only
    PI->>PI: the caller's bit set for this mandate (the owner's or the guardian's): a shape judge's in each pin recorded at install, a venue decoder's beside its pin (the module itself is not called)
    Note over AP: validation: a paused module's calls are refused, the rest of the mandate runs
    G->>AP: pause(account, id, module, false): clears the guardian's bit only
    O->>AP: pause(account, id, module, false): clears both
```

The guardian can stop a module of one mandate of one account and lift its
own stops, and nothing more: it never lifts what the owner paused, it widens
nothing, and the owner removes it with `setGuardian(id, 0)`. A pause holds
two bits, the owner's and the guardian's, and validation refuses while
either is set. `pause` finds a judge's pins from the selectors recorded at
install and does not call the judge, so a judge cannot keep itself from
being paused. A pause of a venue reaches its orders registered before it,
too: an order's record names its venue by a tag (the low 80 bits of the venue's
pause key with the lowest bit set, 79 bits of entropy, in the record's
first slot), and the account vouches for no
order whose venue is paused, so the venue cannot settle it until the pause
is lifted. The flag is in the account's slots, so validation may
read it (a shape judge's flag shares its pin's slot and costs nothing; a
venue decoder's costs one slot on venue operations). There is no flag for
everyone at once: validation may not read one, and so a module is stopped
for each account that pinned it ([#251](https://github.com/postcryptum-research/agent-keys/issues/251),
decision 2). A mandate that continues an installation, as a rotation's
does, starts with that installation's guardian and with its pauses of the
modules both pin, each with who set it: the install reads them from the
policy's own record of the ended installation, or asks the instance that
holds it, as it does for the counts (#846,
[`CONTRACTS.md`](CONTRACTS.md)). Any other new installation starts with no
guardian and nothing paused. Two other levers stay: the owner rotates the module out of
the mandate, and the tools refuse a module that a deployments file marks
as withdrawn: no mandate is installed with it and the CLI refuses the
agent's use of it ([`DEPLOYMENTS.md`](DEPLOYMENTS.md#withdrawn-modules)). A
phone build that no longer lists a module refuses every mandate that pins
it, as before.

The owner's side: `permission guardian` and `permission pause` in the CLI
send both calls from the account, each tried from the account before the
owner signs. `permission rotate` asks the owner's word on both
(`--guardian`, `--paused`) and refuses where a node shows otherwise (#838).
On a policy that carries them itself (#846) it sends nothing for them:
the install has read the old installation's record, so a guardian or a
pause a node hid goes on too, and a pause stays whose it was. From an
instance that has no answer for them, and after `--no-carry`, it names the
guardian for the new permission in the same operation and pauses there
each module the owner named, as the owner's pause.
`permission show` names the guardian and what is paused
([`AGENT_CONFIG.md`](AGENT_CONFIG.md)). The owner's phone reads both calls
on a policy its build knows to have them, and shows a guardian named or
removed, a pause lifted, and a pause for another account's mandate as rows
that stand out; it refuses a guardian call placed before a change of the
account's validators in the same operation, which would apply to the
mandate the operation replaces; on any other policy both stay calls it
cannot read
([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)).

### Storage, and what validation may read

```mermaid
flowchart TB
    L["PolicyStorage.Layout at slot 0"] --> C["configs[id][account]"]
    L --> A["allowed[keccak(m, target, selector)][account] = kind, unlimited"]
    L --> S["shapes[keccak(m, selector)][account] = judge, role, who paused"]
    L --> GD["guardians[keccak(m)][account], modulePaused[keccak(m, module)][account], judgeSelectors[keccak(m, judge)][account]"]
    L --> T["tokens, payees, venues, x402 records ... [key][account]"]
    A --> R["slot = keccak(account ‖ keccak(key ‖ place))<br/>the account innermost:<br/>storage ERC-7562 lets validation use"]
```

In validation a contract the account calls may touch only storage
associated with the account (ERC-7562: `keccak(account ‖ x) + n`). So
every value sits under a key with the account innermost, and nothing the
policy reads in validation is global: no implementation slot, no module
registry, no pause flag. That is why the division pins judges in each
mandate rather than in a registry, and why a module is switched off per
account (#251, decision 2).

### What it costs

Measured on the source, against the whole policy before the division [V
`test_measure_validationGas_*`, `test_measure_installGas` in
`contracts/test/AgentPermission.t.sol`, 2026-11-28; the size and the two
Safe rows again on 2026-11-29, with the judge's bounded call and the check
of its answer (#263)]:

| | Before | Now |
|---|---|---|
| `AgentPolicy` size | 24,437 bytes | 20,525 (`PolicyInstall` 12,409, `SafeShapes` 2,844) |
| validation: a plain call | 34,313 gas | 34,474 |
| a token transfer | 41,946 | 42,107 |
| a Safe transaction | 42,703 | 50,086 |
| a Safe `multiSend` of two legs | 60,213 | 78,386 |
| an install of two entries and a token limit | 178,346 | 188,979 |

What moved out of validation costs nothing there; what a judge reads costs
a slot, a cold call and the copy of the calldata, paid only by the
mandates that use it. Every operation pays about 150 gas for the check of
whether its mandate names the native token's ERC-20 face (the next
section); one that names it pays a slot more.

The second step, the views behind the fallback and `PolicyInstall` on its
own, measured on the source against the build of commit
`39b936962895995936d4bf9e7963c3692041c213` (#531) [V `forge build --sizes`,
`test_measure_*` in `contracts/test/AgentPermission.t.sol` and
`test_measure_aViewThroughTheFallback` in `contracts/test/PolicyFuzz.t.sol`,
2026-12-20]:

| | Before | Now |
|---|---|---|
| `AgentPolicy` runtime | 23,950 bytes | 19,647 |
| `AgentPolicy` creation code (EIP-3860 allows 49,152) | 43,980, holding `PolicyInstall`'s | 20,060 |
| `PolicyInstall` runtime | 19,775 | 19,410 (its `paymaster` view moved out) |
| `PolicyViews` runtime | — | 5,481 |
| validation: a plain call | 35,075 gas | 35,097 |
| a token transfer | 45,680 | 45,702 |
| a Safe transaction | 50,858 | 50,881 |
| a Safe `multiSend` of two legs | 79,444 | 79,468 |
| an install of two entries and a token limit | 440,407 | 440,323 |
| a view (`tokenLimit`), the policy and its storage cold | 13,568 | 17,069 |

Validation's code did not change; the 22 to 24 gas are the function
dispatcher's, which with fewer functions finds `checkUserOpPolicy` one
comparison later [I: one comparison of the dispatcher costs 22 gas]. A
view pays a cold DELEGATECALL and the table, which an `eth_call` does not
pay for; a successor's install pays it for each of the two to four
questions it asks a predecessor of this shape.

The third step, the records by DELEGATECALL, measured on the source
against the build of commit `8a611f58662767b34697f1e6ab0829e7a34f6e84`
(#534) [V `forge build --sizes`, `test_measure_*` in
`contracts/test/AgentPermission.t.sol` and `contracts/test/Trading.t.sol`,
2026-12-20]:

| | Before | Now |
|---|---|---|
| `AgentPolicy` runtime | 19,647 bytes | 15,587 |
| `AgentPolicy` creation code | 20,060 | 16,133 |
| `PolicyRecords` runtime | — | 6,318 |
| `PolicyInstall`, `PolicyViews` runtime | 19,410, 5,481 | the same bytecode |
| validation: a plain call | 35,097 gas | 34,869 |
| a token transfer | 45,702 | 45,434 |
| a Safe transaction | 50,881 | 50,624 |
| a Safe `multiSend` of two legs | 79,468 | 79,211 |
| an x402 registration, the records part cold | 85,423 | 89,152 |
| a second x402 registration, the part warm | 85,579 | 86,808 |
| a CoW order, the records part cold | 144,757 | 148,639 |
| a second order, the part warm | 123,937 | 125,319 |
| an install of two entries and a token limit | 440,323 | 440,323 |
| a view (`tokenLimit`), the policy and its storage cold | 17,069 | 17,119 |

A registration pays the DELEGATECALL and the copy of its calldata: 1,229
to 1,382 gas with the part's address warm, 3,729 to 3,882 the first time
in a transaction, when the address is cold (EIP-2929). An operation that
registers nothing pays 228 to 268 gas less than before [I: the dispatcher
and the `_judge` that lost the registrations' code; not traced]. A view
pays one comparison of the table more.

The contracts are compiled through solc's IR (`via_ir` in
`contracts/foundry.toml`), which optimizes a contract as a whole where the
direct pipeline optimizes piece by piece. The source is the same in both
columns [V the runtime code of `forge inspect`, `contracts/benchmarks/gas.json`
with forge 1.8.5, 2026-12-27]:

| | Direct pipeline | Through the IR |
|---|---|---|
| `AgentPolicy` runtime | 15,683 bytes | 13,170 |
| `PolicyInstall` runtime | 19,189 | 14,484 |
| `PolicyRecords` runtime | 9,612 | 8,343 |
| `PolicyViews` runtime | 5,923 | 4,921 |
| `P256Signer`, `P256Validator` runtime | 2,407, 2,036 | 1,810, 1,586 |
| an agent operation, the policy's storage cold | 106,751 gas | 103,405 |
| the same with totals | 109,407 | 105,913 |
| a token transfer, the policy's storage cold | 115,965 | 112,642 |
| the same with a token total | 121,682 | 118,093 |

The gas is that of the whole `handleOps` call: 2,196 to 2,605 of the
difference is the policy's, 293 the agent key's signer, 691 the paymaster's.
What the tests and the proofs run is this code too
([`FUZZING.md`](FUZZING.md#contracts-the-code-the-tests-run)). Solidity's
documentation lists what the two pipelines do differently for the same source
([its page](https://docs.soliditylang.org/en/latest/ir-breaking-changes.html)),
and `contracts/src` uses none of it: no state variable has an initial value,
no contract of ours has a modifier, no expression changes a variable that it
also reads, the arguments of `addmod` and `mulmod` are plain values, and the one
assembly block that reads a value narrower than a word (`_isDelegation`) is
followed by a comparison, which cleans it [V the syntax trees of the build, and
a run of that block on memory full of ones, 2026-12-27]. The instances on the
test networks are from the IR since 2026-12-31; those before them are from the
direct pipeline ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)).

### One budget where the native token is an ERC-20 too

On Arc, USDC is the gas token (18 decimals) and the ERC-20 at
`0x3600000000000000000000000000000000000000` (6 decimals): two doors to one
balance. A mandate may name that ERC-20 as the native token's face, in the
fourteen-word install form, by token and decimals. What the mandate's limit
of that token charges in an operation (transfers, approvals, x402 payments,
orders) then counts against the native cap per operation and the native
budget too, scaled to 18 decimals, with the value sent and the gas: one
budget bounds all of it. Validation adds the token's total for the
operation once, at its end, from the sum the token limit already keeps, so
no path that charges the token is missed. Naming a face only adds a limit:
the policy takes any of the mandate's limited tokens, and the owner's
phone takes only the face its build knows for the chain, at its decimals.
An x402 payment that is reclaimed gives its charge back to the token's
budget and, scaled the same way, to the native budget and its total (AK8-11
of the eighth audit, #566); the instances from before 2026-12-24 return it
to the token's budget alone ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The steps,
and what was measured at each, are on #251.

## The signer trait

`signer/crates/hw-signer` defines the only platform-specific seam:

```rust
pub trait HardwareSigner {
    fn public_key(&self) -> Result<PublicKey, SignerError>;        // (x, y)
    fn sign_digest(&self, digest: &[u8; 32]) -> Result<Signature, SignerError>; // (r, s), low-s
    // defaults: a chip signs the operation's hash and needs nothing more
    fn sign_user_op(&self, ctx: &UserOpContext<'_>) -> Result<Signature, SignerError>;
    fn needs_request(&self) -> bool;
}
```

A digest goes in, `(r, s)` comes out. That is all a chip sees; a signer with
a human behind it (the owner's phone) refuses bare digests and receives the
whole operation as an `owner-core` sign request, shows it, and signs only
what it showed. Everything above it — UserOperation
building, signature packing, bundler I/O — is platform-neutral. Backends are
cargo features so a machine compiles only the one it has:

| Feature | Platform | Mechanism | Status |
|---|---|---|---|
| `software` | all | in-memory `p256` key — **dev/CI only**, never for a funded account | done |
| `tpm` | Linux | TPM 2.0 via `tss-esapi`; keys created under the SRK (`0x81000001`), transient or persisted | done |
| `secure-enclave` | macOS | Secure Enclave via CryptoKit (Swift shim); the enclave-wrapped key blob is kept in a file per label — no keychain entitlements needed | done — run on an Apple M1 Mac (2026-10-21): hardware test, vector `p256_enclave.json` verified by the Solidity tests, and an account with both keys in the enclave on Base Sepolia — see `docs/SECURE_ENCLAVE.md` |
| `windows-tpm` | Windows | TPM 2.0 via CNG's Platform Crypto Provider, keys by name | done — run on a Windows 11 PC: hardware test, key in the TPM, vector `p256_windows.json` verified by the Solidity tests — see `docs/WINDOWS.md` |
| `tropic01` | any (USB) | Tropic Square TROPIC01 USB DevKit — an open-architecture secure element; P-256 keys generated in an ECC slot, one secure session per operation over the vendor's Rust SDK (`tropicsquare/libtropic-rs`) | done — hardware test, vector `p256_tropic01.json`, and an agent operation on Base Sepolia — see `docs/TROPIC01.md` |
| `yubikey-piv` (`yubikey` in `agent-signer`) | any (USB) | YubiKey 5 PIV slot over PC/SC; keys are generated with ykman, the PIN is asked at use | done — vector `p256_yubikey.json` — see `docs/YUBIKEY.md` |

Two key holders are not cargo features of `hw-signer`: an encrypted key file
(`agent-signer/src/keyfile.rs`; owner and recovery keys only) and the
owner's phone (`agent-signer/src/phone.rs` with the shared core
`mobile/owner-core`; vector `p256_android.json`; `docs/MOBILE_OWNER_DESIGN.md`).

Signatures are normalized to low-s off-chip: `(r, n − s)` is equally valid,
RIP-7212 accepts either, and the Solady verifier rejects high-s to kill
malleability.

## Repository layout

```
signer/        Rust workspace: hw-signer (trait + backends), agent-signer (CLI)
contracts/     Foundry: P256 validators (root, recovery), permission signer,
               agent policy, Safe nonce assertion, paymaster, demo targets
               (the account itself is ZeroDev Kernel); tests consume JSON
               vectors produced by the Rust CLI
mobile/        phone owner apps (android, ios) and their shared Rust core
               (owner-core), which the CLI also uses
examples/      agent framework integrations
scripts/       helper scripts: the source record, the test fixtures, the
               crates' packaging, the ERC-7562 check (erc7562/)
docs/          this document and design notes
audits/        the internal audits' reports, each finding with its issue
               and pull request
experimental/  experiments outside the deployable contracts (hybrid/: the
               post-quantum test)
packaging/     the packages published under the project's names (crates.io,
               npm, PyPI)
legacy/        legacy Python prototype (src/, tests/) — kept as reference
               until the Rust CLI reaches parity, then removed
```

Secrets (RPC URLs, the testnet gas wallet) live **outside** the repository
in `../.env` and `../gas-wallet.key`. `.gitignore` refuses `.env`,
`.env.*` and `*.key` if they are ever copied in; keep them outside the
repository all the same.

## Development

Any platform — software backend, no hardware needed:

```sh
cd signer && cargo test
cd contracts && forge test --evm-version osaka
# The P-256 precompile (RIP-7212) comes with the Osaka rules (forge 1.8 or
# later): without the flag every P-256 check fails (AA24). CI runs forge 1.10.0.
```

Linux — TPM backend:

```sh
sudo apt install libtss2-dev libclang-dev    # ESAPI headers + bindgen
sudo usermod -aG tss "$USER"                 # access to /dev/tpmrm0; re-login
cd signer
cargo test --features tpm -- --ignored       # signs inside the TPM
cargo run -p agent-signer --features tpm -- vector --backend tpm --message hello
```

The system `tpm2-tss` must be 4.1.5 or later, or 4.2.1 or later: thirteen
advisories were published from 2026-10-26 to 2026-11-04, some in the ESAPI
library the backend links ([`THIRD_PARTIES.md`](THIRD_PARTIES.md)).
`pkg-config --modversion tss2-esys` gives the installed version; a
distribution's package may carry the fixes under an older number, which its
security notices say.

Lessons that cost real debugging time:

- Talk to `/dev/tpmrm0` (kernel resource manager, group `tss`), never raw
  `/dev/tpm0` (root-only, single client).
- `ReadPublic` and `TR_FromTPMPublic` have no auth area. Run them with
  `execute_without_session`; under the password session tpm2-tss 4.0.1 returns
  `TPM_RC_HANDLE`, and with the crate's pre-generated bindings it segfaulted.
- Build `tss-esapi` with `generate-bindings` so bindgen targets the installed
  tpm2-tss 4.x headers.
- The signing key must be *unrestricted*: a restricted key refuses to sign a
  host-computed digest without a TPM hash-check ticket.
- Kernel permission ids must be *clean* 4-byte values. `bytes4(keccak256(…))`
  leaves the rest of the hash as dirty low-order bits, and
  `ValidatorLib.permissionToIdentifier` ORs the raw word in assembly: the
  permission installs under `0x02 ‖ id ‖ garbage`, the nonce encodes
  `0x02 ‖ id ‖ 0…0`, and every operation fails the allowed-selector check
  with `InvalidValidator()` after the signer has already passed.

## Roadmap

- **Phase 0 — prove the primitive. Done (2026-10-20).** Vectors signed by the
  software backend and inside a TPM 2.0 (Intel PTT) both verify on-chain
  through RIP-7212 in `forge test`; a `P256.verifySignature` call costs about
  11k gas including test overhead. The secp256k1-recovery path in
  `legacy/src/sign.py` is obsolete.
- **Phase 1 — on-chain.** *1a done (2026-10-20):*
  `contracts/src/P256Validator.sol`, an ERC-7579 validator on ZeroDev Kernel
  v3.3. `forge test` runs the full ERC-4337 path — EntryPoint v0.7 →
  `KernelFactory.createAccount` → Kernel → validator → `execute` — with a
  P-256 signature, and the committed TPM vector passes the validator.
  *1b done (2026-10-20):* the agent key as a Kernel *permission* instead of
  root — `contracts/src/P256Signer.sol` (`ISigner`) plus
  `contracts/src/AgentPolicy.sol` (`IPolicy`): single-call `execute` only,
  (target, selector) allow-list with `0x00000000` for plain transfers, value
  cap per operation, total budget, hard expiry enforced by the EntryPoint via
  `validUntil`, and ERC-1271 refused so the agent cannot sign permits or
  orders off-chain. `forge test` covers allowed/denied targets and selectors,
  cap and budget, expiry, and that the agent key is rejected on the root
  path while the owner key is not. Permission signature format:
  `0xff ‖ r ‖ s`; nonce key: `0x00 ‖ 0x02 ‖ id(4) ‖ 0×16 ‖ nonceKey(2)`.
  Today `AgentPolicy` also accepts a batch `execute` (default exec type),
  holds a time window `[validAfter, validUntil]` and per-token limits,
  passes calls through an owned Safe, refuses the account, its EntryPoint
  and itself as targets, and makes one ERC-1271 exception: registered x402
  authorizations (`docs/ERC1271.md`).
  Deployed since 2026-11-27
  ([#80](https://github.com/postcryptum-research/agent-keys/issues/80)):
  a budget per period, and trading. The agent does not call a venue. It
  registers an order with the policy; the policy asks the venue's decoder
  (`contracts/src/venues/`, a contract with no storage, read by `STATICCALL`
  and pinned by its code hash) whether the order is within the owner's
  terms, charges what it sells to the token's limits, and the account then
  vouches for exactly that order when the venue asks, until the order ends.
  The venue takes the tokens through an allowance the owner gives with the
  mandate; a job escrow takes them through one the agent gives, uses and
  withdraws in a single operation. A new venue is a new decoder; the policy
  does not change. The policy may not read the clock during validation, so an
  operation names its period and the policy answers with that period's window,
  which the EntryPoint enforces; across a renewal up to two budgets can be spent in a
  short time, and the phone says so (`docs/AGENT_CONFIG.md`,
  `docs/FUZZING.md`). The first live order, on Sepolia through CoW Swap:
  `docs/TRADING_WALKTHROUGH.md`.
  *1c done:* `script/Deploy.s.sol` deploys the three modules and a demo
  target through the canonical CREATE2 deployer (salt 0) and records them in
  `deployments/<chainid>.json`; Kernel v3.3, its factory and EntryPoint v0.7
  are ZeroDev's and eth-infinitism's canonical deployments. Today the script
  also deploys `P256RecoveryValidator`, `TimelockedP256RecoveryValidator`,
  `SafeNonceAssert` and `WhitelistPaymaster`; the validator with a delay is
  deployed with its least delay, ten minutes on a test network and one day
  on every other chain, which the file records beside its address
  ([#588](https://github.com/postcryptum-research/agent-keys/issues/588)). The file also records `solc`, `evmVersion` and `viaIR`: the
  compiler settings of `foundry.toml` with which the instances under the
  unversioned names were built, so that their code can be rebuilt and
  compared; a file without `viaIR` is of instances from the direct pipeline (issue #123; `test/DeploymentsRecord.t.sol` holds the script,
  `foundry.toml` and each chain's file equal). [V] Compared on chain for Base
  Sepolia on 2026-11-24 (the instances then current, now kept under
  versioned names), against a build of commit `175acbf3a3127e804a45a3e4dd097165f0a4c922` with solc 0.8.38
  and `cancun` (master has moved ahead since, `VERSION` among the changes):
  - `P256Validator`, `P256RecoveryValidator`, `P256Signer` and
    `SafeNonceAssert` equal byte for byte;
  - `AgentPolicy` and `WhitelistPaymaster` equal outside their immutable
    slots, which hold `0xC14AbFF54D40f4DAf665391E0B7079bd53EB8279` and the
    EntryPoint `0x0000000071727De22E5E9d8BAf0edAc6f37da032`;
  - `DemoCounter` was deployed before metadata was turned off. Its code is
    that build's followed by solc's metadata (solc 0.8.34): the same code,
    at another address than a fresh CREATE2 of that build.
- **Phase 2 — off-chain. Done (2026-10-20).** `agent-signer` derives the
  account from the two hardware public keys and the mandate (`agent.*.json`),
  builds the `PackedUserOperation` with `alloy`, fetches `userOpHash` from the
  EntryPoint, signs it through the `HardwareSigner` trait, frames the
  signature for the root or the permission path, and submits
  `EntryPoint.handleOps` itself from a gas wallet — no bundler, no paymaster,
  no custodian. (Today the hash is computed locally by `owner-core` and
  compared with `EntryPoint.getUserOpHash` before anything is signed.)
  First on-chain run on Base Sepolia: account
  `0xEdB645B14e2f952C5784e34949b58F0826fBc9E9`, tx
  `0x785332105fd8085d50e542ff9f677eba964399bbc0d71333ddd71fed03e669bb`
  (deploys the account and executes the agent's call in one operation).
  Lessons: `alloy`'s `abi_encode()` on a dynamic tuple prepends an offset
  word — use `abi_encode_params()` for `abi.encode(a, b, c)`; public RPC
  replicas lag behind the one that returned the receipt, so post-inclusion
  reads are pinned to the receipt's block; simulate `createAccount` before
  funding a counterfactual address.
- **Phase 3 — operations.**
  - *3.1 Secure Enclave backend — done (2026-10-21).* Written on CryptoKit
    (2026-10-20), then run on an Apple M1 Mac: the Swift shim built
    unchanged, the hardware test passed, the enclave signed the vector
    `p256_enclave.json`, and an account whose owner and agent keys both live
    in the enclave executed an agent operation and a root operation on Base
    Sepolia. `docs/SECURE_ENCLAVE.md` is the procedure plus the run record.
  - *3.2 Paymaster — done (2026-10-20).* `contracts/src/WhitelistPaymaster.sol`
    on eth-infinitism's `BasePaymaster` v0.7.0: the sponsor keeps a deposit
    in the EntryPoint and lists the accounts it pays for; sponsorship and
    authorization stay separate checks. Deployed on Base Sepolia at
    `0xe314e95bef9b891c48429aD127D79e601240BB52`; a sponsored agent
    operation (tx `0xae73b53d17b74ad8c7b6d65f8cc98abd40c513a808b09764828dff8a3a5f2106`)
    left the account's balance untouched. `agent-signer paymaster
    deposit|sponsor` and `--sponsored` on `op send` / `demo`. Today that
    address is recorded as `whitelistPaymasterV1`; the current paymaster
    (`whitelistPaymaster` in `deployments/84532.json`,
    `0x38Ee9954eF664b6B5CEA0106bba6392E0551410a`) gives each account a gas
    budget and a per-operation cap (`paymaster sponsor --budget
    --max-per-op`), and `paymaster stake` exists.
  - *3.3 done (2026-10-20).* **Rotation and revocation:** root operations
    signed by the owner key — `permission revoke` uninstalls the agent
    permission; `permission rotate` replaces it in one batch (uninstall the
    old id, `installValidations` the one the config describes, grant
    `execute`), with the install nonce derived from Kernel's rule
    (`currentNonce()`, plus one when re-installing the same id). The config
    pins the deployed `account` so a changed mandate or key describes the
    *next* permission, not a new address. **PCR sealing:** `key create
    --pcrs 0,2,4,7` creates a key whose auth policy is `TPM2_PolicyPCR`
    over those registers with `userWithAuth` cleared; signing opens a policy
    session with an empty digest so the TPM compares the registers' current
    values itself, and refuses once the measured boot state changed (the
    hardware test seals to the resettable PCR 16, extends it, sees the refusal,
    resets it). On Base Sepolia: rotation `agnt → agn2` to a sealed key, tx
    `0x4519a35b5acdc19ffe713326964b5214677825d11040684f9869adbd8b195370`;
    the sealed key's first sponsored operation, tx
    `0xc8117420694a9c17d3c91a14df3ce70f00298d2bc0fcd38f55997c1bfc75db4b`.
  - *3.4 done (2026-10-20): gas benchmark* — `docs/BENCHMARK.md`,
    `contracts/test/GasBenchmark.t.sol`. P-256 verification via RIP-7212
    costs the same as `ecrecover` (7,433 vs 7,402 gas) at RIP-7212's
    price; at EIP-7951's (Ethereum since Osaka, and forge from 1.8) it is
    10,883, so hardware keys carry a small penalty there; the full agent path (real EntryPoint, Kernel,
    policy + signer, paymaster) added about 77k gas per operation at that
    date, about 79k with the policy deployed on 2026-11-21, about 89k (at
    EIP-7951's price) with the one deployed on 2026-11-28; large payloads
    are dominated by data cost, as the paper found.
  - *3.5 done (2026-10-20): bundler RPC as a drop-in.* `--bundler <url>` or
    `BUNDLER_URL` routes an operation through an ERC-4337 bundler: the
    operation is serialized in the v0.7 unpacked form, the bundler's
    `eth_estimateUserOperationGas` replaces our limits (the hash covers them,
    so the hardware signs a second time), `eth_sendUserOperation`, then
    `eth_getUserOperationReceipt` until inclusion. (Today the estimate runs
    with a placeholder signature, so the hardware signs once, over the final
    gas fields — a second time only if the bundler raises its fee floor.)
    Pimlico's public endpoint
    (no key, 20 requests/minute) accepted an agent operation and included
    it. That shows delivery, not conformance to ERC-7562: this endpoint was
    later found to enforce none of the validation rules on Base Sepolia, and
    a rule-enforcing bundler refuses the storage layout of the `AgentPolicy`
    deployed that day ([#83](https://github.com/postcryptum-research/agent-keys/issues/83); the instance deployed on 2026-11-21 has the
    layout that passes, with the account as the innermost key of every
    mapping). The
    operation: tx
    `0xb42e30ae72ac8d676c33198b65ae85e8ef06936d15b28cda5832ed4cc0527675`,
    paid from the account's EntryPoint deposit; the gas wallet took no part.
    A *sponsored* operation went through the same way (tx
    `0x59b2814afc86bd161cd0ebf8abb96824a881746375881fabc686bb17c4c2539f`):
    the chip signs, the paymaster pays, the bundler relays — no gas wallet
    anywhere in the path. Trust does not change: a bundler can delay or
    drop, not forge or redirect; the gas figures it proposes are bounded
    (see the first section), and what it says of an operation's outcome is
    held against the chain's own receipt
    ([`WALKTHROUGH.md`](WALKTHROUGH.md), "Through a bundler"). Pimlico's
    public testnet endpoint relayed
    from an unstaked paymaster; bundlers with default ERC-7562 reputation
    rules require a staked one (`paymaster stake`).
  - **TROPIC01 backend — done.** `hw-signer/src/tropic01.rs`; the owner
    (TPM) rotated the agent permission `agn2 → trp1` onto the key in ECC
    slot 1 of a TROPIC01 USB DevKit (tx
    `0x44bb4d6625e5ff3548273fc2f3009eb4e30fde333da8a78ef6fa74d8809bb133`),
    and the chip signed a sponsored agent operation under `AgentPolicy`
    (tx `0x6c1060b43c1a40e3d123fe766adad914edccac8e9596cc1dc658617cf53622b5`).

  Lessons from 3.3: a fixed `callGasLimit` is a trap — an execution phase
  that runs out of gas reverts with *no data*, the outer `handleOps`
  still succeeds and the sponsor pays; `agent-signer` now estimates the
  execution as a call from the EntryPoint and treats
  `UserOperationEvent.success == false` as failure. `cast run` replays in a
  local EVM without RIP-7212 unless given `--evm-version osaka`, so it shows
  `AA24 signature error` for operations the chain accepted; use it only
  with the flag, or trace the execution calldata with `cast call --from
  <EntryPoint> --trace`, where no signature is involved.

  Lesson from 3.2: solc's metadata hash embeds compiler settings, so adding
  remappings changed every contract's creation code and the deploy script
  minted a second, unused set of modules
  (`0xA3DFEebc75623266beBBA9fEAEd8Df7Cd0cceE97`,
  `0x492E57EEB529338b0c48b5e8Be52508E5AeE6267`,
  `0xFA85F816a6698C9725dad58919054067E41391E8`,
  `0x617D8f2e2039265558cF7e8Ecb311480a227a5f5`). Bytecode is now
  metadata-free (`bytecode_hash = "none"`, `cbor_metadata = false`) and the
  script reuses addresses recorded in `deployments/<chainid>.json` whenever
  they hold code.
- **Phase 4 — gas benchmark** on Base Sepolia, mirroring the reference paper's
  measurements with a TPM in place of the ATECC608A.

## License

`signer/` is Apache-2.0 (`signer/LICENSE`, `signer/NOTICE`); contracts,
docs, examples, scripts and legacy are MIT (`LICENSE`); `mobile/` is
pending. Dependencies keep their own licenses: Solady (MIT), ZeroDev Kernel
(MIT), alloy (MIT / Apache-2.0), tss-esapi (Apache-2.0).
