# Walkthrough: one operation, from the chip to the chain

How an account comes to be, how one operation is formed, signed, delivered,
validated and executed, and what follows what. [`HOW_IT_WORKS.md`](HOW_IT_WORKS.md)
is the idea on one page and [`ARCHITECTURE.md`](ARCHITECTURE.md) the design;
this page follows the bytes. It ends with a hello world in which every value
comes from a run.

It is written for a reader who knows what a transaction is and has not
followed an ERC-4337 operation through. Each section can be read alone.

**Marks.** `[V …]` is verified, with its source: a file of this repository,
a test, or a command of the run in [section 8](#8-a-hello-world-with-real-values).
`[I]` is inferred. Dates are UTC. The contracts of others are read at the
versions the repository pins in `contracts/lib/`: Kernel v3.3
(`kernel/src/`) and EntryPoint v0.7 (`account-abstraction/contracts/core/`).

## 1. The cast

| Part | What it is | What it does here |
|---|---|---|
| **The chip** | a secure element with a P-256 key: a TPM 2.0, an Apple Secure Enclave, a TROPIC01, a YubiKey | signs a 32-byte hash and returns `(r, s)` |
| **`agent-signer`** | this project's CLI (`signer/crates/agent-signer`) | builds the operation, asks the chip for the signature, delivers the operation, reads the result |
| **The account** | a smart account: a small proxy contract whose code is ZeroDev's Kernel v3.3 | holds the funds; checks who may act through it; makes the calls |
| **The modules** | this project's contracts, which Kernel calls from the account | `P256Validator` holds the owner key, as the account's root. `P256Signer` holds the agent key and `AgentPolicy` the agent's mandate; the two together are the agent's **permission**. `P256RecoveryValidator` holds the recovery key |
| **The EntryPoint** | ERC-4337's shared contract, v0.7, at `0x0000000071727De22E5E9d8BAf0edAc6f37da032` on every chain the project runs on | takes signed operations, has each account validate its own, then executes them and settles the gas |
| **A bundler** | a service with an ordinary wallet | puts operations into a transaction that calls the EntryPoint, and is repaid by the EntryPoint |
| **The gas wallet** | a small ordinary wallet of the user's own | does the bundler's job when there is no bundler: `agent-signer` sends the transaction from it |
| **A paymaster** | a contract with a deposit at the EntryPoint | pays an operation's gas in place of the account |

A **user operation** (below: an operation) is what the agent signs: a
description of one action of the account. It is not a transaction. A
transaction carries it to the EntryPoint, and that transaction is sent and
signed by the bundler or the gas wallet, with an ordinary secp256k1 key that
has no rights over the account.

```mermaid
flowchart LR
    subgraph host["the agent's machine"]
        A["agent"] -->|"target, value, data"| S["agent-signer"]
        S -->|"32-byte hash"| C["chip"]
        C -->|"r, s"| S
    end
    S -->|"the signed operation"| B["bundler<br/>or the gas wallet"]
    subgraph chain["the chain"]
        B -->|"a transaction:<br/>handleOps"| EP["EntryPoint"]
        EP -->|"1. validate"| K["the account<br/>(Kernel)"]
        K -->|"the agent's mandate"| AP["AgentPolicy"]
        K -->|"the agent's key"| PS["P256Signer"]
        K -->|"the owner's key (root)"| PV["P256Validator"]
        EP -->|"2. execute"| K
        K -->|"the call"| T["target contract"]
        PM["paymaster<br/>(optional)"] -.->|"pays the gas"| EP
    end
```

**"The key never leaves the chip", in practice.** Three things cross the
chip's boundary, and the private key is none of them
[V `signer/crates/hw-signer/src/lib.rs`, the `HardwareSigner` trait]:

- out, when the key is made and whenever asked: the public key, two 32-byte
  coordinates `(x, y)`;
- in, at each signature: 32 bytes, the hash to sign;
- out: 64 bytes, the signature `(r, s)`.

The chip does not know what the hash is a hash of. It signs whatever the
host presents, so a compromised agent can have it sign a harmful operation.
What the chip gives is that nobody else can sign as this agent; what holds
the agent itself is the mandate on chain
([`ARCHITECTURE.md`](ARCHITECTURE.md#threat-model-for-an-agent)).

## 2. How an account comes to be

### Two keys, and only their public halves

An account starts from two keys: the **owner key** (on a separate device)
and the **agent key** (in the chip of the agent's machine). Each is made
inside its device, and `agent-signer key create` or `key show` prints its
`(x, y)`. Creating the account needs the public halves only: the config
carries the owner's as `ownerPublicKey`, so the agent's machine never opens
the owner key [V `chain.rs`, `account_material`].

### The address is computed, not assigned

The account's address is known before anything is deployed. It is a CREATE2
address, and everything it is computed from is fixed in advance
[V `kernel/src/factory/KernelFactory.sol`, `getAddress`]:

- the deployer: Kernel's factory;
- the code deployed: a 61-byte ERC-1967 proxy that points at the Kernel
  implementation;
- the CREATE2 salt: `keccak256(initData ‖ salt)`, where `salt` is the
  config's (0 by default) and `initData` is the call that sets the account
  up (next heading).

`agent-signer` asks the factory (`getAddress(initData, salt)`) and `account
status` prints the answer as `derived from keys + mandate` [V `chain.rs`,
`Session::open`]. Three things follow:

- The address can receive funds before the account exists. `account fund`
  first simulates the creation and refuses to send to an address that could
  never be deployed [V `chain.rs`, `fund`].
- Anyone may deploy the account, and only as described: other `initData`
  gives another address.
- A changed mandate or key gives another address. Once the account exists,
  the config pins it (its `account` field) and the rest of the file
  describes the next permission ([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).

### What `initialize` installs

`initData` is the calldata of Kernel's `initialize`
[V `mobile/owner-core/src/kernel.rs`, `init_data`; Kernel's `Kernel.sol`,
`initialize`]:

| Field of `initialize` | What fills it | What Kernel does with it |
|---|---|---|
| `rootValidator` | `0x01 ‖ P256Validator's address` (21 bytes) | makes it the account's root and calls `P256Validator.onInstall` |
| `validatorData` | `abi.encode(x, y)` of the owner key | the validator stores the key under the account (`publicKeys[account]`) |
| `hook`, `hookData` | zero, empty | no hook |
| `initConfig[0]` | `installValidations([0x02 ‖ permissionId ‖ 16 zero bytes], [{nonce: 1, hook: address(1)}], [permission data], [""])` | installs the agent's permission (below) |
| `initConfig[1]` | `grantAccess(the same id, execute.selector, true)` | the permission may use the account's `execute`, and no other function of it |

The **permission data** is a list of two entries, the policy first and the
signer last, each `0x0000 ‖ module address ‖ its install data`
[V `kernel.rs`, `permission_entries`; Kernel's `ValidationManager.sol`,
`_installPermission`]:

- `AgentPolicy`, with the mandate: in its shortest form
  `abi.encode(targets, selectors, maxValuePerOp, budget, validUntil, tokens,
  validAfter)`. Kernel calls `AgentPolicy.onInstall(permissionId ‖ mandate)`.
  Longer forms add payee lists, a budget period, venues and judges
  ([`AGENT_CONFIG.md`](AGENT_CONFIG.md), [`CONTRACTS.md`](CONTRACTS.md#agentpolicy)).
- `P256Signer`, with `abi.encode(x, y)` of the agent key. Kernel calls
  `P256Signer.onInstall(permissionId ‖ x ‖ y)`.

Each module keeps what it was given under the account that called it, so
one deployment of a module serves every account.

With `"ownerKeyOnly": true` in the config `initConfig` is empty: the
account is created with the owner key alone, its address no longer depends
on the mandate, and the owner installs the first mandate afterwards
(`permission add`) [V `kernel.rs`, `init_data_owner_key_only`].

### When the code appears on chain

There are two ways, and the address is the same either way [V `chain.rs`,
`init_code`, `create`]:

1. **With the first operation** (the default). The operation's `initCode`
   field is `FactoryStaker ‖ deployWithFactory(KernelFactory, initData,
   salt)`. The EntryPoint runs it at the start of that operation's
   validation, so the account has code a moment before it is asked to
   validate the operation that created it. The `FactoryStaker` is ZeroDev's
   contract (on Arc testnet an instance of this project's own,
   [`DEPLOYMENTS.md`](DEPLOYMENTS.md#a-staker-of-this-projects-own-staked))
   that holds a stake at the EntryPoint and calls Kernel's factory:
   ERC-7562 lets a first operation write the modules' storage only when the
   factory it names is staked ([section 6](#6-what-validation-runs-and-under-which-rules-erc-7562)).
   Where no approved staker is deployed, `initCode` names Kernel's factory
   itself: `KernelFactory ‖ createAccount(initData, salt)`.
2. **With a plain transaction**: `account create` sends
   `KernelFactory.createAccount(initData, salt)` from the gas wallet. An
   `ownerKeyOnly` account is created this way, then given its mandate by the
   owner.

```mermaid
sequenceDiagram
    participant G as gas wallet or bundler
    participant EP as EntryPoint
    participant SC as SenderCreator
    participant F as FactoryStaker, then KernelFactory
    participant K as the account
    participant M as the modules
    G->>EP: handleOps([operation with initCode])
    EP->>SC: createSender(initCode)
    SC->>F: deployWithFactory(factory, initData, salt)
    F->>K: CREATE2 of the proxy
    F->>K: initialize(...)
    K->>M: P256Validator.onInstall(owner key)
    K->>M: AgentPolicy.onInstall(id, mandate)
    K->>M: P256Signer.onInstall(id, agent key)
    EP->>K: validateUserOp(operation, hash, missing funds)
    Note over EP,K: from here on, as for any operation (section 5)
```

## 3. How one operation is formed

### The call, wrapped

The agent wants one call: a target, a value, calldata (`op send --target
… --wei … --data …`). The account makes calls through Kernel's
`execute(bytes32 execMode, bytes executionCalldata)`, so the call is
wrapped [V `kernel.rs`, `execute_calldata`, `execute_batch_calldata`]:

- one call: `execMode` is 32 zero bytes, `executionCalldata` is
  `target (20 bytes) ‖ value (32 bytes) ‖ data`;
- several calls (`op batch`): `execMode` begins with `0x01`,
  `executionCalldata` is `abi.encode` of a list of `(target, value,
  callData)`. They run together or not at all.

The mandate accepts `execute` in these two forms and in no other: not as a
DELEGATECALL, and not in the mode that lets a failed call pass [V
`contracts/src/AgentPolicy.sol`, `_judgeExecute`].

### The fields of the operation

EntryPoint v0.7 takes a `PackedUserOperation` of nine fields
[V `signer/crates/agent-signer/src/chain.rs`, `send_raw_at`]:

| Field | What fills it |
|---|---|
| `sender` | the account's address |
| `nonce` | `EntryPoint.getNonce(account, key)`: the next number in the sequence of `key`, and `key` says who validates (below). `--nonce` reuses the nonce of an earlier attempt, so that a retry can never run twice |
| `initCode` | empty for an account that exists; otherwise as in [section 2](#when-the-code-appears-on-chain) |
| `callData` | the wrapped call |
| `accountGasLimits` | two 16-byte numbers: `verificationGasLimit ‖ callGasLimit` |
| `preVerificationGas` | a flat amount of gas the EntryPoint adds to what it measures: it pays whoever sends the transaction for its overhead and the operation's bytes |
| `gasFees` | two 16-byte numbers: `maxPriorityFeePerGas ‖ maxFeePerGas` |
| `paymasterAndData` | empty when the account pays. Sponsored: `paymaster (20) ‖ its verification gas (16) ‖ its postOp gas (16)` |
| `signature` | [section 4](#4-how-it-is-signed); the one field the hash does not cover |

Where the gas figures come from, when `agent-signer` delivers the operation
itself [V `chain.rs`, `send_raw_at`, `estimate_call_gas`]:

| Figure | Value |
|---|---|
| `verificationGasLimit` | 300,000 for an account that exists, 1,500,000 for a first operation |
| `callGasLimit` | the node's `eth_estimateGas` of the EntryPoint calling the account with `callData`, plus 30%, at least 150,000. For a first operation, with no account to call yet: each inner call estimated as sent from the account's address, plus 40,000 per call, plus 30%, at least 300,000 |
| `preVerificationGas` | 100,000 |
| the two fees | the node's EIP-1559 estimate, never under the node's `eth_gasPrice`: the tip at least that price less the base fee, the fee cap at least that price ([FAQ](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)) |
| paymaster's verification gas, sponsored | 100,000, and 0 for `postOp` |

With a bundler, its own estimate replaces the three gas limits and its
published prices the fees, each within a bound
([section 5](#two-ways-to-deliver)).

### The nonce says who validates

The EntryPoint reads a nonce as `key (192 bits) ‖ sequence (64 bits)` and
asks only that the sequence be the next one for that key
[V `account-abstraction/contracts/core/NonceManager.sol`]. Kernel gives the
key a meaning [V Kernel's `utils/ValidationTypeLib.sol`, `decodeNonce`;
`kernel.rs`, `permission_nonce_key`, `validator_nonce_key`, `root_nonce_key`]:

```
mode (1 byte) ‖ type (1) ‖ identifier (20) ‖ nonce key (2) ‖ sequence (8)
```

| Who signs | `type` | `identifier` |
|---|---|---|
| the agent, under its permission | `0x02` | the 4-byte permission id, then 16 zero bytes |
| the owner, as root | `0x00` | zero (the whole key is 0) |
| the recovery key | `0x01` | the recovery validator's address |

`mode` is `0x00`, and the nonce key is 0. Each key has its own sequence, so
the agent's operations and the owner's do not wait for each other.

### The hash

What the chip signs is the **user operation hash**
[V `account-abstraction/contracts/core/UserOperationLib.sol`, `encode`;
`EntryPoint.sol`, `getUserOpHash`; `mobile/owner-core/src/user_op.rs`]:

```
inner      = keccak256(abi.encode(sender, nonce, keccak256(initCode), keccak256(callData),
                                  accountGasLimits, preVerificationGas, gasFees,
                                  keccak256(paymasterAndData)))
userOpHash = keccak256(abi.encode(inner, entryPoint, chainId))
```

It covers every field but the signature, and names the EntryPoint and the
chain, so a signature is good for one operation at one EntryPoint on one
chain. `agent-signer` computes it locally, asks the EntryPoint for the same
(`getUserOpHash`), and signs nothing if the two differ [V `chain.rs`,
`user_op_hash_checked`].

## 4. How it is signed

### What the chip receives and returns

The chip receives the 32 bytes of the user operation hash, as they are: no
prefix, no second hashing. It returns `(r, s)`, 32 bytes each
[V `hw-signer/src/lib.rs`, `sign_digest`; `chain.rs`, `sign_op`].
It cannot tell what the 32 bytes stand for, so it signs whatever hash it is
handed: what holds a signature to the owner's terms is the CLI's checks
before it and the mandate on chain after it
([`FAQ.md`](FAQ.md#does-the-agent-sign-whatever-it-is-told)).

- **Low-s.** For every valid `(r, s)` the pair `(r, n − s)` is valid too.
  Each backend replaces an `s` above `n/2` by `n − s` before returning
  [V `normalize_low_s`, called in every backend of `hw-signer/src/`]. On
  chain the verifier refuses a high `s` [V `solady/src/utils/P256.sol`,
  `verifySignature`], so there is one accepted signature, not two.
- **No recovery id.** An Ethereum wallet's signature lets the chain recover
  the signer's address. A P-256 signature is checked against a public key
  the chain already holds: the one the module stored at install.

### The signature field, as the account expects it

| Who signs | The `signature` field | Bytes |
|---|---|---|
| the agent, mandate without a budget period | `0xff ‖ r ‖ s` | 65 |
| the agent, mandate with a budget period | `0x00 ‖ 0x0000000000000006 ‖ period index (6 bytes) ‖ 0xff ‖ r ‖ s` | 80 |
| the owner as root, the recovery key | `r ‖ s` | 64 |

A permission's signature has a part for each policy, then the signer's
[V Kernel's `ValidationManager.sol`, `_checkUserOpPolicy`; `kernel.rs`,
`permission_signature_of`, `root_signature`]. A policy's part is its index
(one byte), a length (eight bytes) and its bytes; a policy without a part is
skipped; `0xff` says the signer's bytes follow. Kernel cuts the field apart
and hands each module its own bytes: `AgentPolicy` gets its part (nothing,
or the six bytes of the period index, `chain time / period`), `P256Signer`
gets `r ‖ s`.

### The owner on a phone

A chip signs the hash and sees nothing else. An owner key on a phone gets
more: `agent-signer` sends the whole operation as a sign request (a QR code
opens a one-shot session on the local network), the phone decodes it,
recomputes the hash from what it decoded, shows the owner what the
operation does, and signs that hash in its secure hardware after a
biometric check [V `chain.rs`, `sign_op`, for what the CLI sends]. The
phone's side:
[`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md#23-signing-a-root-operation).

## 5. How it reaches the chain (ERC-4337)

```mermaid
sequenceDiagram
    participant A as agent
    participant S as agent-signer
    participant C as chip
    participant B as bundler or gas wallet
    participant EP as EntryPoint
    participant K as the account
    participant T as target
    A->>S: target, value, data
    S->>S: nonce, gas figures, the operation, its hash
    S->>C: userOpHash
    C-->>S: r, s
    S->>B: the signed operation
    B->>EP: transaction: handleOps([operation], beneficiary)
    Note over EP,K: phase 1, validation
    EP->>K: validateUserOp(operation, userOpHash, missing funds)
    K-->>EP: a time window, or a failure
    Note over EP,T: phase 2, execution
    EP->>K: callData: execute(...)
    K->>T: the call
    EP-->>B: the gas cost, to the beneficiary
    S-->>A: transaction, block, gas
```

### Two ways to deliver

**Self-bundled.** With `GAS_WALLET_KEYFILE` set and no bundler,
`agent-signer` sends `EntryPoint.handleOps([operation], beneficiary)` as an
ordinary transaction from the gas wallet, with the gas wallet as
beneficiary. Before sending, it has the node estimate the transaction's
gas, which runs it: an operation that fails validation makes that estimate
revert with the EntryPoint's reason, `agent-signer` prints the reason, and
nothing is sent and no gas is spent [V `chain.rs`, the error branch after
`handleOps(...).send()`; section 8: the block number does not move].

**Through a bundler.** With `BUNDLER_URL` (or `--bundler`) the operation
goes over the bundler's JSON-RPC [V `signer/crates/agent-signer/src/bundler.rs`]:

1. `eth_estimateUserOperationGas`, with a placeholder signature of the real
   one's length. The bundler's three gas figures replace the CLI's own,
   each under a ceiling: twice the CLI's figure for the two limits, and for
   `preVerificationGas` twice the larger of the CLI's figure and what the
   operation's bytes cost. The verification limit gets 20% on top. Fees
   come from the bundler when it publishes them, up to twice the node's
   `maxFeePerGas`, or up to the config's `bundlerFeeFloorWei` where the
   owner set one.
2. The hash is computed over the final fields and the chip signs once.
3. `eth_sendUserOperation`; the hash the bundler returns must be the one
   computed.
4. `eth_getUserOperationReceipt`, asked every two seconds for up to 120.
   Of the bundler's answer one thing is read: the transaction it names.
5. That transaction's receipt is read from the chain's own node, and the
   outcome is the EntryPoint's `UserOperationEvent` in it for this
   operation's hash, sender and nonce: whether it ran, its block and its
   gas. A log of another contract with the event's form is passed over.

A bundler can delay or drop an operation. It cannot change one: the
signature covers every field. The bounds in step 1 are there because the
gas figures are the one thing a bundler proposes, and they pay it
([`FAQ.md`](FAQ.md#do-i-need-a-bundler-or-a-gas-wallet)).

Nor is its word on the outcome taken, in either direction (AK8-06 of the
eighth audit). A bundler that reports an operation included which the
chain does not show, or shows in no event of the EntryPoint's, gets "it
may still be included" from the CLI, never "included". A bundler that
answers with a refusal has the signed operation all the same, so the CLI
asks the chain: if the operation is there, the command reports it as
made; if it is not, the command fails with the bundler's reason and names
the nonce a retry passes (`--nonce`), under which the two cannot both run
[V `calls_with_rules_under_a_mandate`, `sponsored_and_bundled`,
`an_operation_not_read_is_never_taken_for_no_charge`].

### The EntryPoint's two phases

`handleOps` takes a list of operations and goes through it twice
[V `account-abstraction/contracts/core/EntryPoint.sol`].

**Phase 1, validation**, for each operation in turn:

1. The hash, and the **prefund**: the most the operation can cost,
   `(verificationGasLimit + callGasLimit + preVerificationGas + the
   paymaster's two limits) × maxFeePerGas`.
2. If `initCode` is not empty, the account is created (`AA1x` errors).
3. `account.validateUserOp(operation, userOpHash, missingAccountFunds)`,
   with `verificationGasLimit` as its gas. A revert is `AA23 reverted`.
4. The prefund is taken from the account's deposit at the EntryPoint
   (`AA21` if it is short), or from the paymaster's.
5. The nonce's sequence must be the next for its key (`AA25`), and moves on.
6. With a paymaster: `paymaster.validatePaymasterUserOp` (`AA3x`).
7. The account's answer is read: a failed signature is `AA24 signature
   error`; a time window that does not contain the block's time is `AA22
   expired or not due`. The EntryPoint is the one that reads the clock.

One failure here reverts the whole transaction.

**Phase 2, execution**, after every operation has validated:

8. The EntryPoint calls the account with `callData`, with `callGasLimit` as
   its gas. If this call reverts, the transaction does not: the operation is
   recorded as failed and its gas is still paid.
9. The actual gas cost is computed, the rest of the prefund goes back to
   the deposit, and `UserOperationEvent` is emitted.
10. The beneficiary receives the gas cost of all operations.

### What a bundler simulates, and why

A bundler pays for the `handleOps` transaction and is repaid from the
operations in it. An operation that fails validation on chain reverts the
bundle and repays nothing [V `EntryPoint.sol`, `FailedOp`]. So a bundler
runs each operation's validation off chain before accepting it, and has to
know that the result will hold in the block. That is what ERC-7562 is for:
it restricts what validation may depend on [I: the purpose as the standard
states it; this repository tests the rules, not a bundler's motives].

## 6. What validation runs, and under which rules (ERC-7562)

```mermaid
flowchart TB
    EP["EntryPoint"] -->|"validateUserOp(operation, hash, missing funds)"| K["the account (Kernel):<br/>the nonce says who validates"]
    K -->|"type 0x02: the agent"| AP["AgentPolicy.checkUserOpPolicy<br/>window, calls, limits, budget"]
    AP -->|"refused"| X1["PolicyFailed:<br/>AA23 at the EntryPoint"]
    AP -->|"a time window"| PS["P256Signer.checkUserOpSignature<br/>r, s against the agent key"]
    K -->|"type 0x00: root"| PV["P256Validator.validateUserOp<br/>r, s against the owner key"]
    PS --> PC["P-256 precompile,<br/>or the fallback verifier"]
    PV --> PC
    PC --> KC["Kernel: permission installed and not revoked,<br/>its selector granted, missing funds paid"]
    KC --> T["EntryPoint: signature good?<br/>inside the window now?"]
    T -->|"no"| X2["AA24 or AA22"]
    T -->|"yes"| E["execution"]
```

### The path, in order

For an operation of the agent [V Kernel's `Kernel.sol`, `validateUserOp`,
and `ValidationManager.sol`, `_validateUserOp`; `contracts/src/AgentPolicy.sol`,
`checkUserOpPolicy`; `contracts/src/P256Signer.sol`]:

1. **EntryPoint → account.** Only the EntryPoint may call `validateUserOp`.
2. **Kernel reads the nonce**: type `0x02` and the permission id.
3. **Kernel → `AgentPolicy.checkUserOpPolicy(id, operation)`**, which checks,
   in this order:
   - the mandate is installed for this account and id;
   - the mandate's time window, and under a budget period the period the
     operation names;
   - `callData` is `execute` with one call or a batch, and every call in it
     is on the allow-list by target and selector, is not a forbidden target
     (the account itself, Permit2, the policy outside its own entry
     points), and keeps the token rules when the target is a limited token;
   - the value moved is within `maxValuePerOp`;
   - no allowance granted in the operation is left open;
   - who pays the gas: with no paymaster, the operation's maximum gas cost
     is added to the value;
   - the sum fits what is left of `budget`, and `spent` grows by it.

   It answers with the time window the operation is good in, or with a
   failure. Kernel turns a failure into the revert `PolicyFailed(0)`, which
   also undoes what the policy counted.
4. **Kernel → `P256Signer.checkUserOpSignature(id, operation, userOpHash)`**,
   with `r ‖ s` as the signature. The signer loads the key stored for this
   id and account and verifies. A wrong signature is answered as a failure,
   not a revert (the EntryPoint then says `AA24`).
5. **Kernel's own checks**: the permission has not been uninstalled or
   revoked, and the function `callData` calls (`execute`) was granted to it.
   It then pays the EntryPoint the missing funds from the account's balance.
6. **Back at the EntryPoint**: the failure flag and the window, against the
   block's time.

For the owner the nonce is of type root, and steps 3 and 4 are one call,
`P256Validator.validateUserOp(operation, userOpHash)`: a 64-byte signature
against the key stored for the account. No policy runs: root may do
anything [V `contracts/src/P256Validator.sol`].

### What ERC-7562 forbids, and how the modules stay inside

A rule-enforcing bundler traces the validation and applies rules. The ones
that shape this project, as that checker applies them to recorded traces
[V [`scripts/erc7562/README.md`](../scripts/erc7562/README.md)]:

| Rule | How the modules keep it |
|---|---|
| No banned opcode, and the one that reads the block's time is banned: a test policy that reads `TIMESTAMP` is refused as "banned opcode" | No module reads the clock in validation. The mandate's window is *returned* to the EntryPoint, which enforces it. Under a budget period the operation names its period in the policy's part of the signature, and the policy answers with that period's window [V `AgentPolicy.sol`, `_enterPeriod`] |
| A contract called in validation may touch only storage that belongs to the account: slots of the form `keccak(account ‖ x) + n` with a small `n`. Transient storage counts as storage | Every mapping of the modules has the account as its innermost key, so every slot has that form [V `contracts/src/policy/PolicyStorage.sol`; `P256Signer.sol`; `P256Validator.sol`]. The policy's sums per operation are in transient storage under the same form |
| So nothing global may be read: no registry, no switch for everyone | A judge or a venue decoder is pinned in each mandate by address and code hash, asked by `STATICCALL`, and reads no storage; a module is paused per account ([`ARCHITECTURE.md`](ARCHITECTURE.md#storage-and-what-validation-may-read)) |
| In an operation with `initCode`, the modules' writes for the new account are allowed only when the factory it names is staked (STO-022) | The first operation names the staked `FactoryStaker` of the deployments file (ZeroDev's; on Arc testnet the project's own), not Kernel's factory [V `kernel.rs`, `init_code_staked`] |
| An unstaked paymaster may touch only the sender's storage | `WhitelistPaymaster` keeps one slot per account, `sponsorships[account]`, and runs no `postOp` [V `contracts/src/WhitelistPaymaster.sol`] |

This is checked, not assumed. `scripts/erc7562/` holds recorded traces with
the checker's verdicts, and CI replays every `handleOps` of the CLI's
local-chain tests under the bundler's tracer and fails on a slot that is not
the account's or on a banned opcode. The page also records that the keyless
public bundlers tried on Base Sepolia enforced none of the rules on
2026-11-20: an operation's inclusion there says nothing about them.

### The P-256 check: the precompile and the fallback

Both key modules verify through Solady's `P256.verifySignature(hash, r, s,
x, y)` [V `solady/src/utils/P256.sol`]:

1. A `STATICCALL` to the precompile at
   `0x0000000000000000000000000000000000000100` (RIP-7212; on Ethereum,
   EIP-7951) with the 160 bytes `hash ‖ r ‖ s ‖ x ‖ y`. It returns the
   number 1 for a valid signature and nothing otherwise.
2. If nothing came back and the chain is not known to have the precompile
   (no code at Solady's canary address), the same bytes go to Solady's
   verifier contract at `0x000000000000D01eA45F9eFD5c54f037Fa57Ea1a`: the
   same check in Solidity, at about 300k gas instead of 6,900 (3,450 at
   RIP-7212's price).
3. The signature counts only with `s ≤ n/2`.

On a chain with neither the precompile nor the verifier every signature
fails. A bundler's checker has to be told the precompile exists on the
network: that is the bundler's configuration, not the modules'
([`scripts/erc7562/README.md`](../scripts/erc7562/README.md)).

## 7. Execution and after

### The call runs, or reverts

The EntryPoint calls the account with `callData`. Kernel's `execute`
accepts the call because it comes from the EntryPoint, and makes the inner
call: the target sees the **account** as `msg.sender`, never the bundler.

If the inner call reverts, the transaction still succeeds. The operation is
recorded with `success = false`, its gas is paid, its nonce is used, and
what the policy counted in validation stays counted
[V `EntryPoint.sol`, `innerHandleOp`]. `agent-signer` therefore does not
take a transaction's success for the operation's: it finds the
`UserOperationEvent` with its hash and reports a failure unless `success`
is true [V `chain.rs`, `send_raw_at`].

### Who pays, and what the policy counts

Without a paymaster the account pays, through its **deposit** at the
EntryPoint [V `EntryPoint.sol`, `_validateAccountPrepayment`,
`_postExecution`; `Kernel.sol`, `validateUserOp`]:

1. In validation the EntryPoint tells the account how much the deposit
   lacks for the prefund, and the account sends that from its balance.
2. The prefund is taken from the deposit.
3. After execution the actual cost is `gas used × min(maxFeePerGas,
   maxPriorityFeePerGas + the block's base fee)`. The gas used includes
   `preVerificationGas` and a penalty of 10% of the unused `callGasLimit`.
4. The rest of the prefund returns to the deposit. It stays at the
   EntryPoint and pays for later operations.
5. The beneficiary (the bundler, or the gas wallet) receives the actual cost.

The mandate counts something else: the **maximum**. For an operation the
account pays for, `AgentPolicy` adds `(verificationGasLimit + callGasLimit +
preVerificationGas) × maxFeePerGas` and the value moved to `spent`, in
validation, and gives nothing back [V `AgentPolicy.sol`, `_maxGasCost`].
So `budget` is an upper bound on what the agent's operations can cost the
account, and it is used up faster than the account's balance falls.

With a paymaster the policy counts the value only, and `WhitelistPaymaster`
charges the operation's maximum cost to the account's sponsorship, also
without a refund. Token limits are counted in the same validation, per token
([`AGENT_CONFIG.md`](AGENT_CONFIG.md)).

### The events, and what `agent-signer` prints

| Event | From | Says |
|---|---|---|
| `BeforeExecution()` | EntryPoint | validation of the whole bundle passed |
| the target's own events | the target | what the call did |
| `UserOperationEvent(userOpHash, sender, paymaster, nonce, success, actualGasCost, actualGasUsed)` | EntryPoint | the operation's outcome and what it paid |
| `UserOperationRevertReason(userOpHash, sender, nonce, revertReason)` | EntryPoint | why the inner call reverted, when it did |

A first operation adds the events of the account's creation
([section 8](#the-first-operation-creates-the-account)).

`agent-signer` prints its progress on standard error: `nonce`, `gas limits`,
`path` (which key, which validation path), `gas paid by`, `userOpHash`,
`delivery`. The result goes to standard output: `included: tx … (block …,
… gas)`, or with `--json` one line with `account`, `userOpHash`, `nonce`,
`tx`, `block`, `gasUsed`.

### On an explorer

Open the transaction `agent-signer` printed:

- **From** is the bundler or the gas wallet, **To** is the EntryPoint, and
  the function is `handleOps`. The account is not the sender.
- In the **logs**, `UserOperationEvent` names the account as `sender`,
  carries the user operation hash as its first indexed field, and says
  `success`. The target's events are between `BeforeExecution` and it.
- The **internal calls** show EntryPoint → account → target.
- The **account's** page shows a 61-byte proxy. Its activity is under
  internal transactions, since it never sends a transaction itself [I: how
  an explorer lays this out; the facts are the receipt's and the trace's].

What the chain enforces for the account is read with `agent-signer
permission show` and `account status`. To replay a transaction locally:
`cast run --evm-version osaka <tx>`; without the flag the local EVM has no
P-256 precompile and shows `AA24` for an operation the chain accepted
([`ARCHITECTURE.md`](ARCHITECTURE.md#roadmap), lessons of phase 3).

## 8. A hello world, with real values

One account, two operations: the first creates the account, the second is
the hello world, a call of `increment()` on the demo counter, followed
field by field.

**These values are from a local chain** (anvil 1.8.5 with the Osaka rules,
chain id 31337) **with software keys of the test build**, run on
2026-12-10. The keys are two fixed numbers in a file: such keys are for
tests only, a regular build refuses them, and they must never hold funds.
The contracts are the code of the CLI's test fixture
(`signer/crates/agent-signer/tests/fixtures/chain-code.json`: this
project's modules as built from the repository, and the EntryPoint, Kernel
and its factories as they stand on Base Sepolia), installed as the
integration tests install it (`tests/anvil_cli.rs`). Run again from a fresh
chain, with the commands exactly as this page gives them, it gave the same
addresses, hashes and signatures [V the commands below: the transaction
hashes repeat, and they cover the signatures].

The fixture was then as commit `226e396d0cb9b0a1698b829b1007c01e93bac88b`
left it: the policy at `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`, the
address and the code of the instance then current on the test networks.
The fixture now holds the policy of 2027-01-01, at
`0xa644A43C5D1AdF2fa719A3eF4892751fFA8918f8`
([`DEPLOYMENTS.md`](DEPLOYMENTS.md)). The mandate names its policy and the
account's address follows from the mandate, so with the fixture as it is
now the same commands give another account address and other hashes [I].
The values below are those of the run of 2026-12-10.

### The chain and the config

From the repository's root; needs `anvil` and `cast` (Foundry 1.8 or
later), `jq`, and Rust 1.94.1 or later:

```sh
(cd signer && cargo build -p agent-signer --features insecure-software-keys)

F=signer/crates/agent-signer/tests/fixtures/chain-code.json
W=$(mktemp -d)                                   # this run's files
anvil --hardfork osaka --config-out $W/anvil.json > /dev/null &
ANVIL=$!
export ETH_RPC_URL=http://127.0.0.1:8545         # for cast
until cast block-number > /dev/null 2>&1; do sleep 1; done
addr() { jq -r ".contracts.$1.address" $F; }

# 1. the code of the EntryPoint, Kernel, its factories and this project's modules
jq -r '.contracts[] | "\(.address) \(.code)"' $F |
  while read -r a c; do cast rpc anvil_setCode $a $c > /dev/null; done

# 2. the staked factory, as on the public chains: an owner for this copy
#    (anvil's second account), its approval of Kernel's factory, its stake
STAKER=$(addr kernelFactoryStaker); OWNER=0x70997970C51812dc3A010C7d01b50e0d17dc79C8
cast rpc anvil_setStorageAt $STAKER 0xffffffffffffffffffffffffffffffffffffffffffffffffffffffff74873927 \
  0x00000000000000000000000070997970C51812dc3A010C7d01b50e0d17dc79C8 > /dev/null
cast send --unlocked --from $OWNER $STAKER 'approveFactory(address,bool)' $(addr kernelFactory) true > /dev/null
cast send --unlocked --from $OWNER --value 0.1ether $STAKER 'stake(address,uint32)' $(addr entryPoint) 86400 > /dev/null

# 3. the deployments file, the gas wallet (anvil's first account) and the .env
jq '{chainId: 31337} + (.contracts | map_values(.address))' $F > $W/deployments.json
jq -r '.private_keys[0]' $W/anvil.json > $W/gas.key
printf 'RPC_URL=%s\nGAS_WALLET_KEYFILE=%s\n' $ETH_RPC_URL $W/gas.key > $W/.env

# 4. the agent config: two software keys (test build only), one allowed call
cat > $W/agent.json <<EOF
{
  "deployments": "deployments.json",
  "owner": { "software": "0x1100000000000000000000000000000000000000000000000000000000000001" },
  "ownerPublicKey": { "x": "0x9ede7b0c60c65b43413d82c649abf711df5721bc081158ce7f8e463e3cbe6812",
                      "y": "0xc85fdb66503dcf0c02bee9ae0f122593f3cfc42ece747f9e9ad823c4bf970613" },
  "agent": { "software": "0x1100000000000000000000000000000000000000000000000000000000000002" },
  "agentPublicKey": { "x": "0x2f23ebb1c38db28363df39984086922a0585f3fa7fd315d8925ebd1663548c9f",
                      "y": "0x689bdaa9d3c18660d3666e2e507f0bb1a485d2c002b1129f5a0c1a20d6ef51c9" },
  "permissionId": "0x68656c6f",
  "salt": "0x0",
  "policy": {
    "allow": [ { "target": "$(addr demoCounter)", "selector": "0xd09de08a" } ],
    "maxValuePerOp": "0",
    "budget": "10000000000000000",
    "validAfter": 0,
    "validUntil": 1830297600
  }
}
EOF

# 5. the CLI, with this run's files and none of the shell's own settings
cli() { env -u BASE_SEPOLIA_RPC_URL -u RPC_URL -u BUNDLER_URL -u GAS_WALLET_KEYFILE -u GAS_TOKEN_PAYMASTER \
          signer/target/debug/agent-signer "$@" --agent $W/agent.json --env-file $W/.env; }
```

The mandate: the agent may call `increment()` (`0xd09de08a`) on the demo
counter, move no value, and spend at most 0.01 ETH on gas, until
2028-01-01 00:00:00 UTC (1830297600). When done: `kill $ANVIL; rm -rf $W`.

### The address, before anything exists

```console
$ cli account status
chain:          31337
kernel impl:    0xd6CEDDe84be40893d153Be9d467CD6aD37875b28
account:        0x58538f212933733560368a0F653C5489d9a0aE8a (derived from keys + mandate)
deployed:       false
permission:     0x68656c6f not installed
balance:        0 wei
ep deposit:     0 wei
gas wallet:     0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266
gas balance:    10000000000000000000000 wei
paymaster:      (not in deployments)
demo counter:   0x29da894F3E456CAC92b3EC76710524E74411E99f (count = 0)
```

`cli account init-data` prints what the address is computed from: the
factory `0x2577507b78c2008Ff367261CB6285d44ba5eF2E9`, the staker
`0xd703aaE79538628d27099B8c4f621bE4CCd142d5`, the salt (zero), `initData`
(1,796 bytes) and `initCode` (1,976 bytes). Decoded with `cast
calldata-decode 'initialize(bytes21,address,bytes,bytes,bytes[])'`,
`initData` is the table of [section 2](#what-initialize-installs) with
these values:

| Field | Value |
|---|---|
| `rootValidator` | `0x019b6f7a83e10f3360af6b34f672c0ac5295f72d63`: type `0x01`, then `P256Validator` |
| `validatorData` | the owner's `x ‖ y`, as in the config |
| `initConfig[0]` | `installValidations` (`0x9198bdf5`) for `0x0268656c6f` followed by 16 zero bytes, with nonce 1. The policy's entry names `0xA093527dD217A4BA397D611F3c3F161358fEEC9c` and carries the seven-parameter mandate; the signer's names `0xd88d25Ca3e042A28893781935756ee90Bc2d2769` and carries the agent's `x ‖ y` |
| `initConfig[1]` | `grantAccess` (`0xb9b82941`) of `0xe9ae5c53`, `execute`, to the same id |

The factory confirms the address [V `cast call`]:

```console
$ cast call $(addr kernelFactory) 'getAddress(bytes,bytes32)(address)' $(cli account init-data | sed -n 's/^initData: //p') $(cli account init-data | sed -n 's/^salt: *//p')
0x58538f212933733560368a0F653C5489d9a0aE8a
```

### The first operation creates the account

```console
$ cli account fund --wei 10000000000000000
funded 0x58538f212933733560368a0F653C5489d9a0aE8a with 10000000000000000 wei: tx 0x06c7bffd622beeff1a8a0b4d900a595961071546239c3e53a4d713cf9c126e42
$ cli demo
nonce:          0x268656c6f0000000000000000000000000000000000000000000000000000
gas limits:     verification 1500000, call 300000
WARNING: using a software Agent key — insecure, tests only
path:           permission (agent key)
gas paid by:    the account
userOpHash:     0xcf5d4a1dd2110eef4ff118cd05abc35908440032e8d9564d94c472b61224d811
delivery:       self-bundled via handleOps
included: tx 0xd1fcfe06c82e1ebe347c0de49e94c9301b14e59bdbc64855ff5406a0eedfd612 (block 4, 736427 gas)
counter:  0 -> 1
```

`demo` is `op send` with the counter's `increment()` as the call. The
account did not exist, so the operation carried `initCode`. What the
transaction did, in order, from its trace and receipt [V `cast run
--evm-version osaka` and `cast receipt` of
`0xd1fcfe06c82e1ebe347c0de49e94c9301b14e59bdbc64855ff5406a0eedfd612`]:

| # | Call | Event |
|---|---|---|
| 1 | EntryPoint → SenderCreator `0xEFC2c1444eBCC4Db75e7613d20C6a62fF67A167C` → `FactoryStaker.deployWithFactory` → `KernelFactory.createAccount`: the proxy is created at the account's address | |
| 2 | factory → account: `initialize`; the root is set | `RootValidatorUpdated` (account) |
| 3 | account → `P256Validator.onInstall` | `P256KeyRegistered(account, x, y)`, `ModuleInstalled(1, validator)` |
| 4 | account → itself: `installValidations` → `AgentPolicy.onInstall` → `PolicyInstall.onInstall` by DELEGATECALL | `AgentPolicySet(account, id, validUntil 1830297600, maxValuePerOp 0, budget 10000000000000000)`, `ModuleInstalled(5, policy)` |
| 5 | account → `P256Signer.onInstall` | `P256SignerRegistered(account, id, x, y)`, `ModuleInstalled(6, signer)` |
| 6 | account → itself: `grantAccess` | `SelectorSet(0xe9ae5c53, id, true)` |
| 7 | back in the EntryPoint | `AccountDeployed(userOpHash, account, factory = the staker, paymaster = 0)` |
| 8 | EntryPoint → account: `validateUserOp` → `AgentPolicy.checkUserOpPolicy` → `P256Signer.checkUserOpSignature` → the precompile. The account sends the EntryPoint the whole prefund, 2,912,345,249,100,000 wei | `Deposited(account, 2912345249100000)` |
| 9 | EntryPoint → account: `execute` → counter: `increment()` | `BeforeExecution`, `Incremented(account, 1)` |
| 10 | settlement: the gas wallet receives 527,186,833,417,408 wei | `UserOperationEvent` with `success` = true, `actualGasCost` = 527186833417408, `actualGasUsed` = 785978 |

The account now has code: 61 bytes, a proxy whose ERC-1967 implementation
slot holds Kernel, `0xd6CEDDe84be40893d153Be9d467CD6aD37875b28`
[V `cast code`, `cast storage`]. Of the 0.01 ETH it was funded with,
7,087,654,750,900,000 wei are still its balance and 2,385,158,415,682,592
wei are its deposit at the EntryPoint: the prefund less the actual cost
[V `cli account status`].

### The hello world

```console
$ cli op send --target 0x29da894F3E456CAC92b3EC76710524E74411E99f --data 0xd09de08a --json
nonce:          0x268656c6f0000000000000000000000000000000000000000000000000001
gas limits:     verification 300000, call 150000
WARNING: using a software Agent key — insecure, tests only
path:           permission (agent key)
gas paid by:    the account
userOpHash:     0x2b897866c1d50f5b7d5e310a81a3629738958f5d9d335d9d02943674d2c3c263
delivery:       self-bundled via handleOps
{"account":"0x58538f212933733560368a0F653C5489d9a0aE8a","userOpHash":"0x2b897866c1d50f5b7d5e310a81a3629738958f5d9d335d9d02943674d2c3c263","nonce":"0x268656c6f0000000000000000000000000000000000000000000000000001","tx":"0xb669d36963990d9bc5d219d9cbde18a885c31d6305b4891d7668ca10ad2849d5","block":5,"gasUsed":173561}
```

The CLI prints the user operation hash and the transaction; the other
values below are read from the chain with `cast`.

**1. The call.** Target `0x29da894F3E456CAC92b3EC76710524E74411E99f`,
value 0, data `0xd09de08a` (`cast sig 'increment()'`).

**2. The call, wrapped** into `callData`, 164 bytes:

```
e9ae5c53                                                          execute(bytes32,bytes)
0000000000000000000000000000000000000000000000000000000000000000  execMode: one call
0000000000000000000000000000000000000000000000000000000000000040  where executionCalldata begins
0000000000000000000000000000000000000000000000000000000000000038  its length: 56 bytes
29da894f3e456cac92b3ec76710524e74411e99f                          target
0000000000000000000000000000000000000000000000000000000000000000  value
d09de08a                                                          data: increment()
0000000000000000                                                  padding to a whole word
```

**3. The operation**, as the transaction carries it [V `cast
calldata-decode` of the transaction's input]:

| Field | Value |
|---|---|
| `sender` | `0x58538f212933733560368a0F653C5489d9a0aE8a` |
| `nonce` | `0x000268656c6f0000000000000000000000000000000000000000000000000001` |
| `initCode` | empty |
| `callData` | the 164 bytes above |
| `accountGasLimits` | `0x000000000000000000000000000493e0000000000000000000000000000249f0`: 300,000 and 150,000 |
| `preVerificationGas` | 100,000 |
| `gasFees` | `0x000000000000000000000000000000010000000000000000000000004ff55bbf`: 1 wei and 1,341,479,871 wei |
| `paymasterAndData` | empty: the account pays |
| `signature` | 65 bytes, below |

The nonce, read as Kernel reads it (the CLI prints it as a number, without
its leading zeros):

```
00                                        mode
02                                        type: a permission
68656c6f00000000000000000000000000000000  the permission id, then zeros
0000                                      nonce key
0000000000000001                          sequence: this permission's second operation
```

**4. The hash**, by hand:

```sh
ACC=0x58538f212933733560368a0F653C5489d9a0aE8a
NONCE=0x000268656c6f0000000000000000000000000000000000000000000000000001
ZERO=0x0000000000000000000000000000000000000000000000000000000000000000
CALLDATA=$(cast calldata 'execute(bytes32,bytes)' $ZERO $(cast concat-hex $(addr demoCounter) $ZERO 0xd09de08a))
LIMITS=0x000000000000000000000000000493e0000000000000000000000000000249f0
FEES=0x000000000000000000000000000000010000000000000000000000004ff55bbf
EMPTY=$(cast keccak 0x)
INNER=$(cast keccak $(cast abi-encode 'f(address,uint256,bytes32,bytes32,bytes32,uint256,bytes32,bytes32)' \
  $ACC $NONCE $EMPTY $(cast keccak $CALLDATA) $LIMITS 100000 $FEES $EMPTY))
cast keccak $(cast abi-encode 'f(bytes32,address,uint256)' $INNER $(addr entryPoint) 31337)
```

```
0x2b897866c1d50f5b7d5e310a81a3629738958f5d9d335d9d02943674d2c3c263
```

The same as the CLI printed, and as `EntryPoint.getUserOpHash` answers for
these fields. On the way: `keccak256(callData)` is
`0x55e2799a15aa235ecb904016a680368460b107cb78178f86ba1d4428c618cce6` and
`inner` is `0x1e48079035038fcae1477ae148b0672d5760757d6750c0c15edb7d8a88609a12`.

**5. The signature.** The agent key signed those 32 bytes. The field:

```
ff                                                                the signer's part follows
5ad10bbc4afa8ee7093b3a29c46adfd831bbc8c0356e605792ab528c3cf8c984  r
335765ea712bdac181b39f9462867996aab1e17f9d6e027b3a786d6987ec81fa  s
```

`s` is below `n/2`
(`0x7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8`).
Anyone can check the signature against the public key, here by asking the
chain's precompile directly:

```console
$ HASH=0x2b897866c1d50f5b7d5e310a81a3629738958f5d9d335d9d02943674d2c3c263
$ R=0x5ad10bbc4afa8ee7093b3a29c46adfd831bbc8c0356e605792ab528c3cf8c984
$ S=0x335765ea712bdac181b39f9462867996aab1e17f9d6e027b3a786d6987ec81fa
$ X=0x2f23ebb1c38db28363df39984086922a0585f3fa7fd315d8925ebd1663548c9f
$ Y=0x689bdaa9d3c18660d3666e2e507f0bb1a485d2c002b1129f5a0c1a20d6ef51c9
$ cast call 0x0000000000000000000000000000000000000100 $(cast concat-hex $HASH $R $S $X $Y)
0x0000000000000000000000000000000000000000000000000000000000000001
```

With one bit of the hash changed the precompile returns nothing.

**6. The transaction** [V `cast tx`]: from the gas wallet
`0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266`, to the EntryPoint, an
ordinary type-2 transaction with the gas wallet's own nonce 2 and a gas
limit of 318,308. Its input is `handleOps` (`0x765e827f`) with a list of
one operation and the gas wallet as beneficiary. Its hash is
`0xb669d36963990d9bc5d219d9cbde18a885c31d6305b4891d7668ca10ad2849d5`. The
transaction's own signature is the gas wallet's; the account's authority is
the P-256 signature inside.

**7. Inside the transaction** [V `cast run --evm-version osaka`; the
trace prints addresses and arguments in full, and they are replaced by
their names here; gas is in brackets]:

```
[149953] EntryPoint::handleOps
  ├─ [98483] account::validateUserOp(operation, userOpHash, missing funds: 0)
  │   ├─ [93571] Kernel::validateUserOp  [delegatecall]
  │   │   ├─ [30433] AgentPolicy::checkUserOpPolicy(id, operation with an empty signature)
  │   │   │   └─ ← 0x00000000000000006d1820000000000000000000000000000000000000000000
  │   │   ├─ [12459] P256Signer::checkUserOpSignature(id, operation with the signature r ‖ s, userOpHash)
  │   │   │   ├─ [6900] PRECOMPILES::p256Verify(userOpHash, r, s, x, y)  [staticcall]
  │   │   │   │   └─ ← true
  │   │   │   └─ ← 0, as 32 zero bytes
  │   └─ ← 0x00000000000000006d1820000000000000000000000000000000000000000000
  ├─ emit BeforeExecution()
  ├─ [17379] EntryPoint::innerHandleOp
  │   ├─ [11562] account::execute(execMode, target ‖ value ‖ data)
  │   │   ├─ [11274] Kernel::execute  [delegatecall]
  │   │   │   ├─ [6780] DemoCounter::increment()
  │   │   │   │   ├─ emit Incremented(by: account, count: 2)
  │   ├─ emit UserOperationEvent(success: true, actualGasCost: 142819643357356, actualGasUsed: 241652)
  ├─ [0] gas wallet::receive{value: 142819643357356}()
```

Three things to see:

- Kernel gave the policy an empty signature and the signer the 64 bytes
  `r ‖ s`, as [section 4](#the-signature-field-as-the-account-expects-it)
  says.
- The policy's answer is a time window and no failure: `validAfter` 0,
  `validUntil` `0x00006d182000` = 1830297600, the mandate's own. The
  signer's answer is 0, success.
- `missing funds` is 0: the deposit left by the first operation covers this
  one's prefund.

**8. The receipt** [V `cast receipt`]: status 1, 173,561 gas, three logs:

| Log | From | Decoded |
|---|---|---|
| `BeforeExecution` | EntryPoint | |
| `Incremented` | the counter | `by` = the account, `count` = 2 |
| `UserOperationEvent` | EntryPoint | `userOpHash` as above, `sender` = the account, `paymaster` = 0, `nonce` as above, `success` = true, `actualGasCost` = 142,819,643,357,356 wei, `actualGasUsed` = 241,652 |

**9. The money.**

| | wei |
|---|---|
| The prefund: (300,000 + 150,000 + 100,000) × 1,341,479,871 | 737,813,929,050,000 |
| The actual cost: 241,652 gas × 591,013,703 (the block's base fee plus the 1 wei tip) | 142,819,643,357,356 |
| The account's deposit before and after | 2,385,158,415,682,592 → 2,242,338,772,325,236 |
| What the mandate counted for this operation: the prefund | 737,813,929,050,000 |
| The mandate's `spent` after both operations, of a `budget` of 10,000,000,000,000,000 | 3,650,159,178,150,000 |

The 241,652 gas are 115,771 measured in validation, 100,000 of
`preVerificationGas`, about 12,090 of execution and about 13,791 of penalty
for the unused `callGasLimit`. The gas wallet paid 102,576,929,306,383 wei for
the transaction (173,561 gas) and received the 142,819,643,357,356 wei.
The mandate counted about five times what the account paid, as
[section 7](#who-pays-and-what-the-policy-counts) says
[V `cast call` of `EntryPoint.balanceOf` and `AgentPolicy.configs`; `cli
permission show` prints `spent  chain 3650159178150000`].

### The same request, outside the mandate

```console
$ cli op send --target 0x000000000000000000000000000000000000dEaD --wei 1
nonce:          0x268656c6f0000000000000000000000000000000000000000000000000002
gas limits:     verification 300000, call 150000
WARNING: using a software Agent key — insecure, tests only
path:           permission (agent key)
gas paid by:    the account
userOpHash:     0x04befc750e9728dc0edd7d39bd17079f4b9bd58bc889d56c6aa3dccd190b52d0
delivery:       self-bundled via handleOps
Error: EntryPoint rejected the operation: AA23 reverted (op 0), inner revert 0x3e4983f60000000000000000000000000000000000000000000000000000000000000000
```

The chip signed it: it signs any hash. The account refused it:
`0x3e4983f6` is Kernel's `PolicyFailed(uint256)`, with index 0, the
permission's first policy, `AgentPolicy`. The refusal came from the node's
simulation of the transaction, so nothing was sent: the chain is still at
block 5, and the permission's next nonce is still the one printed here
[V `cast block-number`; `EntryPoint.getNonce`].

### The same on Base Sepolia

The first operation of an account on Base Sepolia whose agent key is in a
Mac's Secure Enclave, from the record in
[`SECURE_ENCLAVE.md`](SECURE_ENCLAVE.md#base-sepolia-step-8): the same
command, `demo`, on a public test network with a key in a chip.

- account `0xD62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628`
- user operation hash
  `0x0893b341617b0b849fd55a683d8095ae544e0d7fcba92564405cf3b798f84cfc`
- transaction
  [`0xc431bafe3588431c82b96aac7318c3c4340e16be784322bba5d801f3a401300c`](https://sepolia.basescan.org/tx/0xc431bafe3588431c82b96aac7318c3c4340e16be784322bba5d801f3a401300c),
  block 48414001, 664,572 gas

Its receipt, read from a public RPC on 2026-12-10 [V `cast receipt
--rpc-url https://sepolia.base.org`]: status 1, to the EntryPoint, and
thirteen logs, the same thirteen events in the same order as the local
first operation above. `UserOperationEvent` carries that hash, `success` =
true, `actualGasCost` = 4,416,390,000,000 wei, `actualGasUsed` = 736,065;
the counter's event says 27. Two differences from the local run: the
modules are the instances of that date, kept in
[`DEPLOYMENTS.md`](DEPLOYMENTS.md) as earlier instances, and
`AccountDeployed` names Kernel's factory itself, since the run is from
before the first operation went through the staked factory.

## 9. Where it differs

- **A Safe owned by the account.** The agent's call is the Safe's
  `execTransaction`. `op send --safe-nonce <n>` sends a batch of two calls:
  `SafeNonceAssert.check(safe, n)`, then the Safe transaction. The policy
  admits a Safe transaction only right after that guard, asks the mandate's
  shape judge where the inner call lies, and judges the inner call as the
  Safe will make it. A retry reverts at the guard instead of running twice.
  [`ERC1271.md`](ERC1271.md#variant-1--safe-pass-through-implemented),
  [`ARCHITECTURE.md`](ARCHITECTURE.md#validation-of-one-operation).
- **An x402 payment.** Two signatures by the agent key, and only the first
  is an operation. First an operation calls `AgentPolicy.x402Authorize`,
  and validation charges the amount to the token's limit. Then the key
  signs the payment authorization itself, a message, which goes to the
  server. When the token asks the account whether it signed
  (`isValidSignature`), the policy says yes for what was registered, an
  authorization or an order, and for nothing else.
  [`ERC1271.md`](ERC1271.md#x402--registered-authorizations-implemented-since-agentpolicy-v6).
- **A sponsored operation.** With `--sponsored`, `paymasterAndData` names
  the `WhitelistPaymaster`. The prefund comes from the paymaster's deposit,
  the EntryPoint asks the paymaster in validation, and the paymaster
  charges the account's sponsorship. The policy counts only the value
  against the budget. The account then needs no native token.
  [`CONTRACTS.md`](CONTRACTS.md#whitelistpaymaster),
  [`FAQ.md`](FAQ.md#who-pays-for-gas). Gas paid in a token through another
  party's paymaster: [`CIRCLE.md`](CIRCLE.md).
- **The owner's operations (root).** The nonce's key is 0, the signature is
  `r ‖ s`, and `P256Validator` checks it against the owner key. No policy
  runs. This is how the mandate is installed, rotated and revoked: an
  operation whose calls go to the account itself (`installValidations`,
  `grantAccess`, `uninstallValidation`). `agent-signer` opens the owner key
  for these commands only, and checks before it signs that it is the key
  the chain holds as root.
  [`AGENT_CONFIG.md`](AGENT_CONFIG.md#which-commands-read-what-and-what-they-change),
  [`KEY_POLICY.md`](KEY_POLICY.md).
- **Recovery.** The recovery key has a validator of its own,
  `P256RecoveryValidator`, which the owner installs and grants one function
  of the account: `changeRootValidator`. `owner recover` is an operation
  whose nonce names that validator and whose `callData` is that one call.
  The validator accepts it only as the takeover to itself, byte for byte:
  Kernel would make any validator the call names the root (#816).
  After it the recovery key is root and hands root to a new owner key.
  [`RESILIENCE.md`](RESILIENCE.md), [`RECOVERY_DRILL.md`](RECOVERY_DRILL.md).
- **The hybrid experiment** (a second, post-quantum signature beside the
  P-256 one) exists in [`experimental/hybrid`](../experimental/hybrid/README.md)
  and is outside every release: [`POST_QUANTUM.md`](POST_QUANTUM.md).
