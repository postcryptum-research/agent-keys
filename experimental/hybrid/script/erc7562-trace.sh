#!/bin/sh
# What a bundler that enforces the ERC-7562 validation rules makes of the hybrid's operations.
# An account is moved to the split (the owner on ML-DSA-65, the agent on the hash-based scheme) in
# a test; its state and the bundler's call for one operation of each are put on a local chain; each
# call is run plainly, which must succeed, and then under the bundler's validation tracer; and the
# rule checker of scripts/erc7562 gives its verdict on each trace.
#
# Everything it writes is under trace/, which is not kept: the account's mandate is dated from the
# moment of the run, so its digests and their ML-DSA-65 signatures are the run's own.
# Needs anvil, node with scripts/erc7562 installed (npm ci there), python3, and OpenSSL 3.5 or later.
set -eu
cd "$(dirname "$0")/.."
mkdir -p trace/vectors
MLDSA_SIGN=true MLDSA_VECTORS=trace/vectors ERC7562_OUT=trace FOUNDRY_PROFILE=trace \
    forge test --match-test test_trace_writesTheStateAndTheTwoOperations | grep -E "PASS|FAIL"
(cd ../../scripts/erc7562 && node write-tracer.mjs "$OLDPWD/trace/tracer.js" > /dev/null)
python3 script/erc7562_trace.py trace trace/tracer.js
for name in owner-mldsa65 agent-hash-based; do
    (cd ../../scripts/erc7562 && node check-traces.mjs "$OLDPWD/trace/$name.json")
done
