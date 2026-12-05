#!/bin/sh
# Makes the ML-DSA-65 vectors of the tests again: every key and every signature the tests ask for, signed by
# OpenSSL (3.5 or later) as a standard signer signs. Run it after a change that alters what the tests sign
# (a digest names addresses and nonces, so a change of the test setup changes it). A plain `forge test`
# only reads the files; it fails with "no ML-DSA-65 vector" when one is missing.
set -eu
cd "$(dirname "$0")/.."
rm -rf test/vectors/mldsa65
mkdir -p test/vectors/mldsa65
MLDSA_SIGN=true FOUNDRY_PROFILE=vectors forge test --match-contract MlDsa65
echo "vectors: $(find test/vectors/mldsa65 -name '*.sig' | wc -l | tr -d ' ') signatures, $(find test/vectors/mldsa65 -name '*.pub' | wc -l | tr -d ' ') keys"
