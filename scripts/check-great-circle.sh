#!/usr/bin/env bash
# One great circle: distance, course, destination and offset from a leg come from
# `crates/great-circle`. This gate rejects, in production Rust and Swift outside that crate:
#   1. a radius of the Earth, in metres or nautical miles;
#   2. a length of a degree, which is the same radius for a flat Earth;
#   3. sines and cosines of two latitudes multiplied, which is a haversine or a course written out.
# Copies disagree: the nav log, the map and the side view then give the same leg three lengths,
# and a flat copy is hundreds of kilometres wrong in the middle of a long leg.
set -euo pipefail

root="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
cd "$root"

radius='(6_?37[01]_?[0-9]{3}|3_?4(37|40)\.[0-9])'
degree='11(0_?[5-9][0-9]{2}|1_?(1[13-9]|[03][0-9])[0-9])(\.[0-9]|[^0-9_]|$)'
latitude='[a-z0-9_.]*(lat|phi)[a-z0-9_.]*'
of_latitude="((sin|cos)\\($latitude\\)|$latitude\\.(sin|cos)\\(\\))"
pattern="(^|[^0-9A-Za-z_.])($radius|$degree)|$of_latitude *\\* *$of_latitude"

# Each allowed exception, with the reason it is not another great circle.
is_allowed() {
    case "$1" in
        # Curvature of the ray or of the grid is part of the model of these.
        crates/sim-radar/src/tail/wind.rs | crates/sim-transponder/src/radar.rs) ;;
        crates/sim-atmosphere/src/regional.rs | crates/sim-weather/src/thermals.rs) ;;
        # Constants of a body, and its size in the shader.
        crates/sim-bodies/src/descriptor.rs) ;;
        flightdeck/swift/FlightDeckKit/Sources/FlightDeckKit/XrSpatialControls.swift) ;;
        # Tests that stand on the globe of the shaders.
        adapters/sim-maplibre/src/atmosphere/field/probe.rs) ;;
        adapters/sim-maplibre/src/atmosphere/field/probe/*) ;;
        # A tangent plane for polygon arithmetic or a fit to a drawing, a few miles wide.
        flightdeck/crates/flightdeck-map/src/georef/apd_graticule.rs) ;;
        flightdeck/crates/flightdeck-map/src/georef/apd_thresholds.rs) ;;
        flightdeck/crates/flightdeck-notam/src/textgeo/corridor.rs) ;;
        # Copies that still have to go. Do not add to these.
        adapters/sim-link-host/src/chain.rs | adapters/sim-link-host/src/flyable.rs) ;;
        adapters/sim-link-host/src/flyable/cifp.rs | crates/sim-scenery/src/ad_hoc.rs) ;;
        adapters/sim-maplibre/src/geodesy.rs) ;;
        apps/simulate-app/src/efb_plan/navlog.rs) ;;
        apps/simulate-app/src/platform/web/monitor_view/match_panel.rs) ;;
        apps/simulate-app/src/weather_rig/startup/showcases.rs) ;;
        apps/simulate-app/src/weather_showcase/specs.rs) ;;
        crates/sim-radar/examples/hurricane_console.rs) ;;
        crates/sim-radar/examples/hurricane_scope.rs) ;;
        crates/sim-weather/src/dead_reckoning.rs | crates/sim-weather/src/storms/eval.rs) ;;
        crates/sim-weather/src/ingest/nexrad.rs | crates/sim-weather/src/ingest/notam.rs) ;;
        flightdeck/App/SourcesPad/MaplibreMetalView.swift) ;;
        flightdeck/App/SourcesPad/PadCockpitView.swift) ;;
        flightdeck/swift/FlightDeckKit/Sources/FlightDeckKit/*) ;;
        *) return 1 ;;
    esac
}

failures=0
fail() {
    echo "check-great-circle: $*" >&2
    failures=$((failures + 1))
}

production_sources() {
    find adapters apps crates flightdeck vehicles -type f \( -name '*.rs' -o -name '*.swift' \) \
        -not -path '*/target/*' -not -path '*/.build/*' -not -path '*/tests/*' \
        -not -path '*/Tests/*' -not -name 'tests.rs' -not -name '*Tests.swift' \
        -not -path 'crates/great-circle/*' 2>/dev/null | sort
}
# The loop below would not notice if xargs did not start.
xargs true </dev/null || fail "xargs does not start; on Windows, a very long PATH can cause that"

# Tests are at the end of a file: a `#[cfg(test)]` module with a body, or a `#[test]` function.
matches='
    FNR == 1 { in_tests = 0; after_cfg = 0 }
    after_cfg && /^[ \t]*mod [a-z_]+ \{/ { in_tests = 1 }
    /^#\[test\]/ { in_tests = 1 }
    { after_cfg = /^[ \t]*#\[cfg\(test\)\]/ }
    !in_tests && !/^[ \t]*\/\// && $0 ~ pattern { print FILENAME ":" FNR ":" $0 }
'
while IFS= read -r hit; do
    [ -n "$hit" ] || continue
    is_allowed "${hit%%:*}" && continue
    fail "spherical geometry outside crates/great-circle: $hit"
done < <(production_sources | tr '\n' '\0' | pattern="$pattern" xargs -0 awk '
    BEGIN { pattern = ENVIRON["pattern"] }'"$matches")

if [ "$failures" -ne 0 ]; then
    exit 1
fi
