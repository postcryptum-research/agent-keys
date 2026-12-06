#!/bin/sh
# Signs one 32-byte digest with one of the test's ML-DSA-65 keys, as a standard signer does: pure ML-DSA
# (FIPS 204), empty context, the 32 bytes as the message. The tests call it only when they are run to make
# their vectors (script/mldsa65-vectors.sh); a plain `forge test` reads the files it left.
#
#   mldsa65-sign.sh <key name> [<digest, 64 hex digits, with or without 0x>]
#
# Writes, under test/vectors/mldsa65 or the folder MLDSA_VECTORS names, <key name>.pub (the 1952-byte public key, hex) and, given a digest,
# test/vectors/mldsa65/<key name>/<digest>.sig (the 3309-byte signature, hex), and prints what it wrote.
# The keys are test keys: each is made from the SHA-256 of a label that is in this file, so anybody can
# make them again. The signature is the deterministic variant, so that the files come out the same.
# Needs OpenSSL 3.5 or later (ML-DSA): OPENSSL names the binary, `openssl` by default.
set -eu
name=$1
digest=$(printf '%s' "${2:-}" | sed 's/^0x//')
[ -z "$digest" ] || [ "${#digest}" = 64 ] || { echo "a digest is 64 hex digits" >&2; exit 1; }
case "$name" in *[!a-z0-9-]*|"") echo "a key name is lower-case letters, digits and hyphens" >&2; exit 1;; esac
ossl=${OPENSSL:-openssl}
"$ossl" list -signature-algorithms 2>/dev/null | grep -q "ML-DSA-65" || { echo "$ossl has no ML-DSA-65: OpenSSL 3.5 or later is needed" >&2; exit 1; }
dir=$(cd "$(dirname "$0")/.." && pwd)/${MLDSA_VECTORS:-test/vectors/mldsa65}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
seed=$(printf 'agent-keys hybrid test, ML-DSA-65 key: %s' "$name" | "$ossl" dgst -sha256 -r | cut -d' ' -f1)
"$ossl" genpkey -algorithm ML-DSA-65 -pkeyopt "hexseed:$seed" -out "$tmp/key.pem" 2>/dev/null
mkdir -p "$dir/$name"
# The public key is the last 1952 bytes of its DER form
"$ossl" pkey -in "$tmp/key.pem" -pubout -outform DER 2>/dev/null | tail -c 1952 | xxd -p -c 100000 | tr -d '\n' > "$tmp/pub.hex"
[ "$(wc -c < "$tmp/pub.hex" | tr -d ' ')" = 3904 ] || { echo "unexpected public key length" >&2; exit 1; }
# Each file is written beside its place and moved there, so a test never reads half of one
printf '0x%s\n' "$(cat "$tmp/pub.hex")" > "$dir/.$name.pub.$$"
mv -f "$dir/.$name.pub.$$" "$dir/$name.pub"
[ -n "$digest" ] || { printf '0x%s' "$(cat "$tmp/pub.hex")"; exit 0; }
printf '%s' "$digest" | xxd -r -p > "$tmp/digest.bin"
"$ossl" pkeyutl -sign -inkey "$tmp/key.pem" -rawin -in "$tmp/digest.bin" -pkeyopt deterministic:1 -out "$tmp/sig.bin" 2>/dev/null
sig=$(xxd -p -c 100000 "$tmp/sig.bin" | tr -d '\n')
[ "${#sig}" = 6618 ] || { echo "unexpected signature length" >&2; exit 1; }
printf '0x%s\n' "$sig" > "$dir/$name/.$digest.sig.$$"
mv -f "$dir/$name/.$digest.sig.$$" "$dir/$name/$digest.sig"
printf '0x%s' "$sig"
