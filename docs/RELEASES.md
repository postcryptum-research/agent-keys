# Releases and published names

Where agent-keys is published, under which names, and how a release goes out. The official sources are
this repository, its release tags, and the packages below published by the project's owners; anything
else using these names is not ours.

## The names

| Registry | Name | What it is |
|---|---|---|
| crates.io | `hw-signer` | P-256 signing with a key held in hardware (`signer/crates/hw-signer`) |
| crates.io | `agent-keys` | the core shared by the CLI and the owner apps (`mobile/owner-core`, published under this name) |
| crates.io | `agent-signer` | the command line (`signer/crates/agent-signer`) |
| npm | `agent-signer`, `hw-signer` | pointers only (`packaging/npm/`): they install nothing and say where the real tool comes from |
| npm | `@agent-keys` | the scope for our npm packages (an MCP server, framework adapters) |
| PyPI | `agent-signer`, `hw-signer` | pointers only (`packaging/pypi/`): importing from them raises `ImportError`; the commands print where the real tool comes from |
| Android, iOS | `io.postcryptum.agentkeys.owner` | the owner app's package and bundle id in a release build ([below](#the-owner-app-on-android)); a development build is `dev.tpmsign.owner.spike` |

The npm scopes `@agent-signer` and `@hw-signer` are held empty, so that no one else can publish under
them; nothing is ever published there.

The name `agent-keys` is refused to everyone on npm and on PyPI, as too similar to an existing project,
`agentkeys` (an unrelated API key manager); our npm packages live under `@agent-keys`.

PyPI has no scopes: a Python package of ours will be named `agent-keys-<what>` (`agent-keys-mcp`,
`agent-keys-langchain`), importable as `agent_keys`; the module name is not registered on PyPI. The prefix
cannot be reserved there, so the README of each such package names the official ones.

## Versions

The crates and the agent skills carry one version, the agent-keys release's: for the skills it is the
`version` of their Claude Code plugin ([Publishing](#publishing-the-owners-steps), step 5). In development, until the
first deployment to a mainnet fixes the versions (house rule 9), a release is a pre-release, `X.Y.Z-pre.N`,
tagged `vX.Y.Z-pre.N` at the commit a full
internal audit read, with the fixes of its findings ([below](#when-a-release-is-made)); `0.1.0-pre.1` was
published from a recorded commit of `master` before this rule. Each published manifest names its commit
under `[package.metadata.source]`, and `agent-signer --version` prints it after the number: `agent-signer
0.1.0-pre.4 (commit <all 40 characters>)` `[V signer/crates/agent-signer/build.rs]`. A build from a checkout
of this repository names the checkout's commit, and adds `, with uncommitted changes` when something the
binary is built from differs from it; a build from an archive with neither takes the commit from
`AGENT_SIGNER_COMMIT` in the build's environment, and without it says `commit not recorded`. The versions
published before this (up to `0.1.0-pre.3`) print the number alone. A pre-release is never what `cargo install` picks by default. Once
the versions are fixed, a release is `vX.Y.Z` and a pre-release of a version `vX.Y.Z-pre.N`: the same two
shapes, which `scripts/release-tag.sh` accepts and nothing else. Which audits a release had is in its
notes, with each report's place in `audits/`, and on its entry on the Releases page; it is not in the
tag's name ([#475](https://github.com/postcryptum-research/agent-keys/issues/475)).

The parts keep their own numbers: each contract its `VERSION` (house rule 9), the phone's core and the
owner apps theirs. A release lists them in one table, which says what works with what.

## When a release is made

Agreed in [#340](https://github.com/postcryptum-research/agent-keys/issues/340). The aim is a release
rare enough to mean something and frequent enough that what it gathers stays small; a rule here says what
it saves.

- **A full internal audit and a release are one event.** The commit a full audit covered, with the fixes of
  its findings re-read by the auditing side, is what gets the tag. No release exists that no full audit
  covered, and there is one criterion to agree, not two. A full audit covers the whole product code by
  reading all that changed since the commit the last one covered. When a full audit is made is in
  [`audits/README.md`](../audits/README.md#full-internal-audits).
- **A tag goes through a pull request.** The one who prepares a release
  opens a pull request with its notes (`docs/releases/<tag>.md`: the tagged
  commit, the table of the parts' numbers, the deployments) and the
  release's section of [`CHANGELOG.md`](../CHANGELOG.md), with the README's
  Scorecard number brought up to date
  ([`THIRD_PARTIES.md`](THIRD_PARTIES.md#to-refresh)), and the other
  account merges it. The merge is the agreement to the tag, and the tag is
  placed by CI, not by hand: the file's name is the tag, the notes say
  which commit it goes on, in the line ``**The tag** `<tag>` is on `<the commit, all 40
  characters>` ``, and the workflow `release`, on the
  merge to `master`, puts an annotated tag on that commit, pushes it and
  drafts the entry on the repository's
  [Releases page](https://github.com/postcryptum-research/agent-keys/releases)
  from the notes, marked a pre-release for a `-pre.N` tag; the entry is
  published with the MCP bundle, after an approval
  ([below](#from-the-merge-to-the-entry)). `scripts/release-tag.sh` places
  the tag; CI runs its check and its cases,
  `scripts/release-tag-test.sh`, on every pull request. The script refuses
  a file not named for a tag, notes that name no commit or a commit the
  merge does not descend from, and two new tags in one merge; a placed tag
  is never moved. A disagreement about a tag is settled as any other, in
  that pull request. The two tags before this rule (`v0.1.0-pre.2`,
  `v0.1.0-pre.3`) were put by hand and got their entries by hand when this rule landed.
- **No tag between full audits.** The instances on the test networks stay named by their date and commit
  ([`DEPLOYMENTS.md`](DEPLOYMENTS.md)).
- **What a release is:** the tag; its entry on the Releases page; the table of the parts' numbers; the
  deployments it works against, by the commits `DEPLOYMENTS.md` names; its notes; and its section of the
  changelog, which says what changed ([below](#the-changelog)). The one built binary on the entry is
  the MCP bundle's ([below](#the-mcp-bundle)), from the release after `v0.1.0-pre.4` on.
- **What a user is told:** that the release was audited internally and not externally, with the report's
  place in `audits/`, and that the project runs on test networks.
- **Experiments** (`experimental/`) are in the tree and outside what a release claims, and outside a full
  audit while they are experiments. What moves from there into the product is read when it moves, as any
  change is, and by the next full audit. An experiment's contracts on a test network are recorded under the
  experiment's name, with the line that no regular build of a tool installs them.

## The MCP bundle

The MCP server as one file that Claude for macOS installs ([`MCP_SERVER.md`](MCP_SERVER.md#the-bundle)):
`agent-keys-<version>-darwin-arm64.mcpb`, for Macs with Apple silicon, holding a `distribution` build of
`agent-signer` (issue #35). Every release after `v0.1.0-pre.4` carries it; the earlier tags get none. No
code-signing certificate is used for now (the owner's decision of 2026-12-20 UTC), so there is no Windows
bundle yet, and the bundle is not signed with `mcpb sign`, which no client can verify today. What makes it
checkable is on the release's entry, three files that do not change after publication:

- the bundle;
- `<bundle>.sigstore.json`, its build-provenance attestation, signed through Sigstore with the identity of
  the workflow run that built it, with no key of ours to hold or lose;
- `SHA256SUMS`, with the bundle's SHA-256, which the MCP Registry entry carries too (`fileSha256`).

### From the merge to the entry

Merging the release's pull request starts it, and one approval ends it:

| Job | What it does | May write |
|---|---|---|
| `tag` (workflow `release`) | places the tag on the commit the notes name and pushes it | `contents` |
| `draft` | creates the entry from the notes as a **draft**, which only those who can write to the repository see | `contents` |
| `check` (from here on the workflow `mcpb`, called by `release`) | refuses unless the notes on `master` name the tag's commit, the entry is not published yet, and the environment `release-bundles` exists with its rules | nothing |
| `bundle` | on `macos-latest`: checks out the tagged commit, runs the cases of `pack.sh` (`pack-test.sh`), builds the binary, packs it (`packaging/mcpb/pack.sh`, which refuses a checkout that is not the binary's commit or has a change under `signer/`, `mobile/owner-core/` or `packaging/mcpb/`, before and after its tools have run), starts it from the unpacked bundle (`smoke.sh`), writes `SHA256SUMS` | nothing |
| `attest` | makes the attestation of the bundle; builds nothing | `id-token`, `attestations` |
| `publish` | waits for an approval at the environment `release-bundles`; verifies the attestation as a user does, attaches the three files to the draft, compares what GitHub holds with them, and publishes the entry; builds nothing | `contents` |

`release` calls `mcpb` itself, since a tag pushed with a run's own token starts no other run
`[V https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow,
read 2026-12-22]`. The steps that decide something are in `scripts/release-entry.sh`, whose cases CI runs
on every pull request (`scripts/release-entry-test.sh`).

**Approving.** The one who merged started the run and cannot approve it, so the other owner does, within
30 days `[I from the environment's rule on self-review; no release has run this way yet]`. The attestation exists by then, so the bundle can be checked first: download the run's artifacts
(`gh run download <run id>`) and verify the bundle as [below](#checking-a-bundle).

**Rehearsing,** with no tag and no release: `gh workflow run mcpb.yml --ref <branch>` builds, packs,
starts the bundle and writes `SHA256SUMS`, keeps both as the run's artifact for three days, and stops
before anything is attested or published. Do it on the commit to be tagged before the release's pull
request is merged: a fault in that commit's build cannot be repaired after the tag is on it.

**If it stops,** the run is red, the tag stays where it is and the entry stays a draft. Do not publish the
draft by hand: an immutable release takes no file afterwards.

- A failure that passes (a runner, a network) or a missing environment, now created: `gh run rerun <run
  id> --failed`. The failed jobs only: run again, `tag` finds the tag placed and has nothing to do, and
  the jobs after it are skipped.
- A fault in the workflow or in `scripts/release-entry.sh`: fix it on `master` by a pull request, then,
  from `master`, `gh workflow run mcpb.yml -f tag=v<version>`. It builds from the same tagged commit, and
  makes the draft if the run stopped before it.
- A fault in the tagged commit itself (its build, its `packaging/mcpb/`): the tag does not move, so this
  release has no bundle. The owner decides whether to publish the draft without one (`gh release edit
  v<version> --draft=false`), with a line in the notes that says so; the next release carries it.

### Once, by an admin

Before the first release with a bundle. Both are repository settings, which no workflow can make:

1. **The environment `release-bundles`.** It must exist before the run: GitHub creates a missing
   environment on its first use, with no rule, and the job would publish without waiting for anyone `[V
   https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments,
   read 2026-12-22]`. So `check` reads its rules first, and refuses while it is missing, has no required
   reviewer, lets one approve their own run, or deploys from anything but `master`. Settings, Environments,
   New environment, the name `release-bundles`, Configure environment; then:
   - tick **Required reviewers** and add the organisation's owners; tick **Prevent self-review**; untick
     **Allow administrators to bypass configured protection rules** (`check` does not ask for this one);
     Save protection rules;
   - under **Deployment branches and tags** choose **Selected branches and tags**, **Add deployment branch
     or tag rule**, the ref type **Branch**, the name `master`, Add rule. No other rule: a run from another
     branch uses that branch's copy of the workflow;
   - no secret: nothing here uses one.
2. **Immutable releases.** Settings, General, the section Releases, **Enable release immutability**. It
   holds for the releases published from then on: their files and tag can no longer change, their notes can
   `[V https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases, read
   2026-12-22]`. While it is off, a release is published all the same and the run then fails, saying so:
   that release's files can still be replaced, the bundle and `SHA256SUMS` together, and the registry's
   entry names no bundle from it (`packaging/mcp-registry/check.sh` refuses). The setting is on `[V the
   repository's `immutable-releases` setting through GitHub's API, read 2026-12-24]`.

### Checking a bundle

With the bundle and `SHA256SUMS` downloaded from the release's entry:

```sh
shasum -a 256 -c SHA256SUMS
gh attestation verify agent-keys-<version>-darwin-arm64.mcpb --repo postcryptum-research/agent-keys \
  --signer-workflow postcryptum-research/agent-keys/.github/workflows/mcpb.yml \
  --source-ref refs/heads/master --deny-self-hosted-runners
gh release verify-asset v<version> agent-keys-<version>-darwin-arm64.mcpb --repo postcryptum-research/agent-keys
```

- The first says that the file arrived whole, and no more: whoever could replace the bundle could replace
  `SHA256SUMS`.
- The second says that this repository's workflow `mcpb`, as it is on `master`, built this very file on a
  GitHub runner. The commit the attestation names is the one the workflow itself was read from, on
  `master` after the merge, and not the tagged commit, which the workflow checks out. With `--bundle
  <bundle>.sigstore.json` it reads the attestation from that file instead of GitHub's API.
- The third, on an immutable release, says that the file is the one published under that tag. The notes
  name the tag's commit, and the bundle names it too, in its manifest (`unzip -p <bundle> manifest.json`,
  the `documentation` link): `pack.sh` writes there the commit the binary was built from, and refuses one
  that is not the checkout's. The launcher, the manifest and the licence list in the bundle are that
  commit's too: `pack.sh` refuses a change under `packaging/mcpb/` as it refuses one under `signer/`.

**The binary inside says `0.1.0`, the bundle `0.1.0-pre.N`.** The tree's version is `0.1.0` in development
(house rule 9), and the bundle's binary is built from the tagged tree as it is: `agent-signer --version`
prints `0.1.0` and the tagged commit, which says exactly what it is. `publish-crates` writes the release's
number into copies of the crates and records the commit in each. Written into the checkout, the number
would make the build one "with uncommitted changes", which `pack.sh` refuses, and dropping that refusal
would lose what ties the binary to its commit.

## The changelog

Agreed in [#399](https://github.com/postcryptum-research/agent-keys/issues/399).
[`CHANGELOG.md`](../CHANGELOG.md), at the root, says what changed for a user: one section a release, the
newest first, and "Unreleased" on top. It is the one place that text lives; a release's notes link to its
section and keep the tagged commit, the numbers, the deployments and the audit.

- **Who writes it.** The one who prepares a release gathers its section from the pull requests merged since
  the last tag (`git log --merges --first-parent <last tag>..master`), under a short head written for a user.
  No line is asked of every pull request: with pull requests merged in parallel, several a day, it would be a
  file of conflicts.
- **Two kinds of pull request write their own line,** under "Unreleased": one that fixes a finding (under
  "Security", with its issue and severity), and one that lands after a tag and changes what the tagged
  release does.
- **A fix that lands after a tag is written twice:** under "Unreleased", and as one dated line under the
  released version it affects ("Known after the release"), saying what is known and where the fix is. A
  reader of a tagged version reads its own section.
- **What a user sees,** and so what gets an entry: a change to a command, a flag, a refusal or its wording,
  the config, a default, a contract's behaviour or address, the phone's review, or a published crate's
  interface; a minimum that rises (the Rust or Foundry version, a supported system); a network added or
  dropped; and every fix of a finding. Docs, tests, CI and internal changes get none.
- **One changelog for the repository,** as a release is one tag. An entry names its part in front
  (`agent-signer:`, `contracts:`, `owner app:`).
- **Experiments get no entries.** A regular build does not reach them and a release claims nothing about
  them. The changelog links once to the experiment's own dated list.

## The releases

| Tag | Date (UTC) | Commit | Audit | Notes |
|---|---|---|---|---|
| `v0.1.0-pre.5` | 2026-12-25 | `b32a7b6356d26db4629881d1c08b6a23624866d9` | [`audit8`](../audits/audit8/README.md) | [`releases/v0.1.0-pre.5.md`](releases/v0.1.0-pre.5.md) |
| `v0.1.0-pre.4` | 2026-12-18 | `ff24a564f5b25996fbef04adba812822a9a32578` | [`audit7`](../audits/audit7/README.md) | [`releases/v0.1.0-pre.4.md`](releases/v0.1.0-pre.4.md) |
| `v0.1.0-pre.3` | 2026-12-11 | `0280438f740f317a59bc14714296afa39d99a11a` | [`audit6`](../audits/audit6/README.md) | [`releases/v0.1.0-pre.3.md`](releases/v0.1.0-pre.3.md) |
| `v0.1.0-pre.2` | 2026-12-08 | `91e75dccc513be1adc3f065bcf211dfd9b944c40` | [`audit5`](../audits/audit5/README.md) | [`releases/v0.1.0-pre.2.md`](releases/v0.1.0-pre.2.md) |

`0.1.0-pre.1` (crates.io, 2026-11-30) was published from
`42bc6cf5e821a979295483bce1f721e106bc0f29` before this rule, with no tag
and no full audit.

Two pages give a reader the line that installs the latest published version, with its number:
the repository's README ("Quick start") and the crate's (`signer/crates/agent-signer/README.md`). The pull
request that records a release's publication moves both, once crates.io serves the version.

## The owner app on Android

Decided by the owner on 2026-12-20 (UTC), answering questions 3 and 7 of
[`APP_ATTEST_ORG.md`](APP_ATTEST_ORG.md) §8. No APK has been released yet.

- **The id.** A release build is `io.postcryptum.agentkeys.owner` (the
  release build type in `mobile/android/app/build.gradle.kts`, the Release
  configuration in `mobile/ios/project.yml`). A development build keeps
  `dev.tpmsign.owner.spike`, the id the keys of the installed development
  app are bound to ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md)
  §5.2).
- **The first channel is a self-signed APK on the
  [Releases page](https://github.com/postcryptum-research/agent-keys/releases).**
  It is signed with the project's release key, which the owner holds;
  CI never has it. No store is in the signing path, so Google is not in the app's
  trust root (`APP_ATTEST_ORG.md` §7). The key's certificate is public:
  subject `CN=Agent Keys owner app`, valid from 2026-12-20 to 2056-12-12
  (UTC), in this repository as
  `signer/crates/agent-signer/src/attestation/owner-release.pem`. The
  SHA-256 of its DER is
  `6a3d215ffd3873132ad8d50dae37fadd4476e2d93701a120d10083aa83b2b395`, which
  anyone can reproduce, and which `apksigner verify --print-certs` prints
  for a released APK:

  ```sh
  openssl x509 -in signer/crates/agent-signer/src/attestation/owner-release.pem -outform DER | shasum -a 256
  ```

  The CLI pins that digest (`PINNED_SIGNING_DIGESTS`, since 2026-12-20); a
  `distribution` build of the CLI does not compile without it, accepts the
  release id alone, and has no `--android-app-digest`, the flag with which
  a development build accepts a developer's own certificate
  ([`MOBILE_OWNER_DESIGN.md`](MOBILE_OWNER_DESIGN.md) §5.2 says why).
- **A release needs two people,** the owner and the second reviewer, as a
  tag does ([above](#when-a-release-is-made)): the APK is built from the
  release's tagged commit, and the owner signs it.
- **Play comes later,** as a second channel with its own digest: Play App
  Signing signs with Google's key, so a Play build carries another
  certificate, pinned beside ours, and puts Google in that channel's trust
  root.

## What the published crates differ in

`scripts/publish-crates.sh` assembles the copies from the committed tree and packages the three together:

- one version for the three;
- `hw-signer` has no TROPIC01 backend: its vendor library comes from git, which crates.io refuses, so that
  backend builds from this repository only;
- `agent-keys` is `mobile/owner-core` under its published name, with the deployment files it embeds
  copied into the crate: every `contracts/deployments/<chain id>.json` that `src/facts.rs` names, which
  `build.rs` must check too (the script refuses to package when the two name different sets);
- `agent-keys` also carries the CLI's test fixture (`signer/crates/agent-signer/tests/fixtures/chain-code.json`),
  which its development feature `test-chains` reads, so that the test build (`agent-signer` with
  `insecure-software-keys`) builds from the registry as it does from a clone (#645);
- `agent-signer` has no `hybrid-experimental` feature: the feature's one dependency is the experiment's
  signer (`experimental/hybrid/signer`), which is in no registry;
- `agent-keys` and `agent-signer` are packaged without their `tests/` folders (#657): the core's
  integration tests name the crate `owner_core` and do not build under its published name, and the CLI's
  need the repository around them. The tests are the repository's and run from a clone. One exception
  remains in a package: `agent-signer`'s unit tests are in its `src/` and so in its package, and they do
  not build from it, since `src/agent.rs` reads two example configs from `signer/`, outside the crate.
  `hw-signer`'s tests are in its package and build from it;
- path dependencies carry the version;
- `agent-signer`'s README, which is the crate's page on crates.io, names the version being published in
  its install lines, whatever number the tree's README carries.

The code is otherwise the repository's. CI runs the script's check on every pull request, so a change
that would no longer package fails there. The check packages and builds the three with their default
features, and then unpacks the three packages and builds the test build from them, each crate from its own
package, as an install from the registry has them: a file read by a path that leaves its crate fails the
second build, where the first does not see it. It also refuses a package of `agent-keys` or `agent-signer`
that holds a `tests/` folder.

Each crate carries `LICENSE` and `NOTICE` in its own folder, copies of `signer/`'s (`mobile/`'s for
`agent-keys`), since cargo packs nothing outside a crate's folder; the script refuses to package when a
copy differs from its original. The crates published up to `0.1.0-pre.4` carry neither file;
`0.1.0-pre.5` is the first that does.

## Publishing (the owner's steps)

1. **Crates.** A version can be yanked but never deleted, so the crates are published from a release's
   tag and from nothing else. Two ways:
   - **By the workflow `publish-crates`,** with no token stored anywhere (crates.io's "trusted
     publishing"): one owner starts it,
     `gh workflow run publish-crates.yml -f version=<number> -f commit=<the tagged commit> -f publish=true`,
     and the other approves it at the environment `crates-io`. Without `publish=true` it runs its check
     alone. It refuses unless the tag `v<number>` is on that commit and the release's notes on `master`
     name it, and it publishes the tagged commit as that commit's own script packages it; crates.io gives
     the run a token for 30 minutes and for these crates only. The token is in the upload step alone,
     which builds nothing: the crates are packaged and verified in the step before it, without the
     token, so no dependency's build script ever runs with it. Once, before its first use: the environment
     `crates-io` with the rules of `mcp-registry` below (it exists since 2026-12-11); and, in the
     settings of each of the three crates on crates.io, under "Trusted Publishing", a GitHub entry with
     the owner `postcryptum-research`, the repository `agent-keys`, the workflow's file name
     `publish-crates.yml` and the environment `crates-io` (the owner's step, made on 2026-12-12). Its
     first upload was `0.1.0-pre.4`, on 2026-12-18 (UTC): started by one owner, approved by the other,
     and crates.io records each of the three as published by the workflow `[V the crates.io API, read
     on 2026-12-18]`, and `0.1.0-pre.5` on 2026-12-25 the same way. A mismatch between an entry and the
     run stops it before anything is uploaded.
   - **By hand,** as the releases so far were: `cargo login` with a crates.io token made for the day
     (scope: publishing new versions of these three crates; revoked afterwards), then from a clean
     checkout of the tagged commit: `VERSION=<the release's number> scripts/publish-crates.sh` (the
     check), then the same with `--publish`, which refuses to run without the number. Then make the crates owned by a team of the organisation, not by one person:
   `for c in hw-signer agent-keys agent-signer; do cargo owner --add github:postcryptum-research:devs "$c"; done`
   (`cargo owner` takes one crate at a time). Published as `0.1.0-pre.1` on 2026-11-30 and as `0.1.0-pre.3`
   on 2026-12-11 (UTC, crates.io), the second from its tag; `0.1.0-pre.4` was published by the workflow
   on 2026-12-18, and `0.1.0-pre.5` on 2026-12-25.
2. **npm.** Create the organisations `agent-keys`, `agent-signer` and `hw-signer` on npmjs.com (free for
   public packages). Then, logged in with two-factor authentication, in each folder under
   `packaging/npm/`: `npm publish --access public` (done for `agent-signer` and `hw-signer` on 2026-11-30, UTC).
   A pointer is published again only when its text changes: `agent-signer` `0.0.2`, whose install line
   names `--version` (no published version of the crate is picked by `cargo install` without it), was
   published on 2026-12-13 (UTC); `hw-signer` names no install line and stayed at `0.0.1`. The next
   version of each, `agent-signer` `0.0.3` and `hw-signer` `0.0.2`, published on 2026-12-26 (UTC),
   states the license of the tool it names, Apache-2.0, where the pages said MIT, and carries its text
   ([`LICENSING.md`](LICENSING.md)), and `agent-signer`'s install line names `--locked` as the README's
   does.
3. **The MCP Registry**, after the crates of that version are on crates.io and the release's entry is
   published with its bundle. The environment `mcp-registry`
   has to exist with two rules before the workflow is ever run (GitHub creates a missing environment with
   no rule), and exists since 2026-12-10 (#413): required reviewers (the organisation's owners, who cannot
   approve their own run), and "Deployment branches" limited to `master`. The second matters because a workflow can be started by hand
   from any branch, and the run then uses that branch's copy of the workflow, with the right to sign in to
   the registry: limited to `master`, a run from another branch cannot reach that job even if it is approved
   by mistake. Then run the workflow
   `mcp-registry` by hand with the version (`gh workflow run mcp-registry.yml -f version=<version>`) and
   approve it. It refuses unless crates.io serves that version of `agent-signer` with the entry's name in
   its README and the release `v<version>` is published. `packaging/mcp-registry/check.sh <version>` writes
   the entry, `packaging/mcp-registry/server.json`: the crate, and beside it the release's bundle, a package
   of the registry's type `mcpb`, with the file's URL on the Releases page and its `fileSha256` from
   `SHA256SUMS`, held to the file GitHub serves; for a release with no bundle, the crate alone. The hash
   says that the entry names the file on the page now, and whoever can replace the bundle there can
   replace `SHA256SUMS` with it. So the check also verifies the bundle's attestation, the release's
   `<bundle>.sigstore.json`, as ["Checking a bundle"](#checking-a-bundle) does, and takes a bundle from an
   immutable release alone: a file this repository's workflow did not build, a bundle without an
   attestation and a release whose files can still change are each refused `[V
   `packaging/mcp-registry/check-test.sh`]`. The registry
   itself does not check that hash, and a client must before it runs the file `[V the registry's
   package-types.mdx and the schema of 2025-12-11, read 2026-12-22]`. The workflow then publishes it under
   `io.github.postcryptum-research/agent-keys`, signed in with the run's own identity. The committed file is
   the last entry published, since `0.1.0-pre.5` the crate with the bundle; the pull request that records a
   release's publication brings it up, with the same command. `agent-signer`
   `0.1.0-pre.3` is the first published version that carries the name in its README, and the registry
   lists the server with it since 2026-12-11 (UTC); with `0.1.0-pre.5`, the first with a bundle, as its
   latest version since 2026-12-25, 14:16 UTC.
4. **PyPI.** With a PyPI account (two-factor authentication) and an API token whose scope is the whole
   account (a new project cannot be named in a token before it exists), in each folder under
   `packaging/pypi/`: `uv build`, then `uv publish --token <token>` (done for `agent-signer` and `hw-signer`
   on 2026-11-30, UTC). Revoke the token afterwards, and add a second owner to each project. A later
   version needs only a token scoped to that project. `0.0.2` of both, whose install line names
   `--version`, was published on 2026-12-13 (UTC), each with a token scoped to its project and revoked
   after. `0.0.3` of both, published on 2026-12-26 (UTC), states Apache-2.0 and carries its text, as on
   npm, and its install line names `--locked`.
5. **The agent skills.** In [agent-keys-skills](https://github.com/postcryptum-research/agent-keys-skills),
   a pull request sets `version` in `.claude-plugin/plugin.json` to the release's number, with the skills'
   texts as they were last run ("Run on" in that repository's README). Claude Code installs a plugin at
   the version it computes for it and replaces the installed copy only when that version changes: with
   `version` set, a user keeps the release they installed, however many commits follow, until the next
   release changes the number; with none, the commit is the version and every merged commit is offered
   `[V https://code.claude.com/docs/en/plugins/loading.md, "Versions and updates", read 2026-12-17]`. The
   field is a plain string, not held to semver, so a pre-release's number goes in as it is. Until
   `v0.1.0-pre.4` the plugin carries no `version`, and Claude Code takes each merged commit.
