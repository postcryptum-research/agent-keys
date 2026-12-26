#!/usr/bin/env bash
# The cases of pointer-licence.sh, each on a copy of the files it reads; and the repository as it is.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); repo=$(cd "$here/.." && pwd)
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
ok() { echo "  PASS $1"; }; bad() { echo "  FAIL $1"; cat "$T/out"; exit 1; }
fresh() { rm -rf "${T:?}/r"; mkdir -p "$T/r/signer" "$T/r/packaging"; cp "$repo/signer/Cargo.toml" "$repo/signer/LICENSE" "$T/r/signer/"
  cp -R "$repo/packaging/npm" "$repo/packaging/pypi" "$T/r/packaging/"; }
# case <name> <accepts|refuses> <what the output names>, after the copy was changed
case_() { local name=$1 want=$2 names=${3:-}
  if "$here/pointer-licence.sh" "$T/r" > "$T/out" 2>&1; then got=accepts; else got=refuses; fi
  [ "$got" = "$want" ] || bad "$name ($got)"
  [ -z "$names" ] || grep -qF -- "$names" "$T/out" || bad "$name (does not name $names)"
  ok "$name"; }
fresh; case_ "the pointers as they are" accepts "4 pointer packages"
fresh; sed -i.bak 's/"license": "Apache-2.0"/"license": "MIT"/' "$T/r/packaging/npm/hw-signer/package.json"
case_ "an npm pointer that states another license" refuses 'packaging/npm/hw-signer states "MIT"'
fresh; sed -i.bak 's/^license = "Apache-2.0"/license = "MIT"/' "$T/r/packaging/pypi/agent-signer/pyproject.toml"
case_ "a PyPI pointer that states another license" refuses 'packaging/pypi/agent-signer states "MIT"'
fresh; echo changed >> "$T/r/packaging/pypi/hw-signer/LICENSE"
case_ "a license text that is not the signer's" refuses "packaging/pypi/hw-signer/LICENSE is not signer/LICENSE"
fresh; rm "$T/r/packaging/npm/agent-signer/LICENSE"
case_ "a pointer without the license text" refuses "packaging/npm/agent-signer/LICENSE is not signer/LICENSE"
fresh; rm -rf "$T/r/packaging/npm" "$T/r/packaging/pypi"
case_ "no pointer at all" refuses "no pointer package found"
"$here/pointer-licence.sh"
