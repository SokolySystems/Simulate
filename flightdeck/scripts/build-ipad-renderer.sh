#!/usr/bin/env bash
# The iPad static library must understand the very same style properties as the
# workspace renderer. Build both iOS slices from the Cargo-pinned MapLibre tree.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
out="$root/target/flightdeck-maplibre"
cd "$root"
read -r url rev < <(python3 - <<'PY'
import tomllib
with open("Cargo.toml","rb") as f:
    dep = tomllib.load(f)["workspace"]["dependencies"]["maplibre"]
print(dep["git"], dep["rev"])
PY
)
[[ "$rev" =~ ^[a-f0-9]{40}$ ]] || { echo "Missing MapLibre revision" >&2; exit 1; }
src="$out/source-$rev"
if [[ ! -d "$src" ]]; then
    mkdir -p "$out"
    work="$(mktemp -d "$out/.source.XXXXXX")"
    trap '\rm -rf "$work"' EXIT
    # An archive keeps Cargo.lock and build products out of user checkouts.
    repo=""
    for path in "$root/../${url##*/}" "${CARGO_HOME:-$HOME/.cargo}"/git/checkouts/"${url##*/}"-*"/${rev:0:7}"; do
        if git -C "$path" cat-file -e "$rev^{commit}" 2>/dev/null; then
            repo="$path"
            break
        fi
    done
    if [[ -z "$repo" ]]; then
        repo="$work/git"
        git init -q --bare "$repo"
        git -C "$repo" fetch --quiet --depth=1 "$url" "$rev"
    fi
    mkdir "$work/src"
    git -C "$repo" archive "$rev" | tar -xf - -C "$work/src"
    mv "$work/src" "$src"
fi

apple="$src/apple/visionos"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
    echo "==> Building iPad MapLibre $rev ($target)"
    cargo build --release --target "$target" --target-dir "$out/target" \
        --manifest-path "$apple/Cargo.toml"
done
cp -f "$apple/maplibre_visionos.h" "$out/"
