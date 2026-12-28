#!/usr/bin/env bash
# Every check of the accounting model, as CI runs them (docs/ACCOUNTING_MODEL.md):
# the sources, a build from nothing, the axioms of each theorem, a replay of the
# compiled proofs through the checker the toolchain ships, the exported proofs through
# its second type checker, the histories the contract is replayed on, and each rule
# broken alone.
# It needs the `bin` of the Lean release in `lean-toolchain` on the PATH.
set -euo pipefail
cd "$(dirname "$0")"

want=$(sed 's|.*:v||' lean-toolchain)
have=$(lean --version | sed -n 's/^Lean (version \([^,]*\),.*/\1/p')
[ "$have" = "$want" ] || { echo "check: Lean $have on the PATH, lean-toolchain says $want" >&2; exit 1; }

# nothing in the sources that widens what a proof rests on
if grep -n -w -E 'sorry|admit|native_decide|axiom|unsafe|implemented_by|extern|partial' Accounting.lean Accounting/*.lean Corpus.lean; then
  echo "check: a source file uses what the model may not" >&2; exit 1
fi

# Lean's subtraction stops at zero where the contract's reverts: each one in the model's
# definitions is among those docs/ACCOUNTING_MODEL.md accounts for (section 5)
subtractions=$(grep -v -E '^[[:space:]]*(--|/-)' Accounting/Model.lean | grep -c -E '[[:alnum:]_)] - [[:alnum:]_(]' || true)
if [ "$subtractions" -ne 13 ]; then
  echo "check: Model.lean subtracts in $subtractions lines, and section 5 of docs/ACCOUNTING_MODEL.md accounts for 13" >&2; exit 1
fi

rm -rf .lake
lake build

# each theorem rests on the three standard axioms, or on none
one='(propext|Classical\.choice|Quot\.sound)'
ok="^'Accounting\.[A-Za-z0-9_.']+' (does not depend on any axioms|depends on axioms: \[$one(, $one)*\])\$"
axioms=$(lake env lean Axioms.lean)
echo "$axioms"
asked=$(grep -c '^#print axioms ' Axioms.lean)
answered=$(echo "$axioms" | grep -c -E "$ok" || true)
if [ "$answered" -ne "$asked" ] || [ "$(echo "$axioms" | wc -l)" -ne "$asked" ]; then
  echo "check: $asked theorems asked, $answered rest on the standard axioms alone" >&2; exit 1
fi

# every theorem the model states is among those asked
stated=$(sed -n 's/^theorem \([A-Za-z0-9_.'"'"']*\).*/\1/p' Accounting/*.lean | LC_ALL=C sort)
missing=$(LC_ALL=C comm -23 <(echo "$stated") <(sed -n 's/^#print axioms //p' Axioms.lean | LC_ALL=C sort))
[ -z "$missing" ] || { echo "check: not in Axioms.lean: $missing" >&2; exit 1; }

modules=$(ls Accounting/*.lean | sed -e 's|/|.|' -e 's|\.lean$||')
# shellcheck disable=SC2086
lake env leanchecker $modules
echo "leanchecker: $(echo "$modules" | wc -l | tr -d ' ') modules replayed"

# the same declarations, with all of Lean's own they rest on, through the type checker
# written apart from Lean's kernel that the toolchain ships; an axiom beyond the three
# is not admitted, so a proof that used one would not check
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# shellcheck disable=SC2086
lake env leanexport $modules > "$tmp/export"
cat > "$tmp/config.json" <<JSON
{"export_file_path": "$tmp/export", "use_stdin": false, "num_threads": 2,
 "permitted_axioms": ["propext", "Classical.choice", "Quot.sound"],
 "unpermitted_axiom_hard_error": false, "nat_extension": true, "string_extension": true,
 "print_success_message": true}
JSON
second=$(nanoda_bin "$tmp/config.json" 2>&1) || { echo "$second" >&2; echo "check: the second type checker refuses" >&2; exit 1; }
echo "$second" | head -n 1
echo "$second" | grep -q -E '^Checked [0-9]+ declarations with no typechecker errors' \
  || { echo "check: the second type checker did not say it checked" >&2; exit 1; }

# the histories that contracts/test/AccountingReplay.t.sol makes on the policy are
# the ones the model prints now, with its answers
corpus=../../contracts/test/vectors/accounting-histories.txt
lake exe corpus > "$tmp/corpus"
cmp "$tmp/corpus" "$corpus" \
  || { echo "check: $corpus is not what \`lake exe corpus\` prints; write it again from the model" >&2; exit 1; }
echo "corpus: $(grep -c '^T ' "$corpus") histories, as the model prints them"

python3 mutations.py
echo "check: all passed"
