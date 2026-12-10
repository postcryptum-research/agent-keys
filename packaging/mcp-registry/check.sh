#!/usr/bin/env bash
# The MCP Registry entry (server.json, beside this file) against what the
# registry asks of it and against the crate it names.
#
#   packaging/mcp-registry/check.sh             the file and the crate's README, in the repository
#   packaging/mcp-registry/check.sh 0.1.0-pre.3 also: write that version into server.json, and ask
#                                               crates.io whether it serves that version of the
#                                               crate with the entry's name in its README, which is
#                                               how the registry checks who owns the crate
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
entry="$here/server.json"
readme="$root/signer/crates/agent-signer/README.md"
fail() { echo "mcp-registry: $*" >&2; exit 1; }

name="$(jq -r .name "$entry")"
[ "$name" = "io.github.postcryptum-research/agent-keys" ] || fail "the entry's name is $name"
description="$(jq -r .description "$entry")"
[ "${#description}" -le 100 ] || fail "the description has ${#description} characters; the registry takes 100"
[ "$(jq -r '.packages | length' "$entry")" = 1 ] || fail "one package is expected"
[ "$(jq -r '.packages[0].registryType' "$entry")" = cargo ] || fail "the package is not a cargo one"
crate="$(jq -r '.packages[0].identifier' "$entry")"
[ "$crate" = agent-signer ] || fail "the package is $crate, not agent-signer"
[ "$(jq -r '.packages[0].transport.type' "$entry")" = stdio ] || fail "the transport is not stdio"
[ "$(jq -r '.packages[0].packageArguments[0].value' "$entry")" = mcp ] || fail "the first argument is not the mcp command"

# crates.io drops HTML comments when it renders a README, so the name has to
# be visible text: a line with the token, outside any comment.
marker="mcp-name: $name"
grep -F -- "$marker" "$readme" | grep -v -F -- '<!--' > /dev/null || fail "the crate's README does not show \"$marker\""

if [ $# -ge 1 ]; then
  version="$1"
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || fail "\"$version\" is not a version"
  tmp="$(mktemp)"
  jq --arg v "$version" '.version = $v | .packages[0].version = $v' "$entry" > "$tmp" && mv "$tmp" "$entry"
  api="https://crates.io/api/v1/crates/$crate/$version"
  yanked="$(curl --fail --silent --show-error --location --max-time 30 -A "agent-keys-mcp-registry-check" "$api" | jq -r '.version.yanked')" \
    || fail "crates.io does not serve $crate $version"
  [ "$yanked" = false ] || fail "$crate $version is yanked on crates.io"
  curl --fail --silent --show-error --location --max-time 30 -A "agent-keys-mcp-registry-check" "$api/readme" | grep -F -- "$marker" > /dev/null \
    || fail "the README of $crate $version on crates.io does not show \"$marker\": the registry would refuse the entry"
fi
[ "$(jq -r .version "$entry")" = "$(jq -r '.packages[0].version' "$entry")" ] || fail "the entry's version and the package's differ"
echo "mcp-registry: $name, $crate $(jq -r .version "$entry"): ok"
