#!/bin/sh
# Makes the P-384 vectors of the tests again: every key and every signature the tests ask for, signed by
# script/p384-sign.py (Python's `cryptography`, OpenSSL underneath). Run it after a change that alters what
# the tests sign. A plain `forge test` only reads the files; it fails with "no P-384 vector" when one is
# missing.
set -eu
cd "$(dirname "$0")/.."
rm -rf test/vectors/p384
mkdir -p test/vectors/p384
P384_SIGN=true FOUNDRY_PROFILE=vectors forge test --match-contract P384
echo "vectors: $(find test/vectors/p384 -name '*.sig' | wc -l | tr -d ' ') signatures, $(find test/vectors/p384 -name '*.pub' | wc -l | tr -d ' ') keys"
