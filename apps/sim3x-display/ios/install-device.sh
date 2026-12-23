#!/usr/bin/env bash
# Builds the Sim3X display and installs it on an iPad or an iPhone that is connected or on
# this network: the first iPad found, or the device given.
#
# Usage: install-device.sh [device identifier]
#
# DEVELOPMENT_TEAM and BUNDLE_ID take the place of the ones in project.yml.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
built="$(cd "$here/../../.." && pwd)/target/sim3x-device"
device="${1:-$(xcrun devicectl list devices 2>/dev/null |
    awk '/connected|available/ && /iPad/ { for (i = 1; i <= NF; i++) if ($i ~ /^[0-9A-Fa-f-]{24,}$/) { print $i; exit } }')}"
if [ -z "$device" ]; then
    echo "No iPad found; connect one or give its identifier (xcrun devicectl list devices)." >&2
    exit 1
fi

xcodegen --quiet --spec "$here/project.yml"
xcodebuild -quiet -project "$here/Sim3XDisplay.xcodeproj" -scheme Sim3XDisplay \
    -configuration Release -destination "generic/platform=iOS" -derivedDataPath "$built/derived" \
    -allowProvisioningUpdates \
    ${DEVELOPMENT_TEAM:+DEVELOPMENT_TEAM="$DEVELOPMENT_TEAM"} \
    ${BUNDLE_ID:+PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_ID"} build
xcrun devicectl device install app --device "$device" \
    "$built/derived/Build/Products/Release-iphoneos/Sim3X.app"
xcrun devicectl device process launch --device "$device" \
    "${BUNDLE_ID:-systems.sokoly.sim3x-display}"
