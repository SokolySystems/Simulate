#!/usr/bin/env bash
# Build FlightDeckPad and install it on connected iPads.
#
#   flightdeck/install-ipad.sh                       # every connected iPad, project.yml signing
#   flightdeck/install-ipad.sh <udid> [<udid> ...]   # these devices only
#
# Environment (all optional):
#   DEVELOPMENT_TEAM   signing team ID (default: the team in project.yml)
#   BUNDLE_ID          bundle identifier (default: the one in project.yml). With a free
#                      Apple ID use your own, e.g. com.<you>.flightdeck.dev.
#   CONFIGURATION      Debug | Release (default: Release)
#   FLIGHTBAG_DIST     a local Flightbag dist/cycles/<date> directory; newer packs and
#                      chart packs there are staged over the release downloads
#   LINKPROBE_LOCAL_XCCONFIG  avionics-link LinkProbe Local.xcconfig holding the Garmin
#                      Connext ACCESSORY_* values (default: ../avionics-link/...)
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
XCF_DIR="${REPO_ROOT}/target/flightdeck-ffi/FlightDeckFFI.xcframework"
RES_DIR="${REPO_ROOT}/target/ipad-bundle-resources"
CONFIGURATION="${CONFIGURATION:-Release}"
DERIVED="${REPO_ROOT}/target/ipad-derived"
APP_BUNDLE="${DERIVED}/Build/Products/${CONFIGURATION}-iphoneos/FlightDeckPad.app"
PROJECT_BUNDLE_ID="com.sokolysystems.visionsvs.pad"
BUNDLE_ID="${BUNDLE_ID:-${PROJECT_BUNDLE_ID}}"
LINKPROBE_LOCAL_XCCONFIG="${LINKPROBE_LOCAL_XCCONFIG:-${REPO_ROOT}/../avionics-link/app/LinkProbe/Config/Local.xcconfig}"
PAD_LOCAL_XCCONFIG="${REPO_ROOT}/flightdeck/App/Config/Local.xcconfig"

if [[ $# -gt 0 ]]; then
  DEVICE_UDIDS=("$@")
else
  DEVICE_UDIDS=()
  while IFS= read -r udid; do
    DEVICE_UDIDS+=("${udid}")
  done < <(xcrun devicectl list devices 2>/dev/null \
    | awk '/connected/ && /iPad/ { for (i = 1; i <= NF; i++) if ($i ~ /^[0-9A-Fa-f-]{24,}$/) print $i }')
  if [[ ${#DEVICE_UDIDS[@]} -eq 0 ]]; then
    echo "No connected iPad found; connect one or pass UDIDs as arguments." >&2
    exit 2
  fi
fi

if [[ ! -d "${XCF_DIR}" ]]; then
  echo "==> Building FlightDeckFFI.xcframework..."
  "${REPO_ROOT}/flightdeck/build-xcframework.sh"
fi

if [[ -f "${LINKPROBE_LOCAL_XCCONFIG}" ]] && ! grep -q '^ACCESSORY_' "${PAD_LOCAL_XCCONFIG}" 2>/dev/null; then
  mkdir -p "$(dirname "${PAD_LOCAL_XCCONFIG}")"
  grep '^ACCESSORY_' "${LINKPROBE_LOCAL_XCCONFIG}" >> "${PAD_LOCAL_XCCONFIG}" || true
  chmod 600 "${PAD_LOCAL_XCCONFIG}"
  echo "==> Staged local Garmin Connext CXP credentials into gitignored Config/Local.xcconfig"
fi

echo "==> Staging bundle resources..."
"${REPO_ROOT}/flightdeck/scripts/fetch-bundle-resources.sh" --with-generated

if [[ -n "${FLIGHTBAG_DIST:-}" && -d "${FLIGHTBAG_DIST}" ]]; then
  for f in airspace.pmtiles cifp_procedures.bin dtpp_plates.bin \
    vfr_sectional.pmtiles vfr_terminal.pmtiles ifr_low.pmtiles ifr_high.pmtiles \
    airport_surface.pmtiles airport_surface_svs.json \
    cifp_faa_cifp.json dtpp_faa_dtpp.json \
    chart_faa_vfr_sectional.json chart_faa_vfr_terminal.json chart_faa_ifr_low.json chart_faa_ifr_high.json; do
    if [[ -f "${FLIGHTBAG_DIST}/${f}" && ( ! -f "${RES_DIR}/${f}" || "${FLIGHTBAG_DIST}/${f}" -nt "${RES_DIR}/${f}" ) ]]; then
      echo "==> Staging ${f} from ${FLIGHTBAG_DIST}"
      cp -f "${FLIGHTBAG_DIST}/${f}" "${RES_DIR}/${f}"
    fi
  done
  if [[ -f "${FLIGHTBAG_DIST}/manifest.json" && ( ! -f "${RES_DIR}/flightbag_nasr_manifest.json" || "${FLIGHTBAG_DIST}/manifest.json" -nt "${RES_DIR}/flightbag_nasr_manifest.json" ) ]]; then
    cp -f "${FLIGHTBAG_DIST}/manifest.json" "${RES_DIR}/flightbag_nasr_manifest.json"
  fi
fi
if [[ ( ! -f "${RES_DIR}/airport_surface.pmtiles" || ! -f "${RES_DIR}/airport_surface_svs.json" ) && -f "${HOME}/Flightbag/scripts/build-airport-surface.py" ]]; then
  echo "==> Building airport surface PMTiles & SVS pack..."
  python3 "${HOME}/Flightbag/scripts/build-airport-surface.py" --out-dir "${RES_DIR}"
fi

XCODE_PROFILES_DIR="${HOME}/Library/Developer/Xcode/UserData/Provisioning Profiles"
mkdir -p "${XCODE_PROFILES_DIR}"
shopt -s nullglob
for dl_prof in "${HOME}"/Downloads/*.mobileprovision; do
  prof_uuid="$(security cms -D -i "${dl_prof}" 2>/dev/null | plutil -extract UUID raw -o - - 2>/dev/null || true)"
  if [[ -n "${prof_uuid}" && ! -f "${XCODE_PROFILES_DIR}/${prof_uuid}.mobileprovision" ]]; then
    echo "==> Importing downloaded provisioning profile ${dl_prof} (${prof_uuid})..."
    cp -f "${dl_prof}" "${XCODE_PROFILES_DIR}/${prof_uuid}.mobileprovision"
  fi
done
shopt -u nullglob

SIGNING=()
[[ -n "${DEVELOPMENT_TEAM:-}" ]] && SIGNING+=("DEVELOPMENT_TEAM=${DEVELOPMENT_TEAM}")
[[ "${BUNDLE_ID}" != "${PROJECT_BUNDLE_ID}" ]] && SIGNING+=("PRODUCT_BUNDLE_IDENTIFIER=${BUNDLE_ID}")

echo "==> Building signed ${CONFIGURATION} FlightDeckPad.app (bundle ${BUNDLE_ID})..."
(
  cd "${REPO_ROOT}/flightdeck/App"
  xcodegen generate
  xcodebuild \
    -project FlightDeck.xcodeproj \
    -scheme FlightDeckPad \
    -configuration "${CONFIGURATION}" \
    -destination "platform=iOS,id=${DEVICE_UDIDS[0]}" \
    -derivedDataPath "${DERIVED}" \
    -allowProvisioningUpdates \
    ${SIGNING[@]+"${SIGNING[@]}"} \
    build
)

EXIT_STATUS=0
for UDID in "${DEVICE_UDIDS[@]}"; do
  echo "==> Installing FlightDeckPad.app onto device ${UDID}..."
  if xcrun devicectl --timeout 180 device install app --device "${UDID}" "${APP_BUNDLE}"; then
    echo "==> Installed on ${UDID}. Launching ${BUNDLE_ID}..."
    xcrun devicectl --timeout 8 device process launch --terminate-existing --device "${UDID}" "${BUNDLE_ID}" \
      || echo "App installed on ${UDID}; unlock the iPad (and trust the developer once) to launch it."
  else
    echo "WARN: devicectl install failed on ${UDID}"
    EXIT_STATUS=1
  fi
done
exit "${EXIT_STATUS}"
