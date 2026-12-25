#!/usr/bin/env bash
# Structural rules rustc and Clippy cannot express:
#   - no mod.rs, and no utils.rs / helpers.rs / common.rs modules
#   - no stray copies ("name 2.rs", *.bak, *.orig)
#   - at most 500 lines per .rs file; lib.rs at most 100 lines and starting
#     with a crate-level //! doc comment
#   - at most 80 lines per function (a brace-depth heuristic; braces inside
#     strings or comments can confuse it)
#   - no `+= 1` in production code: monotonic counters use wrapping_add
#   - each package states its licence, so that a licence check in a repository
#     that depends on it can read the licence from the manifest
# Usage: scripts/check-structure.sh [repo-root]
set -euo pipefail

root="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
cd "$root"

failures=0
fail() {
    echo "check-structure: $*" >&2
    failures=$((failures + 1))
}

tree_files() {
    # SwiftPM checks out third-party sources under each package's build directory.
    find . \( -path ./target -o -path ./.git -o -path '*/dist' -o -path ./book/build \
        -o -path ./.claude -o -path './flightdeck/swift/*/.build' \) -prune -o -type f "$@" -print | sort
}

while IFS= read -r file; do
    case "${file##*/}" in
        mod.rs) fail "$file: use name.rs + name/ instead of mod.rs" ;;
        utils.rs | helpers.rs | common.rs) fail "$file: name modules by domain" ;;
        # The awk below sees no line of an empty file.
        lib.rs) [ -s "$file" ] || fail "$file: must start with a //! crate doc comment" ;;
    esac
done < <(tree_files -name '*.rs')

while IFS= read -r file; do
    fail "$file: stray copy or backup file"
done < <(tree_files \( -name '* 2.*' -o -name '*.bak' -o -name '*.orig' \))

# One awk reads all the files. Starting programs for each file takes many minutes on Windows.
violations="$(tree_files -name '*.rs' | tr '\n' '\0' | xargs -0 awk '
    function end_file() {
        if (lib && lines > 100) print file ": " lines " lines (lib.rs limit 100)"
        if (!lib && lines > 500) print file ": " lines " lines (limit 500)"
    }
    FNR == 1 {
        end_file()
        file = FILENAME
        lib = file ~ /\/lib\.rs$/
        production = file !~ /\/tests\.rs$/ && file !~ /\/tests\//
        depth = 0
        in_fn = 0
        if (lib && $0 !~ /^\/\/!/) print file ": must start with a //! crate doc comment"
    }
    production && ($0 " ") ~ /\+= *1[^0-9.]/ && $0 !~ /^[[:space:]]*\/\// {
        print file ": \047+= 1\047 in production code; use wrapping_add(1) for counters"
        production = 0
    }
    !in_fn && /(^|[^[:alnum:]_])fn[ \t]+[A-Za-z_][A-Za-z0-9_]*/ { in_fn = 1; start = FNR; base = depth; opened = 0 }
    {
        lines = FNR
        line = $0
        opens = gsub(/\{/, "{", line)
        closes = gsub(/\}/, "}", line)
        depth += opens - closes
        if (in_fn && opens > 0) opened = 1
        if (in_fn && opened && depth <= base) {
            if (FNR - start + 1 > 80)
                printf "%s:%d: function has %d lines (limit 80)\n", file, start, FNR - start + 1
            in_fn = 0
        }
        if (in_fn && !opened && line ~ /;[ \t]*$/) in_fn = 0
    }
    END { end_file() }
')"
while IFS= read -r violation; do
    [ -z "$violation" ] || fail "$violation"
done <<< "$violations"

while IFS= read -r file; do
    grep -q '^\[package\]' "$file" || continue
    grep -qE '^license(\.workspace)? = ' "$file" || fail "$file: states no license"
done < <(tree_files -name Cargo.toml)

if [ "$failures" -gt 0 ]; then
    echo "check-structure: $failures violation(s)" >&2
    exit 1
fi
echo "check-structure: ok"
