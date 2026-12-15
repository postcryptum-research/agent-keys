#!/bin/sh
# Asks Arc's own post-quantum precompile about every SLH-DSA vector the tests use: each signature must
# verify for its key and digest, and the same signature with one bit changed must not. The tests stand the
# precompile in (the test framework has none); this is where the real one answers for the same files.
# Read-only: `eth_call`, nothing sent. ARC_RPC names the endpoint (Arc testnet's public one by default).
#
#     script/slhdsa-arc.sh
set -eu
cd "$(dirname "$0")/.."
RPC="${ARC_RPC:-https://rpc.testnet.arc.io}"
P=0x1800000000000000000000000000000000000004
F="verifySlhDsaSha2128s(bytes,bytes,bytes)(bool)"
checked=0
for sig_file in test/vectors/slhdsa/*/*.sig; do
  name=$(basename "$(dirname "$sig_file")")
  digest=0x$(basename "$sig_file" .sig)
  key=$(tr -d '\n' < "test/vectors/slhdsa/$name.pub")
  sig=$(tr -d '\n' < "$sig_file")
  # one bit of the signature's 101st byte changed: 2 hex digits of prefix, 200 of the first 100 bytes
  flipped=$(printf '%s' "$sig" | awk '{ h = substr($0, 203, 1); d = index("0123456789abcdef", h) - 1;
    printf "%s%s%s", substr($0, 1, 202), substr("1032547698badcfe", d + 1, 1), substr($0, 204) }')
  yes=$(cast call "$P" "$F" "$key" "$digest" "$sig" --rpc-url "$RPC")
  no=$(cast call "$P" "$F" "$key" "$digest" "$flipped" --rpc-url "$RPC")
  echo "$name $digest: as signed $yes, one bit changed $no"
  [ "$yes" = true ] && [ "$no" = false ] || { echo "Arc's precompile does not agree with the vector above" >&2; exit 1; }
  checked=$((checked + 1))
done
[ "$checked" -gt 0 ] || { echo "no vectors: run script/slhdsa-vectors.sh first" >&2; exit 1; }
echo "$checked signatures: each verified by Arc's precompile as signed, and refused with one bit changed ($RPC)"
