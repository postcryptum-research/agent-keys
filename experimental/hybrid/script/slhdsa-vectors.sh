#!/bin/sh
# Makes the SLH-DSA vectors of the tests again: every key and every signature the tests ask for, signed by
# script/slhdsa-sign.mjs (the noble library). Run it after a change that alters what the tests sign. A plain
# `forge test` only reads the files; it fails with "no SLH-DSA vector" when one is missing. The library is
# installed under script/.noble, a folder the repository ignores; its version is pinned here.
set -eu
cd "$(dirname "$0")/.."
if [ ! -d script/.noble/node_modules/@noble/post-quantum ]; then
  npm install --prefix script/.noble --no-save --silent @noble/post-quantum@0.5.2
fi
rm -rf test/vectors/slhdsa
mkdir -p test/vectors/slhdsa
SLHDSA_SIGN=true FOUNDRY_PROFILE=vectors forge test --match-contract SlhDsa
echo "vectors: $(find test/vectors/slhdsa -name '*.sig' | wc -l | tr -d ' ') signatures, $(find test/vectors/slhdsa -name '*.pub' | wc -l | tr -d ' ') keys"
