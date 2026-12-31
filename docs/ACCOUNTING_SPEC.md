# The mandate's accounting: a transition specification

## 1. Purpose and status

This document states the accounting of an agent's mandate under
`AgentPolicy`: the limits an owner installs, the counters the policy keeps
and every transition that moves a counter. It is written from the
documentation alone (`docs/`, `CHANGELOG.md`, the reports in `audits/`) and
not from the code, so that it can be held against the code: where the two
disagree, one of them is wrong or the docs have a gap. It is the first
step of issue #568 (priority 0). The model in Lean built from it, with the
properties of section 5 proven, is in
[`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md), with the replay of its
histories on the contract. The rules are those the
docs give for the policy deployed to the test networks on 2026-12-24 `[V
CONTRACTS.md, "AgentPolicy", Instances]`, and one the policy of 2026-12-31 has besides: a
venue's refund (4.12, #674), which the model has as well. Sections 2 to 9
but for 4.12 are that reading and were written without the code; section 10
holds them against the contract and was written with it open.

**Scope.** One installation of one permission of one account, and its
successor at a rotation. Out of scope, named and not specified: the venue
decoders and trading rules beyond what they charge; the allow-list and the
payee lists, except that a call they refuse is a refused charge; signatures,
keys and the ERC-1271 answer; the phone's review; recovery; the ERC-7562
rules; the bundler; the allowances an owner gives a spender or a paymaster.

**Marks.** `[V file, "section", part]`: a doc states the rule there. `[I]`:
inferred here. `[I, Qn]`: the reading chosen for open question n (section 8).

## 2. State

Amounts are natural numbers and arithmetic is exact `[I, Q8]`. `x'` is `x`
after a transition. `N` marks the native side. `a` ranges over the mandate's
limited assets: an ERC-20 token, or one id of an ERC-6909 contract, kept as a
token's limit under its own key `[V CONTRACTS.md, "AgentPolicy", Ids of an
ERC-6909 contract]`.

| Variable | Meaning | Unit | Range or width |
|---|---|---|---|
| `installed` | the id has a mandate (`validUntil != 0`) | boolean | |
| `epoch` | how many times the id was uninstalled on this policy | count | not stated |
| `validAfter`, `validUntil` | the mandate's window, both ends inclusive | Unix seconds | 48 bits; `validAfter < validUntil`, `validUntil > 0` |
| `period` | length of a budget window; 0: none, a budget is for the mandate's life | seconds | 32 bits |
| `capN` | most native value one operation may move (`maxValuePerOp`) | wei | 128 bits |
| `budgetN` | native budget per window, or for life (`budget`) | wei | 128 bits |
| `totalN` | native total over the mandate's life; 0: none | wei | 128 bits; needs `period > 0`; at least `budgetN` |
| `feeCap` | ceiling on an operation's `maxFeePerGas`; 0: none (a shorter install form) | wei per gas | 1 to 2^64 - 1 |
| `pm[p]` | for a paymaster `p` the mandate names: `sponsor`, or `(tok, price)` | `price`: units of `tok` per 10^18 wei | at most four; `price` 1 to 2^88 - 1; `tok` limited |
| `face` | none, or `(f, d)`: the ERC-20 that moves the native balance, and its decimals; `scale = 10^(18 - d)` | | `d <= 18`; `f` a limited token |
| `cap[a]`, `budget[a]` | most of `a` in one operation; budget of `a` per window, or for life | units of `a` | 128 bits (stated for an id) |
| `total[a]` | total of `a` over the mandate's life; 0: none | units of `a` | needs `period > 0`; at least `budget[a]`; width not stated |
| `x402[a]` | the token's signing domain is installed: x402 payments on | boolean | tokens only |
| `spentN`, `seenN` | native amount charged, and the window it counts for (`periodSeen`) | wei; window index | `seenN`: 48 bits, never falls; `spentN`: not stated |
| `totalSpentN` | native amount charged over the installation's life, less refunds | wei | not stated |
| `spent[a]`, `seen[a]` | the same pair for an asset (`TokenState.seen` is `seen[a]`) | units of `a`; window index | as the native pair |
| `totalSpent[a]` | amount of `a` charged over the installation's life, less refunds | units of `a` | not stated |
| `reg[g]` | record of the registered x402 authorization with EIP-712 digest `g`: `(tok, value, validBefore, chargedIn)`, or absent | units; seconds; window index | |
| `paid[p]` | record of what was paid at a venue from an operation's own approval and has not come back, `p` being the venue, the call and the token (4.12): `(sum, part, k)`, or absent | units; units; window index | `part <= sum`, 128 bits; `k`: 48 bits |
| `now` (environment) | the block's timestamp | Unix seconds | |
| `used[g]` (environment) | the token's word (`authorizationState`) that the nonce was used or cancelled | boolean | |

Derived: `win(t) = floor(t / period)` with a period, 0 without. Window `w`
is the seconds `w * period` to `(w + 1) * period - 1`, counted from
1970-01-01 00:00:00 UTC, fixed and not rolling `[V AGENT_CONFIG.md,
"Choosing the window and the budget"]`. `cur(c, s, w)`, a period count as
window `w` sees it, is `c` if `period = 0` or `s = w`, and 0 if `s < w`
`[I, Q5]`.

## 3. Inputs

**An operation of the agent's** brings:

- `w`, the window it names in six bytes of its signature; 0 without a period
  `[V WALKTHROUGH.md, "The signature field, as the account expects it"]`;
- `legs`, its calls (one or a batch, with those inside a Safe transaction),
  each with a native `value` and at most one metered amount: `(a, amount)`
  of a token's `transfer`, `transferFrom`, `approve`, `increaseAllowance` or
  an id's three functions; an x402 registration `(tok, to, value,
  validAfter, validBefore, nonce)` with digest `g`; an order or a priced
  call `(tok, mostSold, validTo)` as a decoder answers;
- `gasA = verificationGasLimit + callGasLimit + preVerificationGas`, `gasP
  = gasA` plus the paymaster's two limits, and `fee`, its `maxFeePerGas`;
- `payer`: `account` (an empty paymaster field) or a paymaster's address;
- `now` at inclusion, held by the EntryPoint to the window the policy returns.

```
V       = sum of value over the legs
bill    = ceil(gasP * fee * price / 10^18)   if pm[payer] = (tok, price), else 0
M[a]    = sum of the metered amounts of a over the legs, plus bill if a is that tok
G       = gasA * fee                         if payer = account, else 0
F       = M[f] * scale                       if face = (f, d), else 0
chargeN = V + F + G
```

**An owner's action** brings install data (the configuration of section 2
and, for a carry, a predecessor `(policy, codeHash, id, epoch)`) or the id to
uninstall. **A reclaim** brings `(id, tok, to, value, validAfter,
validBefore, nonce)`, which give `g`; the account calls it, in an operation
of the agent's with that call on its allow-list or by the owner.

## 4. Transitions

### 4.1 Charge

- *Name:* `charge`: an accepted operation of the agent's, with its value,
  token transfers and approvals, registrations, legs and gas.
- *Guard:* all of:
  1. `installed` and `validAfter <= now <= validUntil`;
  2. with a period, `w >= seenN` and `win(now) = w` (a window's last second
     inclusive `[I, Q3]`);
  3. `feeCap = 0` or `fee <= feeCap`;
  4. `payer = account` or `pm[payer]` is defined (a field naming no
     paymaster, the zero address or the account is refused);
  5. every leg passes the rules out of scope, every metered asset has a
     limit, and no allowance of the agent's is left open at the end;
  6. `V + F <= capN` (gas is not held to the cap `[I, Q6]`);
  7. `cur(spentN, seenN, w) + chargeN <= budgetN`;
  8. `totalN = 0` or `totalSpentN + chargeN <= totalN`;
  9. for every asset `a` charged: `w >= seen[a]` `[I, Q5]`, `M[a] <=
     cap[a]`, `cur(spent[a], seen[a], w) + M[a] <= budget[a]`, and
     `total[a] = 0` or `totalSpent[a] + M[a] <= total[a]`.
- *Effect:*

  ```
  seenN'       = w
  spentN'      = cur(spentN, seenN, w) + chargeN
  totalSpentN' = totalSpentN + chargeN            where totalN != 0
  for each asset a charged:
    seen[a]'       = w
    spent[a]'      = cur(spent[a], seen[a], w) + M[a]
    totalSpent[a]' = totalSpent[a] + M[a]         where total[a] != 0
  ```

  Nothing else changes. The charge is made in validation: it stands whatever
  the gas then costs, and where the execution reverts. A sponsor charges
  nothing; a token paymaster's bill is never given back; an approval is
  charged like a transfer and its withdrawal charges 0.
- *Refused when:* a guard fails: the whole operation, every leg; state
  unchanged (the account reverts what the policy wrote on the way).
- *Source:* `[V CONTRACTS.md, "AgentPolicy", Rules it enforces: Native
  value, Tokens, Gas price, Paymasters, Window, Budget per period; Who calls
  it, and when]`; `[V AGENT_CONFIG.md, "The gas: a ceiling on its price"; "A
  total over the mandate's life"]`; `[V ARCHITECTURE.md, "The parts and who
  calls them"]` (one cap, one budget and one total over transfers,
  registrations and the bill).

### 4.2 Turn of a period

- *Name:* `turn`: time passes into a later window. No transaction marks it.
- *Guard:* `period > 0`.
- *Effect:* no stored variable changes. From a window's first second,
  `cur(c, s, w) = 0` for every period count with an earlier marker, so the
  next `charge` naming `w` starts that count from its own amount `[I, Q5]`.
  Totals are untouched. What an order, a priced call, a bill or an
  unreclaimed registration charged leaves a period count this way only, and
  stays in its total. Across a boundary up to two budgets can be spent in a
  short time, and no more.
- *Refused when:* an operation names a window earlier than `seenN`, or one
  `now` is not in (4.1, guard 2); state unchanged.
- *Source:* `[V AGENT_CONFIG.md, "policy", row period]`; `[V
  AGENT_CONFIG.md, "Choosing the window and the budget"]` (a count of an
  earlier window is nothing spent in this one, and the next charge starts it
  afresh); `[V CONTRACTS.md, "AgentPolicy", Budget per period]`.

### 4.3 x402 registration

- *Name:* `register`: a leg of a `charge` that calls the policy's
  `x402Authorize` with no native value.
- *Guard:* that of 4.1 with `value` in `M[tok]`, and: the account's own call
  (not inside a Safe transaction); `from` is the account; `x402[tok]`; `to`
  on the token's payee list; `validBefore != 0`; with a period, `validBefore
  <= (w + 1) * period`; `reg[g]` absent `[I, Q4]`.
- *Effect:* that of 4.1, and `reg[g]' = (tok, value, validBefore, w)`,
  written in validation with the charge `[I, Q12]`. The account then vouches
  for `g` until `min(validBefore, validUntil)`, while the installation stands.
- *Refused when:* as 4.1; state unchanged.
- *Source:* `[V ERC1271.md, "x402"]`; `[V CONTRACTS.md, "AgentPolicy",
  x402; State per account]`; `[V AGENT_CONFIG.md, "policy", row period]`.

### 4.4 x402 reclaim

- *Name:* `reclaim`: `x402Reclaim`, called by the account.
- *Guard:* `reg[g] = (tok, v, vb, k)` in the id's current installation, for
  the token named; `now >= vb` `[I, Q3]`; `used[g]` false.
- *Effect:*

  ```
  spent[tok]'      = spent[tok] - min(v, spent[tok])             if period = 0 or seen[tok] = k
  totalSpent[tok]' = totalSpent[tok] - min(v, totalSpent[tok])   where total[tok] != 0
  if face = (tok, d), with n = v * scale:
    spentN'      = spentN - min(n, spentN)                       if period = 0 or seenN = k
    totalSpentN' = totalSpentN - min(n, totalSpentN)             where totalN != 0
  reg[g]' = absent
  ```

  Each period count is held to its own marker `[I, Q2]`, so a registration
  of an earlier period returns to the totals alone. Nothing else returns:
  not the gas of the registering operation, not the gas of the agent's
  operation that carries the reclaim (a `charge` of its own), nothing native
  for a token that is not the face.
- *Refused when:* no record under the current installation (never
  registered, another token, a field changed, reclaimed already, or of an
  earlier installation `[I, Q11]`): `X402NotRegistered`; `now < vb`:
  `X402StillLive`; `used[g]`: `X402Settled`. A revert; state unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", Functions: x402Reclaim,
  nativeFace, A total over the mandate's life]`; `[V FUZZING.md, "Contracts:
  AgentPolicy"]`; `[V audits/audit8/README.md, AK8-11]`; `[V ERC1271.md,
  "x402"]`.

### 4.5 Settle and cancel

- *Name:* `settle`: the token marks the nonce used (a facilitator presents
  the authorization and `value` moves to `to`) or cancelled. The token's
  transition, not the policy's.
- *Guard:* the token's own; for a use, the account vouches for `g` (4.3).
- *Effect:* `used[g]' = true`; no counter and no record changes. The charge
  is then final: it leaves its period count at the turn, stays in its total.
- *Refused when:* the token refuses; state unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", Functions: x402Reclaim]`; `[V
  ERC1271.md, "x402"]`; `[V MCP_SERVER.md, "The tools"]`.

### 4.6 Order or priced call

- *Name:* `order`: a leg of a `charge` that calls `orderRegister`.
- *Guard:* that of 4.1 with `mostSold` in `M[tok]`, and: the token has a
  limit and no payee list; an order ends in the window it is charged in,
  `validTo <= (w + 1) * period - 1`, and is not registered already.
- *Effect:* that of 4.1. No transition gives the charge back, with one
  exception: a call whose decoder answers that it takes what the operation
  approved (#674). It charges nothing of its own: the approval, an earlier
  leg, is a leg of 4.1. What it paid is recorded, and 4.12 can give it back.
- *Refused when:* as 4.1; state unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", Orders through a venue's
  decoder; Calls through a venue's decoder]`; `[V AGENT_CONFIG.md, "policy",
  row period]`; `[V FUZZING.md, "Contracts: trading"]`.

### 4.7 Install

- *Name:* `install`, plain: the owner installs a mandate under an id.
- *Guard:* not `installed`; the configuration within the ranges of section
  2; a total has its limit; a mandate with venues has `period > 0`.
- *Effect:* `installed' = true`; the configuration is the install data;
  `spentN' = seenN' = totalSpentN' = 0`; `spent[a]' = seen[a]' =
  totalSpent[a]' = 0` for every asset; `reg'` empty; `epoch` unchanged.
- *Refused when:* a revert (`AlreadyInitialized`, `InvalidConfig`); state
  unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", State per account; Install
  data; Functions: onInstall]`; `[V AGENT_CONFIG.md, "policy"]`.

### 4.8 Carry-over

- *Name:* `install-carry`: an install that names a predecessor `P`, an
  ended installation of the same account, on this policy or another.
- *Guard:* that of 4.7, and: `P`'s policy has the code the owner pinned and
  answers in form; `P` has ended (its epoch is one below its id's epoch now
  and that id is not installed again), asked before anything is written; a
  carried window `s` can be reached (`s * period` within 48 bits) and starts
  before the mandate's last second (`s * period < validUntil`) `[I, Q13]`.
- *Effect:* as 4.7, except:

  ```
  if period = P.period (0 = 0 included):
    for each asset a limited here: spent[a]' = min(P.spent[a], budget[a]); seen[a]' = P.seen[a]
    if face = P.face:              spentN'   = min(P.spentN, budgetN);     seenN'   = P.seenN
  totalSpentN'   = min(P.totalSpentN, totalN)      where totalN != 0 and P kept a native total
  totalSpent[a]' = min(P.totalSpent[a], total[a])  where total[a] != 0 and P kept a total of a
  ```

  A count not named starts from 0. Totals are carried under another period
  too, and the native total under another face `[I, Q9]`. `reg'` is empty:
  registrations and orders are not carried, and what they charged is in the
  counts. A carried count that reaches its total installs a mandate that
  refuses every charge to it. Whatever `P` answers, the new installation
  accepts nothing the same mandate installed plainly would refuse. In the
  model: `carry_only_refuses_more` (`ACCOUNTING_MODEL.md`, section 4); on
  the contract, `testFuzz_aCarryNeverAcceptsWhatAPlainInstallRefuses`.
- *Refused when:* a guard fails: a revert, never a plain install instead;
  state unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", Functions: Carrying the counts
  over, A total over the mandate's life]`; `[V AGENT_CONFIG.md, "From file to
  contracts"]`; `[V FUZZING.md, "Carried counts at a rotation (#287)"]`; `[V
  audits/audit4/README.md, AK-2026-12-02-01]`.

### 4.9 Rotation

- *Name:* `rotate`: the owner's one operation: `uninstall` of the old id,
  then `install` or `install-carry` of the new one, which may be the same.
- *Guard:* that of 4.10, then that of 4.7 or 4.8.
- *Effect:* 4.10, then 4.7 or 4.8. Kept: the counts and totals 4.8 names.
  Reset to 0: every period count where the period changes, the native count
  where the face changes, a total the predecessor did not keep, and all of
  them where no predecessor is named. Dropped: the old installation's
  registration and order records, and their refunds with them (4.4).
- *Refused when:* either part reverts, both together `[I]`; state unchanged.
- *Source:* `[V AGENT_CONFIG.md, "From file to contracts"]`; `[V
  AGENT_CONFIG.md, "A total over the mandate's life", Rotation and add]`;
  `[V ARCHITECTURE.md, "The policy is the attack surface", point 3]`.

### 4.10 Revoke

- *Name:* `uninstall`: the owner removes the permission.
- *Guard:* `installed`.
- *Effect:* `installed' = false` (`validUntil' = validAfter' = 0`); `epoch'
  = epoch + 1`. The ended installation's counts and totals stay readable for
  a successor (the native count until the id's next install) and nothing
  moves them again: no operation validates, no registration is vouched for,
  and a reclaim reads the current installation alone.
- *Refused when:* no mandate (`NotInitialized`); state unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", Functions: onUninstall,
  Carrying the counts over]`; `[V ERC1271.md, "x402"]`.

### 4.11 Which counters each transition moves

`m` is an amount in an asset's units and `k` the window a registration was
charged in; without a period every `if` holds. The face's rows are the
scaling: one unit of the face is `scale` wei `[V ARCHITECTURE.md, "One
budget where the native token is an ERC-20 too"]`.

| Transition, and what it carries | `spent[a]` | `totalSpent[a]` | `spentN` | `totalSpentN` | `reg[g]` |
|---|---|---|---|---|---|
| `charge`: value `V`, self-paid gas `G` | | | `+ V + G` | `+ V + G` | |
| `charge`, `register`, `order`, bill: `m` of an asset that is not the face | `+ m` | `+ m` | | | set by `register` |
| the same, `m` of the face | `+ m` | `+ m` | `+ m * scale` | `+ m * scale` | set by `register` |
| `reclaim` of `v`, not the face | `- v` if `seen[a] = k` | `- v` | | | deleted |
| `reclaim` of `v`, the face | `- v` if `seen[a] = k` | `- v` | `- v * scale` if `seenN = k` | `- v * scale` | deleted |
| `turn` | read as 0 | | read as 0 | | |
| `venue-reclaim` of `v`, `q` of it charged in `k`, not the face | `- q` if `seen[a] = k` | `- v` | | | |
| `venue-reclaim` of `v`, `q` of it charged in `k`, the face | `- q` if `seen[a] = k` | `- v` | `- q * scale` if `seenN = k` | `- v * scale` | |
| `settle`, a refused transition | | | | | |
| `install` | 0 | 0 | 0 | 0 | empty |
| `install-carry` | cut carry, same period | cut carry | cut carry, same period and face | cut carry | empty |
| `uninstall` | frozen | frozen | frozen | frozen | dead |

### 4.12 A venue's refund

- *Name:* `venue-reclaim`: `venueReclaim`, called by the account.
- *The record.* A `charge` whose leg pays a call at a venue from what the
  operation approved, `x` of `tok`, also writes, with `(sum, part, k) =
  paid[p]` (all 0 where absent):

  ```
  paid[p]' = (sum + x, (part if k = w, else 0) + x, w)
  ```

  It is written in validation with the charge, and refused where `x = 0`
  (an approval of nothing admits no call, D9) or where `sum + x` does not
  fit 128 bits. A mandate with venues has `period > 0`.
- *Guard:* the venue is one of the current installation, its decoder's code
  as pinned and not paused; no other refund is being measured for the
  account; `paid[p] = (sum, part, k)` with `sum > 0`; and `r > 0`, where `r`
  is what the account's balance of `tok` grew by in the venue's refund call,
  which the policy makes itself.
- *Effect:* with `v = min(r, sum)` and `q = min(v, part)`:

  ```
  spent[tok]'      = spent[tok] - q                              if seen[tok] = k
  totalSpent[tok]' = totalSpent[tok] - min(v, totalSpent[tok])   where total[tok] != 0
  if face = (tok, d):
    spentN'      = spentN - min(q * scale, spentN)               if seenN = k
    totalSpentN' = totalSpentN - min(v * scale, totalSpentN)     where totalN != 0
  paid[p]' = (sum - v, part - q, k)
  ```

  What came back is taken from the last period's part first. The token's own
  count is subtracted with a checked operation, as in D1 of 10.2.
- *Refused when:* a guard fails: `VenueUnavailable`, `NothingPaid`,
  `NothingCameBack`, or the venue's own revert; state unchanged.
- *Source:* `[V CONTRACTS.md, "AgentPolicy", A venue's refund; "IVenueRefund"]`;
  `[V FUZZING.md, "Contracts: a venue's refund"]`.

## 5. Properties

- **P1.** In every reachable state `spentN <= budgetN` and `spent[a] <=
  budget[a]`, so no window's count passes its budget: an accepted operation
  keeps it (4.1, guards 7 and 9) and a carried count is cut to it (4.8).
- **P2.** Where `totalN != 0`, `totalSpentN <= totalN`; where `total[a] !=
  0`, `totalSpent[a] <= total[a]`.
- **P3.** A refused transition, by any "Refused when" of section 4, leaves
  every variable of section 2 as it was: configuration, counts, markers,
  records.
- **P4.** A successful `reclaim` of `(tok, v, vb, k)` lowers each counter
  4.4 names for it by exactly `v`, or `v * scale` on the native side, and
  changes no other. So no `min` of 4.4 ever binds: each intended counter
  holds at least the refund.
- **P5.** A `reclaim` deletes `reg[g]`, so between two successful reclaims
  of one `g` there is a `register` of `g` that charged its value again: the
  refunds of `g` never outnumber its registrations. The bound is for each
  registration, since a reclaimed authorization can be registered again
  `[V ERC1271.md, "x402"]`.
- **P6.** For a `reclaim` at `now` with `win(now) > k`, the current window's
  counts, `cur(spent[tok], seen[tok], win(now))` and `cur(spentN, seenN,
  win(now))`, are unchanged; only `totalSpent[tok]` and, at the face,
  `totalSpentN` fall.
- **P7.** Conservation. Each total of an installation equals what install
  wrote, plus the charges to it, less the refunds from it. Each period
  count, as window `w` sees it, equals what was carried into `w`, plus the
  charges made in `w`, less the refunds of registrations charged in `w` and
  reclaimed while the marker is `w`. A turn drops a period count and nothing
  else. A rotation raises no count: each starts at or below what the ended
  installation held, and a registration open at the rotation loses its
  refund.
- **P8.** Scaling. A charge `m` to the face adds exactly `m * scale` to the
  native side and a refund `v` removes exactly `v * scale`, with no rounding:
  since install, the face's share of `totalSpentN` is `scale` times the
  face's charges less its refunds. An accepted operation has `M[f] * scale
  <= capN < 2^128`, so a scaled charge, and the refund of a part of it, fits
  the native width once the product is formed without loss `[I, Q8]`. The
  one rounding is the paymaster's bill: upwards, and never refunded.
- **P9.** A `venue-reclaim` lowers `totalSpent[tok]` by exactly `v`, which is
  at most what the account received and at most what is recorded, and each
  period count by at most `q <= v`, only while it is in the period of that
  charge. So the refunds of one `p` never exceed its charges, and P1 and P2
  stand. In the model: `ret_exact`, `returns_le_fundings` and
  `ret_leaves_other_windows` (`ACCOUNTING_MODEL.md`, section 4); the
  contract is held to these rules over histories by
  `testFuzz_reclaim_anyHistory`.
- **No marker ahead of the clock** (D3). In every reachable state, under
  times that do not run backwards and carries under the same period whose
  predecessor kept this (under another period a carry takes no marker),
  `seenN <= win(now) + 1` and `seen[a] <= win(now) + 1` for every asset
  with a period, and every marker is 0 without one (D6). An operation
  writes the window its time is in, a reclaim and a
  venue-reclaim keep the markers, an install starts them from none, and a
  carry takes the predecessor's; the policy cannot hold the predecessor to
  a clock it may not read, so there the invariant rests on its word. In the
  model: `no_marker_ahead_of_the_clock` (`ACCOUNTING_MODEL.md`, section 4).

## 6. A machine-readable summary

```yaml
notation: "x' is x after the transition; cur(c,s,w) = c if period = 0 or s = w, 0 if s < w; win(t) = floor(t / period), 0 without a period; V, bill, M[a], G, F, chargeN as in section 3"
transitions:
  - name: charge
    guard: "installed; validAfter <= now <= validUntil; period = 0 or (w >= seenN and win(now) = w); feeCap = 0 or fee <= feeCap; payer = account or pm[payer] defined; legs allowed and no allowance left open; V + F <= capN; cur(spentN,seenN,w) + chargeN <= budgetN; totalN = 0 or totalSpentN + chargeN <= totalN; for each charged a: w >= seen[a], M[a] <= cap[a], cur(spent[a],seen[a],w) + M[a] <= budget[a], total[a] = 0 or totalSpent[a] + M[a] <= total[a]"
    effect: "seenN' = w; spentN' = cur(spentN,seenN,w) + chargeN; totalSpentN' = totalSpentN + chargeN if totalN != 0; for each charged a: seen[a]' = w, spent[a]' = cur(spent[a],seen[a],w) + M[a], totalSpent[a]' = totalSpent[a] + M[a] if total[a] != 0"
    refused: "any guard false: the whole operation; state unchanged"
  - name: turn
    guard: "period > 0; now enters a window w later than a marker"
    effect: "no stored change; cur(c,s,w) = 0 for each period count with s < w; totals unchanged"
    refused: "an operation naming w < seenN or a window now is not in; state unchanged"
  - name: register
    guard: "charge guard with value in M[tok]; the account's own call; from = account; x402[tok]; to on the payee list; validBefore != 0; period = 0 or validBefore <= (w + 1) * period; reg[g] absent"
    effect: "charge effect; reg[g]' = (tok, value, validBefore, w)"
    refused: "as charge; state unchanged"
  - name: reclaim
    guard: "reg[g] = (tok, v, vb, k) in the current installation; now >= vb; not used[g]"
    effect: "spent[tok]' = spent[tok] - min(v, spent[tok]) if period = 0 or seen[tok] = k; totalSpent[tok]' = totalSpent[tok] - min(v, totalSpent[tok]) if total[tok] != 0; if face = (tok, d) and n = v * scale: spentN' = spentN - min(n, spentN) if period = 0 or seenN = k, totalSpentN' = totalSpentN - min(n, totalSpentN) if totalN != 0; reg[g]' = absent"
    refused: "no record (X402NotRegistered), now < vb (X402StillLive), used[g] (X402Settled): revert; state unchanged"
  - name: settle
    guard: "the token's own; the account vouches for g when the nonce is used"
    effect: "used[g]' = true; no counter and no record changes"
    refused: "the token refuses; state unchanged"
  - name: order
    guard: "charge guard with mostSold in M[tok]; tok limited, no payee list; validTo <= (w + 1) * period - 1 for an order; not registered already; a call that takes the approval takes x > 0 of it"
    effect: "charge effect; no refund, but for a call that takes what the operation approved, x > 0 of tok: paid[p]' = (sum + x, (part if k = w, else 0) + x, w)"
    refused: "as charge; state unchanged"
  - name: venue-reclaim
    guard: "the venue is of the current installation, its code as pinned, not paused; no other refund being measured; paid[p] = (sum, part, k), sum > 0; r > 0, the growth of the account's balance of tok in the refund call the policy makes"
    effect: "v = min(r, sum), q = min(v, part); spent[tok]' = spent[tok] - q if seen[tok] = k; totalSpent[tok]' = totalSpent[tok] - min(v, totalSpent[tok]) if total[tok] != 0; if face = (tok, d): spentN' = spentN - min(q * scale, spentN) if seenN = k, totalSpentN' = totalSpentN - min(v * scale, totalSpentN) if totalN != 0; paid[p]' = (sum - v, part - q, k)"
    refused: "VenueUnavailable, NothingPaid, NothingCameBack, or as the venue reverts; state unchanged"
  - name: install
    guard: "not installed; configuration within the ranges of section 2; a total has its limit; venues need period > 0"
    effect: "installed' = true; configuration set; spentN' = seenN' = totalSpentN' = 0; spent[a]' = seen[a]' = totalSpent[a]' = 0; reg' empty; epoch unchanged"
    refused: "revert; state unchanged"
  - name: install-carry
    guard: "install guard; P has the pinned code and answers in form; P ended, same account; carried window s: s * period within 48 bits and s * period < validUntil"
    effect: "install effect, except: if period = P.period: spent[a]' = min(P.spent[a], budget[a]), seen[a]' = P.seen[a], and if face = P.face: spentN' = min(P.spentN, budgetN), seenN' = P.seenN; totalSpentN' = min(P.totalSpentN, totalN) if totalN != 0 and P kept one; totalSpent[a]' = min(P.totalSpent[a], total[a]) if total[a] != 0 and P kept one; reg' empty"
    refused: "revert, no plain install instead; state unchanged"
  - name: rotate
    guard: "uninstall guard, then install or install-carry guard"
    effect: "uninstall effect, then install or install-carry effect"
    refused: "either part reverts: both revert; state unchanged"
  - name: uninstall
    guard: "installed"
    effect: "installed' = false; validUntil' = validAfter' = 0; epoch' = epoch + 1; the ended installation's counts, totals and records are moved by no later transition"
    refused: "no mandate (NotInitialized); state unchanged"
```

## 7. Assumptions

| # | The model takes as given | Stated or inferred |
|---|---|---|
| 1 | Time is the block's timestamp. Validation reads no clock: the policy returns a window and the EntryPoint holds the block's time to it, both ends inclusive; the reclaim reads the clock itself | `[V WALKTHROUGH.md, "The EntryPoint's two phases"; CONTRACTS.md, "PolicyRecords"]`; that time never runs backwards is `[I]` |
| 2 | A failed validation undoes everything the policy wrote in it | `[V CONTRACTS.md, "AgentPolicy", Who calls it, and when]` |
| 3 | A limited token behaves as an ERC-20 and an x402 token as EIP-3009: it answers `authorizationState` truthfully, and a nonce once used or cancelled stays so | the refund rests on that word `[V CONTRACTS.md, "AgentPolicy", Functions: nativeFace]`; that it never turns back is `[I]` |
| 4 | The face is the chain's own ERC-20 of its gas token, at the decimals the owner stated; wrong decimals miscount the native side and leave the token's own limit whole | `[V FUZZING.md, "Contracts: AgentPolicy"]` |
| 5 | A predecessor answers truthfully for its ended installation: it is the code the owner pinned | `[V CONTRACTS.md, "AgentPolicy", Functions: Carrying the counts over]` |
| 6 | Two mandates of one account keep separate counters, and their budgets add | `[V ARCHITECTURE.md, "The policy is the attack surface", point 3]` |
| 7 | Two authorizations that differ in a field have different digests | `[I]` |
| 8 | No sum, product or scaling wraps | `[I, Q8]` |

## 8. Open questions

Each row is a point where the docs are silent, unclear or say two things.
"Chosen" is the reading section 4 took.

| # | Question | Docs involved | Why the model needs it | Chosen |
|---|---|---|---|---|
| Q1 | Does a reclaim at the native face return the native charge? | `ARCHITECTURE.md`, "One budget where the native token is an ERC-20 too": to the token's budget, "not to the native one"; `CONTRACTS.md`, "AgentPolicy" (`nativeFace`), `DEPLOYMENTS.md` and `audits/audit8/README.md` (AK8-11): to the native count and total too | 4.4, P4, P6 and P8 differ between the two | the later rule (AK8-11); the first doc reads as not updated |
| Q2 | Is a reclaim's period test made against the stored markers (`seen[tok]`, `seenN`) or against the clock's window? | `CONTRACTS.md`, "AgentPolicy" (`nativeFace`: "while it is in the period the payment was registered in"); `FUZZING.md`, "Contracts: AgentPolicy" (a broken rule held the native count "to the token's period marker, not its own"); `CONTRACTS.md`, "PolicyRecords" (the reclaim reads the clock) | the stored count after a late reclaim differs; `cur` does not, so P6 holds under both | the stored markers |
| Q3 | Is a reclaim at exactly `validBefore` accepted, and is a window's last second `(w + 1) * period - 1` inclusive? | `ERC1271.md`, "x402" ("only past `validBefore`"); `CONTRACTS.md`, `x402Reclaim` (`X402StillLive`: "before `validBefore`"); `MCP_SERVER.md`, "The tools"; `AGENT_CONFIG.md`, "policy", row period | the guards of 4.1 and 4.4 at a boundary second | `now >= validBefore`; the last second inclusive |
| Q4 | Is a second registration of a digest whose record still exists refused, or charged again over one record? | `CONTRACTS.md`, x402 ("recorded once under its EIP-712 digest"); `ERC1271.md`, "x402" ("A reclaimed authorization, or any expired one, can be registered again", and "only another reclaim returns it") | P5 and P7: two charges over one record leave a charge that no reclaim returns | refused while a record exists |
| Q5 | Are period counts reset when a window is first named, or each at its own next charge; does `seenN` move on an operation that charges nothing native; can `seen[a]` be later than `seenN`, and is a window earlier than `seen[a]` refused? | `CONTRACTS.md`, "AgentPolicy" (Budget per period: "a later one starts the budgets afresh"; State per account: `TokenState`, with the window its count is of); `AGENT_CONFIG.md`, "Choosing the window and the budget" ("the next charge starts the token afresh") | the stored state between charges, and the carry of a count of an earlier window | each count at its own next charge; `seenN` on every accepted operation; an earlier window refused for each counter |
| Q6 | Does the gas count against `maxValuePerOp`? | `CONTRACTS.md`, "AgentPolicy": Native value (the value moved) against `nativeFace` ("counts against `maxValuePerOp` and the native budget with the value sent and the gas") | guard 6 of 4.1 | no: the value and the face's charge only |
| Q7 | Does a token paymaster's bill in the face count against the native limits? | `ARCHITECTURE.md`, "One budget where the native token is an ERC-20 too" names transfers, approvals, x402 payments and orders, and says no path that charges the token is missed | `F` in section 3 | yes: the bill is in `M[f]` |
| Q8 | In what widths are the counters, a token's total, `M[f] * scale`, `gasA * fee` and the bill held, and what happens to a value that does not fit? | widths are stated for limits, times, the period, the fee ceiling and the price only (`CONTRACTS.md`, "AgentPolicy", Install data) | P8 asks that every conversion between widths be justified | exact arithmetic; a value that does not fit refuses the transition |
| Q9 | Under another face, is the native total carried, and the native marker? | `AGENT_CONFIG.md`, "From file to contracts" (the native count only with the same face); of the total and the marker, no word | 4.8 and P7 | the total carried; the marker and the count not |
| Q10 | A registration open at a rotation keeps its charge in the carried counts and loses its refund: is that loss to a total meant? | `ERC1271.md`, "x402" (a reinstall has "a fresh budget", and reclaiming before a rotation is "budget bookkeeping only"), which reads as written before the carry; `CONTRACTS.md`, Carrying the counts over | P7 across rotations | as the stated rules compose: the charge kept, the refund lost |
| Q11 | Does a reclaim of a registration of an earlier installation revert, or succeed and return nothing? | `CONTRACTS.md`, `nativeFace` ("returns nothing here"); `audits/audit8/README.md`, AK8-11 ("refused already") | the replay of a trace; the state is unchanged either way | a revert (`X402NotRegistered`) |
| Q12 | Is the record written in validation with the charge, so that both stand when the operation's execution reverts? | `CONTRACTS.md`, "AgentPolicy", Who calls it, and when ("only leave a record once validation has registered the call"); `ERC1271.md`, "x402", step 1 | P7: a charge without its record has no refund | both in validation |
| Q13 | Which carried windows are held to the two reachability checks: the native one, or each asset's too? | `CONTRACTS.md`, Carrying the counts over; `audits/audit4/README.md`, AK-2026-12-02-01 | the guard of 4.8 | every carried window |
| Q14 | Can a refund exceed what a counter holds, so that a `min` of 4.4 binds? | `CONTRACTS.md`, "AgentPolicy" (a total: "never below zero"; `nativeFace`: "each giving back at most what it holds"); `FUZZING.md`, "Contracts: AgentPolicy" (the return "that stops at zero"); no doc says when | P4 and P7 claim exact refunds | the clamp is kept in 4.4 and P4 claims it never binds; a run where it binds is a finding |

## 9. Source map

A heading is cited by its words; `AGENT_CONFIG.md`'s "policy" is the section
of the mandate's fields.

| Rule or variable | Doc and section |
|---|---|
| `validAfter`, `validUntil`, `capN`, `budgetN`, `period`, `total`, `feeCap`, `pm`, `face` and their ranges | `AGENT_CONFIG.md`, "policy"; `CONTRACTS.md`, "AgentPolicy", Install data |
| `epoch`, `spent`, `seen`, `reg`, `chargedIn` | `CONTRACTS.md`, "AgentPolicy", State per account |
| windows fixed from 1970-01-01 00:00 UTC; the operation names its window | `AGENT_CONFIG.md`, "policy" and "Choosing the window and the budget"; `WALKTHROUGH.md`, "The signature field, as the account expects it" |
| native value, cap and budget; who pays the gas | `CONTRACTS.md`, "AgentPolicy", Native value; `audits/audit2/README.md`, AK-2026-11-27-01 |
| self-paid gas `gasA * fee`, charged in validation, never returned | `AGENT_CONFIG.md`, "The gas: a ceiling on its price"; `WALKTHROUGH.md`, "Who pays, and what the policy counts" |
| the fee ceiling; paymasters, the bill and its rounding | `CONTRACTS.md`, "AgentPolicy", Gas price and Paymasters; `AGENT_CONFIG.md`, "The gas: a ceiling on its price" |
| token and id amounts summed over an operation | `CONTRACTS.md`, "AgentPolicy", Tokens and Ids of an ERC-6909 contract |
| totals: rules, charges, carry, refund | `CONTRACTS.md`, "AgentPolicy", A total over the mandate's life; `AGENT_CONFIG.md`, "A total over the mandate's life" |
| x402 registration and its bound by the window | `ERC1271.md`, "x402"; `CONTRACTS.md`, "AgentPolicy", x402; `AGENT_CONFIG.md`, "policy", row period |
| reclaim: guard, refunds, earlier periods, the face | `CONTRACTS.md`, "AgentPolicy", `x402Reclaim` and `nativeFace`; `FUZZING.md`, "Contracts: AgentPolicy"; `audits/audit8/README.md`, AK8-11; `CHANGELOG.md`, 0.1.0-pre.5 |
| a venue's refund: the record, the guard, what returns to which count | `CONTRACTS.md`, "AgentPolicy", A venue's refund |
| orders and priced calls: charged, not refunded | `CONTRACTS.md`, "AgentPolicy", Orders and Calls through a venue's decoder; `FUZZING.md`, "Contracts: trading" |
| the native face and its scaling | `ARCHITECTURE.md`, "One budget where the native token is an ERC-20 too"; `CONTRACTS.md`, "AgentPolicy", `nativeFace`; `CIRCLE.md` |
| install, uninstall, epochs | `CONTRACTS.md`, "AgentPolicy", Functions; `ERC1271.md`, "x402" |
| carry-over and rotation | `CONTRACTS.md`, "AgentPolicy", Carrying the counts over; `AGENT_CONFIG.md`, "From file to contracts"; `FUZZING.md`, "Carried counts at a rotation (#287)"; `audits/audit4/README.md`, AK-2026-12-02-01 |
| a refusal changes nothing | `CONTRACTS.md`, "AgentPolicy", Who calls it, and when; `FUZZING.md`, "Beyond fuzzing: a proof of the budget" |

## 10. Held against the contract

Read on 2026-12-25 (UTC) against the sources of master
`82956b218998a998c7445ec28d75f673c88ee951`. A row says what the contract
does, with the function that decides it. That is the contract's behaviour,
which is not by that alone what is meant: where a row ends in "open", the
question stays with issue #568. The model takes sections 2 to 6 with the
corrections of 10.2.

### 10.1 The open questions

| # | What the contract does | Decided in | The reading chosen in section 8 |
|---|---|---|---|
| Q1 | a reclaim at the face returns the native count and the native total too | `PolicyRecords._refund` | stands |
| Q2 | the stored markers: the token's count is returned where the record's `chargedIn` equals the token's marker, the native one where it equals `periodSeen` | `PolicyRecords._refund` | stands |
| Q3 | a reclaim reverts `X402StillLive` while `block.timestamp < validBefore`, so at `validBefore` it is accepted; a window's last second is inside it | `PolicyRecords.x402Reclaim`; `AgentPolicy._enterPeriod` | stands, with D4 |
| Q4 | a registration is refused while a record of the digest exists; the reclaim deletes the record, and the authorization then registers and is charged again | `PolicyRecords._recordX402`; `test_anAuthorizationRegistersAgainOnlyAfterItsReclaim` | stands |
| Q5 | the native count and marker move when an operation names a later window, whatever it charges; an asset's at its own next charge | `AgentPolicy._enterPeriod`; `PolicyLedger._tokenSpent` | in part: D3 |
| Q6 | the cap is held before the gas is added: `V + F` alone | `AgentPolicy.checkUserOpPolicy` | stands |
| Q7 | the bill is added to what the operation moved of its token before the face is read, so a bill in the face is in `F` | `AgentPolicy._billedByAPaymaster`, `_faceMoved` | stands |
| Q8 | counts and totals are 128 bits, markers 48, a record's value 128 and its end 48. Every sum and product is formed in 256 bits with checked arithmetic and held against its 128-bit limit before it is cut; one that overflows reverts | `PolicyStorage`; `checkUserOpPolicy`; `_tokenSpent`; `_refund` | stands |
| Q9 | the native total is carried whatever the face and the period; the native count and its marker only under the same period and the same face | `PolicyInstall._installTotals`, `_carryOver` | stands; open (10.3) |
| Q10 | as chosen: the charge is in the carried counts and no reclaim under the new installation finds the record | `PolicyRecords.x402Reclaim`, which takes the mandate key of the id's current epoch; `test_aReclaimAfterARotationIntoATotal` | stands; open (10.3) |
| Q11 | a revert, `X402NotRegistered` | the same | stands |
| Q12 | both in validation: the registration runs under `checkUserOpPolicy` and writes the record and the charge there | `AgentPolicy._register`; `PolicyRecords.registerX402` | stands |
| Q13 | the native window alone, and only where the native count is carried | `PolicyInstall._carryOver` | differs: D5 |
| Q14 | no path was found on which a refund exceeds a counter. Three of the four counters stop at zero; the token's count of the period is subtracted with a checked operation (D1) | `PolicyRecords._refund` | stands as P4, proven in the model (`reclaim_exact`, [`ACCOUNTING_MODEL.md`](ACCOUNTING_MODEL.md)) |

### 10.2 Where the contract differs from sections 2 to 6

- **D1. The token's count of the period is not clamped** (4.4). The
  contract subtracts `v` from `spent[tok]` with checked arithmetic: if the
  count held less, the reclaim would revert and nothing would change. The
  three other counters give back at most what they hold. Correct the
  specification: `spent[tok]' = spent[tok] - v`, refused where `v >
  spent[tok]`. Under P4 the two never differ.
- **D2. Three guards of a registration are missing** (4.3): `value > 0` (a
  record of value zero is how the contract says "none"), `value < 2^128`
  and `validBefore < 2^48`. Correct the specification.
- **D3. An asset has no guard of its own against an earlier window** (4.1,
  guard 9). The contract starts an asset's count afresh whenever its marker
  differs from the window named, and writes that window as the marker; the
  one refusal of an earlier window is the native marker's (guard 2), and
  the EntryPoint holds the window named to the clock. After a plain install
  `seen[a] <= seenN` always, so the guard follows. After a carry under
  another face the native marker starts from none while the assets' are
  carried, and there it follows from the clock alone: a marker an honest
  predecessor wrote is never ahead of it `[I, assumption 5]`. Correct the
  specification: drop `w >= seen[a]` from guard 9, write the effect as
  `cur` with "differs" in place of "earlier", and add the invariant "no
  marker is ahead of `win(now)`" to section 5.
- **D4. A window of one second is refused** (4.1, guards 1 and 2). The
  window an operation is valid in is the mandate's cut to the period's
  (and to an order's bounds); the contract refuses it where its first
  second is not before its last. So under a period the mandate's last
  second is not usable where it is the first second of its window, nor its
  first second where that is a window's last, and under a period of one
  second no operation passes (`test_aWindowOfOneSecondIsRefused`). Correct
  the specification: add `max(validAfter, w * period) < min(validUntil,
  (w + 1) * period - 1)` to guard 2.
- **D5. The reachability checks of a carry are of the native window**
  (4.8). An asset's carried marker is not checked, and need not be: by D3
  it refuses nothing. Correct the specification.
- **D6. A marker is the window's index plus one**, and zero says "none
  seen"; without a period `chargedIn` and both markers are zero, which is
  how every refund's test holds there. The model should keep that form, so
  that window 0 and "none" stay apart.
- **D7. An operation registers a digest once** (4.3). The contract reads an
  operation's registrations in order, and each writes its record before the
  next is read (Q12): the same digest a second time in one operation finds
  the record of the first and is refused, as it is in a later operation,
  and the whole operation with it (`PolicyRecords._recordX402`;
  `test_anAuthorizationRegistersOnceInAnOperation`). Section 4.3 states
  `reg[g]` absent of one registration, read before the operation. Correct
  the specification: add "and `g` is not registered earlier in the same
  operation" to the guard.
- **D8. The window that 48-bit time cuts short takes no operation** (4.1,
  guard 2; 4.8). Under a period the contract refuses a window whose last
  second, `(w + 1) * period - 1`, is not before `2^48 - 1`, so that the
  marker `w + 1` and the next window's first second fit 48 bits
  (`AgentPolicy._enterPeriod`;
  `test_period_theCountOfPeriodsNeverWrapsToZero`). A mandate whose
  `validUntil` lies in that window is not usable in it. A carry holds the
  predecessor's marker `s` to the same bound, `s * period <= 2^48 - 1`: it
  is the carried window's last second that has to be within 48 bits, where
  4.8 reads as its first (`PolicyInstall._carryOver`;
  `test_refusesAWindowNoOperationCanReach`). The replay of the model's
  histories holds the first on the contract, in the history "the end of
  48-bit time" `[V ACCOUNTING_MODEL.md, 7]`. Correct the specification: add
  `(w + 1) * period < 2^48` to guard 2, and in 4.8 read "within 48 bits" as
  `s * period < 2^48` with `s` the marker.
- **D9. A payment into a venue is of something** (4.12, the record). The
  contract takes a call that pays from the operation's approval only where
  that approval is of a positive amount: `_paidByApproval` answers false
  for an approval of 0, and the call, and the operation with it, is refused
  (`PolicyRecords.registerOrder`; sources of
  `d3ba9692454c0402749bfb7087b5e5f84c2af650`, 2026-12-28). Section 4.12
  wrote the record for `x` of `tok` with no bound on `x`, and the model
  written from it accepted a payment of nothing and wrote a record of
  nothing. The replay of the model's histories found it, in the history "a
  payment of nothing" `[V ACCOUNTING_MODEL.md, 7]`. Correct the
  specification: the record is written for `x > 0`, and an approval of 0 is
  refused with its call.

### 10.3 Three questions, and what was decided

Each was put to the owner in #568 and decided on 2026-12-25 (UTC). None
changes the contract, and the model follows the contract as it is.

- **A total across a change of face (Q9).** The native total is carried to
  a mandate with another face, or none, and the native count of the period
  is not. Both are in wei. It stays: a carried total can only refuse more,
  and nothing passes with it that would not pass without it.
- **A registration open at a rotation (Q10).** Its charge is carried and
  its refund is lost: for the rest of its period in a budget, for good in
  a total over the mandate's life. It stays, for the same reason: the loss
  is on the refusing side, and to give the refund back the new
  installation would have to read its predecessor's records. The owner
  reclaims before a rotation that carries (`ERC1271.md`, "x402").
- **A period of one second (D4).** It installs and never validates. The
  install stays as it is; the command line refuses what would install
  such a mandate, and the phone's review refuses the install (#568). One
  already on chain is still read, so that it can be removed.

