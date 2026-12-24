#!/usr/bin/env bash
# The entry of a release on the repository's Releases page, from its draft to its publication with the MCP bundle
# (docs/RELEASES.md, "The MCP bundle"). The workflows `release` and `mcpb` run it, from master's checkout:
#   release-entry.sh check <tag>          before anything is built: may this run release this tag; prints "commit=<40 hex>"
#   release-entry.sh draft <tag>          create the entry as a draft, from docs/releases/<tag>.md, unless there is a draft
#   release-entry.sh publish <tag> <dir>  attach the bundle, its attestation and SHA256SUMS to the draft, and publish it
# Refuses, in all three: a tag of another shape or not placed; notes on this checkout that do not name the tag's
# commit; an entry that is published already, which never changes. `check` refuses a run from another branch than
# master and an environment `release-bundles` that is missing or open: GitHub creates a missing one with no rule, so
# the job that publishes would wait for nobody. `publish` refuses other files than the three, a SHA256SUMS that is not
# the bundle's, a bundle the attestation does not hold for, and a draft that carries anything else; and it fails,
# the release published, where the release is not immutable.
set -euo pipefail
cd "$(dirname "$0")/.."
REPO=${GITHUB_REPOSITORY:-postcryptum-research/agent-keys}
die() { echo "release-entry: $*" >&2; exit 1; }
[ $# -ge 2 ] || die "usage: release-entry.sh check|draft <tag>, or publish <tag> <dir>"
MODE=$1
TAG=$2
NOTES="docs/releases/$TAG.md"
T=$(mktemp -d); trap 'rm -rf "${T:?}"' EXIT

# the tag is placed, and the notes on this checkout, the agreement to it, name its commit
agreed() {
  [[ "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-pre\.[0-9]+)?$ ]] || die "$TAG is not a tag of this project"
  [ -s "$NOTES" ] || die "$NOTES is not in this checkout: the release's pull request is not merged"
  git fetch --quiet origin "refs/tags/$TAG:refs/tags/$TAG" || die "origin has no tag $TAG, or not the one this checkout has"
  COMMIT=$(git rev-parse "refs/tags/$TAG^{commit}")
  tr -s '\n ' '  ' < "$NOTES" | grep -F "**The tag** \`$TAG\` is on \`$COMMIT\`" > /dev/null || die "$TAG is on $COMMIT, which $NOTES does not name"
}

# draft, published or none. Only a token that can write contents sees a draft; to another it is "none".
entry() {
  local draft
  if draft=$(gh release view "$TAG" -R "$REPO" --json isDraft --jq .isDraft 2>"$T/err"); then
    if [ "$draft" = true ]; then echo draft; else echo published; fi
  elif grep -q 'release not found' "$T/err"; then echo none
  else cat "$T/err" >&2; die "GitHub did not say whether $TAG has an entry"; fi
}

guarded() {
  local env="repos/$REPO/environments/release-bundles" reviewers branches
  reviewers=$(gh api "$env" --jq '[.protection_rules[] | select(.type == "required_reviewers" and .prevent_self_review) | .reviewers[]] | length') \
    || die "cannot read the environment release-bundles: an admin creates it first (docs/RELEASES.md, \"Once, by an admin\")"
  [ "$reviewers" -gt 0 ] || die "the environment release-bundles has no required reviewer, or lets one approve their own run"
  branches=$(gh api "$env/deployment-branch-policies" --jq '[.branch_policies[] | .type + " " + .name] | join(", ")') || branches=any
  [ "$branches" = "branch master" ] || die "the environment release-bundles deploys from \"$branches\", not from the branch master alone"
}

draft() {
  local state flags=(--draft --verify-tag)
  state=$(entry)
  [ "$state" != published ] || die "$TAG is published already: a published release does not change"
  [ "$state" = none ] || { echo "release-entry: $TAG has its draft"; return; }
  [[ "$TAG" != *-pre.* ]] || flags+=(--prerelease)
  { echo "The notes as a file, with working links: [\`$NOTES\`](https://github.com/$REPO/blob/master/$NOTES)."; echo; cat "$NOTES"; } > "$T/notes.md"
  gh release create "$TAG" -R "$REPO" "${flags[@]}" --title "$TAG" --notes-file "$T/notes.md"
}

publish() {
  local dir=$1 bundle="agent-keys-${TAG#v}-darwin-arm64.mcpb" files f
  files=("$bundle" "$bundle.sigstore.json" SHA256SUMS)
  [ "$(ls -A "$dir" | sort)" = "$(printf '%s\n' "${files[@]}" | sort)" ] || die "$dir holds $(ls -A "$dir" | xargs), not ${files[*]}"
  (cd "$dir" && shasum -a 256 "$bundle") | cmp -s - "$dir/SHA256SUMS" || die "SHA256SUMS is not the bundle's"
  # as a user verifies it (docs/RELEASES.md)
  gh attestation verify "$dir/$bundle" --bundle "$dir/$bundle.sigstore.json" --repo "$REPO" \
    --signer-workflow "$REPO/.github/workflows/mcpb.yml" --source-ref refs/heads/master --deny-self-hosted-runners \
    || die "the attestation does not hold for $bundle"
  draft
  gh release upload "$TAG" -R "$REPO" --clobber "${files[@]/#/$dir/}"
  gh release view "$TAG" -R "$REPO" --json assets --jq '.assets[] | .digest + " " + .name' | sort > "$T/attached"
  for f in "${files[@]}"; do echo "sha256:$(shasum -a 256 < "$dir/$f" | cut -d' ' -f1) $f"; done | sort | cmp -s - "$T/attached" \
    || die "the draft of $TAG holds other files than the three: $(cat "$T/attached")"
  gh release edit "$TAG" -R "$REPO" --draft=false
  # Said as a failure, though the release is out and stays: its files can still be replaced, and the
  # registry's entry does not name a bundle from it (packaging/mcp-registry/check.sh; AK8-08)
  [ "$(gh release view "$TAG" -R "$REPO" --json isImmutable --jq .isImmutable)" = true ] \
    || die "$TAG is published and not immutable: the repository's setting is off (docs/RELEASES.md, \"Once, by an admin\")"
}

case "$MODE $#" in
  "check 2")
    [ "${GITHUB_REF:-}" = refs/heads/master ] || die "a release runs from master, not from ${GITHUB_REF:-an unnamed branch}"
    agreed
    STATE=$(entry)
    [ "$STATE" != published ] || die "$TAG is published already: a published release does not change"
    guarded
    echo "commit=$COMMIT" ;;
  "draft 2") agreed; draft ;;
  "publish 3") agreed; publish "$3" ;;
  *) die "usage: release-entry.sh check|draft <tag>, or publish <tag> <dir>" ;;
esac
