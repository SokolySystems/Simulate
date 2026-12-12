#!/usr/bin/env bash
set -euo pipefail

if [[ $# -gt 0 ]]; then
  DEVICE_UDIDS=("$@")
else
  DEVICE_UDIDS=(
    "00008132-001139CA2685001C"
    "8f2c27b13e027f5444215d3e14394c121ea5ad97"
  )
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
XCF_DIR="${REPO_ROOT}/target/flightdeck-ffi/FlightDeckFFI.xcframework"
RES_DIR="${REPO_ROOT}/target/ipad-bundle-resources"
APP_BUNDLE="${REPO_ROOT}/target/ipad-derived/Build/Products/Release-iphoneos/FlightDeckPad.app"
BUNDLE_ID="com.sokolysystems.visionsvs.pad"
FLIGHTBAG_DIST="/Users/fangluo/Flightbag/dist/cycles/2026-10-29"
FLIGHTBAG_NASR_ZIP="/Users/fangluo/Flightbag/data/cache/2026-10-29/28DaySubscription_Effective_2026-10-29.zip"
FLIGHTBAG_STYLE="/Users/fangluo/Flightbag/styles/airspace_vfr_sectional.json"
LINKPROBE_LOCAL_XCCONFIG="/Users/fangluo/avionics-link/app/LinkProbe/Config/Local.xcconfig"
PAD_LOCAL_XCCONFIG="${REPO_ROOT}/flightdeck/App/Config/Local.xcconfig"

if [[ ! -d "${XCF_DIR}" ]]; then
  echo "==> Building FlightDeckFFI.xcframework..."
  "${REPO_ROOT}/flightdeck/build-xcframework.sh"
fi

if [[ -f "${LINKPROBE_LOCAL_XCCONFIG}" && ! -f "${PAD_LOCAL_XCCONFIG}" ]]; then
  mkdir -p "$(dirname "${PAD_LOCAL_XCCONFIG}")"
  grep '^ACCESSORY_' "${LINKPROBE_LOCAL_XCCONFIG}" > "${PAD_LOCAL_XCCONFIG}" || true
  chmod 600 "${PAD_LOCAL_XCCONFIG}"
  echo "==> Staged local Garmin Connext CXP credentials into gitignored Config/Local.xcconfig"
fi

mkdir -p "${RES_DIR}"
if [[ -d "${FLIGHTBAG_DIST}" ]]; then
  for f in airspace.pmtiles vfr_sectional.pmtiles vfr_terminal.pmtiles ifr_low.pmtiles ifr_high.pmtiles cifp_procedures.bin dtpp_plates.bin airport_surface.pmtiles airport_surface_svs.json; do
    # Preserve newer AIRAC packs already staged in target/ipad-bundle-resources (e.g. AIRAC 2612 downloads).
    if [[ ( ! -f "${RES_DIR}/${f}" || "${FLIGHTBAG_DIST}/${f}" -nt "${RES_DIR}/${f}" ) && -f "${FLIGHTBAG_DIST}/${f}" ]]; then
      echo "==> Staging offline pack ${f}..."
      cp -f "${FLIGHTBAG_DIST}/${f}" "${RES_DIR}/${f}"
    fi
  done
fi
if [[ ( ! -f "${RES_DIR}/nasr_waypoints.bin" || "${REPO_ROOT}/flightdeck/scripts/build-nasr-waypoints.py" -nt "${RES_DIR}/nasr_waypoints.bin" ) && -f "${FLIGHTBAG_NASR_ZIP}" ]]; then
  echo "==> Building offline NASR waypoint index..."
  python3 "${REPO_ROOT}/flightdeck/scripts/build-nasr-waypoints.py" "${FLIGHTBAG_NASR_ZIP}" "${RES_DIR}/nasr_waypoints.bin"
fi
if [[ ! -f "${RES_DIR}/airport_beacons.json" ]]; then
  echo "==> Fetching surveyed FAA airport beacons (AM_Beacon)..."
  python3 "${REPO_ROOT}/flightdeck/scripts/build-airport-beacons.py" "${RES_DIR}/airport_beacons.json" || true
fi
if [[ ! -f "${RES_DIR}/world_basemap.pmtiles" || ! -d "${RES_DIR}/fonts/Noto Sans Regular" ]]; then
  echo "==> Building offline global OpenMapTiles basemap (z0..z5) & bundled Noto Sans glyphs..."
  python3 "${REPO_ROOT}/flightdeck/scripts/build-offline-basemap.py" "${RES_DIR}/world_basemap.pmtiles" "${RES_DIR}/fonts"
fi
if [[ ! -f "${RES_DIR}/svs_buildings_nj_nyc.pmtiles" ]]; then
  echo "==> Building local NJ/NYC tiered SVS 3D buildings PMTiles..."
  uv run --with duckdb python3 "${REPO_ROOT}/flightdeck/scripts/build-svs-buildings.py" "${RES_DIR}/svs_buildings_nj_nyc.pmtiles"
fi
if [[ ! -f "${RES_DIR}/airport_surface.pmtiles" && -f "${HOME}/Flightbag/scripts/build-airport-surface.py" ]]; then
  echo "==> Building airport surface PMTiles & SVS pack..."
  python3 "${HOME}/Flightbag/scripts/build-airport-surface.py" --out-dir "${RES_DIR}"
fi
if [[ -d "${FLIGHTBAG_DIST}" ]]; then
  # Only seed manifests if missing or older than FLIGHTBAG_DIST so newer AIRAC 2612 JSONs stay intact.
  [[ -f "${FLIGHTBAG_DIST}/manifest.json" && ( ! -f "${RES_DIR}/flightbag_nasr_manifest.json" || "${FLIGHTBAG_DIST}/manifest.json" -nt "${RES_DIR}/flightbag_nasr_manifest.json" ) ]] && cp -f "${FLIGHTBAG_DIST}/manifest.json" "${RES_DIR}/flightbag_nasr_manifest.json"
  [[ -f "${FLIGHTBAG_DIST}/cifp_faa_cifp.json" && ( ! -f "${RES_DIR}/cifp_faa_cifp.json" || "${FLIGHTBAG_DIST}/cifp_faa_cifp.json" -nt "${RES_DIR}/cifp_faa_cifp.json" ) ]] && cp -f "${FLIGHTBAG_DIST}/cifp_faa_cifp.json" "${RES_DIR}/cifp_faa_cifp.json"
  [[ -f "${FLIGHTBAG_DIST}/dtpp_faa_dtpp.json" && ( ! -f "${RES_DIR}/dtpp_faa_dtpp.json" || "${FLIGHTBAG_DIST}/dtpp_faa_dtpp.json" -nt "${RES_DIR}/dtpp_faa_dtpp.json" ) ]] && cp -f "${FLIGHTBAG_DIST}/dtpp_faa_dtpp.json" "${RES_DIR}/dtpp_faa_dtpp.json"
  for cj in chart_faa_vfr_sectional.json chart_faa_vfr_terminal.json chart_faa_ifr_low.json chart_faa_ifr_high.json; do
    [[ -f "${FLIGHTBAG_DIST}/${cj}" && ( ! -f "${RES_DIR}/${cj}" || "${FLIGHTBAG_DIST}/${cj}" -nt "${RES_DIR}/${cj}" ) ]] && cp -f "${FLIGHTBAG_DIST}/${cj}" "${RES_DIR}/${cj}"
  done
fi
cp -f "${FLIGHTBAG_STYLE}" "${RES_DIR}/airspace_vfr_sectional.json"
find "${RES_DIR}" -type d -exec chmod 755 {} +
find "${RES_DIR}" -type f -exec chmod 644 {} +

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

echo "==> Building signed Release FlightDeckPad.app..."
(
  cd "${REPO_ROOT}/flightdeck/App"
  xcodegen generate
  BUILT_WITH_DEVICE_DEST=0
  DEV_LIST_OUT="$(xcrun devicectl list devices 2>/dev/null || true)"
  for REG_UDID in "${DEVICE_UDIDS[@]}"; do
    if printf '%s\n' "${DEV_LIST_OUT}" | grep "${REG_UDID}.*connected" >/dev/null 2>&1; then
      if xcodebuild \
        -project FlightDeck.xcodeproj \
        -scheme FlightDeckPad \
        -configuration Release \
        -destination "platform=iOS,id=${REG_UDID}" \
        -derivedDataPath "${REPO_ROOT}/target/ipad-derived" \
        -allowProvisioningUpdates \
        build; then
        BUILT_WITH_DEVICE_DEST=1
      fi
      break
    fi
  done
  if [[ "${BUILT_WITH_DEVICE_DEST}" -eq 0 ]]; then
    xcodebuild \
      -project FlightDeck.xcodeproj \
      -scheme FlightDeckPad \
      -configuration Release \
      -destination 'generic/platform=iOS' \
      -derivedDataPath "${REPO_ROOT}/target/ipad-derived" \
      -allowProvisioningUpdates \
      build
  fi
)

EXIT_STATUS=0
for UDID in "${DEVICE_UDIDS[@]}"; do
  echo "==> Installing FlightDeckPad.app onto device ${UDID}..."
  if xcrun devicectl --timeout 180 device install app --device "${UDID}" "${APP_BUNDLE}"; then
    echo "==> Installed on ${UDID}. Launching ${BUNDLE_ID}..."
    xcrun devicectl --timeout 8 device process launch --terminate-existing --device "${UDID}" "${BUNDLE_ID}" \
      || echo "App installed on ${UDID}; unlock iPad screen to launch interactively."
  else
    echo "WARN: devicectl install failed on ${UDID}"
    EXIT_STATUS=1
  fi
done
exit "${EXIT_STATUS}"
