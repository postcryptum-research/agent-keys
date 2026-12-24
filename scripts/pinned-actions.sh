#!/usr/bin/env bash
# No workflow runs an action by a name that can move (AK8-10 of the eighth audit, #566; every workflow: #587).
#
#   scripts/pinned-actions.sh [<workflows dir>]     default: .github/workflows
#
# In every workflow file, each `uses:` names a file of this repository (`./...`) or an action at a full commit
# hash. A tag or a branch (`@v4`, `@main`) is whoever holds the action's repository: the code that runs would be
# theirs to change. That costs most where a job can write (`contents: write`, `id-token: write`, `write-all`, ...),
# and a workflow that only reads gets such a permission with one line: so the rule is one for every workflow, and
# no permission is read here. CI runs this on every pull request.
set -euo pipefail
dir=${1:-"$(cd "$(dirname "$0")/.." && pwd)/.github/workflows"}
bad=0
for f in "$dir"/*.yml "$dir"/*.yaml; do
  [ -f "$f" ] || continue
  while IFS= read -r line; do
    n=${line%%:*}; ref=$(sed -E 's/^[0-9]+:[[:space:]]*(-[[:space:]]*)?uses:[[:space:]]*//; s/[[:space:]]+#.*$//; s/[[:space:]]+$//' <<<"$line")
    ref=${ref#\"}; ref=${ref%\"}; ref=${ref#\'}; ref=${ref%\'}
    case "$ref" in ./*) continue ;; esac
    [[ "$ref" =~ @[0-9a-f]{40}$ ]] && continue
    echo "pinned-actions: $f:$n: $ref is not at a full commit hash" >&2
    bad=1
  done < <(grep -nE '^[[:space:]]*(-[[:space:]]*)?uses:' "$f" || true)
done
[ "$bad" = 0 ] || exit 1
echo "pinned-actions: every action of every workflow is at a full commit hash"
