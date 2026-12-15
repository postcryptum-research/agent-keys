#!/bin/sh
# Runs the SLH-DSA tests under Arc's own rules, with Arc's post-quantum precompile answering instead of the
# stand-in: Arc Foundry (circlefin/arc-foundry, Apache-2.0), a fork of Foundry whose tools execute against the
# Arc EVM. Its forge is named by ARC_FORGE, or found as `arc-forge`. A plain `forge test` runs the same tests
# with the stand-in. The account test prints the gas of each step as Arc's EVM counts it.
#
#     script/slhdsa-arc-forge.sh
set -eu
cd "$(dirname "$0")/.."
ARC_FORGE="${ARC_FORGE:-arc-forge}"
command -v "$ARC_FORGE" >/dev/null || { echo "no Arc Foundry: install a release of circlefin/arc-foundry and set ARC_FORGE" >&2; exit 1; }
"$ARC_FORGE" --version | head -1
"$ARC_FORGE" test --network arc --match-contract SlhDsa -vv
