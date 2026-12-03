#!/usr/bin/env bash
# Builds Sokoly EFB product artifacts (`--xcframework`, `--swift-test`, or `--ipad [UDID]`).
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:---xcframework}"
shift || true

cd "$repo_root"
./scripts/check-architecture.sh

case "$mode" in
    --xcframework)
        "$repo_root/apps/flightdeck/build-xcframework.sh"
        ;;
    --swift-test)
        "$repo_root/apps/flightdeck/build-xcframework.sh"
        swift test --package-path "$repo_root/apps/flightdeck/swift/FlightDeckKit" "$@"
        ;;
    --ipad)
        "$repo_root/apps/flightdeck/build-xcframework.sh"
        "$repo_root/apps/flightdeck/install-ipad.sh" "$@"
        ;;
    *)
        echo "usage: $0 [--xcframework|--swift-test [swift-test-args]|--ipad [UDID...]]" >&2
        exit 2
        ;;
esac
