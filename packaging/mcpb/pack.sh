#!/usr/bin/env bash
# Pack agent-keys' MCP bundle (packaging/mcpb/README.md) from a built binary:
#   packaging/mcpb/pack.sh <agent-signer binary> <version> [<out dir>]
# The binary is a macOS arm64 `distribution` build. The manifest is the template with the version
# and the binary's commit written in; it is validated and packed with the mcpb tool pinned by this
# folder's lock file. Prints the bundle's path and its SHA-256. Signs nothing and uploads nothing.
set -euo pipefail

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

if [ ! -d "$here/node_modules/@anthropic-ai/mcpb" ]; then
  (cd "$here" && npm ci --ignore-scripts --no-audit --no-fund)
fi
mcpb="$here/node_modules/.bin/mcpb"

stage=$(mktemp -d)
# the staging copy goes, file by file
trap 'rm -f "$stage/manifest.json" "$stage/server/agent-signer" "$stage/server/launcher.sh"; rmdir "$stage/server" "$stage" 2>/dev/null || true' EXIT
mkdir "$stage/server"
cp "$bin" "$stage/server/agent-signer"
chmod 0755 "$stage/server/agent-signer"
cp "$here/launcher.sh" "$stage/server/launcher.sh"
chmod 0644 "$stage/server/launcher.sh"
node -e '
  const fs = require("fs");
  const [template, manifest, version, commit] = process.argv.slice(1);
  const text = fs.readFileSync(template, "utf8").replaceAll("@VERSION@", version).replaceAll("@COMMIT@", commit);
  if (/@[A-Z]+@/.test(text)) throw new Error("a placeholder left in the manifest");
  fs.writeFileSync(manifest, JSON.stringify(JSON.parse(text), null, 2) + "\n");
' "$here/manifest.template.json" "$stage/manifest.json" "$version" "$commit"

"$mcpb" validate "$stage/manifest.json"
mkdir -p "$out"
bundle="$out/agent-keys-$version-darwin-arm64.mcpb"
"$mcpb" pack "$stage" "$bundle"
echo "bundle: $bundle"
echo "built from: $built"
echo "size: $(wc -c <"$bundle" | tr -d ' ') bytes"
echo "sha256: $(shasum -a 256 "$bundle" | cut -d' ' -f1)"
