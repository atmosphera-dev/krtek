#!/usr/bin/env bash

RELEASE_SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
RELEASE_REPO_ROOT="$( cd "$RELEASE_SCRIPT_DIR/../../.." && pwd )"
# shellcheck source=release-config.sh
source "$RELEASE_SCRIPT_DIR/release-config.sh"
# shellcheck source=../android-sdk.sh
source "$RELEASE_SCRIPT_DIR/../android-sdk.sh"

release_error() {
    echo "Error: $*" >&2
    return 1
}

validate_release_version() {
    # Release versions may be stable, alpha or beta, never a dev suffix or path.
    local semver='(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'
    local calver='[0-9]{4}\.[1-9][0-9]*'
    local prerelease='(-(alpha|beta)[1-9][0-9]*)?'
    [[ "$1" =~ ^($semver|$calver)$prerelease$ ]] ||
        release_error "Invalid release version: $1"
}

release_tag_name() {
    local version="$1"
    validate_release_version "$version" || return 1
    if [[ "$version" == *.*.* ]]; then
        printf 'v%s\n' "$version"
    else
        printf 'android/%s\n' "$version"
    fi
}

checkout_release_version() {
    local version
    version=$(cat "$RELEASE_REPO_ROOT/dist-assets/android-version-name.txt") || return 1
    validate_release_version "$version" || return 1
    printf '%s\n' "$version"
}

release_apk_name() {
    validate_release_version "$1" || return 1
    printf '%s%s.apk\n' "$KRTEK_ARTIFACT_PREFIX" "$1"
}

validate_release_tag() {
    local tag tag_commit head_commit
    tag=$(release_tag_name "$1") || return 1
    tag_commit=$(git -C "$RELEASE_REPO_ROOT" rev-parse --verify --end-of-options \
        "refs/tags/$tag^{commit}") || return 1
    head_commit=$(git -C "$RELEASE_REPO_ROOT" rev-parse --verify --end-of-options \
        'HEAD^{commit}') || return 1
    [[ "$tag_commit" == "$head_commit" ]] ||
        release_error "Existing $tag tag must resolve to this checkout's HEAD."
}

validate_release_apk_name() {
    local apk="$1" expected_name
    expected_name=$(release_apk_name "$2") || return 1
    [[ -f "$apk" && "${apk##*/}" == "$expected_name" ]] ||
        release_error "Expected an existing already-signed OSS production APK named $expected_name."
}

validate_release_apk() {
    local apk="$1" version="$2" analyzer signer actual_version debuggable permissions permission
    validate_release_apk_name "$apk" "$version" || return 1
    analyzer=$(android_sdk_tool apkanalyzer) || return 1
    signer=$(android_sdk_tool apksigner) || return 1
    validate_apk_manifest "$analyzer" "$apk" "$KRTEK_APPLICATION_ID" || return 1
    actual_version=$("$analyzer" manifest version-name "$apk") || return 1
    [[ "$actual_version" == "$version" ]] || {
        release_error "APK version '$actual_version' does not match '$version'."
        return 1
    }
    debuggable=$("$analyzer" manifest debuggable "$apk") || return 1
    [[ "$debuggable" == false ]] || {
        release_error "Release APK must not be debuggable."
        return 1
    }
    permissions=$("$analyzer" manifest permissions "$apk") || return 1
    while IFS= read -r permission; do
        if [[ "$permission" == com.android.vending.BILLING ]]; then
            release_error "Expected OSS APK, found Play billing permission."
            return 1
        fi
    done <<< "$permissions"
    # Validity only: no asserted release signer identity or invented fingerprint.
    "$signer" verify --verbose "$apk"
}

release_gh() (
    cd "$RELEASE_REPO_ROOT" || exit 1
    if [[ -f .envrc ]]; then
        direnv exec . gh "$@"
    else
        gh "$@"
    fi
)

cleanup_release_temp() {
    if [[ -n "${RELEASE_TEMP_DIR:-}" ]]; then
        rm -rf -- "$RELEASE_TEMP_DIR"
    fi
}
