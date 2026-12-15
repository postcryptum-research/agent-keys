#!/bin/sh
# The copies in this folder against their sources (SOURCES), in three questions:
#   1. Is each copied file, byte for byte, what its repository holds at the commit it was copied from?
#   2. Has the repository changed a copied path, or one that was read to write code here, since its
#      history was last reviewed?
#   3. Does the draft of EIP-8141 still pin the commit of the hash-based scheme that SOURCES watches
#      (ethereum/lean-sphincs since the draft's change of 2026-12-11)?
# It ends with status 1 on a "no" to the first, or a "yes" to the second, or a "no" to the third. The
# last two are no fault of this repository: they say that a source has moved, and that someone should
# read what changed, write it in README.md and move "reviewed at" in SOURCES.
# Needs gh, curl and a SHA-256 tool.
set -eu
cd "$(dirname "$0")"
sha() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
# One question to GitHub's API, asked again if the service fails for a moment
api() {
    for attempt in 1 2 3 4; do
        if answer=$(gh api "$@" 2>/dev/null); then
            printf '%s' "$answer"
            return 0
        fi
        sleep "$((attempt * 3))"
    done
    echo "GitHub's API did not answer: $1" >&2
    return 1
}
# The last commit that touched a path, as the history stands at a commit or branch
touched() {
    api "repos/$1/commits?path=$2&sha=$3&per_page=1" --jq '.[0].sha + " of " + .[0].commit.committer.date'
}
tmp=$(mktemp)
list=$(mktemp)
trap 'rm -f "$tmp" "$list"' EXIT
grep -v '^#' SOURCES | grep . > "$list"
status=0
while IFS='|' read -r folder repo commit copied read reviewed; do
    folder=$(echo "$folder" | tr -d ' ')
    repo=$(echo "$repo" | tr -d ' ')
    commit=$(echo "$commit" | tr -d ' ')
    reviewed=$(echo "$reviewed" | tr -d ' ')
    echo "== $folder: $repo at $commit"

    # 1. every file of the folder against the repository at the commit; "-" is a source that is
    # only watched, with nothing copied
    files=0
    for file in $([ "$folder" = "-" ] || (cd "$folder" && find . -type f | sed 's|^\./||' | sort)); do
        files=$((files + 1))
        if ! curl -fsSL "https://raw.githubusercontent.com/$repo/$commit/$file" -o "$tmp"; then
            echo "   NOT FOUND at the commit: $file"
            status=1
        elif [ "$(sha "$tmp")" != "$(sha "$folder/$file")" ]; then
            echo "   DIFFERS from the source: $file"
            status=1
        fi
    done
    [ "$folder" = "-" ] || echo "   $files files compared with the source at the commit"

    # 2. the paths' history, at the last review and now
    branch=$(api "repos/$repo" --jq .default_branch)
    head=$(api "repos/$repo/commits/$branch" --jq '.sha + " of " + .commit.committer.date')
    echo "   the source's $branch is at $head; last reviewed at $reviewed"
    for path_ in $copied $read; do
        before=$(touched "$repo" "$path_" "$reviewed")
        now=$(touched "$repo" "$path_" "$branch")
        if [ -z "$before" ] || [ -z "$now" ]; then
            echo "   COULD NOT READ the history of $path_"
            status=1
        elif [ "$now" != "$before" ]; then
            echo "   CHANGED in the source since the last review: $path_ (last change $now)"
            status=1
        fi
    done

    # 3. the draft that pins the hash-based scheme. Until 2026-12-11 it pinned ethereum/EthLib, the
    # version the check here was written from; it pins ethereum/lean-sphincs now (README.md)
    if [ "$repo" = "ethereum/lean-sphincs" ]; then
        pinned=$(curl -fsSL https://raw.githubusercontent.com/ethereum/EIPs/master/EIPS/eip-8141.md \
            | grep -o 'lean-sphincs repository at commit [0-9a-f]\{40\}' | sort -u | sed 's/.* //')
        if [ "$pinned" = "$commit" ]; then
            echo "   the draft of EIP-8141 pins this commit"
        else
            echo "   THE DRAFT of EIP-8141 pins another commit now: ${pinned:-none found}"
            status=1
        fi
    fi
done < "$list"
[ "$status" = 0 ] && echo "every copy is its source's at the commit it was copied from, and no path has changed since the last review"
exit "$status"
