# Post-quantum signatures: what we want and what we can do

*Facts as of 2026-12-05 (UTC); revisions are dated [below](#revisions). Русская версия: [`POST_QUANTUM_ru.md`](POST_QUANTUM_ru.md).*

*Marks: `[V]` the source itself was read on that date; `[I]` taken from a secondary source or from a search, not checked further. The sources are listed at the end.*

## Why we write this

This project gives an AI agent a key that lives in a hardware chip and signs with ECDSA on the P-256 curve. The owner's key and the recovery key of the account sign on the same curve. On 2 December 2026 the United States government published three documents:

- **A joint statement** of the Office of the National Cyber Director, the National Security Agency and the Cybersecurity and Infrastructure Security Agency. It says that companies building frontier models "have disclosed discoveries that impact the security of some cryptography currently in use", and that these advances "do not present an immediate and widespread threat to that cryptography".
- **A press release** of the National Security Agency, advising operators of national security systems "to immediately accelerate the transition to post-quantum cryptography". It singles out firmware signatures and hardware roots of trust, whose algorithms "may be difficult to update throughout a device's operational lifetime".
- **An advisory**, "Immediate Actions to Push Toward Post-Quantum" (PP-26-4956). Among the algorithms to find and replace it lists "elliptic curves other than P-384 or P-521 for ECDH or ECDSA". P-256 and secp256k1 are both under that wording.

None of the three says which discoveries, names an attack, or gives a reason for the list `[V]`.

*A note on words.* The official documents of the United States government use the term "SI (Super Intelligence)". Its familiar equivalent is AI, and "frontier models" is another name for the same thing. This page uses them as one.

**The government's own assessment is that there is no immediate and widespread threat.** No document requires the public to stop using P-256. The advisory directs operators of national security systems to find and replace such curves, and even there as an orderly transition. None of the three describes an attack that works today. We take that as written. This page is not an alarm; it is a plan for an orderly move.

We build on those curves. We owe the people who use this code a plain statement of where that leaves them and what we will do.

## What others did

In the two weeks after the three documents, the operators of the web's certificates and browsers moved off P-256, in public and on dates. These are moves for TLS, not for signatures on a chain, and every one of them names a bigger classical curve as an interim step and post-quantum algorithms as the destination. None says that P-256 is broken. We list them because they are the clearest sign of how the people who run large systems read the same documents we read `[V the pages in [Sources](#sources), read 2026-12-17]`:

| Who | What | When |
|---|---|---|
| Chrome | stops trusting certification-authority keys on ECDSA P-256 for certificates that chain to a root in its store; a replacement CA should "ideally" be CNSA 1.0 compliant; private PKIs are not touched | from 15 March 2027 (announced 3 December 2026) |
| Apple's root program | a CA must not sign subscriber certificates with a P-256 key from 15 January 2027; every CA certificate with a P-256 key is blocked on 15 March 2027 | policy 2.1 of 10 December 2026 |
| Mozilla (Firefox) | keeps preferring the hybrid key exchange X25519MLKEM768 and, where a server has none, promotes P-384 ahead of X25519 and P-256; 52% of Firefox handshakes already use the hybrid | 3 December 2026; no ship date given |
| Let's Encrypt | asks every ACME client to request 384-bit ECDSA keys and 3072-bit RSA keys by default; its ECDSA roots and intermediates use 384-bit keys already | 3 December 2026 |
| Google Trust Services | replaces its P-256 issuing intermediates with P-384 ones and its RSA-2048 intermediates with RSA-4096, and will revoke the P-256 ones | new defaults in production by 21 December 2026 |
| Cloudflare | renews over a hundred million certificates onto chains with P-384 CA keys only, and moves each certificate's own key from P-256 to P-384, which no browser requires; calls P-384 "just an interim step" and "not post-quantum" | by 15 January 2027 (announced 11 December 2026) |
| PlanetScale | retires P-256 from its public endpoints first, then internal systems, key exchange before certificates; database certificates move to P-384 until post-quantum certificates exist; no removal date set | 10 December 2026 |

Cloudflare's post also says that Windows stops trusting P-256 roots on 23 February 2027 and that Microsoft Edge rejects P-256 CA chains on 15 March 2027; we did not find Microsoft's own notice and give those two dates on Cloudflare's word `[I]`.

What this means for us is small and plain. The curve these operators leave is the curve our agent, owner and recovery keys sign on. The step they take, a bigger classical curve while post-quantum signatures are not ready for their use, is the step our experiment already holds as a switch, P-384 beside P-256 (see [Revisions](#revisions), 2026-12-13). The destination they name is the one this page names. What they do not say is as telling as what they do: not one of them reports an attack, and each keeps P-256 working for its users until a dated day.

## What this page does not mean

- **We are not abandoning what is built on P-256.** The work continues on the present keys and the present checks.
- **Nobody using this code has to do anything now.** There is no requirement to act and no described immediate threat. The project runs on test networks.
- **We are not predicting when, or whether, these curves fail.** We do not know, and the documents do not say.

## What we want

1. **An agent's key that stays in hardware and signs with a post-quantum scheme.** That is the aim. Which designs reach it, and what part a signature made outside the chip may play on the way, is a question for the research; we rule nothing out before it is done.
2. **A move that costs the owner one signed operation.** The same account, the same address, the same funds and limits; a new key and a new check.
3. **One scheme that the chain checks cheaply and the chips sign.** We do not want to pick a scheme alone and leave users on an island.

## What is possible today

- **Replace the check without replacing the account.** The account is a smart account. The check of the owner's key and the check of the agent's key are modules; the owner replaces a module without changing the address. The tools already rotate keys this way. This is the mechanism Ethereum's own route for accounts relies on `[V EIP-8141]`.
- **A hybrid can be built.** ML-DSA (the lattice scheme standardized as FIPS 204) is offered by some hardware key stores already; on others it runs as experimental software, with accelerators planned for 2027 `[I]`. One of them has signed for our test (see [Revisions](#revisions)). A check that demands the present P-256 signature together with an ML-DSA signature can be written. The mechanism for it is built, and tested with a stand-in in ML-DSA's place and with ML-DSA-65 signatures from a software signer, checked by verifiers of other parties (see [Revisions](#revisions)).
- **Keep the mandate as it is.** Nothing in the on-chain policy (limits, venues) depends on the signature scheme. The recovery key is checked on P-256 like the owner's, and moves the same way.
- **What is not ready:** the tools know P-256 modules only. A new scheme needs a new module, and support for it in the command-line tool and in the owner's phone app.

## What we cannot do yet, and why

- **Rely on the scheme Ethereum favours.** Its authors favour a hash-based scheme for accounts (called leanSPHINCS). The draft of EIP-8141 specifies one: stateless, over Keccak-256, since 2026-12-11 a key of 36 bytes and a signature of 5,646 bytes (7,740 before), checked by the protocol itself `[V the draft read on 2026-12-13]`. It is a draft, and the design effort for the scheme says on its own page that it holds no accepted scheme `[V]`. What the draft specifies can be tried; what is learned on it may not carry over to the scheme that is accepted.
- **Sign that scheme in a chip.** We found no secure chip that signs a hash-based scheme for transactions `[I]`. One large maker of hardware wallets has written that committing a device to one algorithm today would be a gamble, and plans its first post-quantum accelerators for 2027 `[V]`.
- **Close the gap ourselves.** The family the chain favours and the family the chips sign are different, and neither side has said it will move. That is decided by the chain's developers and the chip makers, not by us.

## What the hybrid does not protect

These limits hold for the hybrid as it is built in [`experimental/hybrid/`](../experimental/hybrid/README.md). They are written here so that nobody reads more into it.

- **An account moved too late.** The move to pairs is the owner's operation, signed by the owner's present P-256 key. If P-256 falls before the move, whoever can forge that key can move the account to a pair of their own. How late is too late depends on how P-256 falls. An attack that needs a rare quantum computer is costly for each key and aimed at chosen targets, so there may be time to move after the first credible report. A classical method may reach every key at once, or nearly so, as soon as it is known: plan as if only an account moved before is protected, and as if moving after the news is too late. Wherever this page says when to move, it will say under which of the two readings.
- **A copy of an old hash-based key's file.** The agent's hash-based key is a seed sealed to the Secure Enclave. Until 2026-12-12 the seal was a key agreement on P-256 alone: if P-256 falls, a copy of such a file opens without the enclave, so its key should be replaced. A file sealed since then also needs an ML-KEM key of the enclave to open. The agent's second key is an ML-DSA-65 key in the enclave by default, and the hash-based key is an option for small mandates.
- **Whoever runs on the agent's machine.** A chip signs what it is asked while an attacker is there, with one key or with two. A pair changes nothing about that; the mandate is what bounds it. A hash-based seed is in the program's memory while it signs and can be taken away, so after such an incident it should be replaced.
- **What the tools read from the chain.** If the curves that secure the connection to a public RPC fall, that connection may no longer prove which server answers, and what the command line reads is then the word of whoever sits on the line.
- **The keys around the account.** The chain itself, every ordinary account and a bundler's key sign on secp256k1, a curve of the same size as P-256. A mandate's guardian does not need to be one of them: it can be a smart account whose keys are a pair, as the owner's are.

## What we promise

This is a voluntary promise by the developers of this project. Nobody requires it of us. The work done since is listed under [Revisions](#revisions).

- We will begin work on post-quantum signatures for this project. We begin with a hybrid: the present P-256 signature together with a post-quantum one. Whether it becomes the project's transitional scheme is what the test is for.
- We will move the project to a post-quantum scheme as soon as it is clear which scheme and how.
- We will install no post-quantum scheme as the default before the chain and the hardware agree on one. An owner may choose a tested hybrid for their account earlier.
- We will ask the makers of the secure chips this project supports about their post-quantum plans, and write here what they answer.
- We will keep this page current as the facts change, dating each revision.

## What we do not know

- Why the advisory lists the smaller curves, and what the disclosed discoveries are. The three documents do not say.
- Whether what was found needs a quantum computer, and whether it concerns curves of 256 bits in particular. Nothing published says (see the revision of 2026-12-10).
- What the recent work on lattice cryptography will come to mean for ML-DSA's parameters. Nothing published says they are at risk; the hash-based scheme rests on a hash function alone.
- Which scheme Ethereum accounts will use, and when.
- Which scheme the next generation of chips will accelerate.

## Revisions

- **2026-12-05.** The hybrid test has begun: [`experimental/hybrid/`](../experimental/hybrid/README.md). Built and tested there: the mechanism (the owner's key, the recovery key and the agent's key are each accepted only with both signatures), and the way an owner moves an existing account to it, on to another scheme, and back ([`MIGRATION.md`](../experimental/hybrid/MIGRATION.md)). The second scheme in it is a stand-in, an ordinary signature in the place a post-quantum one will take: nothing there is post-quantum yet. It is deployed nowhere and no tool installs it.
- **2026-12-05, later.** ML-DSA-65 is behind the mechanism's second check: two verifiers written by other parties, neither audited, give the same verdict on every test vector and on signatures made by a standard software signer. An account moved to P-256 with ML-DSA-65 works in the tests. One operation then costs about 3.9 million gas where today's costs about 0.3 million, and its signature is 5,472 bytes where today's is 64. No device has signed, and nothing is deployed ([`experimental/hybrid/`](../experimental/hybrid/README.md)).
- **2026-12-05, later still.** The hash-based scheme of the EIP-8141 draft is behind the mechanism's second check too, as a verifier written here from the scheme's definition and held to that definition's own test vectors. An account moved to P-256 with it works in the tests. One operation then costs about 0.5 million gas, against about 3.9 million with ML-DSA-65 and 0.3 million today, and its signature is 7,968 bytes. So the scheme the chain favours is the cheaper one to check, and the scheme the chips sign is the dearer one. Its cost is on the signer, about half a million hashes a signature, and we still know of no secure chip that signs it.
- **2026-12-06.** A hardware key store has signed. An ML-DSA-65 key made in a Secure Enclave, by the system's ordinary call, signed a test message, and both verifiers in the test accept the signature as they accept a software signer's (run on an Apple M1, macOS 27.2.1). It is one signature of a test message: no key store signs an operation yet, and no tool holds a second key.
- **2026-12-06, later.** A tool signs with two keys, in a test. A test build of the command line installs an agent's pair on a local chain and sends the agent's operations with both signatures, the second of the hash-based scheme; with one signature, or with another second key, an operation is refused. The second key there is a seed in the test's own config: no key store holds it, the modules are on no network, and a regular build refuses the setting.
- **2026-12-06, later still.** The agent's second key sealed to a hardware key store. A test build of the command line makes the second key, seals it to a Secure Enclave and signs the agent's operations on a local chain with the key the enclave opens (run on an Apple M1, macOS 27.2.1). While it signs, the second key is in the program's memory, where a process of the same user can take it away; the P-256 key never leaves the chip, and both signatures are still needed.
- **2026-12-06, later again.** The owner's side moved to pairs, with the owner's second key in a hardware key store. A test build of the command line has the Secure Enclave make the owner's and the recovery key's ML-DSA-65 keys, moves an account from P-256 to pairs on a local chain, and signs the owner's operations with both keys, each ML-DSA-65 signature checked on chain by the verifier whose authors report a formal proof, which we have not checked (run on an Apple M1, macOS 27.2.1); the owner's P-256 key alone is then refused. The ML-DSA-65 keys never leave the enclave. The modules are on no network, and a regular build refuses the setting.
- **2026-12-06, later yet.** The recovery and messages on pairs. In the same test build, the recovery key's pair, its second key an ML-DSA-65 key in a Secure Enclave, takes the account back after the owner's pair is lost and moves it to a new device's pair (run on an Apple M1, macOS 27.2.1); and an order the agent signs under a pair is vouched for by the account only with both signatures. On a local chain; the modules are on no network.
- **2026-12-06, late.** The experiment's modules are deployed on Base Sepolia, for a live run: the owner's and the recovery's validators over ML-DSA-65, whose verifier is another party's bytecode whose authors report a formal proof, deployed as it is and not audited; and the agent's signer over the hash-based scheme. Each check verified on chain a signature made outside the chain. It is an experiment's deployment, recorded under the experiment's name; no regular build of a tool installs these modules, and no account uses them yet.
- **2026-12-07.** A live run on a test network. On Base Sepolia an account created as the project creates accounts today was moved to pairs with the experiment's modules: the owner's and the recovery key's second keys ML-DSA-65 keys in a Secure Enclave, the agent's a hash-based key sealed to it. The owner's pair then moved the agent, and the agent acted with its pair under its mandate, each step checked on chain (run on an Apple M1, macOS 27.2.1). One check of a second signature costs about 0.19 million gas for the hash-based scheme and about 3.55 million for ML-DSA-65, besides the signature's bytes; for a message signed under a pair, whoever checks it, a venue or a facilitator, pays that. Since the last entry, in the test build of the command line: the way back from pairs to the present key; and the experiment's tests now run in the project's continuous integration. Not done: an operation through a bundler, and the phone's review of these modules.
- **2026-12-07, later.** Through a public bundler. An agent's operation under its pair was delivered by a public bundler on Base Sepolia, once the command line kept the second check's gas in the limit it sends: the bundler's estimate, made with a stand-in signature, had left that check out. An owner's operation, whose ML-DSA-65 check asks about 4.5 million gas of validation, has not been sent through a bundler yet.
- **2026-12-07, later still.** On a second network, and the owner through a bundler. The modules were deployed on Arc testnet, whose gas token is USDC, and an account there was moved to pairs the same way; its agent paid USDC with both signatures, each check verifying on Arc as on Base Sepolia. And on Base Sepolia a public bundler delivered an owner's operation under the pair, whose ML-DSA-65 check asks about 4.5 million gas of validation.
- **2026-12-10.** A second reading of the cause is in public, and it is not proved. On 5 December the two developers of frontier models whose discoveries the government's statement refers to published a statement of their own: "The weaknesses are in the underlying mathematics and have always existed." It says the findings do not affect NIST's post-quantum standards and are not an immediate threat to the public, and that the methods are not published. It names no algorithm, curve or key size, and does not say whether a quantum computer is needed `[V]`. On 7 December ten Bitcoin developers proposed an upgrade of Bitcoin's signatures that "addresses immediate concerns about the security of 256-bit elliptic curves": a hash-based signature, alone or together with a larger curve, P-521; P-521 alone, where the wallet provides a hash-based path beside it; and, since the post's edit of 8 December, each of these also as a hybrid that keeps today's 256-bit curve as an added signature `[V]`. That is their reading of the documents. It is disputed in their own discussion, and nobody has shown a break. What it would mean here if it is right: the hybrid of this page demands the present P-256 signature together with a second one, so a weakness of 256-bit curves that needs no quantum computer would leave an account on that hybrid resting on its second scheme, with P-256 adding little. Which scheme that is differs by key in the experiment: ML-DSA-65, a lattice scheme, for the owner's and the recovery key, and the hash-based scheme for the agent's. The proposal leaves lattice schemes out for now and names "the recent breakthrough in lattice-based cryptography" as a reason. The statement says its weaknesses are unrelated to the recent work on lattice cryptography of one of its two authors, and that work's own page says: "The results are asymptotic, and the algorithms are not practical for the parameter sets of ML-KEM and ML-DSA" `[V]`. The chain underneath, and every ordinary account on it, signs on a curve of the same size. The promise above stands as written: the check is a module the owner replaces, whichever scheme it holds. We do not know which reading is right.
- **2026-12-12.** The agent's second key is in the chip by default. When no scheme is named, a test build of the command line has the Secure Enclave make the agent's second key as an ML-DSA-65 key, and the agent's operations on a local chain carry both signatures, the second made inside the enclave (run on an Apple M1, macOS 27.2.1); the P-256 key alone is refused. An agent's operation then costs about 3.9 million gas, against about 0.5 million with the hash-based key, which stays an option. The reason is the day P-256 falls: the hash-based key is then a key in a file, as the new section [What the hybrid does not protect](#what-the-hybrid-does-not-protect) says. The agent's signer over ML-DSA-65 is not yet deployed on the test networks.
- **2026-12-12, later.** The agent's hash-based key sealed to two keys of the enclave. A test build of the command line seals the agent's hash-based seed to a P-256 key-agreement key and an ML-KEM-768 key of the Secure Enclave, so that a copy of the file opens only with both: a break of P-256 alone does not open it (run on an Apple M1, macOS 27.2.1). A file sealed before still opens, so that its key can be replaced, and the agent's permission can take a new second key under the same id.
- **2026-12-13.** The agent's signer over ML-DSA-65 is deployed on Base Sepolia and Arc testnet, beside the experiment's other modules, so that an agent's second key held in the Secure Enclave can be used there. On Arc testnet the experiment's account moved its agent onto such a key the same day (run on an Apple M1, macOS 27.2.1) ([`experimental/hybrid/deployments/`](../experimental/hybrid/deployments/README.md)).
- **2026-12-13.** The draft's hash-based scheme changed, and the experiment's check has not. On 2026-12-11 the draft of EIP-8141 moved to a new parameter set of leanSPHINCS, pinned in another repository: a 36-byte key, a 5,646-byte signature, 143 bits of security, and a limit on one key's signatures set by the profile chosen when the key is made: 340,000 for the standard profile, 32,610,000 for the automated one, which that repository names for automated users; earlier keys and signatures do not verify under it `[V]`. The experiment's check verifies the earlier version, so the hash-based option there is of that version until it is moved; the agent's default second key, an ML-DSA-65 key in the chip, is not touched.
- **2026-12-13, later.** P-384 as a second scheme, a switch and not a default. The experiment checks an ECDSA signature on P-384 beside P-256, through another party's library that is not audited for this use: one check costs about 8.7 million gas, and an account moves to it one key at a time, the owner last. It helps only if a classical attack breaks 256-bit curves and not 384-bit ones, and gives nothing against a quantum computer; its key can live in a YubiKey or many TPMs, where ML-DSA cannot yet. Only the check and its tests are built: no tool uses it, and it is deployed nowhere.
- **2026-12-15.** Arc verifies a hash-based signature in a precompile of its own, and Circle advises pairing it with a classical one. The precompile at `0x1800000000000000000000000000000000000004` verifies SLH-DSA-SHA2-128s (FIPS 205, SPHINCS+ as NIST standardized it) at 230,000 gas plus 6 per 32-byte word of message. Its interface in Circle's node calls it experimental and recommends "not to solely rely on them for authentication, but pair them with classical signatures" `[V the interface at commit 205c9f2ef05b809e8fbf0026fae990075b122043; called on Arc testnet on 2026-12-15, it answered false for a zero signature]`. That is the hybrid's design: both signatures, every time. A check through it would cost a fraction of the experiment's ML-DSA-65 check, which runs as contract code (the agent's payment with both signatures on 2026-12-15 took 3,807,994 gas in all `[V](https://explorer.testnet.arc.io/tx/0x0285ccddf242ac7b83775397b1b17a818157911312f67e16a488024c3b76d5af)`). The experiment has such a check, `SlhDsaArcCheck`: tested with the precompile stood in and under Arc's own rules with Arc Foundry, where an agent's operation with both signatures takes 391,101 gas, and its tests' signatures verified by Arc's own precompile on testnet; deployed on Arc testnet on 2026-12-15, and on 2026-12-16 an account's owner, recovery and agent moved onto it with the command line, the agent then paying with both signatures; the command line signs with it (`key second --scheme slhdsa`), its signatures the bytes Arc's precompile accepted ([`experimental/hybrid/`](../experimental/hybrid/README.md#slh-dsa-through-arcs-precompile-on-arc-only)). SLH-DSA and the draft's leanSPHINCS are of one family but different schemes, so their keys and signatures do not carry over. The same day the press reported a bank's USDC transfer on Arc from an ERC-4337 account signed with SLH-DSA, and Circle working on ML-DSA-65 next `[I: press reports; no primary release found]`.
- **2026-12-17.** What others did. A section lists, with dates and the pages themselves, how the operators of the web's certificates and browsers moved off P-256 in the two weeks after the three documents: Chrome, Apple's root program, Mozilla, Let's Encrypt, Google Trust Services, Cloudflare and PlanetScale; each names a bigger classical curve as an interim step and post-quantum algorithms as the destination, and none reports an attack. Our reading of what it means for us is in the section `[V]`.

## Sources

The three United States government documents of 2 December 2026 `[V]`:

- [Joint Statement from ONCD, NSA, and CISA on Recent Advances in Cryptographic and Cybersecurity Capabilities](https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4662453/joint-statement-from-oncd-nsa-and-cisa-on-recent-advances-in-cryptographic-and/)
- [NSA Advises Immediate Transition to Post-Quantum Cryptography to Protect National Security Systems](https://www.nsa.gov/Press-Room/Press-Releases-Statements/Press-Release-View/Article/4662430/nsa-advises-immediate-transition-to-post-quantum-cryptography-to-protect-nation/)
- Cybersecurity Advisory "Immediate Actions to Push Toward Post-Quantum", PP-26-4956, version 1.0, December 2026: linked from both pages above under "Related Links".

The second reading, read on 2026-12-10 `[V]`:

- [The joint statement of the two developers of frontier models, 5 December 2026](https://www.anthropic.com/news/joint-statement-cryptography).
- [Design for a Bitcoin cryptography upgrade](https://delvingbitcoin.org/t/design-for-a-bitcoin-cryptography-upgrade/3338), opened on 7 December 2026: the proposal and the discussion under it, 141 posts when read.
- [The page of the lattice work](https://github.com/anthropics/formal-math/tree/main/lattices) the statement links.

The web's operators, read on 2026-12-17 `[V]`:

- [Keeping HTTPS connections safe in Chrome](https://blog.google/security/keeping-https-connections-safe-in-chrome/), 3 December 2026, updated 11 December.
- [Apple Root Program policy](https://github.com/apple/apple-root-program/blob/main/policy.md), version 2.1 of 10 December 2026, section 1.7.1.
- [Accelerating Mozilla's post-quantum cryptography transition](https://blog.mozilla.org/en/mozilla/post-quantum-transition/), 3 December 2026.
- [Let's Encrypt: Cryptographic Algorithm Plans and Recommendations](https://letsencrypt.org/2026/12/03/crypto-algorithms), 3 December 2026.
- [Google Trust Services: new default certificate chains](https://developers.google.com/public-key-infrastructure/updates/december2026-default-chains), 16 December 2026.
- [Cloudflare: Ahead of the deadline](https://blog.cloudflare.com/pq-your-domain/), 11 December 2026.
- [PlanetScale: Retiring P-256 and moving to post-quantum TLS](https://planetscale.com/blog/retiring-p-256-post-quantum-tls), 10 December 2026.

Ethereum:

- [EIP-8141, Frame Transaction](https://eips.ethereum.org/EIPS/eip-8141) and [EIP-8288, In-mempool signature and proof aggregation](https://eips.ethereum.org/EIPS/eip-8288), both drafts `[V]`.
- [The post of 4 December 2026](https://x.com/i/status/2128671226604495203) that names the hash-based scheme for accounts `[V]`.
- [The design effort for that scheme](https://github.com/leanEthereum/sig.golf-dev), whose page says it holds no accepted scheme `[V]`.
- [Post-quantum cryptography on Ethereum](https://ethereum.org/roadmap/security/quantum-resistance/) and [pq.ethereum.org](https://pq.ethereum.org) `[V]`.

Arc and Circle:

- [Arc's execution layer](https://docs.arc.io/arc/concepts/execution-layer): the table of its precompiles `[V]`.
- [The precompile's interface in Circle's node](https://github.com/circlefin/arc-node/blob/205c9f2ef05b809e8fbf0026fae990075b122043/contracts/src/pq/IPQ.sol) `[V]`.
- [FIPS 205, SLH-DSA](https://csrc.nist.gov/pubs/fips/205/final).
- [The report of 15 December 2026](https://www.theblock.co/news/business/2026-12-15-swissquote-taurus-post-quantum-usdc-transaction-circle-arc-455362) `[I]`.

Hardware:

- [FIPS 204, ML-DSA](https://csrc.nist.gov/pubs/fips/204/final).
- [A hardware wallet maker's statement of 3 December 2026](https://www.ledger.com/blog-preparing-post-quantum-cryptography) `[V]`.
- Hardware key stores that offer ML-DSA: the makers' own pages, found by search `[I]`: [one](https://developer.apple.com/documentation/cryptokit/secureenclave), [two](https://blog.google/security/security-for-the-quantum-era-implementing-post-quantum-cryptography-in-android/), [three](https://trustedcomputinggroup.org/new-computing-specification-implements-pqc-measures-to-protect-users-from-quantum-attacks/).

In this repository: the account's checks are [`P256Validator`](../contracts/src/P256Validator.sol), its recovery twin and [`P256Signer`](../contracts/src/P256Signer.sol); how a module is replaced is in [`REDEPLOY.md`](REDEPLOY.md).
