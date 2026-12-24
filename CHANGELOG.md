# Changelog

What changed for a user of agent-keys, a release a section, the newest
first. The rule it is kept by is in
[`docs/RELEASES.md`](docs/RELEASES.md#the-changelog); each release's tagged
commit, the numbers of its parts, the deployments it works against and its
audit are in its notes under [`docs/releases/`](docs/releases/).

An entry names its part in front where it has one (`agent-signer:`,
`contracts:`, `owner app:`). The post-quantum experiment
(`experimental/hybrid/`) has no entries here: a regular build does not
reach it and a release claims nothing about it. Its dated list is in
[`docs/POST_QUANTUM.md`](docs/POST_QUANTUM.md#revisions).

## Unreleased

Since `v0.1.0-pre.4`. This section holds the fixes of findings and what
changes the behaviour of the tagged release; the rest is gathered when the
next release is prepared, from
`git log --merges --first-parent v0.1.0-pre.4..master`.

### Security

- `agent-signer`: `permission review --out --close-payees` closes an
  ERC-6909 id's open payee list too (#605): to the addresses the id went
  to, or to "none" where no transfer of its contract stays on the
  allow-list. It closed a token's only, and wrote a proposal that
  `permission rotate` refused. The review names such an id `OPEN`, and
  `LEFT OPEN` in the one case it cannot close.
- `owner app`: on a rotation that drops a token's payee list, the row is
  bold and asks the second confirmation when `increaseAllowance` on the
  token stays on the allow-list, as it is when `approve` does: the policy
  holds both to the list, and either names a spender the list no longer
  binds. Before, only `approve` counted and the row read as a tightening
  (AK8-01, the High of the eighth audit).
- `owner app`: a rotation that lengthens or removes the budget period is a
  loosening, as one that sets or shortens it is: the policy carries a count
  only under the same period, so across a change the budgets start full,
  whatever the ended installation spent. The row is bold and asks the second
  confirmation, where lengthening and removal were plain rows. The same for
  the native face, which the policy carries the native count under alone: a
  face set, removed or changed starts the native budget full, and the rows
  say so, the set face bold where it was plain (AK8-04 of the eighth audit,
  #566).
- `owner app`: a rotation whose named installation this phone signed more than
  once, with other terms, says so in bold and asks the second confirmation,
  and so does one that names no installation where this phone signed other
  terms under the id; the last row then says against which record nothing
  loosens. A record is of a signature, not of an inclusion: a broad mandate
  signed and never installed made a raise over the installed one read as a
  cut (AK8-03, #566).
- `owner app`: a rotation that names an installation this phone has no record
  of is compared with the phone's last record, as before, and the last row
  now says against which record nothing loosens, naming "Installation
  differs", as it does after "Signed more than once"; it no longer says that
  nothing loosens against a record that may not be the one installed
  (#586, after AK8-03).
- `owner app`: the totals rules hold for the twenty-three-word form, the one
  with paymasters, as for the twenty-one- and twenty-two-word ones: totals
  without a budget period, a total below its budget, a total of zero or named
  twice, a total without its limit are refused, where that form passed the
  review and the policy refused the install (AK8-09, #566).
- `TimelockedP256RecoveryValidator`, `agent-signer`, `owner app`: a
  recovery key's delay under one day is for a rehearsal (AK8-17 of the
  eighth audit, #566, Low). The validator took a delay from ten minutes on
  every chain, and the CLI only warned about one under a day outside the
  test networks. Now the validator's least delay is fixed when an instance
  is deployed: one day, and ten minutes on an instance deployed for a test
  network, so that through the instance of a network where accounts hold
  value no tool installs a shorter one (#588). `owner add-recovery` and
  `owner replace-recovery` ask the instance for its least and refuse a
  delay under it before anything is signed, naming the least; where a delay
  under one day stands on an account all the same, `health` gives a line
  that needs the owner (#584); the owner app shows any delay under one day
  in a bold row of its own, "Short recovery delay", on every network.
- `AgentPolicy` (`PolicyRecords`): a reclaimed x402 payment in the
  mandate's native face returns its native charge too (AK8-11 of the
  eighth audit, #566, Low). The registration charged the token's limits
  and, scaled to native units, the native budget and its total; the
  reclaim gave back the token's part alone. An agent that registered
  payments and reclaimed them after expiry, paying nothing, used the native
  budget and the native total up, its own later operations refused; no
  value left the account past the owner's limits. Now the native count
  gets the charge back while it is in the period the payment was
  registered in, and the native total always, as the token's do, each
  giving back at most what it holds. The gas of the registering operation
  does not return. The test networks' instances have the fix since the
  redeploy of 2026-12-24; it bears on a chain with a native face, Arc
  testnet.
- `P256Validator`, `P256RecoveryValidator` and `P256Signer`: the install
  refuses the curve's point with x = 0 (#577), as the timelocked recovery
  validator's does since AK8-16. The modules read `x == 0` as "no key", so
  such a key was stored and then verified nothing; in the signer it also
  stayed counted among the account's permissions after its uninstall. A
  key made in a chip is such a point with a chance of about 2^-255. The
  test networks' instances have the rule since the redeploy of 2026-12-24, at
  new addresses.
- `agent-signer`: the paid request of `x402 fetch` follows no redirect. It
  goes to the URL that answered `402`, the last of the first request's
  redirects, and a redirect answered to it is shown with its status and
  its `Location`, not followed, and the command fails, saying what stays
  booked; the MCP tool `pay_x402`, which followed no redirect already,
  returns such an answer as its error. Before, `x402 fetch` sent the
  request carrying `PAYMENT-SIGNATURE` on to wherever a redirect pointed,
  another origin included, which could then present or settle the payment
  itself, though only to the seller and for the amount signed, and printed
  that server's answer (an external conformance check of the x402 client,
  C7, Low).
- `agent-signer`: `permission revoke` and `permission rotate` look for a removed
  mandate's venue allowances at every venue decoder the deployments file names,
  where they walked four of its five: an allowance to the fifth venue's spender
  stood after its mandate unless a config at hand named the venue, and a
  rotation away from it went through without the old config. The walk is over
  every venue kind, the decoders of rules under the file's `callRules…` keys
  and the earlier instances a redeploy keeps (`…DecoderV<n>`) included, and a
  unit test holds it to every such key of every deployments file (AK8-02 of
  the eighth audit, #566).
- `owner app`: on Android, "Delete test-chain enrollments (anvil 31337)",
  which deletes every enrollment of the local chain with its key at one tap,
  with no question and no fingerprint, is in the development build alone,
  as on the iPhone. It was in every build, the release build included
  (AK8-14 of the eighth audit, #566, Low).
- Release tooling, three findings of the eighth audit (#566), none in what a
  user installs from a release made so far. The MCP Registry entry names a
  bundle only after its attestation is verified and only from an immutable
  release, where it held the bundle to its `SHA256SUMS` alone, which whoever
  can replace the bundle can replace with it (AK8-08, Medium); a release
  published without immutability fails its run where it warned. Every
  workflow runs every action at a full commit hash, the two that publish to
  crates.io and to the registry included and those that only read as well
  (#587), and CI refuses another, whatever the workflow's permissions
  (`scripts/pinned-actions.sh`; AK8-10, Low). `pack.sh`
  refuses a change under `packaging/mcpb/` as it refused one under
  `signer/`, before it starts and again before it packs: the launcher and
  the manifest of a bundle are the commit's it names (AK8-15, Low).
- `agent-signer`, `owner app`: the allowance a named token paymaster takes
  its bill through follows the mandate (#561, Medium, of a reading of the
  contracts). What a paymaster takes is its own reckoning, and the mandate
  sees only the charge at the owner's price, so a paymaster that turned on
  the account could take all it was allowed, past the cap and the budget;
  a sponsor with an allowance could take it with nothing counted.
  `permission add` and `permission rotate` now give the paymaster one
  budget of the token it bills and set a sponsor's allowance of a limited
  token to zero; `permission allowance` renews it; a rotation away and a
  revoke take it back. The phone refuses an operation that installs a
  mandate with a larger allowance to its paymaster, one of another token,
  or any to a sponsor. No contract's bytecode changes.
- `agent-signer`: `permission revoke` and `permission rotate` are refused
  where the paymasters of the mandate they remove cannot be read (AK8-07 of
  the eighth audit, #566, Medium). Those are named in the transaction that
  installed the mandate and nowhere else on chain. Where the RPC did not
  show it, the CLI looked at the configs at hand, said so, and went on: a
  paymaster the installed mandate named and neither config did kept its
  allowance past the mandate, one budget of the token at most, to take
  through no policy. Now nothing is sent there. `--from-block <block>`, new
  on both commands, finds the install in the policy's logs on an RPC that
  does not serve the chain's earlier state, and
  `--leave-paymaster-allowances` is the owner's word to go on with the
  paymasters the configs at hand name. A revocation in a hurry takes the
  second: where it was never held up, it now stops once in this case and
  names the option.
- `agent-signer`: an account created with its first mandate is told the
  allowances it lacks (AK8-13 of the eighth audit, #566, Low). Such an
  account held no allowance to a token paymaster its mandate names, and
  the agent's first operation paid in the token was refused, with nothing
  said before. The creation cannot give one: when an
  operation creates the account an `approve` would run in validation and
  write the spender's slot of the token, which a bundler that enforces
  ERC-7562 refuses with the factory staked (`scripts/erc7562/test.mjs`
  holds that). So `account init-data`, `account create` and the agent's
  operation that creates the account now name each allowance owed, with
  the one budget `permission allowance` sets, and `health` holds an
  allowance of zero against the mandate, a venue's or a paymaster's, as a
  line that needs the owner. Init data, addresses and validation are
  unchanged.
- `agent-signer`: `health` says "ok" of a mandate only where it read all of
  it (AK8-05 of the eighth audit, #566, Medium). It took the comparison of
  `permission show`, which asks the chain for each entry the config names,
  and that left an all-clear, exit code 0, for: a permission with no policy,
  under which the account checks the agent's signature and nothing else; a
  policy whose entry tells the account to pass over it; a signer or a policy
  module the deployments file does not name; an entry on chain that the
  config does not name; a token the config says is paid to nobody and the
  chain pays to anyone; a paused module; and a view the RPC failed to answer
  for, read as a view the policy lacks. Each is a `DIFF` of `permission show`
  now, or an error, and `health` also reads the transaction that installed
  the permission and holds its entries to the config's, as `permission show
  --installed` does (`--from-block` as there). Where that transaction cannot
  be read the check is not made, exit code 1. A policy on an earlier
  instance that the deployments file does not keep as `agentPolicyV<n>` is a
  `DIFF` where it read "an older AgentPolicy" before.

- `agent-signer`: what a bundler says of an operation's outcome is held
  against the chain (AK8-06 of the eighth audit, #566, Medium). A bundler's
  report of an inclusion was taken as it came, its `success`, block and gas
  with it, and its refusal was taken as "not made": a bundler that delivers
  an operation and answers that it refused it had the next attempt run the
  call a second time, and one that reports an operation it never delivered
  had the command print `included`. Now the transaction a bundler names is
  read from the chain's own node, and the outcome is the EntryPoint's
  `UserOperationEvent` in it for the operation's hash, sender and nonce; an
  event of that form from another contract is passed over, and without the
  event the error says the operation may still be included. After a
  bundler's refusal the chain is asked for the operation: found, the call
  is reported as made; not found, the error keeps the bundler's reason and
  names the `--nonce` a retry passes, under which the two cannot both run.
- `agent-signer`: `gateway transfer` says "booked, not delivered" only for
  Circle's own refusal (#603). An answer that does not say whether Circle
  took the transfer (none in time, one cut short, a 500 or a 502) is said
  as not known, and every failure after the registration prints the
  transfer's order bytes, its spec hash and the signed request, so that
  the same transfer is put again in place of a second one, charged again.
- `agent-signer`: the gas price ceiling `permission add` and `permission
  rotate` propose where the config states none is never under the node's
  own price (AK8-12, Low). On a chain without a base fee and with blocks
  that pay no tip it was ten times 1 wei, a mandate whose every operation
  the chain would leave unmined until the owner rotated it.
- `agent-signer`: a mandate not yet rotated after a redeploy is asked of
  the policy it is installed with for its gas price ceiling and its
  paymasters (#602). The CLI asked the policy the deployments file names,
  which holds nothing of the account: an agent's operation through a
  paymaster its mandate names was refused before signing, and its price
  was not cut to the ceiling, so the policy refused it.
- `agent-signer`: the operation that creates the account offers at most
  the ceiling its first mandate installs, and a bundler's floor above it
  is refused before the repriced operation is signed (#604). The price
  went uncut there, and while fees stood above the ceiling the policy
  refused the operation the key had signed.

### Changed

- `owner app`, `agent-signer`: a direct ERC-20 `increaseAllowance` or
  EIP-2612 `permit` sent from the root key is named in the review, with the
  spender, the amount and a permit's holder, where it read as a call this
  version cannot decode and, in expert mode, as "Unknown call". What is
  signed or refused is as before: refused with expert mode off, a bold row
  with a warning and the second confirmation with it on (#589, from the
  re-read of the eighth audit's fixes, #566).
- `contracts`: on Arc testnet the deployments file names as
  `kernelFactoryStaker` the `FactoryStaker` this project deployed and
  staked there (#490), `0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710`, in
  place of ZeroDev's, `0xd703aaE79538628d27099B8c4f621bE4CCd142d5`, which
  holds no stake there and is kept as `kernelFactoryStakerV1`;
  `Deploy.s.sol` writes it for that chain. The `initCode` of a new
  account's first operation there names a staked factory, as on the other
  two networks, so that a bundler that enforces ERC-7562 can take it. The
  account's address does not change.
- `agent-signer`: a replaced staker of the account factory
  (`kernelFactoryStakerV<n>`) is refused as a mandate's target, as the
  current one is.
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` pay the
  cheapest of a server's options the account can pay within the caller's
  cap, or the one named by its index in the server's list (`--option`,
  `option`), and nothing else. Before, they took the first option the
  account could pay, whatever its price, and stopped when the cap refused
  it (#488). An option above the cap, to a payee off the token's payee
  list, or of no amount is now passed over with its reason, and each line
  names the option's index. They send the request with a method and a
  JSON body (`--method`, `--data`, `--data-file`; `method`, `data`), the
  same again with the payment; GET without a body as before, and
  `pay_x402`'s reach is the same for every method. The authorization
  lives as long as the option's `maxTimeoutSeconds` down to a minute,
  where it was two minutes at least, so an unsettled payment can be
  reclaimed sooner.
- `agent-signer`: `permission rotate` carries the totals over a mandate's
  life across a change of the budget period (#487). It names the old
  installation where the new mandate sets a total, so each total starts
  from what the old one charged to it, while each budget per period
  starts from zero; before, both started from zero. The `spent amounts:`
  line says which count starts from zero and which is carried, and
  `permission show --installed` names the old installation without
  saying that its counts per period went on. Without a total, a change
  of period carries nothing, as before.
- `owner app`: the review's "Totals continue" row says that a total
  continues also where the predecessor renewed its budgets by another
  period, where each budget per period starts from zero (#487), from the
  next build of the app.
- `agent-signer`: `order call` takes `--nonce`, the EntryPoint nonce an
  earlier attempt printed, as `op send` and `op batch` do: a call at a
  venue of rules retried after a timeout, a CCTP burn say, is then the
  same operation, made once at most and refused as `already used` once it
  was. Its JSON gives the operation's `nonce` and `userOpHash`. Before, a
  retried `order call` was a new operation, charged and made again. When
  an operation went out (a bundler took it, or `handleOps` was sent) and
  its inclusion was not seen, every command that sends one says that it
  may still be included, with its user operation hash, its nonce, how to
  read whether it was, and the `--nonce` a retry passes; `order call` and
  `order swap` said "not made" there, as before a refusal. A bundler that
  gave no answer of its own to the operation (a timeout, a dropped
  connection, a gateway's error in its place) counts as one that may have
  taken it.
- `agent-signer`: a mandate cannot say "pay anyone" (#514). A token's
  `payees` is a list or `"none"`, paid to nobody, which a venue may charge
  and the agent can neither transfer nor pay x402 in; the CLI refuses
  `"none"` beside a `transfer` or `transferFrom` of the token on the
  allow-list or `"x402": true`. `permission add`, `permission rotate` and
  an account's first operation refuse `"anyone"`, which they installed
  before as an open list, and a token without `payees`, now with a message
  that names the token, the two forms and how a mandate installed open is
  closed, and that does not offer `"anyone"`. Such a
  mandate keeps working on chain until it is rotated, and `permission
  show` names it `OPEN`. `permission rotate --add-payee <token> <address>`
  rotates in place to the config with that address on the token's list
  and writes it; `x402 fetch` and `pay_x402` name the seller off the list
  and that command for an option they pass over. `permission review
  --close-payees` closes an open list to `"none"` where the agent paid
  nobody, and `--out` refuses a config with an open list without it.
- `owner app`: the review refuses an install whose token has no payee list
  beside a `transfer` or `transferFrom` of it or x402 in it, and shows a
  token without a list as "none — paid to nobody" (core 0.3.19, apps
  0.4.17).
- `contracts`: `PolicyInstall`, the install code of `AgentPolicy`, refuses
  a token without a payee list beside a `transfer` or `transferFrom` of it
  on the allow-list or with x402 in it (`InvalidConfig`), in every install
  form (#514): a hand-built mandate cannot say "pay anyone" either. A
  token paid to nobody, beside its `approve` alone or with no entry on it,
  installs as before. A change of a deployed contract's source, on the
  test networks since the redeploy of 2026-12-22; a mandate installed so
  before keeps working until rotated.
- `contracts`: an ERC-6909 id has a payee list as a token has (#514), kept
  under its `idAsset` and given in the install's `TokenPayees`: with one,
  `AgentPolicy` lets its `transfer` and `transferFrom` pay, and its
  `approve` name, a listed address only. `PolicyInstall` refuses an id
  without a list on a contract whose `transfer` or `transferFrom` the
  allow-list names, and installs the ids before the lists. A change of a
  deployed contract's source, on the test networks since the redeploy of
  2026-12-22.
- `agent-signer`: a `tokenIds` entry says who the id may be paid to,
  `"payees"`, a list or `"none"`, as a token does (#514); an entry without
  it, `"anyone"`, or `"none"` beside its contract's `transfer` or
  `transferFrom` is refused at an install and a rotation. A list is
  installed under the id's `idAsset`, on a policy the build knows to take
  one. `permission show` reads each id's list back from the chain and the
  install, and names an id installed open `OPEN`.
- `owner app`: the review shows a token id's payee list, and refuses an id
  without one beside its contract's transfer, and a list on a policy not
  known to take one (core 0.3.22, apps 0.4.20).
- `contracts`: a mandate may hold a ceiling on the price per gas (#514), a
  fixed `maxFeePerGas` in a twenty-two-word install form, compared in
  validation with the operation's own `gasFees`; an operation above it is
  refused. `PolicyInstall` refuses an install whose first word names no
  form before anything is read. A change of a deployed contract's source,
  on the test networks since the redeploy of 2026-12-22.
- `agent-signer`: every new mandate on a policy that takes it has a gas
  price ceiling, `policy.maxFeePerGas`, or one `permission add` and
  `permission rotate` propose from the chain's fees and print; an account
  created with its first mandate needs it stated. The agent's operations
  offer at most the installed ceiling, and `permission show` reads it back.
- `owner app`: the review shows a mandate's gas price ceiling, or that it
  has none, and refuses one for a policy not known to take it.
- `contracts`: a mandate names the paymasters it accepts (#514), in a
  twenty-three-word install form; `AgentPolicy` refuses an operation
  through any other, where it took any but the account. A sponsor bills
  nothing; a paymaster that bills a limited token at a price per native
  coin is charged, to that token's cap, budget and total, the most the
  operation can cost at that price. The view `paymaster(account, id,
  paymaster)` is read through the policy. A change of a
  deployed contract's source, on the test networks since the redeploy of
  2026-12-22.
- `agent-signer`: `policy.paymasters` names them; an agent's operation
  through a paymaster the installed mandate does not name
  (`GAS_TOKEN_PAYMASTER`, `--sponsored`) is refused before signing, and
  `permission show` reads each back.
- `owner app`: the review shows each paymaster a mandate names and what it
  may bill, or that it names none, and refuses what the policy refuses.
- `owner app`: under a native budget of 0 the review says that the account
  pays no gas for the agent, and what follows: each operation needs a
  paymaster, one of those the mandate names, and where it names none the
  agent can do nothing. It showed "Budget: 0 ETH" alone.
- `contracts`: `AgentPolicy` is divided a step further (#251): its
  twenty-two views, `paymaster` among them, run in a new fixed part,
  `PolicyViews`, and `setGuardian` and `pause` in `PolicyInstall`, each
  reached through the policy's fallback by DELEGATECALL, at the policy's
  address and with its ABI, which `IAgentPolicy` now declares whole; any
  other unknown call reverts, as before. `PolicyInstall` is deployed on its
  own instead of by the policy's constructor, and the policy is constructed
  with both parts and their code hashes, refusing a part with other code
  (`WrongPart`). `Deploy.s.sol` deploys `PolicyInstall`, then `PolicyViews`,
  then `AgentPolicy`, and records the new part as `policyViews`. The policy
  is 19,647 bytes, its creation code 20,060 (23,950 and 43,980 before);
  validation costs 22 to 24 gas more, a view through the fallback a
  DELEGATECALL more. A change of a deployed contract's source, on the
  test networks since the redeploy of 2026-12-22.
- `contracts`: `AgentPolicy` is divided a third step (#251): the
  registration of an x402 authorization and of a venue's order or call
  runs in a new fixed part, `PolicyRecords`, which validation reaches by
  DELEGATECALL on the policy's storage and transient storage, so that a
  registration is charged with the operation's transfers, ids and
  paymaster bill against one cap per operation, one budget and one total,
  as before; `x402Reclaim` runs there too, through the policy's fallback,
  at the policy's address and with its ABI. The policy is constructed with
  the part and its code hash, as with the other two, refusing other code
  (`WrongPart`); `Deploy.s.sol` deploys `PolicyRecords` after `PolicyViews`
  and before `AgentPolicy`, and records it as `policyRecords`. The policy is
  15,587 bytes, its creation code 16,133 (19,647 and 20,060 before); an
  operation that registers costs about 1,230 to 1,380 gas more, 3,730 to
  3,880 the first time in a transaction, one that does not 228 to 268
  less. A change of a deployed contract's source, on the test networks
  since the redeploy of 2026-12-22.
- `owner app`: the review names the policy's records part,
  `policyRecords`, as it names its install and view code (core 0.3.23,
  apps 0.4.21).
- `agent-signer`: an operation's fees, and those of every transaction the
  CLI sends (`account fund`, `account create`, `handleOps` from the gas
  wallet), are never under the node's own price (`eth_gasPrice`): the tip
  at least that price less the base fee, the fee cap at least that price.
  Before, they were alloy's estimate alone, which on a chain whose base fee
  is 0 and whose last blocks paid no tip, as most of BNB Smart Chain
  testnet's do, is 1 wei, which such a chain is not seen to mine. Where alloy's
  estimate reaches the node's price nothing changes; where the node asks
  more, as Arc testnet's at times does, the tip rises to it, and so does
  the node's `maxFeePerGas` that bounds a bundler's fees.
- `owner app`, `agent-signer`: the owner app's release id is
  `io.postcryptum.agentkeys.owner` (the owner's decision,
  `docs/APP_ATTEST_ORG.md` §8). An Android release build and an iOS Release
  build carry it; a development build keeps `dev.tpmsign.owner.spike`, so
  the keys an installed development app holds stay usable. `key create
  --phone` accepts a key attested to either app, with the app's signing
  certificate pinned or named by `--android-app-digest` as before; before,
  a key attested to any app but the development one was refused. The CLI
  pins the certificate of the release key
  (`6a3d215ffd3873132ad8d50dae37fadd4476e2d93701a120d10083aa83b2b395`), so
  the released app needs no `--android-app-digest` and the result says
  "(pinned)". A `distribution` build of the CLI accepts the release id
  alone, and compiles now that a digest is pinned.
- `agent-signer`: `mcp` reads its ceilings from the environment too, for
  a client that passes an optional setting only there, as an MCP bundle
  does: `AGENT_SIGNER_MCP_MAX_WEI` and `AGENT_SIGNER_MCP_MAX_PAYMENT`
  (`<token>:<amount>` entries, comma-separated), each read only when its
  flag is not given, and an empty one unset. A refusal names the flag or
  the variable that set the ceiling. A blank `--max-wei` or `--max-payment`
  amount is refused when the server starts; before, it was read as a
  ceiling of 0.
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` pass over an
  option above its token's `maxPerOp` in the config, naming the cap,
  before anything is registered, and choose among the rest; with
  `--max-amount` or `max_amount` too, the smaller bound holds. Before, such
  an option was not named; where it was the cheapest in the token of the
  first option the account could pay, it was taken and refused on chain at
  registration, and an option in another token that fitted was never tried
  (an external conformance check of the x402 client, C2). The config's
  figure only narrows the choice: an option a higher cap on chain would
  take is passed over.
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` count an
  authorization's end from the later of the chain's clock and the
  machine's. Before, on a machine whose clock was behind the chain's by
  more than the authorization's lifetime, the payment was registered and
  charged, could not be settled, and the command failed without saying so;
  a failure between the registration and the payment now names the
  transaction and `x402 reclaim`.
- `agent-signer`: the payment of `x402 fetch` and of the MCP tool
  `pay_x402` carries the server's `extensions` back as they came, as x402
  v2 asks of a client. Before, they were left out, so a server that reads
  them in the payment did not find them: a seller's `bazaar` entry was not
  catalogued from a payment of ours.
- `agent-signer`: a config without `account` and without
  `policy.maxFeePerGas` is refused with the case of an existing account
  first: pin `account`. Before, the message named only the ceiling, which
  for an existing account leads to another address.
- `agent-signer`: an answer other than 402 that also carries
  `PAYMENT-REQUIRED` is named and not paid: `x402 fetch` prints a line
  saying that the server answered so and also sent `PAYMENT-REQUIRED`,
  that only a 402 is paid and that nothing was paid, and exits as the
  status has it; the MCP tool `pay_x402` returns the content with a
  `note` saying the same. Before, such an answer was printed with its
  status and the offer went unmentioned; nothing was paid then either
  (an external conformance check of the x402 client, C5).

- `contracts`: `TimelockedP256RecoveryValidator`, a second recovery
  validator, whose key takes root only after a start that is seen on chain
  and a delay the owner chose at install, one day to 30 days, and from 10
  minutes on a test network's instance (#557, #588).
  `P256RecoveryValidator` is unchanged. It is on the test networks since
  the redeploy of 2026-12-24. Its install refuses the curve's point with x = 0, a key the
  module would hold and read as "no key" (AK8-16 of the eighth audit, #566,
  Low).
- `agent-signer`: the config's `recoveryDelay`, a number of seconds or
  `"none"`, says which of the two a recovery key goes on (#557). `owner
  add-recovery` and `owner replace-recovery` refuse a config without it;
  before, every recovery key took root at once and nothing said so. `owner
  recover --start` puts a recovery with a delay on record, `owner recover`
  takes the account over once it is due and until then says when, `owner
  status` shows the delay and the start, and `owner replace-recovery` ends a
  start that is not the owner's.
- `agent-signer`: `health` reads the chain for what needs the owner: a
  started recovery, a root or recovery key that is not the expected one, a
  mandate that has ended or is not as the config says (#557). It opens no
  key, needs the RPC alone, and exits with 2 when something does.
- `owner app`: the review says when a recovery key could take the account
  over, "at once, with no delay" or a delay after a start, and refuses
  install data the validator would not take (core 0.3.25, apps 0.4.23).
- `owner app`: on a rotation, an operation that removes a permission and
  installs one, the review adds the section "Against the mandate it
  replaces": the new mandate compared field by field with the phone's own
  record of the one that ends, each term that lets the agent do more in
  bold and asking the second confirmation, another agent key, another
  installation than the one carried, a missing record and a dropped carry
  marked too, and what tightens or stays listed plainly (#514, item 2).
  The core returns a record of each mandate signed (`mandate_record`) and
  takes the app's records with every request (`open_request`), in the
  order they were signed; the request's `laptop.epoch` hint keys the
  record and decides nothing else. An operation that installs two
  permissions is refused. Core 0.4.0, a binding change. The apps keep the
  records with the enrollment, from the moment the owner signs.
  `agent-signer` gives the hint, and prints the same section before the
  QR, compared with the mandate as the transaction that installed it
  carried it; `permission show` gives the installation's number.

## 0.1.0-pre.4, 2026-12-18

Tag `v0.1.0-pre.4`. Notes: [`docs/releases/v0.1.0-pre.4.md`](docs/releases/v0.1.0-pre.4.md).
Audit: [`audits/audit7`](audits/audit7/README.md).

### Known after the release

Fixed after this tag, under "Unreleased".

- **2026-12-22: a Low in `x402 fetch`, not fixed in this tag (an external
  conformance check of the x402 client, C7).** The paid request, the one
  carrying `PAYMENT-SIGNATURE`, follows a redirect, to another origin too,
  which receives the signed payment and could present or settle it itself,
  though only to the seller and for the amount signed; the command prints
  that server's answer. The MCP tool `pay_x402` follows no redirect.

### For a user, in short

- **A mandate can carry a total over its whole life,** beside its budget
  per period: for the native token, a token and a token id. The policy
  refuses a charge past it, the phone shows it before the owner approves,
  and the command line installs, shows and counts it. It needs a policy
  deployed on the test networks since 2026-12-17.
- **The policy on the three test networks is a new instance,** of
  2026-12-18. A permission on an earlier instance keeps working, held to
  its mandate, until its owner rotates it; the rotation carries what was
  spent, and off the instance of 2026-12-17 what each total was charged.
  The phone signs for the new instance from the owner app 0.4.14.
- **A mandate may not name the account's own validators, nor a module's
  `onInstall` or `onUninstall`.** The policy and the phone's review refuse
  both, and the command line the hooks and the project's own modules.
- **`permission spent` no longer shows 0 for what the policy counted.** An
  operation it cannot read, or a count carried by a rotation whose window
  it cannot settle, is written `spent up to` the policy's own count, and
  `--alert-at` goes by it.
- **A mandate can be read beside what its agent did.** `permission review`
  marks what the agent never used and can write a narrower config;
  `permission spent` gives each budget's share spent and exits with 2 at a
  line the owner sets, for a scheduler.
- **`permission show` says more, and a script can go by it:** x402 for each
  token, the units, `--check` with an exit code, and `--installed`, which
  lists what the permission was installed with.
- **Whether an x402 payment took place is asked of the token,** not taken
  from the server, and a refusal that is likely the settlement's fault is
  said to be.
- **The binary and the account say more about themselves.**
  `agent-signer --version` names the commit it was built from;
  `account status` names the chain, the node that answered and the kind of
  each key.

### Security

Fixes of the four findings of [`audits/audit7`](audits/audit7/README.md),
all in the tagged commit: #492 and #497 (Medium), #493 (Low), and the
third, on what a mandate may name (#502, High), fixed in #495.

- `contracts`, `agent-signer`, `owner app`: a mandate may not name as a
  target a validator the account has installed, under any function, nor a
  module's `onInstall` or `onUninstall` on any target; nor may a venue's
  decoder open either, so a venue whose place or spender is one of the
  account's validators is refused at install, and a judged call of a hook
  in validation. `AgentPolicy` refuses both at install, reading the
  account's validators from it (an account that does not answer the read
  reverts the install, `UnreadValidators`), and the hooks again in
  validation; the CLI refuses the hooks before anything is signed, as it
  refused the project's modules already; the owner app (core 0.3.14, apps
  0.4.13) refuses both and signs no such install. Before, only the CLI
  held the rule for the modules, and the hooks were held by nothing: a
  mandate prepared elsewhere could name them, and the phone showed its
  rows as ordinary allow-list entries (#502, High; fixed in #495).
- `agent-signer`: `permission spent` and `permission review` read an
  operation from its transaction's call of the EntryPoint in either form,
  `handleOps` or `handleAggregatedOps`, and only where it hashes to the hash
  in the EntryPoint's event; `permission show --installed` reads an install
  from either form too. They read `handleOps` alone before, so an operation a
  bundler delivered through `handleAggregatedOps`, or through another
  contract, was not read, and `permission spent` took it for no charge:
  under a budget per period, a token that only such operations charged in
  the current window showed as `spent 0`, and `--alert-at` did not alert.
  The policy's counts on chain were right; the report was not. Now a token
  that no read operation charged, in a window with an operation the command
  could not read, is written `spent up to` with the policy's own count,
  which is never less than what the window spent, `--alert-at` goes by it,
  and a `not read:` line names the operations by their transactions; the
  review names them the same way and still writes no proposal from them
  (#492, Medium; fixed in #496).
- `agent-signer`: `permission spent` shows a count a permission started
  from in the window that count is of. A rotation starts the new permission
  from what the old one spent (#287), and the command took a token's count
  for the current window's only when an operation of this permission, in
  this window, had charged the token. So right after `permission rotate` to
  a new id, a count carried inside its window showed as `spent 0`, and
  `--alert-at` did not alert; after a rotation that changes the native
  token's face it was so for every token. The policy's counts on chain were
  right; the report was not. Now the command asks whether the permission's
  installation began in the current window (the policy's state in the block
  before the window, then the install in the policy's logs of the window's
  blocks) and asks the installation it continues which window each count is
  of: a count carried inside its window is shown and `--alert-at` goes by
  it, and one carried from an earlier window is nothing spent in this one.
  Where the install cannot be read, the count is written `spent up to` and
  a `carried:` line says why; a log read that fails is an error
  (#497, Medium; fixed in #498).
- `contracts`, the proofs: the list of rules broken one at a time, each to
  see its proof fail, gains the booking of the native total over a
  mandate's life (`native-total-booked-short`). The token total had this
  break and the native one did not, so nothing showed that
  `check_total_native_twoPeriods` fails when the native total is booked
  short (#493, Low; fixed in #494). No contract changes.

### Changed

- `contracts`: `AgentPolicy` takes a total over a mandate's life beside its
  budget per period: one for the native budget, one for a token and one for
  a token id (#470). The install data has a twenty-one-word form that sets
  them, and every earlier form decodes as before. Refused at install: a
  total without a period, the form with no total in it, a total below its
  budget, a total of 0, a token's or an id's total without that limit, and
  a token or an id named twice. Every charge that adds to a budget adds to
  its total, and past the total it is refused as past the budget;
  `x402Reclaim` returns to the total what it returns to the budget. At a
  rotation a total starts from what the predecessor charged to the same
  total, cut to the new one, and from zero where the predecessor kept none;
  a carried count that reaches the new total installs a mandate that
  refuses every charge to it. New views: `total`, `tokenTotal`, `idTotal`,
  `totalSpentBefore` and `tokenTotalSpentBefore`. `VERSION` stays `0.1.0`
  (house rule 9) (#473).
- `contracts`: on Base Sepolia, Sepolia and Arc testnet the current
  `AgentPolicy` is a new instance,
  `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, with its install code at
  `0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`, deployed on 2026-12-18 from
  `a6315cf4c74c4d297c589c1c4ceb3a4ce9e37495`: the totals of #473 and the
  rule of #495 on what a mandate may name. Every other contract is where
  it was. The two instances before it hold the permissions on them to
  their mandates as before. That of 2026-12-17,
  `0x0cE01e5dC94cCa22db64D9c846ccfb9a5F4B35Aa`, with its install code at
  `0xC2e068259b443bfE291453f6762F2e8A89a1a428`, is recorded as
  `agentPolicyV16` (Base Sepolia), `agentPolicyV9` (Sepolia),
  `agentPolicyV4` (Arc testnet) and `policyInstallV3`: it takes totals and
  lacks that rule. That of 2026-12-03 (2026-12-04 on Arc testnet),
  `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`, is recorded as
  `agentPolicyV15`, `agentPolicyV8` and `agentPolicyV3`: it takes no total
  (#481, #500).
- `agent-signer`: a config takes a total over the mandate's life:
  `policy.total` (wei), `tokens[].total` and `tokenIds[].total` (the
  token's smallest units). A file whose total has no `period`, is 0 or is
  below its budget is refused at every command. With a total,
  `permission add` and `permission rotate` write the twenty-one-word
  install form; without one the bytes are those of before, so a file
  without totals installs the same mandate and derives the same account.
  Where the config sets a total and the policy its deployments file names
  does not answer `total`, `add`, `rotate` and the account's derivation are
  refused before anything is signed. `permission show` lists `total`,
  `token total` and `token id total`, chain against config, and a
  difference is a `DIFF` that counts for `--check`. `permission rotate` and
  `add` say, with `--dry-run` too, which count each total starts from. A
  rotation that changes the period carries nothing, as before, so its
  totals start from zero (#478).
- `agent-signer`: `permission review`, a new command that sends nothing. It
  reads the agent's operations under the permission since its last install,
  the calls inside a Safe transaction with the shape judge the mandate
  pins, and marks each allow entry, token, payee and venue `used` (how
  often, when last) or `UNUSED`, and a token without a payee list `OPEN`,
  with who it went to. Each token's most in one operation and in one window
  stands beside its cap and budget. `--out <file>` writes the config
  without what was unused, to install in place with
  `permission rotate --old-id <the same id>`, which keeps what was spent:
  it writes a new file only, and only from a config that is the mandate on
  chain; it never empties a payee list, keeps every token once the agent
  has registered an order, keeps the totals, and writes nothing while an
  operation was not read. `--close-payees` closes an open list to the
  addresses paid (#462, #478).
- `agent-signer`: `permission spent`, a new command that sends nothing:
  each budget's share spent in the current window and each total's share
  over the mandate's life, by the latest block's time, in whole per cent
  (`<1%` for a share above none and below one). With
  `--alert-at <percent>` it exits with 2 at or over the line, for a
  scheduler that tells the owner. On a node that has dropped its old blocks
  (EIP-4444) it reads from the blocks the node keeps, and refuses with the
  reason where they do not reach back to the window's start (#462, #465,
  #478, #482).
- `agent-signer`: `permission spent` and `permission review` print the
  bound `validUntil` sets on a mandate with a window: from now it can give
  at most one budget in each window left until `validUntil`, the current
  one included. `spent` adds to each budget the most it can still give,
  which with a total is the smaller of that and what the total has left;
  `review` says which of the two binds (#463, #478).
- `agent-signer`: a scan of logs that meets an RPC's rate limit (JSON-RPC
  `-32005`, HTTP 429) waits and asks for the same range again, up to eight
  times. Before, it was taken for a limit on the range: the range was
  halved down to 50 blocks and the scan gave up. `x402 reclaim`,
  `permission show --installed --from-block` and `permission review` scan
  so (#462).
- `agent-signer`: `permission rotate` refuses an `--old-id` that is not
  installed (revoked, or never added) before the owner signs, and names
  `permission add`; it failed before at the estimate, with the account's
  bare error.
- `agent-signer`: `account status` (and the MCP tool `account_status`)
  names the chain as well as its id, and the kind of each key in the config
  (`agent key:`, `owner key:`, `recovery key:`), so that a test key or an
  owner key on the agent's machine shows without opening the config;
  `owner status` writes the root validator checksummed, as the deployments
  file does.
- `agent-signer`: an account that holds nothing to pay for its creation is
  told to receive some from any wallet, with `account fund` named as the gas
  wallet's way; the message sent a setup with a bundler and no gas wallet to
  a command it cannot run.
- `agent-signer`: `permission show` (and the MCP tool `mandate_show`, which
  returns its text) says for each token whether x402 is on, on chain and in
  the config, and a token whose x402 setting differs is a `DIFF`. Its lines
  name the amounts (`per operation`, `budget`) and their units (`wei` for
  native amounts; a token's smallest units). `permission show --check`
  exits with 2 when the chain and the config differ. `owner status`
  explains `installed`, `may take root` and `is root now` (#405).
- `agent-signer`: `permission show --installed` lists the entries the
  permission was installed with, read from the transaction that installed
  it and each read back from the chain: an entry the chain allows and the
  config does not name is a `DIFF`. The closing line of `permission show`
  (and of `mandate_show`) names the flag (#405).
- `agent-signer`: `permission show --installed` finds the block of the
  install by stepping back from the latest block, so it lists an install
  through an RPC that keeps only recent state, where the install is within
  what that RPC keeps. An older install is an error that names
  `--from-block` (#434).
- `agent-signer --version` prints the commit the binary was built from after
  the number: `agent-signer 0.1.0 (commit <40 characters>)`. A published
  crate takes it from its manifest, a checkout from git (with
  `, with uncommitted changes` when the sources differ from the commit), an
  archive from `AGENT_SIGNER_COMMIT` at build time; without any it says
  `commit not recorded` (#405).
- `agent-signer`: `account status` (and the MCP tool `account_status`,
  which returns its text) has a `node:` line with the client the RPC names,
  and says when the RPC is on this machine, where the chain may be a fork
  with the public network's id. Under `ep deposit` it says that an
  operation's gas comes from the deposit and not from the balance (#405).
- `agent-signer`: when a server refuses an x402 payment as an invalid
  signature, `x402 fetch` adds a `note:` (and `pay_x402` a `note`) that
  the account itself accepted that signature before it was sent, so the
  fault is likely in the settlement: a facilitator that settles with too
  little gas for a smart account's check, or on a node behind the
  registration, reports it so (#435). When the facilitator reports its own
  wallet short of gas (x402's `invalid_exact_evm_facilitator_insufficient_balance`,
  x402-foundation/x402#4708), the note says that instead; the payer's
  `invalid_exact_evm_insufficient_balance` gets no note.
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` ask the token
  whether the authorization was used, right after the server's answer, and
  say `booked` by that: a server that reports a successful settlement and
  did not settle no longer silences the line (the token is asked again for
  a few seconds first, and the line says not to pay a second time). Before, the server's
  `success: true` was believed until the authorization expired (the limit
  noted with #417). A payment the token shows as used while the server
  reported none is said as `settled`. `pay_x402` returns the token's
  answer as `usedAtToken` (#405).
- `agent-signer`: `permission rotate --help` says what the config's own id
  as `--old-id` does: it replaces the permission in place, a new agent key
  under the same id with its spent amounts carried. The behaviour is not
  new; a test holds it now (#444).
- `owner app`, `owner-core`: the review of a mandate whose budgets renew
  has a row "At most in all": each budget at most N times over, N being the
  periods left until "Valid until", counted from the phone's clock when the
  request is opened, or from `validAfter` where that is later (#468). With
  a total the row gives the smaller of the total and N budgets (#477).
- `owner app`, `owner-core`: a mandate with totals is shown with a row for
  each ("Total", "Token total", "Token id total"), and with "Totals
  continue" where it continues a predecessor. The review refuses what the
  policy refuses at install, an encoding that is not the one it would
  write, and totals for a policy instance that does not take them (#477).
- `owner app`, `owner-core`: the apps know the current policy on the three
  test networks, the instance of 2026-12-18, which takes totals as the one
  of 2026-12-17 did; an earlier build refuses a mandate for it, as for any
  policy module it does not know. The instances of 2026-12-17 and
  2026-12-03 are superseded, and the build pins each by address and code
  hash as a known predecessor of a carry, so a rotation off either to the
  current one is shown with its spent amounts carried ("Continues");
  before, only the current policy was one, and such a rotation was
  refused. A new mandate for a superseded instance is refused as before.
  Core 0.3.15, apps 0.4.14 (#481, #500).
- The name holders on npm and PyPI (`agent-signer` 0.0.2 on both,
  `hw-signer` 0.0.2 on PyPI, published on 2026-12-13): the install line
  they print names `--version <a release's number>`, without which
  `cargo install` picks no pre-release (#442).

### By pull request

**The fixes of the audit's findings.** `permission spent` and
`permission review` read `handleAggregatedOps`, and an operation they
cannot read is never taken for no charge (#496, for #492). A count a
rotation carried is shown in the window it is of (#498, for #497). The
break for the native total's booking (#494, for #493). The account's
validators and a module's install hooks refused as a mandate's targets, in
the policy, the command line and the phone's review (#495, the third
finding).

**The policy and its proofs.** A total over a mandate's life beside its
budget per period: the install form, the charges, the carry and the views,
with their tests, two fuzz invariants and four proofs (#473).

**The command line.** `permission show`: x402 for each token, the units and
`--check` (#424); `--installed` (#428), its install found from recent
blocks (#434). `--version` names the commit (#425). `account status`: the
node that answered and where an operation's gas comes from (#426), the
chain's name and each key's kind (#441). x402: whether a payment took
place is asked of the token (#427); a refusal as an invalid signature is
said to be likely the settlement's (#436), and a facilitator short of gas
is said so (#464). An account with nothing to pay for its creation is told
to fund it from any wallet (#440). `permission rotate` refuses a permission
that is not installed (#452), and replaces one in place under its own id,
now tested and in `--help` (#444). `permission review` and
`permission spent` (#462), with the bound `validUntil` sets (#463), `<1%`
for a share below one per cent (#465) and a node that dropped its old
blocks (#482). Totals over a mandate's life (#478).

**The phone.** "At most in all" (#468). Totals encoded and reviewed (#477).
The policy of 2026-12-17 and the one before it as a predecessor, with core
0.3.13 and the apps 0.4.12 (#481). The policy of 2026-12-18 and the two
before it as predecessors, with core 0.3.15 and the apps 0.4.14 (#500).

**The test networks.** The redeploy of `AgentPolicy` with totals recorded
(#481); four mandates moved to it, and the runs under them (#485). The
redeploy with the rule on what a mandate may name recorded (#500); eight
mandates moved to it and a ninth added, each until 2027-03-31, and three
transfers by CCTP into Arc testnet (#501). The runs on Arc testnet of
2026-12-15 (#453). Three x402 payments to a service listed in Circle's
Agent Stack marketplace (#489). A staked factory of the project's own on
Arc testnet, its deploy script, and a first operation through it (#490).

**Packaging, publishing and CI.** The published README names the version
being published, and an upload needs its number (#420). The crates
published as `0.1.0-pre.3`: the install lines and the pages (#421). A
workflow that publishes a release's tag to crates.io with no stored token
(#422), the token held by a step that builds nothing (#423), and the
crates' entries for it set (#430). The name holders' install line names
`--version` (#442), published as 0.0.2 (#449). `source-record` takes a
pre-release tag as fixing no version (#472). Release tags placed by CI
from the notes, with an entry on the Releases page (#476). The skills'
plugin carries the release's number (#480).

**Rules and pages.** House rule 9: versions are fixed at the first mainnet
deployment only (#479); house rule 3: the audit a mainnet deployment needs
is an external one (#483). The README: the problem said first (#431), the
gas wallet where the page introduces its run (#432), long sections moved
into the docs (#438), the top rewritten short (#439), tighter and accurate
on budgets and networks (#469). The bundler first, with a recorded run
with no gas wallet (#437). The FAQ: what the agent's chip signs (#433), how
the contracts keep to the bundlers' validation rules (#446). What `ok` says
on a line of `permission show --installed` (#429). The pages after the
changes of 2026-12-12 (#447). No agent key file, and a budget in all or
per period (#466). The agent skills' repository linked, and the example
skill gives way to it (#467). The MCP server's page: the registry entry is
done, and the other catalogues (#471). The record of `audit6` (#416), and
the notes of `v0.1.0-pre.3` (#419).

**The post-quantum experiment** (`experimental/hybrid/`, and the CLI's
`hybrid-experimental` feature). In the tree and **outside what this release
claims**: no regular build compiles it. The agent's second key in the chip
by default (#443), replaced alone (#444), its hash-based seed sealed to two
enclave keys (#445), with a warning for a seed sealed the earlier way
(#447). P-384 as a second scheme (#450). SLH-DSA through Arc's own
precompile: the check (#455), its tests under Arc's rules (#457), in the
CLI (#458), the deploy script (#459). Its deployments and live runs
recorded (#448, #460, #461). Its third-party sources reviewed again (#451).
The page on what the project wants: Arc's precompile (#454), what the
web's operators did about P-256 (#484), and Bitcoin's proposal reworked as
Waystone, with why the experiment's bigger curve is P-384 (#491).

## 0.1.0-pre.3, 2026-12-11

Tag `v0.1.0-pre.3`. Notes: [`docs/releases/v0.1.0-pre.3.md`](docs/releases/v0.1.0-pre.3.md).
Audit: [`audits/audit6`](audits/audit6/README.md).

### Known after the release

The first is fixed in `0.1.0-pre.4`, the second after it, under
"Unreleased".

- **2026-12-18: a finding in the rule that bounds what a mandate may name,
  not fixed in this tag (the third finding of
  [`audits/audit7`](audits/audit7/README.md), #502, High; fixed in #495).**
  A mandate could name as a target one of the account's validators, or a
  module's `onInstall` or `onUninstall`, on its allow-list or as a venue's
  place or spender. Signed by the owner, such a mandate would let the agent
  change the keys the account's modules hold for it. The CLI refused the
  project's modules on the allow-list; nothing refused the hooks, or a
  validator as a venue's place, and no contract held either; the phone
  showed such an allow-list row as an ordinary one, and refuses a venue's
  decoder its build does not know. The instances of `AgentPolicy` deployed
  on 2026-12-18 hold the rule; the ones this tag's notes name do not.
- **2026-12-22: a Low in `x402 fetch`, not fixed in this tag (an external
  conformance check of the x402 client, C7).** The paid request, the one
  carrying `PAYMENT-SIGNATURE`, follows a redirect, to another origin too,
  which receives the signed payment and could present or settle it itself,
  though only to the seller and for the amount signed; the command prints
  that server's answer. The MCP tool `pay_x402` follows no redirect.

### For a user, in short

- **The two findings known after `0.1.0-pre.2` are fixed in a release:**
  the Secure Enclave key file's public key (#389) and the lock files'
  `serde_json` (#402).
- **An x402 payment that stays booked is said,** by `x402 fetch` and by
  the MCP tool, whenever the server does not report a successful
  settlement; `x402 reclaim` says why it left a registration.
- **`permission revoke --dry-run`** prints the call and sends nothing.
- **The MCP server can be listed in the MCP Registry** once this version's
  crates are published: the crate's README carries the registry's name.
- **One operation from the chip to the chain,** step by step with a worked
  example: [`docs/WALKTHROUGH.md`](docs/WALKTHROUGH.md).

### Security

Fixes of findings, all in the tagged commit: the two known after
`0.1.0-pre.2`, and the one of [`audits/audit6`](audits/audit6/README.md).

- `agent-signer`, `hw-signer`: a Secure Enclave key signs a probe when its
  file is opened, and a file the enclave will not sign with, or whose
  signature does not verify under the public key the file holds, is
  refused. Before, a key file whose public key had been exchanged was
  opened and reported that key, so a command that only read the public key
  could install a key that cannot sign (#389, Low; fixed in #397). Every
  command that opens an enclave key now needs the enclave able to sign.
- `agent-signer`, `owner-core`: the lock files move `serde_json` from
  1.0.154 to 1.0.157. With 1.0.154, a JSON text built for it overflowed the
  parser's stack and ended the process: one line of input ended the MCP
  server (RUSTSEC-2026-0650; with it RUSTSEC-2026-0649 and -0659). It is a
  crash, not a way to move funds. They also move `ecdsa` to 0.17.1, `serde`
  to 1.0.230 and `pin-project-lite` to 0.2.19, all three yanked from
  crates.io since, and `curve25519-dalek` 5.0.0 to 5.1.0
  (RUSTSEC-2026-0620, which a regular build does not compile). CI now
  checks the lock files against the advisory database on every pull
  request and every week (#402, Low).
- `agent-signer`: `x402 fetch` and the MCP tool `pay_x402` say that a
  registered payment stays booked whenever the server does not report a
  successful settlement. They said it only when the server sent no
  settlement at all, so a server that reported a failed one, as an honest
  server does, left the amount booked with no word about it. A settlement
  header that does not decode now ends with an error that names the
  registration and what returns it. No funds were at risk: `x402 reclaim`
  goes by the token and the chain's time. `x402 reclaim` and `x402_reclaim`
  describe `settled` as used or cancelled at the token, which is what the
  token reports (#417, Low).

### Changed

- `agent-signer`: `permission revoke` takes `--dry-run`, as `permission add`
  and `permission rotate` do: it prints the account and the calldata, and
  sends nothing. The permission commands' `--sponsored` is described in
  `--help` (#405).
- `agent-signer`: `key evict --enclave` works on the key file and opens no
  key, so a file that no longer opens can be removed. It shows the file's
  path and the public key the file holds, marked as not verified, and
  removes nothing without `--yes` (#397).
- `agent-signer`: `x402 fetch` ends with a `booked:` line when a payment
  was registered and the server reported no settlement: the amount stays
  booked against the mandate, and `x402 reclaim` returns it once the
  authorization expires. `x402 reclaim` names each registration it found
  and left, with the reason: `settled`, or `not expired` with the chain's
  time. Its `settled:` line is on standard output now and names the
  payment, where it was on standard error and gave a digest. The MCP tools
  carry the same: `booked` in `pay_x402`'s result, `left` and `chainTime`
  in `x402_reclaim`'s (#405).

### By pull request

**The command line.** A Secure Enclave key signs a probe when its file is
opened, and `key evict --enclave` works on the file (#397). The lock files
moved off the versions with advisories (#403). `x402 fetch` and
`x402 reclaim` say what is booked and why a registration was left (#410),
unless the server reports a successful settlement (#418).
`permission revoke --dry-run` (#411).

**Packaging and CI.** The MCP Registry's entry, its check and its
publishing workflow, with the registry's name in the crate's README (#404);
the environment's two rules (#406). The lock files checked against the
advisory database on every pull request and every week (#403).

**Rules and pages.** One operation from the chip to the chain
(`docs/WALKTHROUGH.md`, #401). Four pages brought in step with the code
(#407). The README and the status page name the release and the MCP server
(#409, #412). The changelog's rule (#400). The record of `audit5` (#394)
with its two dated notes (#398, #408), and the notes of `v0.1.0-pre.2`
(#395).

**The post-quantum experiment** (`experimental/hybrid/`). In the tree and
**outside what this release claims**: no regular build compiles it. A
wording pass over its pages (#396), and a dated revision of the page on
what the project wants (#414).

## 0.1.0-pre.2, 2026-12-08

Tag `v0.1.0-pre.2`. Notes: [`docs/releases/v0.1.0-pre.2.md`](docs/releases/v0.1.0-pre.2.md).
Audit: [`audits/audit5`](audits/audit5/README.md).

### Known after the release

The first two are fixed in `0.1.0-pre.3`, the third in `0.1.0-pre.4`, the
fourth after it, under "Unreleased".

- **2026-12-10: the tag's lock files pin `serde_json` 1.0.154, for which
  advisories were published on 2026-12-06 (#402).** A JSON text built for
  it overflows the parser's stack and ends the process: one line of input
  ends the MCP server of a build from this tag with its lock file
  (RUSTSEC-2026-0650). No funds can be moved by it. `cargo install` without
  `--locked` resolves a fixed version; a build from the tag's own lock file
  does not. The lock files of `master` hold 1.0.157.
- **2026-12-09: a Low in the Secure Enclave backend, not fixed in this tag
  (#389, fixed in #397).** A key file whose public key was exchanged is
  restored and reports that public key, though the enclave will not sign
  with it. A command that only reads the public key (`owner add-recovery`,
  or an agent's permission when the config has no `agentPublicKey`) could
  then install a key that cannot sign. It needs write access to the user's
  own key file, and no funds can be moved by it. The fix is in `master` from
  `c343a74f528b1661ebb6801ef4b7988fb680cbe8`; the record is in
  [`audits/audit5`](audits/audit5/README.md#correction-2026-12-09-a-low-found-after-the-report-and-fixed-in-397).
  On this tag, `key check` shows such a file: it signs with the key and
  fails.
- **2026-12-18: a finding in the rule that bounds what a mandate may name,
  not fixed in this tag (the third finding of
  [`audits/audit7`](audits/audit7/README.md), #502, High; fixed in #495).**
  A mandate could name as a target one of the account's validators, or a
  module's `onInstall` or `onUninstall`, on its allow-list or as a venue's
  place or spender. Signed by the owner, such a mandate would let the agent
  change the keys the account's modules hold for it. The CLI refused the
  project's modules on the allow-list; nothing refused the hooks, or a
  validator as a venue's place, and no contract held either; the phone
  showed such an allow-list row as an ordinary one, and refuses a venue's
  decoder its build does not know. The instances of `AgentPolicy` deployed
  on 2026-12-18 hold the rule; the ones this tag's notes name do not.
- **2026-12-22: a Low in `x402 fetch`, not fixed in this tag (an external
  conformance check of the x402 client, C7).** The paid request, the one
  carrying `PAYMENT-SIGNATURE`, follows a redirect, to another origin too,
  which receives the signed payment and could present or settle it itself,
  though only to the seller and for the amount signed; the command prints
  that server's answer. The MCP tool `pay_x402` follows no redirect.

### For a user, in short

- **An agent can be given its tools over MCP.** `agent-signer mcp` serves
  five tools over stdio (the account's state, the mandate, a call, an x402
  payment, a reclaim) and none of the owner's. Its fetch reaches public
  addresses only.
- **A rotation keeps what was spent.** A new permission carries the spent
  amounts of the one it replaces, so rotating a key does not refill the
  budget.
- **The policy on the test networks is the divided one,** with the guards
  the audits asked for, on three networks (Arc testnet is new).
- **Bids at Seaport** can be put under a mandate, shown and revoked (stage
  1; placing the bid from the CLI is not built).
- **Requests end.** RPC and bundler requests have a timeout.

### Security

Fixes of the findings of [`audits/audit5`](audits/audit5/README.md), all
in the tagged commit:

- `agent-signer`: RPC and bundler requests end after `RPC_TIMEOUT_SECS`;
  before, the MCP server could wait for good (#370, Medium, availability;
  fixed in #375).
- `agent-signer`: the MCP fetch admits globally routable unicast addresses
  only; before, its filter was a denylist with special-use holes (#372,
  Low; fixed in #376).
- `agent-signer`: tests hold the MCP fetch's refusal of a proxy and its pin
  to the checked addresses (#391, Low; fixed in #392 and #393).

### By pull request

**The policy and its proofs.** The judge asked with a gas bound and its
answer checked (#270). A decoder's call held to the allow-list's guards, a
delegated judge refused at install (#289), with tests for the judge's rules
(#294). Spent amounts carried over at install (#296), an unreachable
carried window refused (#307). Proofs: the venue-call proofs (#229), the
two-operation proofs (#277), the payee proof's witness (#288), the count of
proofs in CI and what they do not prove (#292, #295), the gas benchmark at
both precompile prices (#273). Comments that said more than the code in
three decoders (#343, #347).

**The command line.** Accounts created from the owner's key alone (#256).
A bundler's fee floor (#275, #290), bounded (#308). x402: offers the
account cannot pay passed over (#279), offer checks hardened (#308).
`permission rotate` carries the spent amounts (#297). The token-paymaster
path tested on a local chain (#298). The pairing listener never binds every
interface (#306, #309). Phone sessions: a reachability check, a code for
light terminals (#267, #268). `order call --allow` (#314). A withdrawn
module takes no new mandate (#317). Seaport, stage 1 (#341, #342). RPC and
bundler requests end after `RPC_TIMEOUT_SECS` (#375). `ruint` 1.21.1 in
place of the yanked 1.21.0 (#280). The features the published crates strip
are expected cfg values (#369).

**The MCP server.** Its design (#281), the server (#364), NAT64 and 6to4
judged as the IPv4 they carry (#367), globally routable unicast only
(#376), tests that hold the refusal of a proxy and the pin to the checked
addresses (#392, #393).

**The phone.** The apps try a request's fetch again (#271, app 0.4.9). The
review says what a payee list for the gas token does not hold (#299), warns
of a function that charges no token at a venue of rules (#310), reads the
carry-over form (#297) and checks the predecessor's code hash (#307).

**The test networks.** Arc testnet and Circle's products under a mandate
(#243). The redeploy of `AgentPolicy` recorded (#313), the owner's
migration to it and the runs on it (#329). The bridge mandate on Arc
testnet removed (#331).

**Recipes and examples.** What an agent can do at well-known protocols
(#221). A bridge recipe is for an account as it was created (#323). The
Jinn example: the boot check, the fixes of the audits, a Safe on Safe's own
code, the full loop on the deployed policy (#258, #260, #319, #320).

**Rules and pages.** House rule 9 in development (#254). The names on the
registries and the apps' licence (#278). Pages that said more than is held
(#293, #312, #361). From a finding to a fix on a mainnet (#315). The copies
of other repositories and their check (#334). Releases and full internal
audits (#348), a full audit covers the whole by reading what changed
(#387). The record of `audit4` (#388). The Russian agreed page (#355).

**The post-quantum experiment** (`experimental/hybrid/`, and the CLI's
`hybrid-experimental` feature). In the tree and **outside what this release
claims**: no regular build compiles it. The page on what the project wants
(#321, #328); the hybrid test and its schemes (#324, #326, #327, #330, #332,
#333, #335, #336, #337, #338, #339); in the CLI (#344, #345, #346, #349,
#350, #352, #354, #356, #360, #363); its deploys and live runs (#351, #353,
#358, #362); kept out of a regular build (#357, #365, #368); the migration
hardened after the audit's reading (#377, #380, #384, #386); its
third-party sources reviewed again (#379).

## 0.1.0-pre.1, 2026-11-30

Published to crates.io from `42bc6cf5e821a979295483bce1f721e106bc0f29`,
before releases had a rule, with no tag and no full audit. No list of
changes was kept for it.
