#!/usr/bin/env bash
# Static CI gate ensuring Production configs, entitlements, Base.xcconfig, and Swift sources
# cannot leak staging/test hosts, RP IDs, or credentials.
set -euo pipefail

repo_root="${1:-$(cd "$(dirname "$0")/../.." && pwd)}"
prod_xcconfig="${repo_root}/flightdeck/App/Config/Production.xcconfig"
base_xcconfig="${repo_root}/flightdeck/App/Config/Base.xcconfig"
prod_entitlements="${repo_root}/flightdeck/App/SourcesPad/FlightDeckPad.Production.entitlements"
kit_sources="${repo_root}/flightdeck/swift/FlightDeckKit/Sources"

fail() {
    echo "check-release-env-gate: FAIL: $*" >&2
    exit 1
}

[[ -f "${prod_xcconfig}" ]] || fail "missing ${prod_xcconfig}"
[[ -f "${base_xcconfig}" ]] || fail "missing ${base_xcconfig}"
[[ -f "${prod_entitlements}" ]] || fail "missing ${prod_entitlements}"

grep -q '^FLIGHTDECK_ENV = production$' "${prod_xcconfig}" || fail "Production.xcconfig missing FLIGHTDECK_ENV = production"
grep -q '^FLIGHTDECK_BUNDLE_ID = systems\.sokoly\.efb$' "${prod_xcconfig}" || fail "Production.xcconfig missing FLIGHTDECK_BUNDLE_ID = systems.sokoly.efb"
grep -q '^CODE_SIGN_ENTITLEMENTS = SourcesPad/FlightDeckPad\.Production\.entitlements$' "${prod_xcconfig}" || fail "Production.xcconfig missing production entitlements"

for cfg_file in "${prod_xcconfig}" "${repo_root}/flightdeck/App/Config/Staging.xcconfig" "${repo_root}/flightdeck/App/SourcesPad/Info.plist"; do
    if grep -iE 'FLIGHTDECK_DEVICE_CREDENTIALS|FlightDeckDeviceCredentials|aerocred' "${cfg_file}"; then
        fail "${cfg_file} contains removed device credential / aerocred reference"
    fi
done

if grep -iE 'api-test|auth-staging|ffspelabs|FLIGHTDECK_STAGING|staging' "${prod_xcconfig}"; then
    fail "Production.xcconfig contains forbidden staging/test token"
fi
if grep -iE 'Local\.xcconfig|Local\.Staging\.xcconfig' "${prod_xcconfig}"; then
    fail "Production.xcconfig must not include local override xcconfig after production settings"
fi

grep -q 'webcredentials:sokoly\.systems' "${prod_entitlements}" || fail "FlightDeckPad.Production.entitlements missing webcredentials:sokoly.systems"
if grep -iE 'staging|test|mode=developer' "${prod_entitlements}"; then
    fail "FlightDeckPad.Production.entitlements contains forbidden staging/test domain or developer mode"
fi

if grep -iE 'api-test\.sokoly\.systems|auth-staging\.sokoly\.systems' "${base_xcconfig}"; then
    fail "Base.xcconfig must not hardcode staging hosts"
fi

if grep -rnE --exclude='BuildEnvironment.swift' 'api-test\.sokoly\.systems|auth-staging\.sokoly\.systems' "${kit_sources}"; then
    fail "FlightDeckKit/Sources must not hardcode staging hosts (only BuildEnvironment.swift may list them for rejection)"
fi

echo "check-release-env-gate: ok"
