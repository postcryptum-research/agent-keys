#!/usr/bin/env bash
# Pack agent-keys' MCP bundle (packaging/mcpb/README.md) from a built binary:
#   packaging/mcpb/pack.sh <agent-signer binary> <version> [<out dir>]
# The binary is a macOS arm64 `distribution` build. The manifest is the template with the version
# and the binary's commit written in; it is validated and packed with the mcpb tool pinned by this
# folder's lock file. Beside it go signer/LICENSE, signer/NOTICE, owner-core's NOTICE under the name
# NOTICE-owner-core, and THIRD-PARTY-LICENSES.txt, made
# by cargo-about (the version below) from this checkout, which must be the binary's commit with
# nothing uncommitted, this folder's files included: pack-test.sh has the cases. Prints
# the bundle's path and its SHA-256. Signs nothing and uploads nothing.
set -euo pipefail

# pinned: mcpb.yml fetches the same release
about_version=0.9.3

here=$(cd "$(dirname "$0")" && pwd)
die() { echo "pack.sh: $*" >&2; exit 1; }

[ $# -ge 2 ] && [ $# -le 3 ] || die "usage: pack.sh <agent-signer binary> <version> [<out dir>]"
bin=$1
version=$2
out=${3:-.}
[ -f "$bin" ] && [ -x "$bin" ] || die "$bin: not an executable file"
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || die "$version: not a version (x.y.z or x.y.z-pre)"

# macOS arm64 only: a bundle's manifest can name the OS and not the CPU
kind=$(file -b "$bin")
[[ $kind == "Mach-O 64-bit executable arm64"* ]] || die "$bin: not a macOS arm64 executable: $kind"

# the binary says what it is: agent-signer <version> (commit <40 hex digits>)
built=$("$bin" --version)
commit=$(sed -n 's/^agent-signer [^ ]* (commit \([0-9a-f]\{40\}\))$/\1/p' <<<"$built")
[ -n "$commit" ] || die "the binary must name the commit it was built from, with nothing uncommitted; it says: $built"
base=$(cut -d' ' -f2 <<<"$built")
[ "$version" = "$base" ] || [[ $version == "$base"-* ]] || die "$version is not the binary's version $base or a pre-release of it"

# The bundle is made of this checkout as well as of the binary: the third-party licences from its lock
# file and manifests, and the launcher, the manifest and the licence settings from this folder. All of it
# is the binary's commit, the one the manifest names, with nothing uncommitted (AK8-15)
top=$(git -C "$here" rev-parse --show-toplevel)
inputs=(signer mobile/owner-core packaging/mcpb)
clean() {
  [ "$(git -C "$top" rev-parse HEAD)" = "$commit" ] && [ -z "$(git -C "$top" status --porcelain --untracked-files=no -- "${inputs[@]}")" ] \
    || die "this checkout must be the binary's commit $commit, with nothing uncommitted under ${inputs[*]}$1"
}
clean ""
[ "$(cargo about --version 2>/dev/null)" = "cargo-about $about_version" ] \
  || die "cargo-about $about_version is needed: cargo install --locked --features cli cargo-about@$about_version"

if [ ! -d "$here/node_modules/@anthropic-ai/mcpb" ]; then
  (cd "$here" && npm ci --ignore-scripts --no-audit --no-fund)
fi
mcpb="$here/node_modules/.bin/mcpb"

stage=$(mktemp -d)
# the staging copy goes, file by file
trap 'rm -f "$stage/manifest.json" "$stage/server/agent-signer" "$stage/server/launcher.sh" "$stage/LICENSE" "$stage/NOTICE" "$stage/NOTICE-owner-core" "$stage/THIRD-PARTY-LICENSES.txt"; rmdir "$stage/server" "$stage" 2>/dev/null || true' EXIT
mkdir "$stage/server"
cp "$bin" "$stage/server/agent-signer"
chmod 0755 "$stage/server/agent-signer"
cp "$here/launcher.sh" "$stage/server/launcher.sh"
chmod 0644 "$stage/server/launcher.sh"
# Apache-2.0 4(a) and 4(d): the licence and the NOTICE go with every copy. The binary holds owner-core
# as well, whose NOTICE is its own file (#597); its LICENSE is the signer's, byte for byte
cp "$top/signer/LICENSE" "$top/signer/NOTICE" "$stage/"
cp "$top/mobile/owner-core/NOTICE" "$stage/NOTICE-owner-core"
chmod 0644 "$stage/LICENSE" "$stage/NOTICE" "$stage/NOTICE-owner-core"
# the crates of the binary's build, each with its licence; a licence about.toml does not accept fails
# here, and so does anything cargo-about warns of (a clarification whose file has changed)
if ! warned=$(cargo about generate --locked --fail -m "$top/signer/crates/agent-signer/Cargo.toml" \
    --features "agent-signer/distribution agent-signer/secure-enclave agent-signer/yubikey" \
    -c "$here/about.toml" -o "$stage/THIRD-PARTY-LICENSES.txt" "$here/about.hbs" 2>&1) || [ -n "$warned" ]; then
  echo "$warned" >&2
  die "cargo-about did not list the binary's crates cleanly"
fi
chmod 0644 "$stage/THIRD-PARTY-LICENSES.txt"
node -e '
  const fs = require("fs");
  const [template, manifest, version, commit] = process.argv.slice(1);
  const text = fs.readFileSync(template, "utf8").replaceAll("@VERSION@", version).replaceAll("@COMMIT@", commit);
  if (/@[A-Z]+@/.test(text)) throw new Error("a placeholder left in the manifest");
  fs.writeFileSync(manifest, JSON.stringify(JSON.parse(text), null, 2) + "\n");
' "$here/manifest.template.json" "$stage/manifest.json" "$version" "$commit"

# and again, now that cargo-about and npm have run here: nothing that goes in changed under them
clean ": a file changed while the bundle was made"
"$mcpb" validate "$stage/manifest.json"
mkdir -p "$out"
bundle="$out/agent-keys-$version-darwin-arm64.mcpb"
"$mcpb" pack "$stage" "$bundle"
echo "bundle: $bundle"
echo "built from: $built"
echo "third-party licences: $(wc -c <"$stage/THIRD-PARTY-LICENSES.txt" | tr -d ' ') bytes"
echo "size: $(wc -c <"$bundle" | tr -d ' ') bytes"
echo "sha256: $(shasum -a 256 "$bundle" | cut -d' ' -f1)"
