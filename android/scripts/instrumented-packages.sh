#!/usr/bin/env bash

# Application IDs are independent of source namespaces and test-module IDs.
instrumented_app_package() {
    case "$1" in
        prod) printf '%s\n' 'io.github.alexindigo.krtek' ;;
        devmole|stagemole) printf 'io.github.alexindigo.krtek.%s\n' "$1" ;;
        *) echo "Error: Unsupported application infra flavor: $1" >&2; return 1 ;;
    esac
}

instrumented_test_package() {
    case "$1" in
        app) printf '%s\n' 'io.github.alexindigo.krtek.test' ;;
        mockapi|e2e|benchmark) printf 'net.mullvad.mullvadvpn.test.%s\n' "$1" ;;
        *) echo "Error: Unsupported test type: $1" >&2; return 1 ;;
    esac
}
