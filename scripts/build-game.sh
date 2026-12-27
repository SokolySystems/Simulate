#!/usr/bin/env bash
# Builds the Simulate game/simulator application artifacts (`--native`, `--wasm`, or `--all`).
# On Windows, `--native` also puts Microsoft's shader compiler and its notices beside the program;
# hand all of them on together.
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:---all}"

cd "$repo_root"
./scripts/check-architecture.sh

build_native() {
    cargo build --release -p simulate
    case "$(uname -s)" in
        MINGW* | MSYS* | CYGWIN*)
            python3 scripts/fetch-dxc.py "${CARGO_TARGET_DIR:-target}/release"
            ;;
    esac
}

case "$mode" in
    --native)
        build_native
        ;;
    --wasm)
        (cd "$repo_root/apps/simulate-app" && trunk build --release)
        ;;
    --all)
        build_native
        (cd "$repo_root/apps/simulate-app" && trunk build --release)
        ;;
    *)
        echo "usage: $0 [--all|--native|--wasm]" >&2
        exit 2
        ;;
esac
