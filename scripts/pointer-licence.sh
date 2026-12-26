#!/usr/bin/env bash
# The pointer packages on npm and PyPI state the license of the tool they name (docs/LICENSING.md).
#
#   scripts/pointer-licence.sh [<repository root>]     default: this repository
#
# A pointer holds a name on a registry and none of the signer's code, so nothing but this check ties what its
# registry page says to the crate's license: on 2026-12-26 the pages said MIT where the crates said Apache-2.0.
# For each folder under packaging/npm and packaging/pypi: the license its manifest states is the one of
# signer/Cargo.toml, and its LICENSE is signer/LICENSE, byte for byte. CI runs this on every pull request.
set -euo pipefail
root=${1:-"$(cd "$(dirname "$0")/.." && pwd)"}
want=$(sed -nE 's/^license[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$root/signer/Cargo.toml" | head -n 1)
[ -n "$want" ] || { echo "pointer-licence: signer/Cargo.toml states no license" >&2; exit 1; }
bad=0; n=0
for d in "$root"/packaging/npm/*/ "$root"/packaging/pypi/*/; do
  d=${d%/}
  if [ -f "$d/package.json" ]; then got=$(sed -nE 's/^[[:space:]]*"license"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p' "$d/package.json" | head -n 1)
  elif [ -f "$d/pyproject.toml" ]; then got=$(sed -nE 's/^license[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$d/pyproject.toml" | head -n 1)
  else continue; fi
  n=$((n + 1))
  [ "$got" = "$want" ] || { echo "pointer-licence: ${d#"$root"/} states \"$got\", and the signer is $want" >&2; bad=1; }
  cmp -s "$d/LICENSE" "$root/signer/LICENSE" || { echo "pointer-licence: ${d#"$root"/}/LICENSE is not signer/LICENSE" >&2; bad=1; }
done
[ "$n" -gt 0 ] || { echo "pointer-licence: no pointer package found under packaging/npm and packaging/pypi" >&2; exit 1; }
[ "$bad" = 0 ] || exit 1
echo "pointer-licence: $n pointer packages state $want and carry its text"
