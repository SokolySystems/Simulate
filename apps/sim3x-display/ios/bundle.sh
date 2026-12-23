#!/usr/bin/env bash
# Builds the Sim3X display for an iPad or an iPhone and puts it into an app bundle.
#
# Usage: bundle.sh simulator|device [cargo build arguments]
#
# Prints the path of the bundle. One for the simulator is signed to run there; one for a
# device is signed by the Xcode project beside this script, which needs the developer's
# certificate.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
# The least system the display runs on, and the SDK its executable is marked as linked with.
# From SDK 27 on the system ends an app at its start unless it uses scenes, which the window
# library does not.
least=17.0
sdk=26.0

case "${1:-}" in
simulator) target=aarch64-apple-ios-sim platform=iossim ;;
device) target=aarch64-apple-ios platform=ios ;;
*)
    echo "usage: bundle.sh simulator|device [cargo build arguments]" >&2
    exit 2
    ;;
esac
shift

built="$(cd "$here/.." && IPHONEOS_DEPLOYMENT_TARGET="$least" cargo build -p sim3x-display \
    --target "$target" --message-format=json-render-diagnostics "$@" |
    sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1)"
bundle="$(dirname "$built")/Sim3X.app"
rm -rf "$bundle"
mkdir -p "$bundle"
vtool -set-build-version "$platform" "$least" "$sdk" -replace \
    -output "$bundle/sim3x-display" "$built" 2>/dev/null
chmod +x "$bundle/sim3x-display"
cp "$here/Info.plist" "$bundle/Info.plist"
if [ "$platform" = iossim ]; then
    codesign --force --sign - "$bundle" 2>/dev/null
fi
echo "$bundle"
