#!/usr/bin/env bash
# The cases of scripts/release-entry.sh, in a throwaway clone and without GitHub (CI runs this on every pull request):
# a `gh` on PATH that keeps the entry in a folder, records every call, and answers from files the cases change.
set -euo pipefail
export LC_ALL=C
ROOT=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT
export S=$T/state; mkdir -p "$T/bin" "$S/assets"
cat > "$T/bin/gh" <<'STUB'
#!/usr/bin/env bash
# the entry is $S/entry (draft or published) with its files in $S/assets; $S/down makes GitHub fail
set -euo pipefail
echo "$*" >> "$S/calls"
[ ! -e "$S/down" ] || { echo "HTTP 502: Bad Gateway" >&2; exit 1; }
filter=; for a in "$@"; do [ "${prev:-}" != --jq ] || filter=$a; prev=$a; done
sum() { shasum -a 256 < "$1" | cut -d' ' -f1; }
case "$1 $2" in
  "api "*/deployment-branch-policies) jq -r "$filter" "$S/branches.json" ;;
  "api "*/release-bundles) [ -e "$S/environment.json" ] || { echo "gh: Not Found (HTTP 404)" >&2; exit 1; }; jq -r "$filter" "$S/environment.json" ;;
  "release view")
    [ -e "$S/entry" ] || { echo "release not found" >&2; exit 1; }
    for f in "$S"/assets/*; do [ -e "$f" ] || continue; jq -n --arg n "$(basename "$f")" --arg d "sha256:$(sum "$f")" '{name: $n, digest: $d}'; done \
      | jq -s --arg e "$(cat "$S/entry")" --arg i "$(cat "$S/immutable")" '{isDraft: ($e == "draft"), isImmutable: ($e != "draft" and $i == "true"), assets: .}' | jq -r "$filter" ;;
  "release create") while [ "$1" != --notes-file ]; do shift; done; cp "$2" "$S/notes.md"; echo draft > "$S/entry" ;;
  "release upload") for a in "${@:3}"; do [ ! -f "$a" ] || cp "$a" "$S/assets/"; done; [ ! -e "$S/corrupt" ] || echo x >> "$S/assets/SHA256SUMS" ;;
  "release edit") echo published > "$S/entry" ;;
  "attestation verify") [ "$(cat "$5")" = "attests $(sum "$3")" ] || { echo "Error: verifying" >&2; exit 1; } ;;
  *) echo "the stub does not know: $*" >&2; exit 2 ;;
esac
STUB
chmod +x "$T/bin/gh"; export PATH="$T/bin:$PATH"

git clone -q --no-tags "$ROOT" "$T/r" 2>/dev/null; rm -rf "$T/r/scripts"; cp -r "$ROOT/scripts" "$T/r/"; cd "$T/r"
git config user.name test; git config user.email test@example.invalid; git config commit.gpgsign false; git config tag.gpgsign false
git init -q --bare "$T/origin"; git remote set-url origin "$T/origin"
git commit -qm "the commit a release names" --allow-empty; A=$(git rev-parse HEAD)
git commit -qm "the merge that declares the tag" --allow-empty
TAG=v9.9.9-pre.1; N=docs/releases/$TAG.md; B=agent-keys-9.9.9-pre.1-darwin-arm64.mcpb
notes() { printf '# agent-keys %s\n\n- **The tag** `%s` is on\n  `%s`: the audited commit.\n' "$1" "$1" "$2" > "docs/releases/$1.md"; }
place() { git tag -f -a "$1" "$2" -m "$1" >/dev/null; git push -qf origin "refs/tags/$1"; git tag -d "$1" >/dev/null; }
environment() { jq -n --argjson self "$1" --argjson n "$2" '{protection_rules: [{type: "required_reviewers", prevent_self_review: $self, reviewers: [range($n) | {}]}, {type: "branch_policy"}]}' > "$S/environment.json"; }
branches() { jq -n '{branch_policies: [$ARGS.positional[] | split(" ") | {type: .[0], name: .[1]}]}' --args "$@" > "$S/branches.json"; }
bundle() { rm -rf "${T:?}/d"; mkdir "$T/d"; echo "the bundle" > "$T/d/$B"; (cd "$T/d" && shasum -a 256 "$B" > SHA256SUMS; echo "attests $(cut -d' ' -f1 SHA256SUMS)" > "$B.sigstore.json"); }
fresh() { rm -rf "${S:?}"; mkdir -p "$S/assets"; echo true > "$S/immutable"; environment true 2; branches "branch master"; notes $TAG "$A"; bundle; : > "$S/calls"; }
ok() { echo "  PASS $1"; }; bad() { echo "  FAIL $1"; cat "$T/out" "$T/err" 2>/dev/null; exit 1; }
run() { scripts/release-entry.sh "$@" >"$T/out" 2>"$T/err"; }
accepts() { local c=$1; shift; if run "$@"; then ok "$c"; else bad "$c (refused)"; fi; }
# a refusal has its reason, and changes nothing on GitHub
refuses() { local c=$1 why=$2; shift 2; : > "$S/calls"
  if run "$@"; then bad "$c (accepted)"; fi
  grep -q "$why" "$T/err" || bad "$c (wrong reason)"
  if grep -E '^release (create|edit)' "$S/calls"; then bad "$c (changed the entry)"; fi
  ok "$c"; }
export GITHUB_REPOSITORY=postcryptum-research/agent-keys GITHUB_REF=refs/heads/master
place $TAG "$A"

echo "check:"
fresh; accepts "a tag placed on the commit its notes name, behind a guarded environment" check $TAG
[ "$(cat "$T/out")" = "commit=$A" ] && ok "it prints the tag's commit" || bad "the commit"
echo draft > "$S/entry"; accepts "a draft is no obstacle" check $TAG
echo published > "$S/entry"; refuses "a published release" "published already" check $TAG
fresh; touch "$S/down"; refuses "GitHub not answering is not \"no entry\"" "did not say whether" check $TAG
fresh; GITHUB_REF=refs/heads/side refuses "a run from another branch" "runs from master, not from refs/heads/side" check $TAG
place v9.9.9-rc1 "$A"; notes v9.9.9-rc1 "$A"; refuses "a tag of another shape" "not a tag of this project" check v9.9.9-rc1; rm docs/releases/v9.9.9-rc1.md
refuses "a tag whose notes are not merged" "is not in this checkout" check v9.9.9-pre.7
notes v9.9.9-pre.2 "$A"; refuses "a tag that is not placed" "origin has no tag" check v9.9.9-pre.2; rm docs/releases/v9.9.9-pre.2.md
notes $TAG "$(git rev-parse HEAD)"; refuses "notes that name another commit" "which $N does not name" check $TAG
fresh; rm "$S/environment.json"; refuses "no environment" "an admin creates it first" check $TAG
fresh; environment true 0; refuses "an environment without a reviewer" "no required reviewer" check $TAG
fresh; environment false 2; refuses "an environment where one approves their own run" "approve their own run" check $TAG
fresh; branches; refuses "an environment open to every branch" "deploys from \"\"" check $TAG
fresh; branches "branch master" "branch side"; refuses "an environment open to a second branch" "not from the branch master alone" check $TAG
fresh; branches "tag master"; refuses "an environment open to a tag named master" "deploys from \"tag master\"" check $TAG

echo "draft:"
fresh; accepts "the entry is created" draft $TAG
grep -q "^release create $TAG -R $GITHUB_REPOSITORY --draft --verify-tag --prerelease --title $TAG " "$S/calls" && ok "as a draft, a pre-release for a -pre.N tag" || bad "the draft's flags"
grep -q "blob/master/$N" "$S/notes.md" && grep -q "the audited commit" "$S/notes.md" && ok "with the notes, and a link to their file on master" || bad "the notes"
: > "$S/calls"; accepts "a second time" draft $TAG; ! grep -q '^release create' "$S/calls" && ok "makes no second draft" || bad "a second draft"
echo published > "$S/entry"; refuses "a published release" "published already" draft $TAG
fresh; touch "$S/down"; refuses "GitHub not answering makes no draft" "did not say whether" draft $TAG
fresh; place v9.9.9 "$A"; notes v9.9.9 "$A"; accepts "a release without a suffix" draft v9.9.9
! grep -q -- --prerelease "$S/calls" && ok "is no pre-release" || bad "marked a pre-release"; rm docs/releases/v9.9.9.md

echo "publish:"
fresh; echo draft > "$S/entry"; accepts "the three files on the draft, then published" publish $TAG "$T/d"
[ "$(cat "$S/entry")" = published ] && [ "$(ls "$S/assets" | xargs)" = "SHA256SUMS $B $B.sigstore.json" ] && ok "the entry holds exactly them" || bad "the entry's files"
[ "$(grep -nE '^(attestation|release (upload|edit))' "$S/calls" | cut -d: -f2 | cut -d' ' -f1,2 | xargs)" = "attestation verify release upload release edit" ] && ok "verified, attached, published, in that order" || bad "the order"
grep '^attestation' "$S/calls" | grep -q -- "--signer-workflow $GITHUB_REPOSITORY/.github/workflows/mcpb.yml --source-ref refs/heads/master --deny-self-hosted-runners" && ok "the attestation is held to the workflow, master and GitHub's runners" || bad "the attestation's identity"
refuses "a second publication" "published already" publish $TAG "$T/d"
fresh; accepts "without a draft one is made first (the run stopped before it)" publish $TAG "$T/d"
grep -q '^release create' "$S/calls" && [ "$(cat "$S/entry")" = published ] || bad "the draft made on the way"
fresh; echo false > "$S/immutable"; if run publish $TAG "$T/d"; then bad "a repository without immutable releases (accepted)"; fi
grep -q 'is published and not immutable' "$T/err" && [ "$(cat "$S/entry")" = published ] && ok "a repository without immutable releases: the release is out, and the run fails saying so" || bad "a release that is not immutable"
fresh; rm "$T/d/$B.sigstore.json"; refuses "no attestation among the files" "holds SHA256SUMS $B, not" publish $TAG "$T/d"
fresh; echo x > "$T/d/more"; refuses "a fourth file" "more, not" publish $TAG "$T/d"
fresh; echo x >> "$T/d/$B"; refuses "a bundle changed after SHA256SUMS" "SHA256SUMS is not the bundle's" publish $TAG "$T/d"
fresh; echo x >> "$T/d/$B"; (cd "$T/d" && shasum -a 256 "$B" > SHA256SUMS); refuses "a bundle the attestation does not cover" "attestation does not hold" publish $TAG "$T/d"
fresh; echo draft > "$S/entry"; echo x > "$S/assets/by-hand"; refuses "a draft that holds another file" "holds other files" publish $TAG "$T/d"
fresh; touch "$S/corrupt"; echo draft > "$S/entry"; refuses "a file that arrived changed" "holds other files" publish $TAG "$T/d"
fresh; echo draft > "$S/entry"; place $TAG "$(git rev-parse HEAD)"; refuses "a tag moved since the build" "which $N does not name" publish $TAG "$T/d"
refuses "a call without the folder" "usage" publish $TAG
echo "release-entry: ALL PASS"
