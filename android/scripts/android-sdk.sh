#!/usr/bin/env bash

# Shared SDK lookup and APK manifest preflight. Sourced by Android tooling.
ANDROID_SDK_HELPER_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"

android_sdk_tool() {
    local name="$1" sdk candidate
    for sdk in "${ANDROID_SDK_ROOT:-}" "${ANDROID_HOME:-}"; do
        [[ -n "$sdk" ]] || continue
        for candidate in "$sdk/cmdline-tools/latest/bin/$name" \
            "$sdk"/cmdline-tools/*/bin/"$name" "$sdk/tools/bin/$name" \
            "$sdk"/build-tools/*/"$name"; do
            if [[ -f "$candidate" && -x "$candidate" ]]; then
                printf '%s\n' "$candidate"
                return 0
            fi
        done
    done
    if command -v "$name"; then
        return 0
    fi
    echo "Error: $name is required; install Android SDK command-line tools (apkanalyzer) and build-tools (apksigner), and set ANDROID_SDK_ROOT, ANDROID_HOME or PATH." >&2
    return 1
}

validate_apk_manifest() {
    local analyzer="$1" apk="$2" expected_package="$3" expected_target="${4:-}"
    local actual_package manifest_xml
    if [[ ! -f "$apk" ]]; then
        echo "Error: APK does not exist: $apk" >&2
        return 1
    fi
    actual_package=$("$analyzer" manifest application-id "$apk") || return 1
    if [[ "$actual_package" != "$expected_package" ]]; then
        echo "Error: $apk has package '$actual_package', expected '$expected_package'." >&2
        return 1
    fi
    manifest_xml=$("$analyzer" manifest print "$apk") || return 1
    python3 "$ANDROID_SDK_HELPER_DIR/apk-manifest.py" \
        "$expected_package" "$expected_target" <<< "$manifest_xml"
}
