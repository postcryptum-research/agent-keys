#!/usr/bin/env bash
# The cases of check.sh, on a copy of the entry and without a network: `gh` answers from a folder of releases, `curl`
# from a folder of files named by their URL. The workflow mcp-registry runs this on a pull request.
set -euo pipefail
export LC_ALL=C
root=$(cd "$(dirname "$0")/../.." && pwd)
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
export W=$T/web; mkdir -p "$T/bin" "$T/r/packaging/mcp-registry" "$T/r/signer/crates/agent-signer"
cat > "$T/bin/curl" <<'STUB'
#!/usr/bin/env bash
url=${!#}; cat "$W/$(tr / _ <<< "$url")" 2>/dev/null || { echo "curl: (22) 404: $url" >&2; exit 22; }
STUB
cat > "$T/bin/gh" <<'STUB'
#!/usr/bin/env bash
# the attestation of a file, here: a file that says "attests <the file's SHA-256>"; and held to the workflow, master and GitHub's runners
if [ "$1 $2" = "attestation verify" ]; then
  held="--repo postcryptum-research/agent-keys --signer-workflow postcryptum-research/agent-keys/.github/workflows/mcpb.yml --source-ref refs/heads/master --deny-self-hosted-runners"
  [ "$4" = --bundle ] && [ "${*:6}" = "$held" ] || { echo "the stub does not know: $*" >&2; exit 2; }
  [ "$(cat "$5")" = "attests $(shasum -a 256 < "$3" | cut -d' ' -f1)" ] || { echo "Error: verifying" >&2; exit 1; }
  exit 0
fi
[ "$1 $2 $4 $5" = "release view -R postcryptum-research/agent-keys" ] || { echo "the stub does not know: $*" >&2; exit 2; }
cat "$W/release-$3" 2>/dev/null || { echo "release not found" >&2; exit 1; }
STUB
chmod +x "$T/bin/curl" "$T/bin/gh"; export PATH="$T/bin:$PATH"
cp "$root/packaging/mcp-registry/check.sh" "$T/r/packaging/mcp-registry/"; cp "$root/signer/crates/agent-signer/README.md" "$T/r/signer/crates/agent-signer/"
E=$T/r/packaging/mcp-registry/server.json; V=9.9.9-pre.1; B=agent-keys-$V-darwin-arm64.mcpb
URL=https://github.com/postcryptum-research/agent-keys/releases/download/v$V
CRATE=https://crates.io/api/v1/crates/agent-signer/$V
served() { echo "${W:?}/$(tr / _ <<< "$1")"; }
serve() { cat > "$(served "$1")"; }
sum() { shasum -a 256 | cut -d' ' -f1; }
fresh() { rm -rf "${W:?}"; mkdir "$W"
  # the committed entry, brought to its crate alone: what a release starts from
  jq '.packages = .packages[:1]' "$root/packaging/mcp-registry/server.json" > "$E"
  echo '{"version": {"yanked": false}}' | serve "$CRATE"
  echo "mcp-name: io.github.postcryptum-research/agent-keys" | serve "$CRATE/readme"
  echo '{"isDraft": false, "isImmutable": true, "assets": [{"name": "'"$B"'"}, {"name": "'"$B"'.sigstore.json"}, {"name": "SHA256SUMS"}]}' > "$W/release-v$V"
  echo "the bundle" | serve "$URL/$B"; echo "$(echo "the bundle" | sum)  $B" | serve "$URL/SHA256SUMS"
  echo "attests $(echo "the bundle" | sum)" | serve "$URL/$B.sigstore.json"; }
# the bundle and its SHA256SUMS replaced together, as one who can write the release's files replaces them
replaced() { echo "another bundle" | serve "$URL/$B"; echo "$(echo "another bundle" | sum)  $B" | serve "$URL/SHA256SUMS"; }
set_() { jq "$1" "$E" > "$T/e" && mv "$T/e" "$E"; }
ok() { echo "  PASS $1"; }; bad() { echo "  FAIL $1"; cat "$T/out"; exit 1; }
accepts() { local c=$1; shift; if "$T/r/packaging/mcp-registry/check.sh" "$@" > "$T/out" 2>&1; then ok "$c"; else bad "$c (refused)"; fi; }
refuses() { local c=$1 why=$2; shift 2; if "$T/r/packaging/mcp-registry/check.sh" "$@" > "$T/out" 2>&1; then bad "$c (accepted)"; fi
  grep -qF -- "$why" "$T/out" && ok "$c" || bad "$c (wrong reason)"; }
# the entry of a release with a bundle, then changed by hand
changed() { fresh; "$T/r/packaging/mcp-registry/check.sh" $V > "$T/out" 2>&1 || bad "the entry to change"; set_ "$1"; }

fresh; accepts "an entry with the crate alone"
accepts "a release with a bundle" $V
[ "$(jq -c '[.version, .packages[0].version, .packages[1]]' "$E")" = '["'$V'","'$V'",{"registryType":"mcpb","identifier":"'$URL/$B'","version":"'$V'","fileSha256":"'"$(echo "the bundle" | sum)"'","transport":{"type":"stdio"}}]' ] \
  && ok "is written as the two packages, the hash from SHA256SUMS" || bad "the entry written"
accepts "the entry so written, by itself"
accepts "written a second time" $V; [ "$(jq '.packages | length' "$E")" = 2 ] && ok "has the bundle once" || bad "the packages"
changed '.packages[1].fileSha256 = "'"$(echo other | sum)"'"'; refuses "a hash that is not the asset's" "fileSha256 is not the asset's"
changed '.packages[1].identifier |= sub("arm64"; "x64")'; refuses "another file's URL" "the bundle's URL is not $URL/$B"
changed '.packages[1].identifier |= sub("postcryptum-research"; "someone")'; refuses "another repository's URL" "the bundle's URL is not $URL/$B"
changed '.packages[1].version = "9.9.9-pre.2"'; refuses "a bundle of another version" "a package's differ"
changed '.packages[0].version = "9.9.9-pre.2"'; refuses "a crate of another version" "a package's differ"
changed '.version = "9.9.9-pre.2"'; refuses "an entry of another version" "a package's differ"
changed '.packages[1].transport.type = "sse"'; refuses "a bundle with another transport" "transport is not stdio"
changed '.packages += [.packages[1]]'; refuses "a third package" 'the packages are "cargo mcpb mcpb"'
changed '.packages |= reverse'; refuses "the bundle first" 'the packages are "mcpb cargo"'
changed '.packages[0].registryType = "npm"'; refuses "another registry's package" 'the packages are "npm mcpb"'
fresh; echo "another bundle" | serve "$URL/$B"; refuses "a SHA256SUMS that is not the asset's" "fileSha256 is not the asset's" $V
# AK8-08: the hash holds, and the file is not the attested one
fresh; replaced; refuses "a bundle replaced with its SHA256SUMS" "the attestation does not hold" $V
changed .; replaced; set_ '.packages[1].fileSha256 = "'"$(echo "another bundle" | sum)"'"'; refuses "the same, in an entry that names the new hash" "the attestation does not hold"
fresh; rm "$(served "$URL/$B.sigstore.json")"; refuses "a bundle without an attestation" "has no attestation for its bundle" $V
fresh; echo "attests nothing" | serve "$URL/$B.sigstore.json"; refuses "an attestation of another file" "the attestation does not hold" $V
fresh; jq '.isImmutable = false' "$W/release-v$V" > "$T/e" && mv "$T/e" "$W/release-v$V"; refuses "a bundle on a release that is not immutable" "is not immutable" $V
fresh; echo "$(echo "the bundle" | sum)  other.mcpb" | serve "$URL/SHA256SUMS"; refuses "a SHA256SUMS that names another file" "does not name $B" $V
fresh; rm "$(served "$URL/SHA256SUMS")"; refuses "a release without SHA256SUMS" "404: $URL/SHA256SUMS" $V
fresh; rm "$(served "$URL/$B")"; refuses "a bundle GitHub does not serve" "does not serve $URL/$B" $V
changed .; echo '{"isDraft": false, "isImmutable": false, "assets": []}' > "$W/release-v$V"; accepts "a release without a bundle, immutable or not" $V
[ "$(jq '.packages | length' "$E")" = 1 ] && grep -q "has no bundle" "$T/out" && ok "is listed with the crate alone, and said so" || bad "the packages"
fresh; rm "${W:?}/release-v$V"; refuses "a release that does not exist" "no release v$V is published" $V
fresh; echo '{"isDraft": true, "assets": []}' > "$W/release-v$V"; refuses "a release still a draft" "still a draft" $V
fresh; rm "$(served "$CRATE")"; refuses "a crate crates.io does not serve" "crates.io does not serve" $V
fresh; echo '{"version": {"yanked": true}}' | serve "$CRATE"; refuses "a yanked crate" "is yanked" $V
fresh; echo "no name" | serve "$CRATE/readme"; refuses "a published README without the name" "does not show" $V
fresh; refuses "what is not a version" "is not a version" latest
echo "mcp-registry: ALL PASS"
