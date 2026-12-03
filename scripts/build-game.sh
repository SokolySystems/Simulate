#!/usr/bin/env bash
# Builds the Simulate game/simulator application artifacts (`--native`, `--wasm`, or `--all`).
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:---all}"

cd "$repo_root"
./scripts/check-architecture.sh

case "$mode" in
    --native)
        cargo build --release -p simulate-app
        ;;
    --wasm)
        (cd "$repo_root/apps/simulate-app" && trunk build --release)
        ;;
    --all)
        cargo build --release -p simulate-app
        (cd "$repo_root/apps/simulate-app" && trunk build --release)
        ;;
    *)
        echo "usage: $0 [--all|--native|--wasm]" >&2
        exit 2
        ;;
esac
