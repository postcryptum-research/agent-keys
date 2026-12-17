#!/usr/bin/env bash
# The tag of a release is decided in a pull request and placed by CI (docs/RELEASES.md, "A tag goes through a
# pull request"). A pull request declares a tag by adding docs/releases/<tag>.md, the release's notes, which name
# the commit the tag goes on: "**The tag** `<tag>` is on `<40 hex characters>`". This script finds the one declared
# tag that does not exist yet, checks that the commit the notes name is in the history of the given commit (the
# merge), and, with --apply (the release workflow, on the merge to master), creates it there as an annotated tag.
# Without --apply it only checks and prints (the pull request's CI).
#   release-tag.sh [--apply] [<commit>]        prints: "tag=<tag> commit=<40 hex>" or "tag="
# Refuses: a file name that is not a tag of this project; empty notes; notes that do not name the tag's commit;
# a named commit that the given commit does not descend from; more than one undeclared tag in one merge. An
# existing tag is never touched.
set -euo pipefail
cd "$(dirname "$0")/.."
APPLY=0; [ "${1:-}" = "--apply" ] && { APPLY=1; shift; }
HEAD_COMMIT=${1:-HEAD}
RE='^v[0-9]+\.[0-9]+\.[0-9]+(-pre\.[0-9]+)?$'
NEW=()
for f in docs/releases/*.md; do
  [ -e "$f" ] || continue
  t=$(basename "$f" .md)
  [[ "$t" =~ $RE ]] || { echo "release-tag: $f is not named for a tag of this project (docs/RELEASES.md)" >&2; exit 1; }
  [ -s "$f" ] || { echo "release-tag: $f is empty" >&2; exit 1; }
  git rev-parse -q --verify "refs/tags/$t" >/dev/null || NEW+=("$t")
done
[ "${#NEW[@]}" -le 1 ] || { echo "release-tag: more than one tag declared and not yet placed: ${NEW[*]}" >&2; exit 1; }
[ "${#NEW[@]}" -eq 1 ] || { echo "tag="; exit 0; }
TAG=${NEW[0]}
NOTES="docs/releases/$TAG.md"
# the commit the notes name, written as: **The tag** `<tag>` is on `<40 hex>` (a line break may fall before the commit)
COMMIT=$(tr '\n' ' ' < "$NOTES" | grep -oE "\*\*The tag\*\* \`$TAG\` is on +\`[0-9a-f]{40}\`" | grep -oE '[0-9a-f]{40}' | head -1 || true)
[ -n "$COMMIT" ] || { echo "release-tag: $NOTES does not say which commit the tag is on (\"**The tag** \`$TAG\` is on \`<40 hex characters>\`\")" >&2; exit 1; }
git cat-file -e "$COMMIT^{commit}" 2>/dev/null || { echo "release-tag: $NOTES names $COMMIT, which is not a commit of this repository" >&2; exit 1; }
git merge-base --is-ancestor "$COMMIT" "$HEAD_COMMIT" || { echo "release-tag: $NOTES names $COMMIT, which $HEAD_COMMIT does not descend from" >&2; exit 1; }
if [ "$APPLY" = 1 ]; then
  git tag -a "$TAG" "$COMMIT" -m "$TAG: declared by $NOTES, placed by CI on the merge to master"
fi
echo "tag=$TAG commit=$COMMIT"
