#!/bin/sh
# Makes the SLH-DSA vectors of the tests again: every key and every signature the tests ask for, signed by
# script/slhdsa-sign.mjs (the noble library). Run it after a change that alters what the tests sign. A plain
# `forge test` only reads the files; it fails with "no SLH-DSA vector" when one is missing. The library is
# installed under script/.noble, a folder the repository ignores; its version is pinned here. The tests sign
# other hashes under Arc's rules (another chain id), so Arc Foundry's forge makes those too (ARC_FORGE, or
# `arc-forge`); without it the script stops, rather than leave script/slhdsa-arc-forge.sh without its files.
set -eu
cd "$(dirname "$0")/.."
ARC_FORGE="${ARC_FORGE:-arc-forge}"
command -v "$ARC_FORGE" >/dev/null || { echo "no Arc Foundry: install a release of circlefin/arc-foundry and set ARC_FORGE" >&2; exit 1; }
if [ ! -d script/.noble/node_modules/@noble/post-quantum ]; then
  npm install --prefix script/.noble --no-save --silent @noble/post-quantum@0.5.2
fi
rm -rf test/vectors/slhdsa
mkdir -p test/vectors/slhdsa
SLHDSA_SIGN=true FOUNDRY_PROFILE=vectors forge test --match-contract SlhDsa
SLHDSA_SIGN=true FOUNDRY_PROFILE=vectors "$ARC_FORGE" test --network arc --match-contract SlhDsa
echo "vectors: $(find test/vectors/slhdsa -name '*.sig' | wc -l | tr -d ' ') signatures, $(find test/vectors/slhdsa -name '*.pub' | wc -l | tr -d ' ') keys"
