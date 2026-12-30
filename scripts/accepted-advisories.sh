#!/usr/bin/env bash
# Is a fix out for an advisory we accepted?
#
# An advisory with no fix we can take is accepted, with its reason, in the
# .cargo/audit.toml beside a lock file, and `cargo audit` is silent about it
# from then on. This says when that reason has ended: in a copy, each lock file
# is moved to the newest versions its manifests allow and scanned with nothing
# accepted. An accepted advisory that is not found there has a fix within
# reach (`cargo update -p <crate>`), or no longer concerns us: the entry goes.
# CI runs it once a week (.github/workflows/advisories.yml).
set -euo pipefail
cd "$(dirname "$0")/.."
copy="$(mktemp -d)"
trap 'rm -rf "$copy"' EXIT
git ls-files -z -- signer mobile/owner-core experimental/hybrid/signer | xargs -0 tar cf - | tar xf - -C "$copy"
status=0
for config in $(git ls-files -- '*.cargo/audit.toml'); do
  dir="${config%/.cargo/audit.toml}"
  accepted="$(grep -oE '^ *"RUSTSEC-[0-9]+-[0-9]+"' "$config" | tr -d ' "')"
  rm "$copy/$config"
  (cd "$copy/$dir" && cargo update --quiet)
  # exits with 1 where it finds something, which is what is asked here
  found="$(cd "$copy/$dir" && cargo audit --json 2>/dev/null || true)"
  jq -e '.database["advisory-count"] > 0' <<<"$found" >/dev/null || { echo "$dir: the scan did not run"; exit 1; }
  for id in $accepted; do
    if jq -e --arg id "$id" '[.vulnerabilities.list[].advisory.id] | index($id)' <<<"$found" >/dev/null; then
      echo "$dir: $id has no fix within reach"
    else
      echo "$dir: $id is accepted and need not be: update the lock file, or drop the entry"
      status=1
    fi
  done
done
exit $status
