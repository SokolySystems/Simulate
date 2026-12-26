#!/usr/bin/env bash
# Formats every package of the workspace, some at a time. `cargo fmt` hands the full path of
# each target's root file to one rustfmt command, which is longer than Windows allows when
# the checkout has a long path.
#
# Usage:
#   scripts/fmt.sh            Format the workspace
#   scripts/fmt.sh --check    Fail if a file is not formatted
set -euo pipefail
cd "$(dirname "$0")/.."

# Two words for each package, so 20 packages in a command. xargs runs every group and
# fails if one of them does.
cargo metadata --no-deps --format-version 1 --locked |
    python3 -X utf8 -I -c '
import json, sys
names = sorted(package["name"] for package in json.load(sys.stdin)["packages"])
sys.stdout.buffer.write("".join(f"-p\n{name}\n" for name in names).encode())
' |
    xargs -n 40 cargo fmt "$@"
