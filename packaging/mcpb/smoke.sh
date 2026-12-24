#!/usr/bin/env bash
# Start agent-keys' MCP bundle as a client starts it (packaging/mcpb/README.md):
#   packaging/mcpb/smoke.sh <bundle.mcpb>
# Unpacks it, takes the execute bit off every file as Claude Desktop has been seen to do (mcpb
# issue #294), and starts the server through the launcher with the command the mcpb library builds
# from the manifest: initialize and tools/list against a dummy config and env file, with an empty
# HOME and no key. No key is opened: the server reads the two files at its start, and neither
# message reaches a chain or a key (src/mcp.rs). A second start sets the max_wei field and sees a
# call above it refused before anything else. Before that: the bundle holds the seven files and no
# other, its LICENSE and NOTICE are signer/'s, its NOTICE-owner-core is owner-core's NOTICE, and its
# THIRD-PARTY-LICENSES.txt is not empty.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
die() { echo "smoke.sh: $*" >&2; exit 1; }

[ $# -eq 1 ] && [ -f "$1" ] || die "usage: smoke.sh <bundle.mcpb>"
if [ ! -d "$here/node_modules/@anthropic-ai/mcpb" ]; then
  (cd "$here" && npm ci --ignore-scripts --no-audit --no-fund)
fi

work=$(mktemp -d)
ext=$work/ext
files=(manifest.json server/agent-signer server/launcher.sh LICENSE NOTICE NOTICE-owner-core THIRD-PARTY-LICENSES.txt)
trap 'for f in "${files[@]}"; do rm -f "$ext/$f"; done; rm -f "$work/agent.json" "$work/agent.env"; rmdir "$ext/server" "$ext" "$work/home" "$work" 2>/dev/null || true' EXIT

"$here/node_modules/.bin/mcpb" unpack "$1" "$ext"
unpacked=$(cd "$ext" && find . -type f | sed 's|^\./||' | sort | tr '\n' ' ')
[ "$unpacked" = "$(printf '%s\n' "${files[@]}" | sort | tr '\n' ' ')" ] || die "the bundle holds $unpacked, not ${files[*]}"
for f in LICENSE NOTICE; do
  cmp -s "$ext/$f" "$here/../../signer/$f" || die "the bundle's $f is not signer/$f"
done
cmp -s "$ext/NOTICE-owner-core" "$here/../../mobile/owner-core/NOTICE" || die "the bundle's NOTICE-owner-core is not mobile/owner-core/NOTICE"
[ -s "$ext/THIRD-PARTY-LICENSES.txt" ] || die "the bundle's THIRD-PARTY-LICENSES.txt is empty"
for f in "${files[@]}"; do chmod 0600 "$ext/$f"; done

# a config whose keys are a Secure Enclave label that does not exist, and endpoints nothing serves
cat >"$work/agent.json" <<'EOF'
{
  "deployments": "./deployments-not-read.json",
  "owner": { "secure-enclave": "mcpb-smoke-never-created" },
  "agent": { "secure-enclave": "mcpb-smoke-never-created" },
  "permissionId": "0x00000001",
  "policy": { "allow": [], "maxValuePerOp": "0", "budget": "0", "validUntil": 0 }
}
EOF
printf 'RPC_URL=http://127.0.0.1:9\nBUNDLER_URL=http://127.0.0.1:9\n' >"$work/agent.env"
mkdir "$work/home"

node "$here/client.mjs" "$ext" "$work/agent.json" "$work/agent.env" "$work/home"
node "$here/client.mjs" "$ext" "$work/agent.json" "$work/agent.env" "$work/home" 500

mode=$(stat -f %Lp "$ext/server/agent-signer")
[ "$mode" = 700 ] || die "the binary is at mode $mode after the launcher, not 700"
echo "the binary's mode after the launcher: $mode"
[ -z "$(ls -A "$work/home")" ] || die "the server wrote to its HOME: $(ls -A "$work/home")"
echo "HOME stayed empty"
