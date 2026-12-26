#!/usr/bin/env bash
# The crates.io copies of hw-signer, agent-keys (mobile/owner-core) and
# agent-signer, packaged together from the committed tree (docs/RELEASES.md).
#
#   scripts/publish-crates.sh             check: package and build all three, upload nothing
#   scripts/publish-crates.sh --publish   upload (after `cargo login`; the owner's step)
#   VERSION=0.1.0-pre.3 scripts/publish-crates.sh           the check, with the number to be published
#   CARGO="cargo +1.95.0" scripts/publish-crates.sh   a pinned toolchain (Cargo 1.90 or newer)
#   scripts/publish-crates.sh --publish --exclude hw-signer   further arguments go to cargo publish
#     (after an upload that stopped partway: skip what is already published)
#
# What the copies change, and why:
# - one version for the three, the release's;
# - hw-signer: no TROPIC01 backend, whose library comes from git, which
#   crates.io refuses (it stays a build from source);
# - agent-keys is mobile/owner-core under its published name, with the
#   deployment files it embeds copied into the crate, and the CLI's test
#   fixture that its development feature reads (#645);
# - agent-signer: no `hybrid-experimental` feature, whose signer is the
#   experiment's and is in no registry (experimental/hybrid);
# - agent-signer: no `mcp-test-resolver` feature, the test build's resolver
#   answer for the MCP fetch (#391);
# - agent-signer's README: its install lines name the version being
#   published, whatever number the tree's README carries;
# - agent-keys and agent-signer: no `tests/` folder in the package. The
#   core's integration tests name the crate `owner_core` and do not build
#   under its published name, and the CLI's need the repository around
#   them; the tests run from a clone (#657);
# - path dependencies carry that version; each manifest records the commit.
set -euo pipefail
MODE="${1:-}"
[ $# -gt 0 ] && shift
# The check runs under a number that is never published and that no page names, so that a
# copy still carrying another number fails it. An upload needs its number said.
if [ "$MODE" = "--publish" ] && [ -z "${VERSION:-}" ]; then
  echo "give the version to publish: VERSION=x.y.z scripts/publish-crates.sh --publish" >&2
  exit 1
fi
VERSION="${VERSION:-0.0.0-check}"
root="$(git rev-parse --show-toplevel)"
rev="$(git -C "$root" rev-parse HEAD)"
if [ -n "$(git -C "$root" status --porcelain -- signer mobile/owner-core contracts/deployments packaging/crates)" ]; then
  echo "uncommitted changes under signer/, mobile/owner-core, contracts/deployments or packaging/crates: commit them first" >&2
  exit 1
fi
# The deployment files owner-core embeds: every one facts.rs names, and
# build.rs must check the same set (so a new chain needs no edit here).
ids_facts="$(git -C "$root" show HEAD:mobile/owner-core/src/facts.rs \
  | grep -oE 'include_str!\("\.\./\.\./\.\./contracts/deployments/[0-9]+\.json"\)' | grep -oE '[0-9]+' | sort -u)"
ids_build="$(git -C "$root" show HEAD:mobile/owner-core/build.rs \
  | grep -oE '"\.\./\.\./contracts/deployments/[0-9]+\.json"' | grep -oE '[0-9]+' | sort -u)"
if [ -z "$ids_facts" ] || [ "$ids_facts" != "$ids_build" ]; then
  echo "facts.rs embeds deployments [$(echo $ids_facts)] but build.rs checks [$(echo $ids_build)]" >&2
  exit 1
fi
deployments="$(for id in $ids_facts; do printf 'contracts/deployments/%s.json ' "$id"; done)"
# Each crate carries LICENSE and NOTICE in its own folder, as cargo packs nothing outside it
# (Apache-2.0 4(a), 4(d)): copies, which must stay their directory's originals.
for copy in signer:signer/crates/hw-signer signer:signer/crates/agent-signer mobile:mobile/owner-core; do
  for f in LICENSE NOTICE; do
    if [ "$(git -C "$root" rev-parse "HEAD:${copy%%:*}/$f")" != "$(git -C "$root" rev-parse "HEAD:${copy#*:}/$f" 2>/dev/null)" ]; then
      echo "${copy#*:}/$f is not ${copy%%:*}/$f: copy it again" >&2
      exit 1
    fi
  done
done
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# shellcheck disable=SC2086 # one path per chain id
git -C "$root" archive HEAD signer mobile/owner-core packaging/crates $deployments | tar -x -C "$work"
ws="$work/publish"
mkdir -p "$ws"
mv "$work/signer/crates/hw-signer" "$work/signer/crates/agent-signer" "$ws/"
mv "$work/mobile/owner-core" "$ws/agent-keys"
mkdir -p "$ws/agent-keys/deployments"
cp "$work"/contracts/deployments/*.json "$ws/agent-keys/deployments/"
# The CLI's test fixture, which the core's development feature (`test-chains`) reads: inside the
# crate as well, so that the test build installs from the registry as it builds from the tree (#645).
# Copied here, before cargo packs anything: the CLI's package leaves its `tests/` out (below), and
# the core's copy of the file must not depend on what that package holds.
mkdir -p "$ws/agent-keys/fixtures"
cp "$ws/agent-signer/tests/fixtures/chain-code.json" "$ws/agent-keys/fixtures/"
cp "$work/packaging/crates/agent-keys/README.md" "$ws/agent-keys/README.md"
cp "$work/signer/Cargo.toml" "$work/signer/Cargo.lock" "$work/signer/clippy.toml" "$ws/"

python3 - "$ws" "$VERSION" "$rev" $ids_facts <<'PY'
import re, sys
ws, version, rev, *ids = sys.argv[1:]

def edit(path, pairs, times=1):
    p = f"{ws}/{path}"
    s = open(p).read()
    for old, new in pairs:
        n = len(re.findall(old, s, flags=re.M))
        if n != times:
            sys.exit(f"{path}: expected {times} of {old!r}, found {n}")
        s = re.sub(old, new, s, flags=re.M)
    open(p, "w").write(s)

def meta(keywords, categories, tests=True):
    kw = ", ".join(f'"{k}"' for k in keywords)
    cat = ", ".join(f'"{c}"' for c in categories)
    # without its integration tests (#657): they do not build from the package
    out = "" if tests else 'exclude = ["/tests/"]\n'
    return f'readme = "README.md"\nkeywords = [{kw}]\ncategories = [{cat}]\n{out}'

source = f'\n[package.metadata.source]\ncommit = "{rev}"\n'

# the workspace: the three crates
edit("Cargo.toml", [(r'^members = \[.*\]$', 'members = ["hw-signer", "agent-keys", "agent-signer"]')])

# hw-signer: no TROPIC01 backend (a git dependency); the dependencies only it used go with it
tropic_only = ["tropic01", "serialport", "embedded-hal", "x25519-dalek", "dummy-pin", "rand_core"]
edit("hw-signer/Cargo.toml",
     [(r'^version = "0\.1\.0"$', f'version = "{version}"'),
      (r'^(description = .*)$', r'\1\n' + meta(["p256", "tpm", "secure-enclave", "erc-4337", "signer"],
                                               ["cryptography", "hardware-support"]).rstrip("\n")),
      (r'^tropic01 = \[.*\]\n', ''),
      # the hybrid experiment's sealing of a secret to the enclave: in no published copy
      (r'^seal = \["dep:zeroize"\]\n', ''),
      # and its ML-DSA-65 key in the enclave
      (r'^mldsa65 = \[\]\n', '')]
     + [(rf'^{re.escape(d)} = \{{.*\}}\n', '') for d in tropic_only])
open(f"{ws}/hw-signer/Cargo.toml", "a").write(source)

# agent-keys: mobile/owner-core under its published name; the deployments it embeds inside the crate
edit("agent-keys/Cargo.toml",
     [(r'^name = "owner-core"$', 'name = "agent-keys"'),
      (r'^version = "[^"]+"$', f'version = "{version}"'),
      (r'^description = .*$', 'description = "The core of agent-keys (an AI agent\'s key held in hardware, its limits '
                              'enforced on chain): Kernel v3.3 encodings, ERC-4337 hashing and the owner\'s mandate '
                              'review, shared by agent-signer and the owner apps"\n'
                              + meta(["erc-4337", "ai-agents", "p256", "account-abstraction", "kernel"],
                                     ["cryptography::cryptocurrencies"], tests=False).rstrip("\n")),
      (r'^publish = false\n', ''),
      (r'^hw-signer = \{ path = "\.\./\.\./signer/crates/hw-signer",',
       f'hw-signer = {{ path = "../hw-signer", version = "={version}",'),
      (r'^# A standalone package.*\n(#.*\n)*\[workspace\]\n?', '')])
open(f"{ws}/agent-keys/Cargo.toml", "a").write(source)
edit("agent-keys/src/facts.rs",
     [(rf'include_str!\("\.\./\.\./\.\./contracts/deployments/{i}\.json"\)', f'include_str!("../deployments/{i}.json")')
      for i in ids])
edit("agent-keys/build.rs",
     [(rf'"\.\./\.\./contracts/deployments/{i}\.json"', f'"deployments/{i}.json"') for i in ids])
# and the fixture: read by the development feature and by its test
edit("agent-keys/src/facts.rs",
     [(r'include_str!\("\.\./\.\./\.\./signer/crates/agent-signer/tests/fixtures/chain-code\.json"\)',
       'include_str!("../fixtures/chain-code.json")')], times=2)

# agent-signer: the two crates above by version; no TROPIC01 feature
edit("agent-signer/Cargo.toml",
     [(r'^version = "0\.1\.0"$', f'version = "{version}"'),
      (r'^(description = .*)$', r'\1\n' + meta(["ai-agents", "erc-4337", "p256", "tpm", "cli"],
                                               ["command-line-utilities", "cryptography::cryptocurrencies"],
                                               tests=False).rstrip("\n")),
      (r'^tropic01 = \["hw-signer/tropic01"\]\n', ''),
      # the hybrid experiment's feature and its signer, which is in no registry (experimental/hybrid)
      (r'^hybrid-experimental = \["dep:leansphincs-signer", "hw-signer/seal", "hw-signer/mldsa65"\]\n', ''),
      (r'^leansphincs-signer = \{ path = .*\n', ''),
      # the test build's resolver answer for the MCP fetch (#391): never in a published copy
      (r'^mcp-test-resolver = \[\]\n', ''),
      (r'^hw-signer = \{ path = "\.\./hw-signer",', f'hw-signer = {{ path = "../hw-signer", version = "={version}",'),
      (r'^owner-core = \{ path = "\.\./\.\./\.\./mobile/owner-core" \}$',
       f'owner-core = {{ package = "agent-keys", path = "../agent-keys", version = "={version}" }}')])
open(f"{ws}/agent-signer/Cargo.toml", "a").write(source)

# agent-signer's README is the crate's page on crates.io: its install lines name the version being
# published. The tree's README names the last one published when it was committed, and a reader who
# copied that line from the new version's page would install the old version.
p = f"{ws}/agent-signer/README.md"
s, n = re.subn(r"(cargo install agent-signer --version )\S+", rf"\g<1>{version}", open(p).read())
if n == 0:
    sys.exit("agent-signer/README.md: no `cargo install agent-signer --version` line to set")
open(p, "w").write(s)
print(f"copies assembled: {version}, from {rev}")
PY

# every install line of the published README names this version and no other
if grep -E "cargo install agent-signer --version" "$ws/agent-signer/README.md" | grep -qv -- "--version $VERSION "; then
  echo "agent-signer/README.md: an install line names another version than $VERSION" >&2
  exit 1
fi

cd "$ws"
if [ "$MODE" = "--publish" ]; then
  ${CARGO:-cargo} publish --workspace --allow-dirty "$@"
else
  ${CARGO:-cargo} publish --workspace --allow-dirty --dry-run "$@"
  # What the registry would give (#645, #657): the three packages unpacked, and the test build
  # made from them, each crate from its own package. `insecure-software-keys` turns on the core's
  # `test-chains`, which reads a file by its path. The packaging above builds the default
  # features alone, and a build in this workspace of copies would still find a file that left
  # its crate for a neighbour's folder; a build from the unpacked packages finds neither.
  ${CARGO:-cargo} package --workspace --allow-dirty --no-verify
  mkdir "$work/packages"
  for crate in hw-signer agent-keys agent-signer; do
    tar -xzf "target/package/$crate-$VERSION.crate" -C "$work/packages"
  done
  for crate in agent-keys agent-signer; do
    if [ -e "$work/packages/$crate-$VERSION/tests" ]; then
      echo "the package of $crate holds its tests/ folder, which does not build from it (#657)" >&2
      exit 1
    fi
  done
  (
    cd "$work/packages/agent-signer-$VERSION"
    CARGO_TARGET_DIR="$work/packages/target" ${CARGO:-cargo} check --features insecure-software-keys \
      --config "patch.crates-io.hw-signer.path=\"$work/packages/hw-signer-$VERSION\"" \
      --config "patch.crates-io.agent-keys.path=\"$work/packages/agent-keys-$VERSION\""
  )
fi
