#!/usr/bin/env bash
# A workflow that holds a write permission runs no action by a name that can move (AK8-10 of the eighth audit, #566).
#
#   scripts/pinned-actions.sh [<workflows dir>]     default: .github/workflows
#
# In every workflow file that grants a write permission to any job (`contents: write`, `id-token: write`,
# `attestations: write`, ..., or `permissions: write-all`), each `uses:` names a file of this repository (`./...`) or an action at a full commit
# hash. A tag or a branch (`@v4`, `@main`) is whoever holds the action's repository: the code that runs with the
# permission would be theirs to change. Held per file, not per job: a job without the permission today gets it with
# one line, and a file is what a review reads. CI runs this on every pull request.
set -euo pipefail
dir=${1:-"$(cd "$(dirname "$0")/.." && pwd)/.github/workflows"}
bad=0
for f in "$dir"/*.yml "$dir"/*.yaml; do
  [ -f "$f" ] || continue
  grep -Eq '^[[:space:]]*([a-z-]+:[[:space:]]*write|permissions:[[:space:]]*write-all)([[:space:]]|$)' "$f" || continue
  while IFS= read -r line; do
    n=${line%%:*}; ref=$(sed -E 's/^[0-9]+:[[:space:]]*(-[[:space:]]*)?uses:[[:space:]]*//; s/[[:space:]]+#.*$//; s/[[:space:]]+$//' <<<"$line")
    ref=${ref#\"}; ref=${ref%\"}; ref=${ref#\'}; ref=${ref%\'}
    case "$ref" in ./*) continue ;; esac
    [[ "$ref" =~ @[0-9a-f]{40}$ ]] && continue
    echo "pinned-actions: $f:$n: $ref is not at a full commit hash, in a workflow that holds a write permission" >&2
    bad=1
  done < <(grep -nE '^[[:space:]]*(-[[:space:]]*)?uses:' "$f" || true)
done
[ "$bad" = 0 ] || exit 1
echo "pinned-actions: every action of a workflow with a write permission is at a full commit hash"
