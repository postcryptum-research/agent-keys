#!/usr/bin/env bash
# The cases of pinned-actions.sh, each on a folder of its own; and the repository's workflows as they are.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
H=3d3c42e5aac5ba805825da76410c181273ba90b1
ok() { echo "  PASS $1"; }; bad() { echo "  FAIL $1"; cat "$T/out"; exit 1; }
# case <name> <accepts|refuses> <what the output names> <<< the workflow
case_() { local name=$1 want=$2 names=${3:-}; rm -rf "${T:?}/w"; mkdir "$T/w"; cat > "$T/w/a.yml"
  if "$here/pinned-actions.sh" "$T/w" > "$T/out" 2>&1; then got=accepts; else got=refuses; fi
  [ "$got" = "$want" ] || bad "$name ($got)"
  [ -z "$names" ] || grep -qF -- "$names" "$T/out" || bad "$name (does not name $names)"
  ok "$name"; }
write=$'permissions:\n  id-token: write\n'
case_ "a tag, with a write permission" refuses "a.yml:4: actions/checkout@v4" <<< "${write}steps:
  - uses: actions/checkout@v4"
case_ "a branch, with a write permission" refuses "owner/action@main" <<< "${write}steps:
  - name: it
    uses: owner/action@main"
case_ "a short hash" refuses "actions/checkout@3d3c42e" <<< "${write}steps:
  - uses: actions/checkout@3d3c42e"
case_ "a tag behind a comment that looks like a hash" refuses "actions/checkout@v4" <<< "${write}steps:
  - uses: actions/checkout@v4 # $H"
case_ "a full hash, with its version as a comment" accepts <<< "${write}steps:
  - uses: actions/checkout@$H # v7.0.1"
case_ "a file of this repository" accepts <<< "${write}steps:
  - uses: ./.github/actions/foundry
  - uses: ./.github/workflows/mcpb.yml"
case_ "a write permission on one job holds the whole file" refuses "actions/cache@v4" <<< "jobs:
  a:
    steps:
      - uses: actions/cache@v4
  b:
    permissions:
      contents: write
    steps:
      - uses: actions/checkout@$H"
case_ "a tag, with read permissions alone" refuses "a.yml:4: actions/checkout@v4" <<< "permissions:
  contents: read
steps:
  - uses: actions/checkout@v4"
case_ "a tag, with no permissions named" refuses "actions/cache@v4" <<< "steps:
  - uses: actions/cache@v4"
case_ "a tag, with write-all" refuses "actions/checkout@v4" <<< "permissions: write-all
steps:
  - uses: actions/checkout@v4"
case_ "a full hash, with read permissions alone" accepts <<< "permissions:
  contents: read
steps:
  - uses: actions/checkout@$H # v7.0.1"
"$here/pinned-actions.sh" > "$T/out" 2>&1 && ok "the repository's workflows" || bad "the repository's workflows"
echo "pinned-actions: ALL PASS"
