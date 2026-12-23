#!/usr/bin/env bash
# The MCP Registry entry (server.json, beside this file) against what the
# registry asks of it, against the crate it names and against the release's MCP bundle.
#
#   packaging/mcp-registry/check.sh             the file and the crate's README, in the repository;
#                                               and the bundle, downloaded, if the file names one
#   packaging/mcp-registry/check.sh 0.1.0-pre.3 also: write that version into server.json, with the
#                                               bundle if that release has one, its hash from the
#                                               release's SHA256SUMS; and ask crates.io whether it
#                                               serves that version of the crate with the entry's
#                                               name in its README, which is how the registry checks
#                                               who owns the crate
#
# The packages are the crate and, from the first release that has one, the bundle (registryType
# "mcpb"). Of a bundle the registry asks for the URL of a GitHub release asset, whole, with "mcp" in
# it, and for fileSha256; it asks GitHub whether the URL answers and leaves the hash to the clients,
# which must check it before they run the file. So the hash is checked here, on the asset itself. [V
# the registry's validator, internal/validators/registries/mcpb.go at
# 35c6e054e6f3c27e13202f869fb4f3dad1e3cd29; docs/modelcontextprotocol-io/package-types.mdx at
# 04623ed9250f633a9bf80f60e8ad2b6a46d049d6; the schema server.json names, 2025-12-11; all read
# 2026-12-22 UTC]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
entry="$here/server.json"
readme="$root/signer/crates/agent-signer/README.md"
repo=postcryptum-research/agent-keys
fail() { echo "mcp-registry: $*" >&2; exit 1; }
fetch() { curl --fail --silent --show-error --location --max-time 120 -A "agent-keys-mcp-registry-check" "$1"; }
bundle() { echo "agent-keys-$1-darwin-arm64.mcpb"; }
download() { echo "https://github.com/$repo/releases/download/v$1/$2"; }

name="$(jq -r .name "$entry")"
[ "$name" = "io.github.postcryptum-research/agent-keys" ] || fail "the entry's name is $name"
description="$(jq -r .description "$entry")"
[ "${#description}" -le 100 ] || fail "the description has ${#description} characters; the registry takes 100"
types="$(jq -r '[.packages[].registryType] | join(" ")' "$entry")"
[ "$types" = cargo ] || [ "$types" = "cargo mcpb" ] || fail "the packages are \"$types\", not cargo, alone or followed by mcpb"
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
  # The release says whether it has a bundle; the ones up to 0.1.0-pre.4 have none. A draft is no release yet.
  release="$(gh release view "v$version" -R "$repo" --json isDraft,assets)" || fail "no release v$version is published"
  [ "$(jq -r .isDraft <<< "$release")" = false ] || fail "the release v$version is still a draft"
  hash=""
  if jq -e '.assets[] | select(.name | endswith(".mcpb"))' <<< "$release" > /dev/null; then
    hash="$(fetch "$(download "$version" SHA256SUMS)" | awk -v f="$(bundle "$version")" '$2 == f { print $1 }')"
    [ -n "$hash" ] || fail "the SHA256SUMS of v$version does not name $(bundle "$version")"
  else
    echo "mcp-registry: the release v$version has no bundle: the entry names the crate alone"
  fi
  tmp="$(mktemp)"
  jq --arg v "$version" --arg url "$(download "$version" "$(bundle "$version")")" --arg hash "$hash" '
    .version = $v | .packages[0].version = $v | .packages = .packages[:1]
    | if $hash == "" then . else .packages += [{registryType: "mcpb", identifier: $url, version: $v, fileSha256: $hash, transport: {type: "stdio"}}] end
  ' "$entry" > "$tmp" && mv "$tmp" "$entry"
  api="https://crates.io/api/v1/crates/$crate/$version"
  yanked="$(curl --fail --silent --show-error --location --max-time 30 -A "agent-keys-mcp-registry-check" "$api" | jq -r '.version.yanked')" \
    || fail "crates.io does not serve $crate $version"
  [ "$yanked" = false ] || fail "$crate $version is yanked on crates.io"
  curl --fail --silent --show-error --location --max-time 30 -A "agent-keys-mcp-registry-check" "$api/readme" | grep -F -- "$marker" > /dev/null \
    || fail "the README of $crate $version on crates.io does not show \"$marker\": the registry would refuse the entry"
fi
listed="$(jq -r .version "$entry")"
[ "$(jq -r '[.packages[].version] | unique | join(" ")' "$entry")" = "$listed" ] || fail "the entry's version and a package's differ"
if [ "$(jq '.packages | length' "$entry")" = 2 ]; then
  url="$(download "$listed" "$(bundle "$listed")")"
  [ "$(jq -r '.packages[1].identifier' "$entry")" = "$url" ] || fail "the bundle's URL is not $url"
  [ "$(jq -r '.packages[1].transport.type' "$entry")" = stdio ] || fail "the bundle's transport is not stdio"
  asset="$(fetch "$url" | shasum -a 256 | cut -d' ' -f1)" || fail "GitHub does not serve $url"
  [ "$(jq -r '.packages[1].fileSha256' "$entry")" = "$asset" ] || fail "the bundle's fileSha256 is not the asset's, $asset"
  crate="$crate and its bundle,"
fi
echo "mcp-registry: $name, $crate $listed: ok"
