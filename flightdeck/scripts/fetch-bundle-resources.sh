#!/usr/bin/env bash
# Stage the files FlightDeckPad bundles into target/ipad-bundle-resources from a
# pinned Flightbag release, verifying sha256 where the release publishes one.
#
#   flightdeck/scripts/fetch-bundle-resources.sh            # required files only
#   FLIGHTBAG_TAG=airac-2026-12-24 flightdeck/scripts/fetch-bundle-resources.sh
#   flightdeck/scripts/fetch-bundle-resources.sh --with-generated   # also basemap/fonts/beacons
#
# Needs authenticated `gh` for releases. Use --force to download again. Archives
# missing NASR vertical references are rebuilt from the verified same-cycle FAA
# subscription. FLIGHTBAG_NASR_ZIP can point to a local copy of that subscription.
#
# Optional (not fetched here; the app copies them if present, else downloads charts
# at runtime from Downloads): vfr_sectional/vfr_terminal/ifr_low/ifr_high .pmtiles,
# chart_faa_vfr_sectional.json, chart_faa_vfr_terminal.json, svs_buildings_nj_nyc.pmtiles.
set -euo pipefail

FLIGHTBAG_REPO="${FLIGHTBAG_REPO:-SokolySystems/Flightbag}"
FLIGHTBAG_TAG="${FLIGHTBAG_TAG:-airac-2026-11-26}"
CHART_TAG="${FLIGHTBAG_CHART_TAG:-airac-2026-10-29}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RES_DIR="${RES_DIR:-${REPO_ROOT}/target/ipad-bundle-resources}"
FORCE=0
WITH_GENERATED=0
for arg in "$@"; do
  case "${arg}" in
    --force) FORCE=1 ;;
    --with-generated) WITH_GENERATED=1 ;;
    -h|--help) sed -n '1d; /^#/!q; p' "$0"; exit 0 ;;
    *) echo "unknown argument: ${arg}" >&2; exit 2 ;;
  esac
done

mkdir -p "${RES_DIR}"
work="$(mktemp -d)"
trap '\rm -rf "${work}"' EXIT

need() { [[ "${FORCE}" -eq 1 || ! -s "${RES_DIR}/$1" ]]; }

# fetch <tag> <asset> [dest-name]
fetch() {
  local tag="$1" asset="$2" dest="${3:-$2}"
  if ! need "${dest}"; then
    echo "keep   ${dest}"
    return
  fi
  gh release download "${tag}" -R "${FLIGHTBAG_REPO}" -D "${work}" -p "${asset}" --clobber
  if gh release download "${tag}" -R "${FLIGHTBAG_REPO}" -D "${work}" -p "${asset}.sha256" --clobber 2>/dev/null; then
    (cd "${work}" && shasum -a 256 -c "${asset}.sha256" >/dev/null) \
      || { echo "sha256 mismatch: ${asset} (${tag})" >&2; exit 1; }
    echo "fetch  ${dest} (${tag}, sha256 ok)"
  else
    echo "fetch  ${dest} (${tag}, no published sha256)"
  fi
  mv -f "${work}/${asset}" "${RES_DIR}/${dest}"
}

# Always verify a complete archive/manifest pair before replacing bundled data.
stage_airspace() {
  local script="${REPO_ROOT}/flightdeck/scripts/stage-airspace.py"
  local dist="${FLIGHTBAG_DIST:-}"
  if [[ "$FORCE" -eq 0 && -n "$dist" && -f "$dist/airspace.pmtiles" && -f "$dist/manifest.json" ]] &&
    [[ "$dist/airspace.pmtiles" -nt "$RES_DIR/airspace.pmtiles" ||
       "$dist/manifest.json" -nt "$RES_DIR/flightbag_nasr_manifest.json" ]]; then
    python3 "$script" "$RES_DIR" "$dist"
  elif need airspace.pmtiles || need flightbag_nasr_manifest.json; then
    mkdir "$work/nasr"
    RES_DIR="$work/nasr" fetch "$FLIGHTBAG_TAG" airspace.pmtiles
    RES_DIR="$work/nasr" fetch "$FLIGHTBAG_TAG" manifest.json
    python3 "$script" "$RES_DIR" "$work/nasr"
  else
    python3 "$script" "$RES_DIR"
  fi
}

stage_airspace
fetch "${FLIGHTBAG_TAG}" nasr_waypoints.bin
fetch "${FLIGHTBAG_TAG}" airport_surface.pmtiles
fetch "${FLIGHTBAG_TAG}" cifp_procedures.bin
fetch "${FLIGHTBAG_TAG}" dtpp_plates.bin
fetch "${FLIGHTBAG_TAG}" airport_surface_faa_airport_surface.json
fetch "${FLIGHTBAG_TAG}" cifp_faa_cifp.json
fetch "${FLIGHTBAG_TAG}" dtpp_faa_dtpp.json
fetch "${CHART_TAG}" chart_faa_ifr_low.json
fetch "${CHART_TAG}" chart_faa_ifr_high.json

# The airspace style lives in the Flightbag tree, not in a release asset; take it
# from the same tag so it matches airspace.pmtiles.
if need airspace_vfr_sectional.json; then
  gh api "repos/${FLIGHTBAG_REPO}/contents/styles/airspace_vfr_sectional.json?ref=${FLIGHTBAG_TAG}" \
    -H "Accept: application/vnd.github.raw" > "${work}/style.json"
  python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "${work}/style.json"
  mv -f "${work}/style.json" "${RES_DIR}/airspace_vfr_sectional.json"
  echo "fetch  airspace_vfr_sectional.json (${FLIGHTBAG_TAG})"
else
  echo "keep   airspace_vfr_sectional.json"
fi

# Generated from third-party services by the scripts in this directory; not yet
# published by Flightbag, so each machine builds its own copy.
missing_generated=()
for f in world_basemap.pmtiles airport_beacons.json fonts; do
  [[ -e "${RES_DIR}/${f}" ]] || missing_generated+=("${f}")
done
if [[ "${WITH_GENERATED}" -eq 1 ]]; then
  [[ -s "${RES_DIR}/airport_beacons.json" ]] \
    || python3 "${REPO_ROOT}/flightdeck/scripts/build-airport-beacons.py" "${RES_DIR}/airport_beacons.json"
  [[ -s "${RES_DIR}/world_basemap.pmtiles" && -d "${RES_DIR}/fonts/Noto Sans Regular" ]] \
    || python3 "${REPO_ROOT}/flightdeck/scripts/build-offline-basemap.py" "${RES_DIR}/world_basemap.pmtiles" "${RES_DIR}/fonts"
elif [[ ${#missing_generated[@]} -gt 0 ]]; then
  echo "missing ${missing_generated[*]} -- rerun with --with-generated (needed to build the app)" >&2
  exit 3
fi

find "${RES_DIR}" -type d -exec chmod 755 {} +
find "${RES_DIR}" -type f -exec chmod 644 {} +
echo "==> ${RES_DIR} ready"
