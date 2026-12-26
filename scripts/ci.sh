#!/usr/bin/env bash
# Local CI in gate order. Every gate must pass before a push. Every cargo step
# is `--locked`: a lock that does not match Cargo.toml is a failure, never an
# update.
#
# Usage:
#   scripts/ci.sh                                  Run all phases across workspace
#   scripts/ci.sh --fast                           Run lint/checks + unit/bin tests
#   scripts/ci.sh --phase <lint|test|release|all>  Run one phase (default: all)
#   scripts/ci.sh --scope <all|efb|sim|affected>   Limit checks to EFB/sim/changed closure
#   scripts/ci.sh --base <ref>                     Git base ref for `--scope affected`
set -euo pipefail
cd "$(dirname "$0")/.."

mode="all"
scope="all"
base_ref=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --fast)
            mode="fast"
            shift
            ;;
        --phase)
            if [[ $# -lt 2 ]]; then
                echo "usage: $0 [--fast | --phase <all|lint|test|release>] [--scope <all|efb|sim|affected>] [--base <ref>]" >&2
                exit 2
            fi
            mode="$2"
            shift 2
            ;;
        --scope)
            if [[ $# -lt 2 ]]; then
                echo "usage: $0 [--fast | --phase <all|lint|test|release>] [--scope <all|efb|sim|affected>] [--base <ref>]" >&2
                exit 2
            fi
            scope="$2"
            shift 2
            ;;
        --base)
            if [[ $# -lt 2 ]]; then
                echo "usage: $0 [--fast | --phase <all|lint|test|release>] [--scope <all|efb|sim|affected>] [--base <ref>]" >&2
                exit 2
            fi
            base_ref="$2"
            shift 2
            ;;
        *)
            echo "unknown option: $1" >&2
            echo "usage: $0 [--fast | --phase <all|lint|test|release>] [--scope <all|efb|sim|affected>] [--base <ref>]" >&2
            exit 2
            ;;
    esac
done

gate() {
    echo "==> $*"
    "$@"
}

run_static_gates() {
    if command -v mdbook >/dev/null 2>&1; then
        gate mdbook build book
    fi
    for check in scripts/check-*.sh; do
        gate "$check"
    done
    gate scripts/use-local-siblings.test.sh
    gate scripts/ci-scope.test.sh
}

SIM_EXCLUDES=(
    --exclude aircraft-registry
    --exclude flightdeck-briefing
    --exclude flightdeck-core
    --exclude flightdeck-link
    --exclude flightdeck-map
    --exclude flightdeck-notam
    --exclude flightdeck-ownship
    --exclude flightdeck-planning
    --exclude flightdeck-store
    --exclude icao-fpl
)

RESOLVED_MODE="$scope"
AFFECTED_PACKAGES=()
SIM_MAPLIBRE_EFB_ONLY="false"

if [[ "$scope" == "affected" ]]; then
    scope_args=()
    [[ -n "$base_ref" ]] && scope_args+=(--base "$base_ref")
    scope_json="$(python3 scripts/ci-scope.py ${scope_args[@]+"${scope_args[@]}"})"
    echo "==> affected CI scope: $scope_json"
    eval "$(python3 - "$scope_json" <<'PY'
import json, shlex, sys
data = json.loads(sys.argv[1])
print(f"RESOLVED_MODE={shlex.quote(data['mode'])}")
print("SIM_MAPLIBRE_EFB_ONLY=" + ("true" if data.get("sim_maplibre_efb_only") else "false"))
pkgs = " ".join(shlex.quote(p) for p in data.get("packages", []))
print(f"AFFECTED_PACKAGES=({pkgs})")
PY
)"
fi

run_lint_all() {
    gate scripts/fmt.sh --check
    gate scripts/check-sibling-sources.sh
    gate cargo clippy --workspace --all-targets --locked -- -D warnings
    gate cargo clippy --workspace --target wasm32-unknown-unknown --locked -- -D warnings
    gate cargo check -p sim-scenario --no-default-features --locked
    gate cargo check -p sim-avionics-panel --locked
    RUSTDOCFLAGS="-D missing_docs -D rustdoc::broken_intra_doc_links" gate cargo doc --workspace --no-deps --locked
    run_static_gates
}

run_lint_efb() {
    gate flightdeck/ci.sh --phase lint
    local extra_flags=(-p sim-maplibre)
    for pkg in ${AFFECTED_PACKAGES[@]+"${AFFECTED_PACKAGES[@]}"}; do
        extra_flags+=(-p "$pkg")
    done
    gate cargo fmt --check "${extra_flags[@]}"
    gate cargo clippy "${extra_flags[@]}" --all-targets --locked -- -D warnings
    gate cargo clippy "${extra_flags[@]}" --target wasm32-unknown-unknown --locked -- -D warnings
    RUSTDOCFLAGS="-D missing_docs -D rustdoc::broken_intra_doc_links" \
        gate cargo doc "${extra_flags[@]}" --no-deps --locked
    gate cargo check -p simulate-app --locked
    run_static_gates
}

is_affected() {
    printf '%s\n' ${AFFECTED_PACKAGES[@]+"${AFFECTED_PACKAGES[@]}"} | grep -qx "$1"
}

run_test_efb() {
    gate flightdeck/ci.sh --phase test
    if ! is_affected sim-maplibre; then
        gate cargo test -p sim-maplibre --lib --locked efb_map
    fi
    for pkg in ${AFFECTED_PACKAGES[@]+"${AFFECTED_PACKAGES[@]}"}; do
        gate cargo test -p "$pkg" --all-targets --locked
    done
}

run_release_efb() {
    gate flightdeck/ci.sh --phase release
    local rel_flags=(-p sim-maplibre)
    for pkg in ${AFFECTED_PACKAGES[@]+"${AFFECTED_PACKAGES[@]}"}; do
        rel_flags+=(-p "$pkg")
    done
    gate cargo build "${rel_flags[@]}" --release --locked
    if is_affected simulate-app; then
        (cd apps/simulate-app && gate trunk build --release --locked)
    fi
}

run_lint_sim() {
    gate scripts/fmt.sh --check
    gate cargo clippy --workspace "${SIM_EXCLUDES[@]}" --all-targets --locked -- -D warnings
    gate cargo clippy --workspace "${SIM_EXCLUDES[@]}" --target wasm32-unknown-unknown --locked -- -D warnings
    gate cargo check -p sim-scenario --no-default-features --locked
    gate cargo check -p sim-avionics-panel --locked
    RUSTDOCFLAGS="-D missing_docs -D rustdoc::broken_intra_doc_links" \
        gate cargo doc --workspace "${SIM_EXCLUDES[@]}" --no-deps --locked
    run_static_gates
}

run_lint_packages() {
    local pkg_flags=()
    for pkg in "${AFFECTED_PACKAGES[@]}"; do
        pkg_flags+=(-p "$pkg")
    done
    gate cargo fmt --check "${pkg_flags[@]}"
    gate cargo clippy "${pkg_flags[@]}" --all-targets --locked -- -D warnings
    gate cargo clippy "${pkg_flags[@]}" --target wasm32-unknown-unknown --locked -- -D warnings
    RUSTDOCFLAGS="-D missing_docs -D rustdoc::broken_intra_doc_links" \
        gate cargo doc "${pkg_flags[@]}" --no-deps --locked
    run_static_gates
}

run_test_packages() {
    local other_flags=()
    local has_sim_maplibre=0
    for pkg in "${AFFECTED_PACKAGES[@]}"; do
        if [[ "$pkg" == "sim-maplibre" && "$SIM_MAPLIBRE_EFB_ONLY" == "true" ]]; then
            has_sim_maplibre=1
        else
            other_flags+=(-p "$pkg")
        fi
    done
    if [[ ${#other_flags[@]} -gt 0 ]]; then
        gate cargo test "${other_flags[@]}" --all-targets --locked
    fi
    if [[ "$has_sim_maplibre" -eq 1 ]]; then
        gate cargo test -p sim-maplibre --lib --locked efb_map
    fi
}

run_release_packages() {
    local pkg_flags=()
    for pkg in "${AFFECTED_PACKAGES[@]}"; do
        pkg_flags+=(-p "$pkg")
    done
    gate cargo build "${pkg_flags[@]}" --release --locked
}

run_lint_docs() {
    gate scripts/check-docs.sh
    gate scripts/check-structure.sh
    if command -v mdbook >/dev/null 2>&1; then
        gate mdbook build book
    fi
}

run_lint_phase() {
    # Most checks need it, and they run after the long builds.
    if ! python3 -c 'import tomllib'; then
        echo "ci: python3 must be Python 3.11 or later; see Prerequisites in README.md" >&2
        exit 2
    fi
    case "$RESOLVED_MODE" in
        all) run_lint_all ;;
        efb) run_lint_efb ;;
        sim) run_lint_sim ;;
        packages) run_lint_packages ;;
        docs) run_lint_docs ;;
        *) echo "unknown resolved scope: $RESOLVED_MODE" >&2; exit 2 ;;
    esac
}

run_test_phase() {
    case "$RESOLVED_MODE" in
        all) gate cargo test --workspace --all-targets --locked ;;
        efb) run_test_efb ;;
        sim) gate cargo test --workspace "${SIM_EXCLUDES[@]}" --all-targets --locked ;;
        packages) run_test_packages ;;
        docs) echo "==> docs scope: skipping Rust test phase" ;;
        *) echo "unknown resolved scope: $RESOLVED_MODE" >&2; exit 2 ;;
    esac
}

run_release_phase() {
    case "$RESOLVED_MODE" in
        all)
            gate cargo build --workspace --release --locked
            (cd apps/simulate-app && gate trunk build --release --locked)
            ;;
        efb) run_release_efb ;;
        sim)
            gate cargo build --workspace "${SIM_EXCLUDES[@]}" --release --locked
            (cd apps/simulate-app && gate trunk build --release --locked)
            ;;
        packages)
            run_release_packages
            if is_affected simulate-app; then
                (cd apps/simulate-app && gate trunk build --release --locked)
            fi
            ;;
        docs) echo "==> docs scope: skipping release phase" ;;
        *) echo "unknown resolved scope: $RESOLVED_MODE" >&2; exit 2 ;;
    esac
}

case "$mode" in
    all)
        run_lint_phase
        run_test_phase
        run_release_phase
        ;;
    fast)
        run_lint_phase
        if [[ "$RESOLVED_MODE" == "all" ]]; then
            gate cargo test --workspace --lib --bins --locked
        else
            run_test_phase
        fi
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

echo "==> all gates passed ($mode, scope=$RESOLVED_MODE)"
