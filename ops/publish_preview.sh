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

title="TianXuanDev Preview $tag"
notes="Android ARM64 development preview built from commit $commit. Not an upgrade for the stable app."
rid=$(gh api --paginate "repos/$repo/releases?per_page=100" --jq ".[] | select(.tag_name==\"$tag\") | .id")
if [[ -z "$rid" ]]; then
    gh release create "$tag" --repo "$repo" --verify-tag --target "$commit" --draft --prerelease --latest=false \
        --title "$title" --notes "$notes"
    rid=$(gh api --paginate "repos/$repo/releases?per_page=100" --jq ".[] | select(.tag_name==\"$tag\") | .id")
fi
[[ "$rid" =~ ^[0-9]+$ ]]
release="repos/$repo/releases/$rid"
validate_release_metadata() {
    local state
    [[ "$(gh api "$release" --jq '[.tag_name,.target_commitish,.prerelease] | join(":")')" == "$tag:$commit:true" ]] || return 1
    state=$(gh api "$release" --jq .draft) || return 1
    case "$state" in
        true)
            [[ "$(gh api "$release" --jq .name)" == "$title" &&
               "$(gh api "$release" --jq .body)" == "$notes" ]] || {
                echo "Existing draft has different release notes; nothing was published." >&2
                return 1
            }
            ;;
        false) ;;
        *) return 1 ;;
    esac
    printf '%s' "$state"
}
draft=$(validate_release_metadata)

# Preflight the entire release before changing it. A draft with a foreign or
# different asset is left untouched rather than silently making it public.
declare -A expected=() paths=() found=()
for artifact in "$@"; do
    name=${artifact##*/}
    [[ "$name" =~ ^[A-Za-z0-9_.-]+$ && -z "${paths[$name]+yes}" ]]
    expected[$name]="sha256:$(sha256sum "$artifact" | cut -d ' ' -f1)"
    paths[$name]=$artifact
done

verify_assets() {
    local entries name state digest
    entries=$(gh api "$release" --jq '.assets[] | [.name, .state, .digest // ""] | @tsv')
    found=()
    while IFS=$'\t' read -r name state digest; do
        [[ -z "$name" ]] && continue
        if [[ ! "$name" =~ ^[A-Za-z0-9_.-]+$ || -z "${expected[$name]+yes}" || -z "$digest" ||
              "${expected[$name]-}" != "$digest" ||
              "$state" != uploaded || -n "${found[$name]+yes}" ]]; then
            echo "Unexpected or mismatched preview asset; nothing was overwritten." >&2
            return 1
        fi
        found[$name]=1
    done <<< "$entries"
}
verify_assets
if [[ "$draft" == true ]]; then
    for artifact in "$@"; do
        name=${artifact##*/}
        if [[ -z "${found[$name]+yes}" ]]; then
            gh release upload "$tag" "${paths[$name]}" --repo "$repo"
        fi
    done
    verify_assets
fi
[[ "${#found[@]}" == "${#expected[@]}" ]]
[[ "$(validate_release_metadata)" == "$draft" ]]
[[ "$(gh api "repos/$repo/git/ref/tags/$tag" --jq '.object | select(.type=="commit") | .sha')" == "$commit" ]]
if [[ "$draft" == true ]]; then
    gh api -X PATCH "$release" -F draft=false -F prerelease=true -f make_latest=false --jq .html_url
fi
[[ "$(gh api "$release" --jq '.draft == false and .prerelease == true')" == true ]]
[[ "$(gh api "repos/$repo/git/ref/tags/$tag" --jq '.object | select(.type=="commit") | .sha')" == "$commit" ]]
