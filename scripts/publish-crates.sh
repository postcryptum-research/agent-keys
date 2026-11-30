#!/usr/bin/env bash
# The crates.io copies of hw-signer, agent-keys (mobile/owner-core) and
# agent-signer, packaged together from the committed tree (docs/RELEASES.md).
#
#   scripts/publish-crates.sh             check: package and build all three, upload nothing
#   scripts/publish-crates.sh --publish   upload (after `cargo login`; the owner's step)
#   VERSION=0.1.0-pre.2 scripts/publish-crates.sh
#   CARGO="cargo +1.95.0" scripts/publish-crates.sh   a pinned toolchain (Cargo 1.90 or newer)
#   scripts/publish-crates.sh --publish --exclude hw-signer   further arguments go to cargo publish
#     (after an upload that stopped partway: skip what is already published)
#
# What the copies change, and why:
# - one version for the three, the release's;
# - hw-signer: no TROPIC01 backend, whose library comes from git, which
#   crates.io refuses (it stays a build from source);
# - agent-keys is mobile/owner-core under its published name, with the two
#   deployment files it embeds copied into the crate;
# - path dependencies carry that version; each manifest records the commit.
set -euo pipefail
VERSION="${VERSION:-0.1.0-pre.1}"
MODE="${1:-}"
[ $# -gt 0 ] && shift
root="$(git rev-parse --show-toplevel)"
rev="$(git -C "$root" rev-parse HEAD)"
if [ -n "$(git -C "$root" status --porcelain -- signer mobile/owner-core contracts/deployments packaging/crates)" ]; then
  echo "uncommitted changes under signer/, mobile/owner-core, contracts/deployments or packaging/crates: commit them first" >&2
  exit 1
fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
git -C "$root" archive HEAD signer mobile/owner-core packaging/crates \
  contracts/deployments/84532.json contracts/deployments/11155111.json | tar -x -C "$work"
ws="$work/publish"
mkdir -p "$ws"
mv "$work/signer/crates/hw-signer" "$work/signer/crates/agent-signer" "$ws/"
mv "$work/mobile/owner-core" "$ws/agent-keys"
mkdir -p "$ws/agent-keys/deployments"
cp "$work/contracts/deployments/84532.json" "$work/contracts/deployments/11155111.json" "$ws/agent-keys/deployments/"
cp "$work/packaging/crates/agent-keys/README.md" "$ws/agent-keys/README.md"
cp "$work/signer/Cargo.toml" "$work/signer/Cargo.lock" "$work/signer/clippy.toml" "$ws/"

python3 - "$ws" "$VERSION" "$rev" <<'PY'
import re, sys
ws, version, rev = sys.argv[1:]

def edit(path, pairs):
    p = f"{ws}/{path}"
    s = open(p).read()
    for old, new in pairs:
        n = len(re.findall(old, s, flags=re.M))
        if n != 1:
            sys.exit(f"{path}: expected one match of {old!r}, found {n}")
        s = re.sub(old, new, s, flags=re.M)
    open(p, "w").write(s)

def meta(keywords, categories):
    kw = ", ".join(f'"{k}"' for k in keywords)
    cat = ", ".join(f'"{c}"' for c in categories)
    return f'readme = "README.md"\nkeywords = [{kw}]\ncategories = [{cat}]\n'

source = f'\n[package.metadata.source]\ncommit = "{rev}"\n'

# the workspace: the three crates
edit("Cargo.toml", [(r'^members = \[.*\]$', 'members = ["hw-signer", "agent-keys", "agent-signer"]')])

# hw-signer: no TROPIC01 backend (a git dependency); the dependencies only it used go with it
tropic_only = ["tropic01", "serialport", "embedded-hal", "x25519-dalek", "dummy-pin", "rand_core"]
edit("hw-signer/Cargo.toml",
     [(r'^version = "0\.1\.0"$', f'version = "{version}"'),
      (r'^(description = .*)$', r'\1\n' + meta(["p256", "tpm", "secure-enclave", "erc-4337", "signer"],
                                               ["cryptography", "hardware-support"]).rstrip("\n")),
      (r'^tropic01 = \[.*\]\n', '')]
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
                                     ["cryptography::cryptocurrencies"]).rstrip("\n")),
      (r'^publish = false\n', ''),
      (r'^hw-signer = \{ path = "\.\./\.\./signer/crates/hw-signer",',
       f'hw-signer = {{ path = "../hw-signer", version = "={version}",'),
      (r'^# A standalone package.*\n(#.*\n)*\[workspace\]\n?', '')])
open(f"{ws}/agent-keys/Cargo.toml", "a").write(source)
edit("agent-keys/src/facts.rs",
     [(r'include_str!\("\.\./\.\./\.\./contracts/deployments/84532\.json"\)', 'include_str!("../deployments/84532.json")'),
      (r'include_str!\("\.\./\.\./\.\./contracts/deployments/11155111\.json"\)', 'include_str!("../deployments/11155111.json")')])
edit("agent-keys/build.rs",
     [(r'"\.\./\.\./contracts/deployments/84532\.json"', '"deployments/84532.json"'),
      (r'"\.\./\.\./contracts/deployments/11155111\.json"', '"deployments/11155111.json"')])

# agent-signer: the two crates above by version; no TROPIC01 feature
edit("agent-signer/Cargo.toml",
     [(r'^version = "0\.1\.0"$', f'version = "{version}"'),
      (r'^(description = .*)$', r'\1\n' + meta(["ai-agents", "erc-4337", "p256", "tpm", "cli"],
                                               ["command-line-utilities", "cryptography::cryptocurrencies"]).rstrip("\n")),
      (r'^tropic01 = \["hw-signer/tropic01"\]\n', ''),
      (r'^hw-signer = \{ path = "\.\./hw-signer",', f'hw-signer = {{ path = "../hw-signer", version = "={version}",'),
      (r'^owner-core = \{ path = "\.\./\.\./\.\./mobile/owner-core" \}$',
       f'owner-core = {{ package = "agent-keys", path = "../agent-keys", version = "={version}" }}')])
open(f"{ws}/agent-signer/Cargo.toml", "a").write(source)
print(f"copies assembled: {version}, from {rev}")
PY

cd "$ws"
if [ "$MODE" = "--publish" ]; then
  ${CARGO:-cargo} publish --workspace --allow-dirty "$@"
else
  ${CARGO:-cargo} publish --workspace --allow-dirty --dry-run "$@"
fi
