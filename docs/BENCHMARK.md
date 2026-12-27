# Gas benchmark: what authorization costs

Reproduces the measurement in Y. Madhwal's reference paper — one logging
event, payload sizes from 10 bytes to 100 kB, local execution gas, every
path warmed up before recording — for the paper's three EOA-submitted
methods and for this project's agent path.

| Method | What is checked | Who submits |
|---|---|---|
| address-only | the sending EOA is on an allow-list | an EOA |
| k1 signature | an independent secp256k1 signature over the payload (`ecrecover`) | an EOA |
| p256 signature | an independent P-256 signature over the payload (RIP-7212 via Solady `P256`) | an EOA |
| p256 agent account + paymaster | **ours**: EntryPoint v0.7 → Kernel v3.3 → `AgentPolicy` + `P256Signer` permission → `execute` → logger, gas paid by `WhitelistPaymaster` | `handleOps`, self-bundled |

The paper's fourth bar was secp256k1 account abstraction against a *mock*
EntryPoint; ours is P-256 against the real one, with a policy module in the
validation path and a real paymaster.

## Results (execution gas, warm, forge local)

`forge test --evm-version osaka --match-contract GasBenchmark -vv` → `contracts/benchmarks/gas.json`

Forge from 1.8 prices the P-256 precompile as EIP-7951 does: 6,900 gas,
Ethereum's price since Osaka. RIP-7212 set 3,450, and on a chain that
charges that, both P-256 columns are 3,450 lower. [V: the two
specifications; against the run of 2026-11-24, the p256 column moved by
exactly 3,450 at every payload size and the address-only and k1 columns did
not move]

| payload | address-only | k1 signature | p256 signature | p256 agent + paymaster |
|---:|---:|---:|---:|---:|
| 10 B | 3,443 | 7,402 | 10,883 | 92,465 |
| 100 B | 4,258 | 8,264 | 11,719 | 93,460 |
| 1 kB | 11,826 | 16,090 | 19,545 | 102,647 |
| 10 kB | 88,868 | 96,074 | 99,885 | 196,412 |
| 100 kB | 956,236 | 1,026,826 | 1,068,223 | 1,304,468 |

The table is the measurement of 2026-11-29. `gas.json` holds the newest one,
of the source since its contracts are compiled through the IR
([`ARCHITECTURE.md`](ARCHITECTURE.md#what-it-costs)): 90,448 in the agent
column at 10 B, the other columns within 150 gas of the table up to 100 B. At
100 kB the two columns that check a signature in `Logger` are 6% higher.

The agent column is the measurement of the policy
deployed on 2026-11-28 (source `0359e51`), at EIP-7951's price; at
RIP-7212's it is 89,015 at 10 B. The source of 2026-11-24 measured 86,016
at 10 B at RIP-7212's price, so the changes since, the division of the
policy ([#251](https://github.com/postcryptum-research/agent-keys/issues/251)) among them, cost about 3,000 gas per operation [I: the
difference, with one P-256 check per operation]. That source already held
a budget per period and orders through a venue's decoder
([#80](https://github.com/postcryptum-research/agent-keys/issues/80)), and
a mandate that uses neither pays 2,793 gas per operation: 2,532 for the
notes they keep for each operation and 261 for the check that the target
is no venue of the account (measured warm; the first call to a target in
a transaction reads a cold slot, 2,100 more on chain). The figures that follow are all at RIP-7212's price. The instance deployed on 2026-11-21 measured
83,223 at 10 B. That instance is one step after the one of 2026-11-20: its
storage is laid out so that every slot validation touches belongs to the
account under ERC-7562 ([#83](https://github.com/postcryptum-research/agent-keys/issues/83)),
663 gas per operation for the extra hashing. Over the instance of
2026-11-10, it knows payee
lists ([#66](https://github.com/postcryptum-research/agent-keys/issues/66)),
288 gas per operation here, holds a token's per-operation cap for the
whole operation and not per call
([#76](https://github.com/postcryptum-research/agent-keys/issues/76)), 402
gas, and refuses Permit2 as a target, 49 gas (the earlier instance measured
81,821 at 10 B on 2026-11-10). The forbidden-target guard costs 141 gas per
operation.

Execution gas is what the call consumes as seen from the caller. A
transaction additionally pays 21,000 base plus calldata (16 gas per non-zero
byte): about 22.8k for the 10-byte calls, as `gas.json` records it
(`intrinsicCalldataEstimate`). That estimate counts every byte as non-zero,
so it is an upper estimate, and it is the same for all four methods: the
agent path's outer transaction also carries the UserOperation envelope,
which is not measured here. With the estimate added, the 10-byte rows are
roughly 26k / 30k / 34k / 115k (26k / 30k / 30k / 112k at RIP-7212's price) — the same shape as the paper's
29,158 / 35,723 / 42,603 / 92,158.

## What the numbers say

**A hardware key costs little extra.** Where the precompile has RIP-7212's
price, P-256 verification is 7,433 gas against 7,402 for `ecrecover`, 31
gas apart; at EIP-7951's price, Ethereum's since Osaka, it is 10,883, 3,481
more. In the paper the
P-256 path cost 6,880 gas more than secp256k1 (and 13,445 more than
address-only); that gap was the cost of verifying P-256 without the
precompile. On chains with the precompile (Base, OP-Stack, Polygon, zkSync, Scroll,
Linea; Ethereum via EIP-7951) the curve the secure elements speak costs, at
either price, at most half again as much as the one Ethereum was built on.

**The agent account costs about 89k gas per operation on top of a bare
call** (86k at RIP-7212's price). That buys: EntryPoint accounting and nonce management, Kernel's
validation routing, the policy check (allow-list, value cap, budget, expiry,
all read from storage), the P-256 signature check, paymaster validation and
settlement, and the account calling the target. The paper measured +63k for
secp256k1 AA with a mock EntryPoint and no policy; +23k at RIP-7212's price for a real EntryPoint
and a policy module is the price of the containment this project is about.

**Large payloads are the data's cost, not the authorization's.** At 10 kB
the authorization overhead is already a minority of the bill for the
signature methods (7k to 11k of 96k to 100k execution gas); for the agent path it is
about half of the execution gas (108k of 196k) and a minority only once the
transaction's calldata cost is counted; at 100 kB the
agent path pays 348k more than address-only because the real EntryPoint
hashes and copies the operation's calldata (the paper's mock did not), while
the signature methods pay 70–112k more for the same reason. The paper's
conclusion stands and is sharper with a real EntryPoint: log compact
readings or commitments on-chain and keep large objects off-chain.

## On-chain reference points (Base Sepolia)

Whole `handleOps` transactions as reported by the receipts, self-bundled:

| operation | tx | gas used |
|---|---|---:|
| agent `increment()`, account pays | `0x00b95a898f5c1751928356f3514a47575d86cd318c6b18e6e183e7abd2fafc84` | 154,412 |
| agent `increment()`, paymaster pays | `0xae73b53d17b74ad8c7b6d65f8cc98abd40c513a808b09764828dff8a3a5f2106` | 163,012 |
| sealed agent key, paymaster pays | `0xc8117420694a9c17d3c91a14df3ce70f00298d2bc0fcd38f55997c1bfc75db4b` | 180,100 |
| first operation, deploys the account | `0x785332105fd8085d50e542ff9f677eba964399bbc0d71333ddd71fed03e669bb` | 700,039 |
| owner rotates the agent permission | `0x4519a35b5acdc19ffe713326964b5214677825d11040684f9869adbd8b195370` | 451,053 |

These include the 21k base, calldata, and the EntryPoint's own bookkeeping
around the measured execution.

## Reproduce

```sh
cd contracts
forge test --evm-version osaka --match-contract GasBenchmark -vv
cat benchmarks/gas.json
```

The benchmark deploys the real EntryPoint v0.7 bytecode, Kernel v3.3, the
three modules and the paymaster locally; `--evm-version osaka` provides the
P-256 precompile, at EIP-7951's price.
