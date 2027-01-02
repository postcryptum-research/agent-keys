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

Since `v0.1.0-pre.5`. This section holds the fixes of findings and what
changes the behaviour of the tagged release; the rest is gathered when the
next release is prepared, from
`git log --merges --first-parent v0.1.0-pre.5..master`.

### Security

Fixes of the three findings of the ninth audit (#747; its record,
`audits/audit9/README.md`, follows the auditing side's re-read of them):
no Critical, no High, no Medium, 2 Low and 1 nit in the report, and none
of them in what the contracts, the tool or the phone decide.

- `scripts/deployed-code.py`, the check that the tests run the code that is
  deployed, read `new X(` with one space only, and `type(X).creationCode`
  in a deploy script with no space at all: a test or a script written with
  other whitespace between the tokens passed it unread. It reads any
  whitespace between them now, and `scripts/deployed-code-test.py` holds
  its forms in CI (AK9-01, Low).
- `owner app`: the bold rows of a job escrow's venue, "May hire" and "Judges
  the work", said that jobs can pay the provider and that a job is paid on
  the evaluator's word; the chain holds the two lists when a job is opened,
  not when it is funded, which the plain row "Earlier jobs" said and the
  bold ones did not. The bold rows say "a job the agent opens under this
  mandate" now (AK9-02, Low).
- `contracts`: the comment of `JobEscrowDecoder` on what its rules do not
  hold names the token among what a new code of the escrow may change; no
  code changed (AK9-03, nit).
- `agent-signer`: the advisories on the locked crates, scanned by the audit
  beside its report (Low). `curve25519-dalek` under the TROPIC01 backend is
  4.1.4, the 4.1 release with the fix of RUSTSEC-2026-0620; the bug is in a
  backend that a stable compiler does not build and in a multiplication
  x25519 does not use. Two stay accepted with their reasons
  (`signer/.cargo/audit.toml`), and CI asks once a week whether a fix for
  one of them is within reach.

Of the auditing side's supplementary reading of the range of the tenth audit
(#772; its record, `audits/audit10/README.md`, follows the re-read):

- `agent-signer`: `channel pay` could charge a deposit to the budget a second
  time. A deposit is kept in the state file before its registration is sent,
  and its transaction is written once the operation is included; a run cut
  short between the two left it without one, and the next run read a deposit
  without a transaction that the node did not show registered as none at
  all, so where the node was behind the registration, or the bundler still
  held the operation, a new deposit was registered and charged beside it.
  The first stays withdrawable: no token is lost, the period's budget and
  the token's total are spent twice. A deposit is now kept with the nonce
  of the operation that registers it; while that nonce is free the next
  registration takes it, so that one of the two can run at most. A deposit
  kept by a version before this one, without a nonce, is named, and no new
  one is registered while it can still be taken (#798, AK10-01, Medium).

Beside the audit:

- `agent-signer`: a request to the session with the owner's phone that
  announces a body and does not send it no longer ends the command or holds
  the session (#756, Low). In `0.1.0-pre.5` a host that reaches the
  session's port on the local network could do both with one request,
  without the code: a length nobody has the memory for aborted the CLI
  (`tiny_http` 0.12.0, fixed in its 0.12.1), and a request to a wrong path,
  or one that is no answer, held the session past its timeout. No key and
  no signature was in reach. `tiny_http` is 0.12.2, which also closes
  RUSTSEC-2026-0729 and RUSTSEC-2026-0730; neither reached the session,
  whose answers carry nothing of a request in their headers and which no
  proxy stands before.

Of an automated review of everything since `v0.1.0-pre.5`:

- `owner app`: four things the review of an operation showed or signed (#774).
  A handover of the account's root to a contract that checks no owner's key is
  refused; signed, it left the owner unable to act or to revoke the agent. An
  unknown token under the signing domain of a token the build knows is refused:
  the agent's x402 payments would have moved the known one, which the screen did
  not name. A domain the build cannot place is in bold and warned of. The names
  in an order's document stand in quotes, marked as unverified. And what becomes
  of a venue's charge is said of a lifetime total too, which counts it for good.
- Payment channels, before their first release: `owner remove-vouchers` takes the
  validator of vouchers off an account although the deployments file marks it as
  withdrawn or names a later one, each command says that an account has a
  withdrawn one, and a deposit is no longer charged for vouchers which the
  validator would refuse: under a permission of another signer than it speaks
  for, or after an `invalidateNonce` (#776). `channel pay` charges one deposit at
  most in a run, names it whenever a payment ends without an answer, and sends
  it again instead of charging another; an answer that was paid for is given out
  whatever is wrong around it; and `channel withdraw` says what it does not know
  of the vouchers given (#777).
- `permission read` could be shown a mandate that is not the one in force (#779).
  An installation is taken only from a call that is known to have run, and a
  second one beside it is an error; a permission that has ended, a token under
  another token's signing domain, and an agent's key that is the account's root
  as well are said and counted as not established, two of them under new kinds
  in the JSON (`notInForce`, `root`). With `--agent-id`, a registry at another
  address than the one the build knows is no longer called the one it read, and
  an agent's URI is printed with its control characters escaped, by `identity
  register` too.
- `permission revoke` and `permission rotate` no longer take a read that failed
  for "no allowance": they end there with nothing sent (#780). A revocation with
  a config that names neither a venue's terms nor its token takes the allowance
  back all the same, by the tokens of the installed mandate, and terms that a
  venue's decoder no longer takes stop what installs them and not the removal.
  In `0.1.0-pre.5` each of the three could leave an allowance, or the mandate,
  standing.
- `agent-signer`: the key in an RPC's or a bundler's URL is taken out of an error
  as the HTTP client prints the URL too (#780). In `0.1.0-pre.5` a line break at
  the end of the variable was enough for the key to stay readable in the answer
  of a tool of the MCP server.
- `x402 fetch` and `pay_x402`: a seller's answer no longer has a payment booked
  for a request the server did not price (#781). A URL with a user or a password
  is refused, and a POST that a redirect would make a GET of is not sent on. More
  than 64 options or signed offers are refused, where comparing them could stall
  the client for minutes; of two signed offers of one option the one in force
  counts; and a server's text cannot end a line of the output or turn its
  writing around.
- `x402 reclaim` returns to the budget what it can find where a node does not
  serve a failed operation or refuses the search for them, and says what it did
  not look at, in the MCP server's result too; `x402 payments` lists the payments
  of a token that does not answer, and those of a permission that was removed
  (#781). In the record of payments a line that was not written whole no longer
  spoils the next one, and a payment that failed keeps its id, its status and
  its settlement.
- A config whose mandate can no longer be installed, and which names no
  `account`, finds the account it made: the mandate can be read and revoked with
  it (#781).
- `identity register` could end in an error after the account was registered, with
  no agent named, and a second try registers a second agent (#783). What the
  registry holds is read at the registration's own block, asked again where a node
  has not seen it, as is the receipt of every transaction the CLI sends, and an error
  after that says what was done; `identity uri`,
  `identity feedback` and `job open` read the same way, and `job open` with a used
  `--nonce` no longer says that no job was opened. `identity feedback --out` writes
  over no file; `identity file` names the policy that holds the permission; JSON
  that gives a name twice is refused in a registration file and in the file of
  `--add-payees`; and an owner's key on a phone is refused for a registration at
  once.
- A host on the owner's network could hold a phone session open past
  `--phone-timeout`, and the phone's answer with it, by asking for the request many
  times and reading nothing (#785). It could sign nothing and learn nothing the
  session does not serve. The answers are written apart from the session, and at most
  200 at a time.
- The phone's review named a venue's superseded decoder by the general name of its
  kind (#822, Low, from a second reading of the tree before the tag). On BNB Smart Chain
  testnet, where the swap decoder is PancakeSwap's, the one before it read "Uniswap swap
  decoder v1 (superseded)" under the mark "verified in this build", and a rotation off
  a mandate that named it showed a Uniswap venue removed and a PancakeSwap one added.
  A superseded decoder is named after its venue, as the current one is. Core 0.4.5,
  apps 0.4.29.
- A development build of the phone's core (`test-chains`) took every current contract
  of Base Sepolia's deployments file as known on the local test chain, and the CLI's
  tests install only part of them there (#823, Info, from the same reading). The
  module of the payment channels was trusted, and the venues' decoders named, at
  addresses that hold no code on that chain. The local chain's facts are the contracts
  of the tests' fixture and no other. No regular build knows that chain.
- `permission rotate --add-payee` writes the config in one piece, and not over an
  edit saved while the owner signed (#785). A mandate for jobs or channels that could
  never pay one is refused where it would be installed, and a rotation of one asks for
  no `--old-config`.
- What `agent-signer` prints of a charge that is not given back (an order, a swap, a
  call at a venue, a transfer through Circle's Gateway) says that a token's total
  counts it for good, and not only that the budget renews (#786).
- The lock file of the ERC-7562 check (`scripts/erc7562`) held `ws` 8.23.1, with four
  advisories on a peer that sends WebSocket frames, and no recorded decision on them
  (#824, Low, from a second reading of the tree before the tag). The check opens no
  WebSocket. The lock file moves to `ws` 8.23.4 and `viem` 2.58.19; what is left are
  the four advisories named with their reasons in `scripts/erc7562/osv-scanner.toml`.
- `agent-signer`: after a redeploy, `owner recover` did not find a recovery key that
  was still on an earlier recovery validator. It said that none was installed and
  advised `owner add-recovery`, which the owner key signs: the key that is lost on the
  day of a recovery (#812). The recovery key was on the chain all the time and could
  take the account over. Where no current recovery validator holds a key of the
  account, `owner recover` and `owner recover --start` run from an earlier one that
  the deployments file names, and say so; where more than one earlier validator holds
  a key, they list them and take the new `--validator <address>`. With no key on any
  of them the message says where the tool looked and names `health`. `health` and
  `owner status` name an earlier validator that holds the key, and `health` no longer
  says of such an account that it has no recovery key.
- `agent-signer`: `owner recover` chose the recovery validator three times, for the
  call that makes it the root, for the nonce key that tells Kernel which validator
  checks the signature, and for the check of the key about to sign (#816, High, from a
  second reading of the tree before the tag). Kernel does not compare the validator
  that signs with the one the call names. On an account with two recovery validators
  that hold different keys, a node that answered one validator at the first choice and
  the other after had the operation name the first and be signed through the second:
  the first validator's key became the root by a signature that was not its own, even
  where its right to take the account over had been withdrawn. The command chooses
  once, and the three are of that one validator. Under the experimental hybrid
  feature `--validator` is looked at before the hybrid pair.
- `agent-signer`: a recovery validator that is installed and can sign nothing was
  chosen ahead of one that works, and the EntryPoint refused the recovery (#818). Kernel
  refuses what a validator signs once `invalidateNonce` has moved the account's nonce
  floor past its install, or once its grant of `changeRootValidator` is withdrawn; the
  install stays. Such a validator is named with the reason by `owner recover`, `owner
  status` and `health` and is passed over, it does not count as the recovery key an
  account is left with when `owner remove-recovery --earlier` is asked, and `owner
  replace-recovery` installs the same key afresh.
- `agent-signer health` said nothing new when a recovery was started on an earlier
  recovery validator (#821). It reads an earlier validator that holds a key as it reads
  a current one: the key, its delay, and "STARTED" with the time from which the account
  can be taken over. For such a start `health` and `owner status` name the command
  that ends it, `owner remove-recovery --earlier <address>`.
- `agent-signer`: a command that sends its operation itself waited without end for a
  transaction the node took and did not mine, and what it had signed stayed in the
  node's pool after the command was stopped (#840, Low, from a check that changes one
  answer of the node at a time, #834). The wait ends after `TX_WAIT_SECS` (300 by
  default) with the transaction's hash, the gas wallet and the nonce it carries. Before
  anything is signed, and again at the send, the gas wallet's count is asked of the node
  twice, in blocks and with what the node holds unmined, and a transaction is sent only
  where the two agree. One wrong count no longer puts a transaction behind a nonce
  nobody sent, where a node holds it until the wallet's next transaction lets it
  through; and a command no longer queues behind an unmined transaction of its wallet:
  it waits for it, and past the limit it is refused before it signs.
- `agent-signer`: a URL over `http` to another machine is not paid (#836, Low, from
  reading the x402 client against a published formal analysis of agent payment
  protocols). `x402 fetch`, `x402 quote`, `channel pay` and the MCP tool `pay_x402` took
  such a URL as they took an `https` one, and followed a redirect from `https` to it. On
  that connection nothing says that the `402` came from the seller: a party on the path
  could name its own payee where the mandate pays anyone, or raise the price to the
  mandate's cap, and read the paid request and its answer. The URL is refused before
  anything is sent and such a redirect is not followed; `http` stays for an address of
  this machine, as a local seller is reached.
- `agent-signer permission rotate`: whether the new mandate counts on from the old one
  is no longer a node's answer (#837, Low, from the check that changes one answer of the
  node at a time, #834). Where the old permission's policy or its installation read as
  absent, or a policy as one that answers for no ended installation, the rotation went
  out in the plain form and the new mandate started from zero: the whole budget again
  within its period, and a total over the mandate's life from its start. The policy
  cannot hold that, since only an install that names the old installation makes it
  carry. Such a rotation is refused with nothing sent, and `--no-carry` is the one way
  to a start from zero, off a policy from before #287 too. Under another budget period
  the install names the old installation all the same, and the policy carries what its
  own record of the two periods allows.
- `agent-signer permission rotate`: the guardian and the pauses of the new mandate are
  the owner's word (#838, Low, from the same check). The rotation set for the new
  mandate whatever guardian the node named for the old one, an address nobody chose
  where the node answered wrongly, and dropped a guardian or a pause the node did not
  show. It takes `--guardian <address>|none` and `--paused <module>[,<module>]|none`, is
  refused without both with what the node shows, and carries a guardian or a pause only
  where the owner's word and the node's agree; where they differ it is refused with
  both. A rotation scripted before this needs the two options added.
- `contracts:` `AgentPolicy` carries a rotation's guardian and pauses itself (#846,
  what the fix of #838 left). A guardian or a pause that the node hid and the owner
  did not name was still gone after a rotation, since a new installation started with
  neither and only the tool's calls set them. A mandate that names the installation
  it continues now starts with that one's guardian and with its pauses of the shape
  judges and venues both pin, each with who set it, read from the policy's own record
  or asked of the instance that holds it (`guardianBefore`, `pausedBefore`); a pause
  carried over stays the guardian's to lift where it was the guardian's. `agent-signer
  permission rotate` sends no call for them on such a policy, and unsets the carried
  guardian on `--guardian none`; the phone's review says whether they continue. The
  instances on the test networks take it with their next redeploy; until then, and
  from an earlier instance, the tool sets both as before.
- `agent-signer permission rotate`, `permission revoke`: no allowance is left standing
  on one answer of the node (#841, Low, from the same check). A node that named no
  policy for the installed permission, no pin for a venue, or another spender than the
  venue's had the removal go without the `approve` that takes the allowance back, and it
  outlived the mandate. A permission the node calls installed with no policy is refused
  (`--leave-unread-allowances` goes on with the configs at hand); a venue a config at
  hand names for the mandate has its allowances set to zero whatever its pin reads; the
  decoder's spender is held against the address the policy recorded at the install; and
  an allowance that came with the mandate, a venue's or a billing paymaster's, is set to
  zero without asking the node whether it is there.
- `P256RecoveryValidator`: until it is the account's root it accepts one call, the
  takeover to itself, byte for byte: `changeRootValidator(this validator, address(1),
  "", "")`, the form the CLI sends (#816, High, the contract's part). Kernel asks a
  validator that is not the root only whether the call's selector was granted to it, and
  `changeRootValidator` makes its argument the root without comparing it with the
  validator that signed. The recovery key's signature on a takeover that named another
  validator of the account made that one the root, and the rule that stopped it was the
  CLI's alone. As root the validator signs as before. `TimelockedP256RecoveryValidator`
  held this rule already.
- `AgentPolicy`: a mandate keeps a venue's own contract and its spender as install read
  and judged them, and a registration, the call after it and a reclaim go by what it
  kept (#817, Medium, from the same reading). They asked the decoder again each time. A
  decoder with the pinned code whose `venue()` is not fixed in that code, a proxy or one
  that reads state, could answer a harmless address at install and the account itself
  in validation: the call it then judged was the account's call to itself, Kernel's
  `changeRootValidator` or `upgradeTo`. A call a decoder judged is also refused outright
  at the account and at the policy. Every decoder of this repository holds its venue as
  an immutable, so no mandate over them was open to it.
- `AgentPolicy`: a shape judge named twice in one mandate is refused (#819, Low). A
  judge whose `shapes()` answered two lists with no selector in common was pinned for
  both, and a pause of it stopped the second list alone.
- The decoders of 1inch, CoW Swap, SwapRouter02 and Seaport: `judge` refuses a pair
  with a token at the zero address, which `checkConfig` refused and `judge` did not
  (#820, Low). A router may count a call to an address without code as a transfer made.
  The Gateway decoder's `judge` matches no route without a minter or a destination
  token.
- These four change contract code: the instances on the test networks carry them with
  their next redeploy, and `docs/DEPLOYMENTS.md` says what they lack until then.

### Changed

- `agent-signer`: a command line the CLI does not take (a mistyped flag, a
  missing value, arguments that do not go together) exits with 1 (#698).
  In `0.1.0-pre.5` it exits with 2, which is also what `health`,
  `permission show --installed --check` and `permission spent --alert-at`
  give when their check was made and found something: a timer with a
  mistyped flag reported a finding where no check was made. Help and
  `--version` exit with 0 as before.
- `agent-signer`: `x402 fetch` and `pay_x402` answer x402's
  `payment-identifier` (#667). Where a seller announces it, the payment
  carries an id of the client's (`pay_` and 32 hexadecimal characters, a
  new one for each payment), printed on a `payment id:` line and returned
  as `paymentId`. In `0.1.0-pre.5` the server's `extensions` go back as
  they came, so a seller that requires the id answers `400` and the
  amount registered for the payment stays booked until `x402 reclaim`.
  The rest of the `extensions` goes back unchanged, as before.
- `agent-signer`: `x402 fetch` and `pay_x402` read a seller's signed offer
  and receipt (x402's `offer-receipt`, #665) and say who signed each: the
  payee, another key, or no valid signature. An option whose own signed
  offer has ended is passed over before anything is registered. New:
  `x402 fetch --record <file>` and `mcp --x402-record <file>` append one
  JSON line for each payment, the signed offer and the receipt in it; the
  file is opened before anything is registered, and a payment is not made
  where it cannot be. `pay_x402`'s result gains `signedOffer` and
  `receipt`. In `0.1.0-pre.5` neither artifact is read and nothing of a
  payment is kept.
- `agent-signer`: a seller's words in the reason an x402 option is passed
  over are printed in quotes, with line breaks and escape sequences
  escaped (#668): `transfer method "permit2"`. In `0.1.0-pre.5` an
  option's `assetTransferMethod` is printed as the seller wrote it, so a
  seller could write a line of its own into the output of `x402 fetch` or
  into `pay_x402`'s refusal. New beside it: `x402 quote <url>` asks what a
  URL costs and whether the mandate could pay each option, with nothing
  registered or signed, and `permission rotate` takes `--add-payee` several
  times and `--add-payees <file>`, several sellers in one rotation.
- `agent-signer`: `permission spent` under a budget per period takes any
  refusal of an old block by the node for a block the node does not serve,
  and prints the node's words where the node does not reach back to the
  window. In `0.1.0-pre.5` it knows error 4444 alone, and through a node
  with other words, among them the public node of Base Sepolia
  `https://base-sepolia-rpc.publicnode.com` as of 2026-12-30, the command
  ends with an error.
  Where the block right before the first one the node serves was refused,
  the command says that the node does not reach back, also when that first
  one has the window's first second as its time: the refused one could have
  the same, and the count would then miss it (#793, Low).
- contracts: the policy announces an x402 payment, an order and a call a
  decoder judged where it books them, in validation (#702). In
  `v0.1.0-pre.5` `X402Authorized` and `OrderRegistered` are emitted when the
  operation runs, so an operation that is included and then fails in
  execution is charged and leaves no event, and the account's own call of
  `x402Authorize` or `orderRegister` leaves an event of something never
  booked. Topics and fields are the same; in a transaction the events now
  stand before the EntryPoint's `BeforeExecution`. `x402 payments` and
  `x402 reclaim` read both kinds of policy and tell them apart by the code.
- contracts: `AgentPolicy`'s constructor refuses a `SafeNonceAssert` address
  without code (#717). A call to such an address succeeds and checks
  nothing. The instances on the test networks each name one that has code.
- `agent-signer`: `x402 reclaim` also returns a registration whose
  operation was included and then failed in execution (#679). The policy
  books a registration when it validates the operation and announces it
  when the operation runs, so such a one is charged and has no event. In
  `0.1.0-pre.5` the command finds registrations by the event alone: the
  charge stays until the period turns, and under a total for the mandate's
  life. Now the account's failed operations are read too, each from the
  transaction that handed it to the EntryPoint; one that cannot be read
  there is said with its transaction. `x402 payments`, new since the tag,
  lists such a registration with the rest.
- `agent-signer`, `agent-keys` (the crates on crates.io): the test build
  installs from the registry (#645). In `0.1.0-pre.5`,
  `cargo install agent-signer --features insecure-software-keys` stops with
  a compile error in `agent-keys`, which cannot read `chain-code.json`: the
  feature turns on the core's `test-chains`, which reads the CLI's test
  fixture by a path that leaves the crate. From the next published version
  the core carries that file, and the check that packages the crates builds
  the test build from the copies. The regular builds from the registry do
  not turn that feature on and were not affected, nor was any build from a
  clone.
- `agent-signer`, `owner app`: a mandate with a budget period of one second
  (`policy.period` of `1`) is refused where it would be installed: by
  `permission add`, `permission rotate` and the creation of an account with
  it, and by the phone's review of the install (#568). The policy takes an
  operation only in a window of two seconds or more, so such a mandate
  installs and never validates. In `0.1.0-pre.5` it is built, shown and
  installed. One already on chain is read and removed as before.
- `agent-signer`: `permission revoke` and `permission rotate` read the
  venues of the mandate they remove from the transaction that installed it,
  as they read its paymasters (#579). In `0.1.0-pre.5` the venues are looked
  for under the decoders the configs at hand and the deployments file name,
  so a venue under another decoder, one of rules the owner deployed, kept
  the allowance to its spender unless `--old-config` named it. Now it is
  found like any other. Where that transaction cannot be read, a removal
  was refused already on a policy that names paymasters, which the current
  instances are, and is now refused on an earlier policy that holds venues
  as well. `--from-block <block>` finds the install in the policy's logs,
  as before, and the option to go on without it is now
  `--leave-unread-allowances`: it covers the venues too, goes by the
  decoders the configs at hand and the deployments file name, and says
  what it leaves standing. Its earlier name,
  `--leave-paymaster-allowances`, is still taken. The tokens sold at a
  venue still come from a config, since the install carries a venue's terms
  as a hash.
- `agent-signer`: the review that `permission rotate` prints before the QR
  reads the mandate it replaces with the command's `--from-block` (#611).
  In `0.1.0-pre.5` the print looked for that mandate's install in the
  chain's earlier state whatever the command was given, so on a node that
  serves recent state only the section "Against the mandate it replaces"
  was missing on the laptop, with a note that named the flag already
  given, while the rotation itself read the install from the policy's
  logs. Nothing on chain and nothing on the phone differed: the phone
  compares with its own record.
- `agent-signer`: an operation of the agent's that the mandate's native
  budget or native total does not cover is refused before the agent's key
  signs, with the figures (#615): the most its gas can cost at the price
  it offers, what the budget has left in this period, and what the total
  has left. In `0.1.0-pre.5` it was signed and sent, and the policy
  refused it in validation in a word that names no limit (`AA23`, Kernel's
  `PolicyFailed`), which left the owner to work out that it was the gas
  price and not the call: the CLI offers no less than the node's
  `eth_gasPrice`, and a node may name far more than the chain's blocks
  pay. Where the node names more than twice what the last blocks paid, the
  CLI now prints both figures. What a mandate allows is unchanged.
- `agent-signer`: a public key written in the config (`ownerPublicKey`,
  `agentPublicKey`, a phone's `publicKey`) is checked to be a point of
  P-256 where the file is read, and a refusal names the field and, for a
  half that is no hex, the half (#644). In `0.1.0-pre.5` a pair that is no
  point was taken: `account status` derived an address from it, and the
  account the agent's first operation created there would have had a root
  key nobody holds, which no one could rotate, revoke or recover. A key as
  `key create` prints it is read as before.
- `agent-signer`: a config whose `ownerPublicKey` is the agent's key is
  refused, at the read of the file where `agentPublicKey` is written and
  where the account is derived otherwise (#647). In `0.1.0-pre.5` the
  agent's first operation created the account with the agent's key as its
  root key, so whoever held the agent's key could revoke the mandate,
  install any other or move the root, and the owner's key had no say.
- `agent-signer`: `owner set-root` refuses the agent's key as the new root
  key, compared with the config's agent key before the challenge is
  printed (#653). In `0.1.0-pre.5` the agent key's `x` and `y` pasted for
  `--public-key`, or its spec given as `--new-key`, handed the root to it:
  the proof of possession does not catch it, since the agent's key can
  sign. An account whose root key is already the agent's is moved back
  with a config that leaves `ownerPublicKey` out and pins `account`:
  `owner set-root` to a key of the owner's, signed by the agent's key as
  the root, is included.
- `agent-signer`: a config value written as a list where the config has an
  object is refused where the file is read, with its place (#682):
  `policy.tokens[0] is a list where the config has an object: each value is
  written with its name, never by position`. In `0.1.0-pre.5` such a value
  is read by position, with nothing said: a token's entry written as
  `["0x036CbD53842c5426634e7929541eC2318f3dCF7e", "100000", "1000000"]`
  loads with a cap per operation of 100000 and a budget of 1000000, and
  with the two numbers the other way round as the opposite, so a reader of
  the file cannot tell which is which. A config written with names is read
  as before.
- `agent-signer`: a string value of a config that is a placeholder between
  angle brackets, such as `"<VALID_UNTIL>"`, is refused where the file is
  read, with every such place named (#669). The starter configs of
  [`examples/mandates/`](examples/mandates/README.md) leave the owner's
  values so, and one of them half filled is stopped by every command
  before anything is sent. In `0.1.0-pre.5` such a string is read as any
  other value: a field that takes any string (a path, a field a key spec
  ignores) takes it, and a field of another type stops the reading at the
  first one, in the word of its type.
- `agent-signer`, `owner app`: a CoW Swap venue's `appData` comes with the
  document it is the hash of (#670). New: `order app-data` builds the
  document for an application's code and a partner fee, in the bytes CoW's
  own library writes, prints it with its hash, and with `--register` hands
  it to an order book and reads it back. The venue's entry takes it as
  `appDataDocument`, and a config whose document does not hash to its
  `appData` is refused. With the document the owner's review shows the
  application, each partner fee with its recipient and each call around an
  order, the fees and the calls in bold and among the warnings;
  `permission show` says the same in a line `order data`; and
  `order sell` prints the document as `appData` with the hash as
  `appDataHash`. In `0.1.0-pre.5` a venue has the hash alone, the review
  says of one that is not zero that the build does not know what it stands
  for, and a printed order carries the hash. A config with the hash alone
  is read as before; the review then says that the document the hash
  stands for was not shown. A request to the owner's phone that is longer
  than the owner apps read (64 KiB) is refused where it is built, with the
  sizes; in `0.1.0-pre.5` it was served, and the phone refused it. The
  owner app shows a document from version 0.4.27 (core 0.4.3).
- `agent-signer`: new, `permission read --account <address> --permission
  <id> --rpc <url>` reads a mandate from the chain with no config, no key
  and no env file (#671). It names the account's code, the policy, the
  signer, each venue's decoder and each shape judge by address and code
  hash, and says which of them this build's deployments record; lists the
  permission's last install, each entry read back from the chain; and says
  what it could not establish: a module no deployments file records, an
  entry the chain does not confirm, a venue's terms, which are on chain as
  a hash alone. The exit code is 2 where anything is not established and 1
  for an error. `--json` gives the same, with the mandate in the form of a
  config's `policy`, and each thing not established with its kind
  (`offChain`, `unknownCode`, `notConfirmed`, `flag`, `noPolicy`; #693).
  With `--agent-id <n>` in place of the account and the permission, the
  account is the wallet an ERC-8004 identity registry holds for the agent
  and the permission is the one the agent's registration file names; the
  file is taken only where it names that wallet on the chain read (#695).
  In `0.1.0-pre.5` a mandate is read from the chain by
  `permission show --installed` alone, which needs the agent's config.
- `agent-signer`: new, the `identity` commands for an ERC-8004 identity
  registry (#672, [`docs/ERC8004.md`](docs/ERC8004.md)). `identity
  register` and `identity uri` are the owner's operations: the account
  registers itself, which makes it the owner of its agent's token and the
  agent's wallet, and sets the agent's URI. `identity file` writes the
  registration file, with the mandate as the `agent-keys-mandate` entry of
  `services`. `identity wallet` has the owner's key sign the binding that
  names the account as the wallet of an agent held elsewhere: the first
  message, as opposed to an operation, that the CLI has an owner's key
  sign, built from the four values it shows. `identity feedback` is the
  agent's operation in the reputation registry: what a settled x402
  payment to another agent was worth, with the payment's transaction as
  the feedback file's proof of payment; a fifth starter mandate,
  `examples/mandates/x402-sellers-feedback.json`, allows it. In
  `0.1.0-pre.5` there are no such commands.
- `agent-signer`: `order sell`, where an order is registered and the account
  then does not vouch for it, says that the charge returns when the budget
  period turns (#748). In `0.1.0-pre.5` the message sends the reader to
  `order reclaim`, a command that does not exist.
- `agent-signer`: everything a command decides on is read at one block,
  named by its hash, and a new exit code, 3, says that nothing was decided
  (#834). Where that block did not stay part of the chain, or the node
  refused a read that named it, the command ends `indeterminate`: it is
  neither a refusal (1) nor a finding of `health`, `permission show
  --installed --check` or `permission spent --alert-at` (2). While nothing
  was signed or sent, the tool first makes the run once more by itself, from
  a fresh block, and says so on the standard error; a report prints nothing
  of such a block. A script or a timer around the tool treats 3 as "run it
  again", and after a signature or a send reads the chain first. A node that
  takes no block hash where a block is named (EIP-1898), or keeps too
  little state to answer for a block some seconds old, can no longer be
  used: `docs/AGENT_CONFIG.md`, "One block behind every decision". In
  `0.1.0-pre.5` each read asks for the node's latest block, so two reads of
  one command can be of two blocks, or of two forks behind one address, and
  there is no exit code 3.

## 0.1.0-pre.5, 2026-12-25

Tag `v0.1.0-pre.5`. Notes: [`docs/releases/v0.1.0-pre.5.md`](docs/releases/v0.1.0-pre.5.md).
Audit: [`audits/audit8`](audits/audit8/README.md).

### For a user, in short

- **A mandate can no longer say "pay anyone".** A token, and an ERC-6909
  id, says who it may be paid to: a list, or `"none"`. The policy, the
  command line and the phone's review refuse an open one. A mandate
  installed open before keeps working until it is rotated; `permission
  show` names it `OPEN`, and `permission rotate --add-payee` or
  `permission review --close-payees` closes it.
- **A mandate holds a ceiling on the price per gas and names its
  paymasters.** The policy refuses an operation that offers more, or that
  goes through a paymaster the mandate does not name, and charges a token
  paymaster's bill to that token's limits. The allowance a paymaster
  takes its bill through comes and goes with the mandate.
- **On a rotation the phone says what the new mandate loosens.** The
  review compares it with the phone's own record of the mandate that
  ends: each term that lets the agent do more is bold and asks a second
  confirmation. An app updated from an earlier version has no records
  yet, and says so at the first rotation of each mandate.
- **A recovery key can wait.** With `recoveryDelay` it takes the account
  over only after a start that is seen on chain and a delay of one day to
  thirty, or from ten minutes on a test network. `agent-signer health`
  reads the chain, opens no key, and exits with 2 when a started
  recovery, a key, a mandate or an allowance needs the owner. The delayed
  validator is on the five test networks since 2026-12-24, and a recovery
  ran through it on Arbitrum Sepolia on 2026-12-25 (#617).
- **Five test networks, and new instances on each.** BNB Smart Chain
  testnet and Arbitrum Sepolia join Base Sepolia, Sepolia and Arc
  testnet. The policy is four contracts now, deployed anew on 2026-12-22
  and again on 2026-12-24 with the audit's contract fixes, beside new
  modules for the keys. A permission on an earlier instance keeps
  working, held to its mandate, until its owner rotates it; the rotation
  carries what was spent, and the new mandate has to say who each token
  is paid to. The phone signs for the instances of 2026-12-24 from the
  owner app 0.4.25.
- **Circle's Gateway and USYC under a mandate.** A `gateway` venue names
  the routes the agent may transfer along, and `gateway deposit`,
  `transfer`, `mint`, `balance` and `status` run them; USYC is bought and
  sold at its Teller on Arc testnet by rules. An example adapter bridges
  USDC through Circle's App Kit.
- **x402 payments are chosen and reported more carefully.** `x402 fetch`
  and `pay_x402` pay the cheapest option within the caller's cap and the
  mandate's, or the one named; send a method and a JSON body; follow no
  redirect with the payment; send the server's `extensions` back; and
  count an authorization's end from the later of the chain's clock and
  the machine's.
- **What a bundler says of an operation is held against the chain.** An
  inclusion is read from the chain's own node, a refusal is checked
  there, and an operation that went out and was not seen included is said
  to be possibly included, with the `--nonce` a retry passes, which
  `order call` now takes too: a call is made once at most.
- **The MCP server comes as a bundle for Claude on macOS,** for Macs with
  Apple silicon, with an attestation of its build and its checksum on the
  release's entry. The owner app's release id is
  `io.postcryptum.agentkeys.owner`, and the command line pins its signing
  certificate.
- **The eighth internal audit: seventeen findings, all fixed and
  re-read:** 1 High, 7 Medium and 9 Low in the report. The High is in
  what the phone showed of a rotation, not in what the chain enforces; by
  the audit's record, nothing in the range lets a bundler, a venue or the
  agent take funds past the mandate's budget on chain. An automated
  reading made after it raised eight items more, none in a contract, all
  fixed (#596, #597, #602 to #605).

### Security

Fixes of the seventeen findings of
[`audits/audit8`](audits/audit8/README.md), AK8-01 to AK8-17 (#566): no
Critical, 1 High, 7 Medium and 9 Low in the report, all in the tagged
commit and re-read by the auditing side; of a Medium from a reading of
the contracts (#561); of a Low from an external conformance check of the
x402 client (C7); and of the items an automated reading of the clients'
side raised after the audit (#602 to #605), each fix read by the auditing
side before it merged.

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
- `agent-signer`: `permission review --out --close-payees` closes an
  ERC-6909 id's open payee list too (#605): to the addresses the id went
  to, or to "none" where no transfer of its contract stays on the
  allow-list. It closed a token's only, and wrote a proposal that
  `permission rotate` refused. The review names such an id `OPEN`, and
  `LEFT OPEN` in the one case it cannot close.

### Changed

- `contracts`, `agent-signer`, `owner app`: two more test networks, BNB
  Smart Chain testnet (chain 97) and Arbitrum Sepolia (chain 421614),
  five in all. The modules were deployed on both on 2026-12-19 from
  `0a6ac8815240323b35ff1c6f38591715095eb7f0`, each at the address it has
  on the other test networks, and `contracts/deployments/97.json` and
  `421614.json` name them; `Deploy.s.sol` deploys to both. On BNB Smart
  Chain testnet the swap decoder,
  `0x1aa0562c7552e3B8b944f52C7F7ECa902C31416F`, is for PancakeSwap's
  SmartRouter, and the account factory's staker is this project's,
  `0x59BFDaFF5Ee421a89a03fc2Ffa8A227c47f54710`, as on Arc testnet; its
  file names no CoW, 1inch, rules or Gateway decoder. On Arbitrum Sepolia
  the swap decoder, `0xEE9f07eB167602C2538E5d47091d6fE7C4fcDb52`, is for
  Uniswap's SwapRouter02, and Circle's Gateway has its decoder there. The
  CLI names both chains, and names the coin, tBNB on chain 97, where an
  account holds nothing to pay with. The owner app knows both chains'
  modules and venues (core 0.3.20, apps 0.4.18), shows native amounts on
  chain 97 in tBNB, and from core 0.3.21 and apps 0.4.19 shows WBNB and
  BUSD there by name and names the swap decoder there after PancakeSwap,
  where it showed the two tokens by address in raw units and the decoder
  as Uniswap's. The first run on each is in `docs/DAPPS.md` (#537, #538).
- `contracts`: on the five test networks `AgentPolicy` was deployed anew
  on 2026-12-22 from `fd7833891db5a21163feeb7060dca434ccfb4d82`, as four
  contracts, each at one address on every chain: the policy
  `0x7F6a41092352164d66F0be0D0a5Da7e8df56CD17`, its install code
  `0x33Ea6608713c08197CD604008eFBF11f6399253E` (`policyInstall`), its
  views `0xE0A2D6Dc64b9DEE5C4FE23e45Ff51ABd56c8c660` (`policyViews`) and
  its records `0xBd9882aDC5dacF0c7B4B7aC1a19cE0fceD7dd008`
  (`policyRecords`): the rules of #514 and the division of #251. Sepolia
  got `GatewayIntentDecoder` with it. Every other contract is where it
  was. The instance of 2026-12-18,
  `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, with its install code at
  `0xdaf2F1FE1793A7c551F09dCe6b9731A99c90913b`, holds the permissions on
  it to their mandates as before and is recorded as `agentPolicyV17`
  (Base Sepolia), `agentPolicyV10` (Sepolia), `agentPolicyV5` (Arc
  testnet) and `agentPolicyV1` (BNB Smart Chain testnet and Arbitrum
  Sepolia): it lacks those rules. A rotation off it to a later instance
  carries the spent amounts and what each total was charged, and the new
  mandate has to say who each token is paid to (#555).
- `contracts`: the current instances on the five test
  networks are of 2026-12-24, deployed from
  `e43ff74dccabb8be9e9c46a72bed673f30c915d6` with the eighth audit's
  fixes in contract code, each at one address on every chain:
  `AgentPolicy` `0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37` with its
  records part at `0x931204F9968676DcBd6F458eBb31b24CCb4bE1F4` (AK8-11;
  its install and view parts are where they were), `P256Validator`
  `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`, `P256RecoveryValidator`
  `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4` and `P256Signer`
  `0x45bEDc30Fa5096c71A989006aB96d3268974538F` (#577), and
  `TimelockedP256RecoveryValidator`
  `0x3c7DcC103baEeaeBC43b648dB0484f0aC7D88860`, on a network for the
  first time, with a least delay of ten minutes, which each file records
  as `timelockedP256RecoveryValidatorMinDelay` (#588). The policy of
  2026-12-22 is recorded as `agentPolicyV18` (Base Sepolia),
  `agentPolicyV11` (Sepolia), `agentPolicyV6` (Arc testnet) and
  `agentPolicyV2` (BNB Smart Chain testnet and Arbitrum Sepolia), its
  records part as `policyRecordsV1`, and the three replaced key modules
  as `p256ValidatorV3`, `p256RecoveryValidatorV3` and `p256SignerV3`
  (Base Sepolia), `p256ValidatorV2`, `p256RecoveryValidatorV2` and
  `p256SignerV2` (Sepolia), and `p256ValidatorV1`,
  `p256RecoveryValidatorV1` and `p256SignerV1` (the other three). An
  account made before keeps the modules it has, and a permission its
  policy, until the owner moves them; a rotation off the policy of
  2026-12-22 carries the spent amounts and what each total was charged
  (#600).
- `owner app`, `owner-core`: the apps know the policy of 2026-12-22 on
  the five test networks from core 0.3.24 and apps 0.4.22; an earlier
  build refuses a mandate for it, as for any policy module it does not
  know. The instance of 2026-12-18 stays a predecessor of a carry, so a
  rotation off it is shown with its spent amounts carried.
  Core 0.4.1 and the apps 0.4.25 know the instances of 2026-12-24: the
  new policy with the policy of 2026-12-22 as a predecessor, the new key
  modules with the replaced ones as superseded, and the delayed recovery
  validator by its address; before, the review named it as the laptop
  sent it, unverified.
- `contracts`: `GatewayIntentDecoder`, a new venue decoder: a transfer at
  Circle's Gateway under a mandate (#518). A burn intent passes only as
  the account's own (the account its depositor and its signer, no
  delegate), from this chain's Gateway wallet, along one of the mandate's
  routes (the source token, the destination's domain, minter and token,
  and a recipient, the account itself or one address), with a fee cap
  within the route's. It is charged its amount and its fee cap to the
  source token's limits when it is registered, with no reclaim, and the
  account vouches for it for an hour at most (`MAX_LIFE`). A deposit
  passes only as `deposit(token, value)` of a route's token, where the
  mandate allows deposits, and is charged nothing; every other call of
  the wallet is refused. A revoke or a pause stops an intent Circle has
  not yet accepted, not one it has, and deposited funds are in Circle's
  wallet, behind a transfer or a withdrawal of about seven days. The
  decoder is at `0x2404898Ca32b6c05EB3F0f33cA6a034F69661099`, recorded as
  `gatewayIntentDecoder`: on Base Sepolia and Arc testnet since
  2026-12-19 (built from `3630cd648b3997e4dd52773f757c4cb44c30619f`), on
  Arbitrum Sepolia, and on Sepolia since 2026-12-22. `Deploy.s.sol`
  deploys it where Circle's wallet has code.
- `agent-signer`: Gateway under a mandate (#522). A venue of the kind
  `"gateway"` in the config has `maxLife`, `deposits` and `routes`; its
  terms go to the decoder before anything is signed, `permission add` and
  `permission rotate` pin them, and `permission show --check` reads them
  back. Where deposits are allowed, the owner's install gives the wallet
  an allowance of one budget of each route's token; the agent approves
  nothing. New commands: `gateway deposit <amount>`; `gateway transfer
  --to-domain <n> --amount <units>` (`--to`, `--token`, `--max-fee`,
  `--vouch-for`, `--dry-run`), which registers the intent, signs it as
  the account, asks Circle's API for the attestation and refuses one that
  does not carry the registered intent byte for byte; `gateway mint`, the
  agent's operation on the destination; `gateway balance` and `gateway
  status`, which send nothing; and `order vouch --order <hex>`, the
  account's signature for an order the policy holds registered and not
  ended. A failure after the registration says that the amount is booked,
  and whether Circle refused the transfer or its outcome is not known
  (#603, under Security).
- `owner app`: the review shows a Gateway venue's routes: the chain, the
  recipient in bold where it is not the account, the fee cap, deposits
  with the wallet's allowance, and in bold that Circle asks the account
  once and that deposits come back by a transfer or a withdrawal of about
  seven days. It refuses an unknown minter or domain and a fee cap above
  the token's cap per operation (core 0.3.17), and knows the decoder on
  Base Sepolia and Arc testnet from core 0.3.18 and apps 0.4.16.
- `contracts`, `owner app`: USYC at its Teller on Arc testnet, as a venue
  of rules. A `CallRulesDecoder` for the Teller,
  `0x9fdF14c5B14173D74C08Af27AebFf39240dC105A`, is at
  `0x98E846cf22F0Cbe3485C633e44f0A04d67CC1438` since 2026-12-19, recorded
  as `callRulesUsycTeller` and built from
  `8a55776138ee75169d5d2335f7ec1dec4dac60da`. Under its rules the agent's
  `deposit` pays USDC it is charged for and receives to the account, its
  `redeem` pays the account for the account's own shares, and nothing
  else at the Teller passes. The owner's install gives the Teller its
  allowance; the agent approves nothing. The owner app knows the decoder
  from core 0.3.16 and apps 0.4.15. The recipe is in `docs/DAPPS.md`.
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
  period, where each budget per period starts from zero (#487), from core
  0.3.16 and the apps 0.4.15.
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
- The MCP server comes as a bundle: from this release on a release's
  entry carries `agent-keys-<version>-darwin-arm64.mcpb`, one file that
  Claude for macOS installs, for Macs with Apple silicon (#541, #549). It
  holds a `distribution` build of `agent-signer` with the Secure Enclave
  and YubiKey backends, asks for the agent config and the env file, and
  takes the two ceilings as optional fields. Beside it go its Sigstore
  build-provenance attestation (`<bundle>.sigstore.json`) and
  `SHA256SUMS`, and the MCP Registry entry names the bundle with its
  SHA-256; `docs/RELEASES.md`, "Checking a bundle", has the three
  commands and what each proves. There is no Windows bundle yet, and
  `cargo install` stays the way elsewhere. The binary inside says `0.1.0`
  and its commit, the bundle the release's number. A `distribution`
  build has no `--android-app-digest`: it accepts the released owner app
  by its pinned certificate and nothing else.
- The published crates (`hw-signer`, `agent-keys`, `agent-signer`) carry
  their `LICENSE` and `NOTICE`; those published up to `0.1.0-pre.4` held
  neither (#542). The licensing is unchanged.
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
  `--owner-key` and `--recovery-key` give the fingerprints the keys on
  chain are held to; without the first, the config's is taken where the
  owner key is a phone's.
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

### Known after the release

- **2026-12-29: a Low in the session with the owner's phone, not fixed in
  this tag (#756).** A host that reaches the session's port on the local
  network can end the command, or hold the session, with one request that
  announces a body and does not send it. No key and no signature is in
  reach: run the command again, on a network of your own or over the
  phone's cable ([`docs/PHONE_SESSION.md`](docs/PHONE_SESSION.md)).

### By pull request

**The fixes of the audit's findings.** The phone's review of a rotation:
a dropped payee list beside `increaseAllowance` (#569, AK8-01); a mandate
signed and never installed taken as the baseline, a change of the budget
period, and the twenty-three-word form (#570, AK8-03, AK8-04, AK8-09); an
installation the phone has no record of (#590, for #586); and a direct
`increaseAllowance` or `permit` named in the review (#593, for #589). The
allowances a removed mandate leaves: at every kind of venue (#571,
AK8-02), to a paymaster whose install cannot be read (#578, AK8-07), and
the first mandate's allowance to its token paymaster (#580, AK8-13). What
the command line reports: `health` (#572, AK8-05), a bundler's word on an
outcome and the proposed gas ceiling (#575, AK8-06, AK8-12). The
contracts: a reclaimed x402 payment in the native face (#581, AK8-11),
the point with x = 0 (#574, AK8-16, and #582 for #577 in the other key
modules), and the recovery validator's least delay (#583 and #585,
AK8-17, and #594 for #588). The release path: the registry's check of a
bundle, the pinned actions and the packaging folder (#573, AK8-08,
AK8-10, AK8-15, and #592 for #587), and the Android development actions
(#576, AK8-14). A paymaster's allowance that follows the mandate (#563,
for #561).

**The items of the automated reading.** An example's reading of a
bundler's answer (#598, for #596) and the notices the MCP bundle carries
(#599, for #597), neither with an entry above: the first is in an
example, and no bundle had been released. The clients' side: the policy a
mandate is installed with asked for its ceiling and its paymasters, and
the ceiling of the operation that creates the account (#606, for #602 and
#604); what `gateway transfer` says after a failed request (#607, for
#603); an id's open payee list in `permission review`, and one list of
the transfer selectors (#608, for #605).

**The policy and its contracts.** A token and an ERC-6909 id paid to a
list or to nobody (#529, #531), the gas price ceiling and the named
paymasters (#531), and the policy divided twice more, into its views and
its records (#534, #535), all for #514 and #251. `GatewayIntentDecoder`
(#518). `TimelockedP256RecoveryValidator` (#558). The deploy script for
BNB Smart Chain testnet and Arbitrum Sepolia (#530), and its gas estimate
with the policy's parts (#554). A Halmos run in CI (#553).

**The command line.** `x402 fetch` and `pay_x402`: the cheapest option
within the caps, a method and a body (#510), the server's `extensions`
sent back (#564), and, inside #539, no redirect with the payment (#546),
an option above the mandate's cap passed over by name (#547) and an
offer beside an answer that is not a 402 never paid (#548). `permission
rotate` carries the totals across a change of the budget period (#511,
#512). `order call --nonce` (#517). Gateway's commands (#522). Fees never
under the node's own price (#536). The recovery delay, `owner recover`
and `health` (#558). An authorization's end from the later clock, and a
config without `account` (#560). `mcp` reads its ceilings from the
environment (#540, inside #539). A bundler that gives no answer may have
taken the operation, and `gateway balance` (#551, inside #539). The
Arc testnet staker in the deployments file (#507).

**The phone.** No install without a payee list (#529, #531); the gas
price ceiling, the paymasters and a zero native budget (#531, #552); a
Gateway venue's routes (#522); the rotation compared with the mandate it
replaces, in the core (#559) and in the apps, with the records they keep
(#562); a paymaster's allowance (#563); the recovery delay (#558); BNB
Smart Chain testnet's tokens and decoders by name (#536); and the release
id `io.postcryptum.agentkeys.owner` (#539).

**Packaging and releases.** The MCP bundle for macOS on Apple silicon,
built and tested in CI (#541), and its release: built from the tag,
attested, approved, then published with its checksums (#549); the
published crates carry `LICENSE` and `NOTICE` (#542); all three inside
#539.

**Examples.** `examples/app-kit/`, an adapter for Circle's App Kit: the
kit builds the calls of a USDC bridge and `agent-signer` sends them as
the account's operation, under the owner's mandate (#517).

**Deployments and their records.** USYC's rules decoder on Arc testnet
(#516) and its runs (#520); Gateway's decoder on Base Sepolia and Arc
testnet, the first transfer and the spends (#524, #527); the App Kit
bridge (#521); BNB Smart Chain testnet and Arbitrum Sepolia (#532) and
the first run on each (#537, #538); seven x402 payments (#533); the
redeploy of 2026-12-22 (#555) and the moves onto it (#556); the redeploy
of 2026-12-24 (#600) and the moves onto it (#612, #613, #614), with a
CCTP transfer and a recovery through the delayed validator on Arbitrum
Sepolia after them (#617). The moves of
2026-12-18 (#501) and the publication of `0.1.0-pre.4` (#506) are of the
release before.

**Audits and docs.** The record of the seventh audit (#503) and the notes
of `0.1.0-pre.4` (#504); the record of the eighth (#595), its re-review
kept whole (#567) and its deployment (#601); the soundness review of the
policy (#515), and its closing sentence once the review of a rotation was
in (#610); hex values written out in the docs (#523).

**Tests.** The hourly budget's tests across the top of the hour (#508,
for #499), a hostile bundler's test (#513, for #509), the local chain's
start (#526, for #525) and a decoder's constructor test (#528, for #519).

**The experiment** (outside what a release claims): the checks over BNB
Smart Chain's precompiles and their records (#543, #544, #545), the
creation block found on a node that keeps little state (#550, inside
#539), `health` of the experimental build (#565), and the manifesto's
pages (#505, #609).

## 0.1.0-pre.4, 2026-12-18

Tag `v0.1.0-pre.4`. Notes: [`docs/releases/v0.1.0-pre.4.md`](docs/releases/v0.1.0-pre.4.md).
Audit: [`audits/audit7`](audits/audit7/README.md).

### Known after the release

Fixed in `0.1.0-pre.5`.

- **2026-12-22: a Low in `x402 fetch`, not fixed in this tag (an external
  conformance check of the x402 client, C7).** The paid request, the one
  carrying `PAYMENT-SIGNATURE`, follows a redirect, to another origin too,
  which receives the signed payment and could present or settle it itself,
  though only to the seller and for the amount signed; the command prints
  that server's answer. The MCP tool `pay_x402` follows no redirect.
- **2026-12-23: a finding in the allowances a removed mandate leaves behind,
  in part in this tag (AK8-02 of [`audits/audit8`](audits/audit8/README.md),
  #566, Medium, held at High by its re-read; fixed in #571).** The kind of
  venue the audit showed it with, Circle's Gateway, came after this tag. The
  list it comes from is in it: `permission revoke` and `permission rotate`
  look for the removed mandate's venues under the decoders of the configs at
  hand and under four that the deployments file names, and not under a
  decoder of rules (the file's `callRules…` keys) or an earlier instance's
  (`cowSwapDecoderV1`). So with a config that no longer names such a venue,
  and no `--old-config`, the venue's spender keeps its allowance, one budget
  of each token sold there, after the mandate is gone, and a rotation goes
  through where it should ask for the old config. This is read from the
  tag's lines and was not run on it; the tag's own comment on the function
  says that a venue under another decoder is not found.
- **2026-12-23: a Medium in what `agent-signer` takes from a bundler, not
  fixed in this tag (AK8-06 of [`audits/audit8`](audits/audit8/README.md),
  #566; fixed in #575).** What a bundler says of an operation is taken as
  fact. Its error to `eth_sendUserOperation` ends the command as not made,
  so a bundler that delivered the operation and answered with an error has
  the next attempt run the call again under a fresh nonce; and its report of
  an inclusion is printed with no look at the chain, so an operation never
  delivered prints as included. Losses stay within the mandate and need a
  retry or a dependent next step. It bears on a config that names a bundler:
  an operation sent by `handleOps` from the gas wallet asks none.
- **2026-12-23: a Medium in the comparison of an installed mandate with its
  config, in part in this tag (AK8-05 of
  [`audits/audit8`](audits/audit8/README.md), #566; fixed in #572).**
  `health`, which the finding names, came after this tag. `permission show
  --check` and the MCP tool `mandate_show` are in it and make the same
  comparison, with no `DIFF` and exit code 0 for a permission with no
  policy, under which the account checks the agent's signature and nothing
  else; for a policy whose entry tells the account to pass over it; and for
  a signer or a policy module the deployments file does not name. Such a
  permission has to have been installed, with the owner's signature, by
  something other than this CLI. The command reports to the owner and moves
  nothing.
- **2026-12-23: a Low in the policy's reclaim of an x402 payment, not fixed
  in this tag (AK8-11 of [`audits/audit8`](audits/audit8/README.md), #566;
  fixed in #581).** Where a mandate's token is the native token's ERC-20
  face, as USDC is on Arc testnet, registering an x402 payment charges the
  token's limits and, in native units, the native budget and its total; a
  reclaim after the payment's end gives back the token's part alone. An
  agent that registers payments and reclaims them, paying nobody, uses the
  native budget and the native total up, and its own later operations are
  refused. No value leaves the account past the owner's limits. The instance
  of `AgentPolicy` this tag's notes name,
  `0x1fCc37F0227046d939cccb04D7Fb89C1774603B4`, is without the fix; the
  instance of 2026-12-24, `0x6C7D35414A2A3Fa1e7C3aa2AeB8f060bed52FF37`, has
  it.
- **2026-12-23: a Low in the Android owner app, not fixed in this tag
  (AK8-14 of [`audits/audit8`](audits/audit8/README.md), #566; fixed in
  #576).** "Delete test-chain enrollments (anvil 31337)" is on the screen of
  every build and deletes every enrollment of chain 31337 with its key in
  one tap, without the two questions and the fingerprint the ordinary
  deletion asks. It needs an unlocked phone and an enrollment of the test
  chain, which only a development build makes. This tag refuses to make a
  release build of the app: its id was not decided yet.
- **2026-12-24: a Low in the key modules, a limit this tag's source states
  (#577, which is AK8-16 of [`audits/audit8`](audits/audit8/README.md) in
  the two modules deployed then; fixed in #582).** `P256Validator`, and
  `P256RecoveryValidator` with it, and `P256Signer` install the curve's
  point with x = 0, which is then read as no key and verifies nothing. It
  takes a provisioning tool that is broken or hostile: a key made in a chip
  is such a point with a chance of about 2^-255. The instances this tag's
  deployments files name, `0x9b6f7A83e10F3360af6B34F672c0AC5295f72d63`,
  `0xb7a06e6c7B5cC9852578EF89f38d161C31218047` and
  `0xd88d25Ca3e042A28893781935756ee90Bc2d2769`, install such a key; those of
  2026-12-24, `0xcF7EC314c43E801c358e6e9F23Af183740aDF26e`,
  `0x44fA0e3F00Cca36cb81fB66bb5941528a44A49c4` and
  `0x45bEDc30Fa5096c71A989006aB96d3268974538F`, refuse it.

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

The first is fixed in `0.1.0-pre.4`, the others in `0.1.0-pre.5`.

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
- **2026-12-23: six findings of the eighth internal audit that this tag has
  too ([`audits/audit8`](audits/audit8/README.md), #566).** They are set out
  under `0.1.0-pre.4` above and hold here as there, but where said: the
  venues a removal looks for (AK8-02, in part); a bundler's word on an
  operation's outcome (AK8-06, Medium); no `DIFF` in `permission show` for a
  permission the account holds to no policy (AK8-05, in part; this tag has
  no `--check`, so no exit code goes by it); a reclaimed x402 payment in the
  native face (AK8-11, Low; the native budget alone, as this tag has no
  total over a mandate's life, and the instance of `AgentPolicy` its
  deployments files name is `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`);
  the Android app's deletion of the test chain's enrollments in one tap
  (AK8-14, Low); and a key whose x is 0 (#577, Low).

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
others in `0.1.0-pre.5`.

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
- **2026-12-23: six findings of the eighth internal audit that this tag has
  too ([`audits/audit8`](audits/audit8/README.md), #566).** They are set out
  under `0.1.0-pre.4` above and hold here as there, but where said: the
  venues a removal looks for (AK8-02, in part); a bundler's word on an
  operation's outcome (AK8-06, Medium); no `DIFF` in `permission show` for a
  permission the account holds to no policy (AK8-05, in part; this tag has
  no `--check`, so no exit code goes by it); a reclaimed x402 payment in the
  native face (AK8-11, Low; the native budget alone, as this tag has no
  total over a mandate's life, and the instance of `AgentPolicy` its
  deployments files name is `0xA093527dD217A4BA397D611F3c3F161358fEEC9c`);
  the Android app's deletion of the test chain's enrollments in one tap
  (AK8-14, Low); and a key whose x is 0 (#577, Low).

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
