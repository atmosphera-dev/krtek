#!/usr/bin/env bash

# This script prepares for a release. Run it with the release version as the first argument and it
# will update version numbers, commit and add a signed tag.

set -euo pipefail

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
# shellcheck source-path=SCRIPTDIR
# shellcheck source=release/release-helpers.sh
source "$SCRIPT_DIR/release/release-helpers.sh"

prepare_release_inputs() {
    local version="$1" assets="$RELEASE_REPO_ROOT/dist-assets"
    local version_name_file="$assets/android-version-name.txt"
    local version_code_file="$assets/android-version-code.txt"
    local version_code changed

    version_code=$(ANDROID_VERSION="$version" cargo run -q --bin mullvad-version versionCode)
    if [[ "$(< "$version_name_file")" != "$version" || ! -s "$assets/relays/relays.json" ]]; then
        "$RELEASE_REPO_ROOT/scripts/commit-relay-list" "$version"
    fi

    printf '%s\n' "$version" > "$version_name_file"
    printf '%s\n' "$version_code" > "$version_code_file"
    changed=$(git diff --name-only -- "$version_name_file" "$version_code_file")
    if [[ -n "$changed" ]]; then
        git commit -S -m "Update Android app version to $version" \
            -- "$version_name_file" "$version_code_file"
    fi
}

main() {
    if [[ $# -ne 1 ]]; then
        release_error "Usage: prepare-release.sh <version> (for example, 0.1.0 or 0.1.0-beta1)"
        return 1
    fi
    local version="$1" tag status
    tag=$(release_tag_name "$version")
    cd "$SCRIPT_DIR"
    status=$(git status --porcelain)
    if [[ -n "$status" ]]; then
        release_error "Release preparation requires a clean checkout."
        return 1
    fi
    if git show-ref --verify --quiet "refs/tags/$tag"; then
        release_error "Tag $tag already exists."
        return 1
    fi

    ./check-changelog.sh "$version"
    prepare_release_inputs "$version"
    git tag -s "$tag" -m "$tag"
    printf 'Verify the prepared release, then push the tag with:\n  git push origin %s\n' "$tag"
}

main "$@"
