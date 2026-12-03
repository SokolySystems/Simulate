#!/usr/bin/env bash
# Local CI in gate order. Every gate must pass before a push. Every cargo step
# is `--locked`: a lock that does not match Cargo.toml is a failure, never an
# update.
#
# Usage:
#   scripts/ci.sh                  Run all phases (lint, test, release)
#   scripts/ci.sh --fast           Run lint/checks + unit/bin tests (`--lib --bins`)
#   scripts/ci.sh --phase <phase>  Run one phase: lint | test | release
set -euo pipefail
cd "$(dirname "$0")/.."

mode="all"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --fast)
            mode="fast"
            shift
            ;;
        --phase)
            if [[ $# -lt 2 ]]; then
                echo "usage: $0 [--fast | --phase <lint|test|release>]" >&2
                exit 2
            fi
            mode="$2"
            shift 2
            ;;
        *)
            echo "unknown option: $1" >&2
            echo "usage: $0 [--fast | --phase <lint|test|release>]" >&2
            exit 2
            ;;
    esac
done

gate() {
    echo "==> $*"
    "$@"
}

run_lint_phase() {
    gate cargo fmt --check
    gate scripts/check-sibling-sources.sh
    gate cargo clippy --workspace --all-targets --locked -- -D warnings
    gate cargo clippy --workspace --target wasm32-unknown-unknown --locked -- -D warnings
    gate cargo check -p sim-scenario --no-default-features --locked
    RUSTDOCFLAGS="-D missing_docs -D rustdoc::broken_intra_doc_links" gate cargo doc --workspace --no-deps --locked
    if command -v mdbook >/dev/null 2>&1; then
        gate mdbook build book
    fi
    for check in scripts/check-*.sh; do
        gate "$check"
    done
    gate scripts/use-local-siblings.test.sh
}

run_test_phase() {
    gate cargo test --workspace --all-targets --locked
}

run_release_phase() {
    gate cargo build --workspace --release --locked
    (cd apps/simulate-app && gate trunk build --release --locked)
}

case "$mode" in
    all)
        run_lint_phase
        run_test_phase
        run_release_phase
        ;;
    fast)
        run_lint_phase
        gate cargo test --workspace --lib --bins --locked
        ;;
    lint)
        run_lint_phase
        ;;
    test)
        run_test_phase
        ;;
    release)
        run_release_phase
        ;;
    *)
        echo "unknown phase: $mode (expected lint, test, or release)" >&2
        exit 2
        ;;
esac

echo "==> all gates passed ($mode)"
