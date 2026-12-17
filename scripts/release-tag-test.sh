#!/usr/bin/env bash
# The cases of scripts/release-tag.sh, in a throwaway clone (CI runs this on every pull request).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
git clone -q "$ROOT" "$T/r"; rm -rf "$T/r/docs/releases" "$T/r/scripts"; cp -r "$ROOT/docs/releases" "$T/r/docs/"; cp -r "$ROOT/scripts" "$T/r/"; cd "$T/r"
git config user.name test; git config user.email test@example.invalid; git config commit.gpgsign false; git config tag.gpgsign false
git tag -l | xargs -r git tag -d >/dev/null          # the clone starts with no tag placed
rm -f docs/releases/*.md
git add -A; git commit -qm "the tree under test" --allow-empty
A=$(git rev-parse HEAD)                               # the commit a release names
git commit -qm "a merge after the audited commit" --allow-empty
H=$(git rev-parse HEAD)                               # the merge the workflow runs on
TAG=v9.9.9-pre.1; R=docs/releases/$TAG.md
notes() { printf '# agent-keys %s\n\n- **The tag** `%s` is on\n  `%s`: the audited commit.\n' "$1" "$1" "$2" > "docs/releases/$1.md"; }
ok() { echo "  PASS $1"; }; bad() { echo "  FAIL $1"; exit 1; }
refuses() { if scripts/release-tag.sh >/dev/null 2>"$T/err"; then bad "$1 (accepted)"; else grep -q "$2" "$T/err" && ok "$1" || bad "$1 (wrong reason: $(cat "$T/err"))"; fi; }

[ "$(scripts/release-tag.sh)" = "tag=" ] && ok "nothing declared, nothing to place" || bad "nothing declared"
notes $TAG "$A"
[ "$(scripts/release-tag.sh)" = "tag=$TAG commit=$A" ] && ok "the check names the declared tag and its commit, and places nothing" || bad "check"
[ -z "$(git tag -l)" ] || bad "the check placed a tag"
[ "$(scripts/release-tag.sh --apply "$H")" = "tag=$TAG commit=$A" ] && [ "$(git rev-parse "$TAG^{commit}")" = "$A" ] && [ "$(git cat-file -t "$TAG")" = "tag" ] \
  && ok "--apply places an annotated tag on the commit the notes name, not on the merge" || bad "apply"
git commit -qm "a later commit" --allow-empty
[ "$(scripts/release-tag.sh --apply HEAD)" = "tag=" ] && [ "$(git rev-parse "$TAG^{commit}")" = "$A" ] && ok "a placed tag is never moved; nothing left to place" || bad "moved"
notes v9.9.9 "$A"
[ "$(scripts/release-tag.sh)" = "tag=v9.9.9 commit=$A" ] && ok "a release without a suffix is declared the same way" || bad "release tag"
notes v9.9.9-pre.2 "$A"; refuses "two undeclared tags in one merge" "more than one"; rm docs/releases/v9.9.9-pre.2.md docs/releases/v9.9.9.md
cp "$R" docs/releases/latest.md;  refuses "a file not named for a tag" "not named for a tag"; rm docs/releases/latest.md
cp "$R" docs/releases/v9.9.8-rc1.md; refuses "a suffix the procedure does not know" "not named for a tag"; rm docs/releases/v9.9.8-rc1.md
cp "$R" docs/releases/v9.9.8-pre-internal-audit.md; refuses "an audit-stage suffix (not a tag of this project)" "not named for a tag"; rm docs/releases/v9.9.8-pre-internal-audit.md
: > docs/releases/v9.9.8.md; refuses "empty release notes" "is empty"; rm docs/releases/v9.9.8.md
printf '# agent-keys v9.9.8\n\nno commit named here\n' > docs/releases/v9.9.8.md; refuses "notes that do not name the commit" "does not say which commit"; rm docs/releases/v9.9.8.md
notes v9.9.8 0123456789abcdef0123456789abcdef01234567; refuses "a commit that is not in the repository" "is not a commit"; rm docs/releases/v9.9.8.md
git checkout -q -b side "$A"; git commit -qm "a commit master does not have" --allow-empty; S=$(git rev-parse HEAD); git checkout -q -
notes v9.9.8 "$S"; refuses "a commit the merge does not descend from" "does not descend from"; rm docs/releases/v9.9.8.md
echo "release-tag: ALL PASS"
