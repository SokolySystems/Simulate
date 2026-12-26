#!/usr/bin/env python3
"""Writes the performance documents, the set file and the manifest with fresh digests.

Run last: it hashes what the other tools wrote.
"""
import hashlib
import json
import math
import os

import details
import flight_model as fm
import shape

ROOT = fm.ROOT
SPEC = "Messerschmitt, Baubeschreibung Me 109 mit DB 601 (E-3, 2,540 kg): guaranteed speeds within 5 %, climb times within 8 %"
RAE = "Morgan and Morris, ARC R&M 2361 (RAE, September 1940), E-3 W.Nr 1304 at 5,580 lb"
KMH, MPH = 1 / 1.852, 1 / 1.150779
SPEC_KG, RAE_KG = 2540.0, 5580 * 0.45359237
# RAE Fig 8, calculated for this pitot head: indicated speed and correction in mph. Its two flight points lie at 75 and 111 mph.
CORRECTION = ((0, 0.0), (61, 20.0), (75, 20.5), (100, 15.5), (125, 10.5), (150, 5.5), (180, 0.0), (200, -3.0), (250, -9.5), (300, -13.0), (340, -14.5), (480, -18.5))

FULL_THROTTLE = 0.97  # above 0.98 the one-minute 1.40 ata opens, and the ram of level flight would reach it


def kcas(kias):
    """Calibrated speed for an indicated one, in knots."""
    mph = kias / MPH
    a, b = next((a, b) for a, b in zip(CORRECTION, CORRECTION[1:]) if mph <= b[0])
    return kias + (a[1] + (b[1] - a[1]) * (mph - a[0]) / (b[0] - a[0])) * MPH


def true_fps(calibrated, metres):
    """True speed in ft/s for calibrated knots in the standard atmosphere."""
    ratio = (1 - 2.25577e-5 * metres) ** 5.25588
    impact = (1 + 0.2 * (calibrated / 661.47) ** 2) ** 3.5 - 1
    mach = math.sqrt(5 * ((impact / ratio + 1) ** (1 / 3.5) - 1))
    return mach * 1116.45 * math.sqrt(1 - 2.25577e-5 * metres)


def put(path, doc):
    """Writes one document with LF line endings."""
    text = doc if isinstance(doc, str) else json.dumps(doc, indent=2, ensure_ascii=False) + "\n"
    full = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def card():
    """The specified speeds and climb, and the measured stalls."""
    stall = lambda label, deg, gear, shown, true: {
        "label": label, "flap_deg": deg, "flap_norm": deg / fm.FLAP_DEG, "bank_deg": 0.0, "gross_mass_kg": round(RAE_KG, 2),
        "target_kias": round(shown * MPH, 1), "target_kcas": round(true * MPH, 1), "gear_down": gear}
    def energy_rate(low_m, high_m, minutes):
        """Mean rate of energy height, ft/min, which the card compares for propellers: a climb at the manual's speeds gains speed too."""
        feet = lambda m: m * fm.FT + true_fps(low + (high - low) * m / 6000, m) ** 2 / (2 * 32.174)
        return (feet(high_m) - feet(low_m)) / minutes

    climb = lambda metres, rate, shown, held: {
        "pressure_alt_ft": round(metres * fm.FT, 1), "gross_mass_kg": SPEC_KG, "climb_kcas": round(kcas(shown * KMH), 1), "target_kias": round(shown * KMH, 1),
        "lean_best_power": False, "target_fpm": round(rate, 1), "target_map_inhg": held}
    level = lambda metres, kmh, held, horse=None: {
        "pressure_alt_ft": round(metres * fm.FT, 1), "gross_mass_kg": SPEC_KG, "target_rpm": fm.MAX_RPM, "fixed_throttle": None if held else FULL_THROTTLE,
        "target_pct_bhp": round(100 * horse / 1020, 1) if horse else None, "target_ktas": round(kmh * KMH, 1), "target_gph": None, "target_map_inhg": held}
    # The manual's best climbing speed falls evenly from 250 km/h indicated at sea level to 208 at 6 km.
    low, high = kcas(250 * KMH), kcas(208 * KMH)
    timed = lambda metres, minutes: {
        "label": f"climb time to {metres} m", "gross_mass_kg": SPEC_KG, "start_alt_ft": 0.0, "end_alt_ft": round(metres * fm.FT, 1), "climb_kcas": round(low, 1),
        "climb_kcas_per_1000ft": round((high - low) / (6 * fm.FT), 3), "target_map_inhg": full, "target_rpm": fm.MAX_RPM, "target_min": minutes}
    full = round(fm.MAP_RATED, 2)
    return {
        "type_designator": "Bf 109 E-4",
        "reference_document": f"NEIGHBOURING VARIANT: no trial of an E-4 was found. Speeds and climb: {SPEC}. That E-3 has an earlier engine: 1,015 PS at sea level and 1,100 PS at 3,700 m, where the DB 601 A-1 with late supercharger of W.Nr 4101 gives 990 PS and 1,020 PS at 4,500 m. The two climb rows are mean rates over 0 to 3 km (3.0 min) and 3 to 6 km (3.3 min), flown at mid height at the manual's best climbing speed. The card compares the rate of energy height, so the printed 3,281 and 2,983 ft/min are raised by the speed gained on the way, V dV/g; the specification does not state the climb power, and 1.30 ata at 2,400 rpm is ASSUMED. The climb times are the six printed ones, from sea level and without the take-off, which the specification does not mention. The maker's own curve beside the print is faster low down: about 0.85, 1.7, 2.65, 3.7, 4.9 and 6.25 min (read by eye). Stalls: {RAE}. Power shares are the handbook chart of the DB 601 A-1 (October 1940) against 1,020 PS. Trials of other E-1 and E-3 aircraft give 464 to 498 km/h at sea level and 564 to 572 km/h near 5 km; see design/sources.json.",
        "rated_bhp": round(fm.RATED_HP, 1),
        "tail_profile": None,
        "tolerances": {"stall_kt": 4.0, "climb_fpm": 262.0, "cruise_ktas": 13.5, "cruise_gph": 40.0, "cruise_pct_bhp": 5.0, "climb_time_pct": 8.0},
        "static_runup": None,
        "stalls": [stall("E-3, gear and flaps up, power off", 0.0, False, 75, 95.5), stall("E-3, gear and flaps down, power off", fm.FLAP_DEG, True, 61, 81)],
        "climb_points": [climb(1500, energy_rate(0, 3000, 3.0), 240, full), climb(4500, energy_rate(3000, 6000, 3.3), 218, full)],
        "climb_time_points": [timed(*row) for row in ((1000, 1.0), (2000, 1.9), (3000, 3.0), (4000, 3.8), (5000, 4.9), (6000, 6.3))],
        "cruise_points": [level(0, 500, full, 990), level(1000, 510, full, 1023), level(2000, 530, full, 1057), level(3000, 540, full, 1040), level(4000, 555, full, 1024),
                          level(5000, 570, None), level(6000, 565, None), level(7000, 560, None)],
        "empirical_segments": []}


def performance():
    """Flight card, speeds and pitot-static correction."""
    put("performance/poh_benchmarks.json", card())
    put("performance/airspeed_envelope.json", {
        "type_designator": "Bf 109 E-4",
        "reference_document": f"Stalling speeds: {RAE}. Limits from the maker's operating manual, indicated: 250 km/h with flaps, 750 km/h in a dive; 150 km/h approach; 250 km/h best climb at sea level, 200 km/h at 7 km. Load factors, rotation, glide, manoeuvring, best angle and cruise limit speeds are ESTIMATES.",
        "reference_mass_kg": SPEC_KG, "positive_limit_g": 7.0, "negative_limit_g": -3.5,
        "vs0_kt": 70.4, "vs1_kt": 83.0, "vfe_kt": round(kcas(250 * KMH), 1), "vfe_takeoff_kt": round(kcas(250 * KMH), 1), "vr_kt": 78.0, "vx_kt": 110.0, "vy_kt": round(kcas(250 * KMH), 1),
        "vg_kt": 115.0, "va_ref_kt": 219.0, "vref_kt": round(kcas(150 * KMH), 1), "vno_kt": 300.0, "vne_kt": round(kcas(750 * KMH), 1)})
    line = [{"kias": round(mph * MPH, 1), "kcas": round((mph + more) * MPH, 1)} for mph, more in CORRECTION]
    put("performance/pitot_static_calibration.json", {
        "type_designator": "Bf 109 E-4",
        "reference_document": f"{RAE}, Fig 8: correction calculated for the pitot head under the port wing, with two flight points. EXTRAPOLATED below 75 and above 340 mph; the same curve is used with flaps down, where the report corrects 61 to 81 mph.",
        "curves": [{"flap_deg": 0.0, "flap_norm": 0.0, "points": line}, {"flap_deg": fm.FLAP_DEG, "flap_norm": 1.0, "points": line[:7]}]})
    put("bf109e4-set.xml", """<?xml version="1.0" encoding="UTF-8"?>
<PropertyList>
  <sim>
    <description>Messerschmitt Bf 109 E-4, W.Nr 4101</description>
    <author>Simulate Reference Flight Dynamics</author>
    <status>beta</status>
    <flight-model>jsb</flight-model>
    <aero>fdm/bf109e4</aero>
    <variant-of>bf109e4</variant-of>
    <model>
      <livery>
        <file type="string">black_12</file>
      </livery>
    </model>
    <flaps>
      <setting>0.000</setting>
      <setting>0.476</setting>
      <setting>1.000</setting>
    </flaps>
  </sim>
</PropertyList>
""")


def frd(s, y, z):
    """Body forward-right-down metres in the frame of the airframe layer."""
    return [round(shape.ORIGIN_S - s, 5), round(y, 5), round(-z, 5)]


def manifest():
    """The manifest over every file the package ships."""
    zero = [[0.0] * 3 for _ in range(3)]
    base = frd(fm.EMPTY_CG, 0, 0)
    rel = lambda s, y, z: [round(a - b, 5) for a, b in zip(frd(s, y, z), base)]
    part = lambda key, name, at, dry=0.0, fluid=0.0, load=0.0, inertia=None, parent="airframe": {
        "key": key, "name": name, "parent": parent, "translation_m": at, "rotation_xyzw": [0.0, 0.0, 0.0, 1.0], "dry_mass_kg": dry,
        "dry_inertia_body": inertia or zero, "initial_fluid_mass_kg": fluid, "initial_payload_mass_kg": load, "attached": True,
        "thermal_capacity_j_k": 0.0, "nominal_power_w": 0.0}
    radii = ((0.25, 9.90), (0.38, shape.LENGTH), (0.39, (9.90 + shape.LENGTH) / 2))
    spin = [round(fm.EMPTY * (r * d / 2) ** 2, 1) for r, d in radii]
    components = [part("airframe", "Airframe, engine and propeller", frd(fm.EMPTY_CG, 0, 0), dry=fm.EMPTY, parent=None, inertia=[[spin[0], 0.0, 0.0], [0.0, spin[1], 0.0], [0.0, 0.0, spin[2]]])]
    components.append(part("fuel_tank", "Fuel tank behind the seat", rel(fm.TANK[0], 0, fm.TANK[1]), fluid=fm.FUEL))
    for key, (name, kg, s, z) in zip(("pilot", "oil", "ammunition"), fm.LOADS):
        components.append(part(key, name, rel(s, 0, z), load=kg))
    components += [part("imu_mount", "Inertial unit mount", rel(fm.CG, 0, 0)), part("baro_mount", "Barometer mount", rel(3.3, 0, 0)),
                   part("fpv_camera_mount", "Forward camera mount", rel(2.95, 0, 0.98))]
    assets = {}
    for folder, _, names in os.walk(ROOT):
        for name in names:
            path = os.path.relpath(os.path.join(folder, name), ROOT).replace(os.sep, "/")
            if path.startswith(("tools/", "design/")) or path in ("syspack.json", "performance/validation.json") or path.endswith((".md", ".pyc")):
                continue
            data = open(os.path.join(ROOT, path), "rb").read()
            if b"\r\n" in data:
                raise SystemExit(f"{path} has CRLF line endings")
            assets[path] = {"sha256": hashlib.sha256(data).hexdigest(), "size_bytes": len(data)}
    head = max((p for part in details.fittings() if part.name == "Wing/Pitot" for p in part.v), key=lambda p: p[1])
    pitot = [round(a - b, 5) for a, b in zip((head[1], head[0], -head[2]), base)]
    pack = open(os.path.join(ROOT, "..", "..", "instruments", "luftwaffe-1940-fighter", "syspack.json"), "rb").read()
    put("syspack.json", {
        "schema_version": 3, "id": "bf109e4", "name": "Messerschmitt Bf 109 E-4", "version": "0.1.0", "kind": "FixedWing",
        "instrument_pack": {"id": "luftwaffe-1940-fighter", "version": json.loads(pack)["version"], "manifest_sha256": hashlib.sha256(pack).hexdigest()},
        "assets": dict(sorted(assets.items())), "components": components,
        "dynamics": {"JsbsimXml": {"aircraft_dir": "aircraft", "model_name": "bf109e4", "entry_asset": "fdm/bf109e4.xml", "virtual_path": "aircraft/bf109e4/bf109e4.xml", "additional_assets": []}},
        "controls": {"has_magnetos": True, "has_starter": True, "has_mixture": True, "has_prop_pitch": True, "has_fuel_cutoff": True,
                     "has_flaps": True, "has_retractable_gear": True, "has_wheel_brakes": True},
        "devices": [
            {"id": "imu", "site": "imu_mount", "kind": {"Icm42688": {"seed": 4101}}},
            {"id": "barometer", "site": "baro_mount", "kind": {"Bmp390": {"bus_id": 0, "i2c_addr": 118}}},
            {"id": "fpv_camera", "site": "fpv_camera_mount", "kind": {"PinholeCamera": {
                "offset_body_m": [0.0, 0.0, 0.0], "body_to_camera_xyzw": [0.5, 0.5, -0.5, 0.5], "width": 800, "height": 600,
                "fx": 600.0, "fy": 600.0, "cx": 399.5, "cy": 299.5, "rate_hz": 30}}},
            {"id": "pitot_static", "site": "airframe", "kind": {"PitotStatic": {
                "pitot_body_m": pitot, "static_body_m": [round(pitot[0] - 0.10, 5), *pitot[1:]], "probe": "left_wing_pitot",
                "total_line_tau_s": 0.15, "static_line_tau_s": 0.3}}}]})


if __name__ == "__main__":
    performance()
    manifest()
    print("manifest written")
