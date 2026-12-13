#!/usr/bin/env bash
# Publish only the assets built from the exact commit and never overwrite an existing asset.
set -euo pipefail
repo=${GH_REPO:?Expected GH_REPO}
tag=${REQUESTED_TAG:?Expected REQUESTED_TAG}
commit=${BUILD_COMMIT:?Expected BUILD_COMMIT}
[[ "$repo" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]
[[ "$tag" =~ ^dev-v[0-9]+\.[0-9]+\.[0-9]+$ && "$commit" =~ ^[a-f0-9]{40}$ ]]
[[ "$#" == 2 && -s "$1" && -s "$2" ]]

ref="refs/tags/$tag"
existing=$(git ls-remote --refs "https://github.com/$repo.git" "$ref")
if [[ -z "$existing" ]]; then
    gh api "repos/$repo/git/refs" -f ref="$ref" -f sha="$commit" --jq '.ref'
fi
actual=$(gh api "repos/$repo/git/ref/tags/$tag" --jq '.object | select(.type=="commit") | .sha')
[[ "$actual" == "$commit" ]] || { echo "Existing preview tag points to another commit; nothing overwritten." >&2; exit 1; }

rid=$(gh api --paginate "repos/$repo/releases?per_page=100" --jq ".[] | select(.tag_name==\"$tag\") | .id")
if [[ -z "$rid" ]]; then
    gh release create "$tag" --repo "$repo" --verify-tag --draft --prerelease --latest=false \
        --title "TianXuanDev Preview $tag" \
        --notes "Android ARM64 development preview built from commit $commit. Not an upgrade for the stable app."
    rid=$(gh api --paginate "repos/$repo/releases?per_page=100" --jq ".[] | select(.tag_name==\"$tag\") | .id")
fi
[[ "$rid" =~ ^[0-9]+$ ]]
release="repos/$repo/releases/$rid"
[[ "$(gh api "$release" --jq .prerelease)" == true ]]
draft=$(gh api "$release" --jq .draft)
for artifact in "$@"; do
    name=${artifact##*/}
    [[ "$name" =~ ^[A-Za-z0-9_.-]+$ ]]
    digest=$(sha256sum "$artifact" | cut -d ' ' -f1)
    selector=".assets[] | select(.name==\"$name\") | [.state,.digest] | join(\":\")"
    observed=$(gh api "$release" --jq "$selector")
    if [[ -z "$observed" && "$draft" == true ]]; then
        gh release upload "$tag" "$artifact" --repo "$repo"
        observed=$(gh api "$release" --jq "$selector")
    fi
    [[ "$observed" == "uploaded:sha256:$digest" ]] || {
        echo "Preview asset $name is missing or differs; no asset was replaced." >&2
        exit 1
    }
done
if [[ "$draft" == true ]]; then
    gh api -X PATCH "$release" -F draft=false -F prerelease=true -f make_latest=false --jq .html_url
fi
[[ "$(gh api "$release" --jq '.draft == false and .prerelease == true')" == true ]]
