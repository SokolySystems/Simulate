#!/usr/bin/env python3
"""Writes the performance documents, the set file and the manifest with fresh digests.

Run last: it hashes what the other tools wrote.
"""
import hashlib
import json
import math
import os

import flight_model as fm
import shape

ROOT = fm.ROOT
IIS = "Informational Intelligence Summary No. 85 (US Army Air Forces, December 1942), Navy trials of the repaired A6M2 c/n 4593 at San Diego"
KT = 1 / 1.150779
TEST_KG = 5555 * 0.45359237
CLIMB_KCAS = 105.0  # ESTIMATE: neither report gives a climbing speed
# Airspeed calibration of c/n 4593, read off the chart in taib-3: a straight line through 120 kt indicated,
# 125.4 kt calibrated, and 240 kt indicated, 251.3 kt calibrated. Read to about 1 kt; EXTRAPOLATED outside 120 to 240 kt.
KCAS = lambda kias: kias * 1.0492 - 0.5 * min(kias / 40, 1.0)


PRINTED_CLIMB = ((0.0, 2750.0, 35.0), (15000.0, 2380.0, 35.0), (20000.0, 1810.0, None), (30000.0, 850.0, None))


def energy_height_rate(alt_ft, printed_fpm):
    """The test card's climb target: the printed rate times 1 + (V/g) dV/dh at constant calibrated speed.

    crates/sim-pack/src/test_card/schema.rs defines target_fpm of propeller aircraft so.
    """
    impact = (1 + 0.2 * (CLIMB_KCAS * 1852 / 3600 / 340.294) ** 2) ** 3.5 - 1

    def true_speed(alt):
        theta = 1 - 0.0019812 * alt / 288.15
        return 340.294 * math.sqrt(5 * theta * ((impact / theta**5.25588 + 1) ** (1 / 3.5) - 1))

    slope = (true_speed(alt_ft + 50) - true_speed(alt_ft - 50)) / 30.48
    return round(printed_fpm * (1 + true_speed(alt_ft) / 9.80665 * slope), 1)


def put(path, doc):
    """Writes one document with LF line endings."""
    text = doc if isinstance(doc, str) else json.dumps(doc, indent=2, ensure_ascii=False) + "\n"
    full = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def card():
    """The tested speeds, climbs and stalls."""
    stall = lambda label, deg, gear, mph: {
        "label": label, "flap_deg": deg, "flap_norm": deg / fm.FLAP_DEG, "bank_deg": 0.0, "gross_mass_kg": round(TEST_KG, 2),
        "target_kias": round(mph * KT, 1), "target_kcas": round(KCAS(mph * KT), 1), "gear_down": gear}
    climb = lambda alt, fpm, held: {
        "pressure_alt_ft": alt, "gross_mass_kg": round(TEST_KG, 2), "climb_kcas": CLIMB_KCAS, "target_kias": round((CLIMB_KCAS + 0.5) / 1.0492, 1),
        "lean_best_power": False, "target_fpm": fpm, "target_map_inhg": held}
    level = lambda alt, mph, held, share=None: {
        "pressure_alt_ft": alt, "gross_mass_kg": round(TEST_KG, 2), "target_rpm": fm.MAX_RPM, "fixed_throttle": None if held else 1.0,
        "target_pct_bhp": share, "target_ktas": round(mph * KT, 1), "target_gph": None, "target_map_inhg": held}
    return {
        "type_designator": "A6M2",
        "reference_document": f"{IIS}: calibrated maximum speeds, rates of climb and indicated stalling speeds; full military load 5,555 lb. The Navy brief on the same trials (Technical Aviation Intelligence Brief No. 3, 4 November 1942) states 5,555 lb, 35 inHg, 2,550 to 2,575 rpm in climb and level flight, mixture set by hand. It states no cowl flap setting and no climbing speed: 105 kt is ASSUMED. The climb targets are rates of energy height, as the test card defines them for propeller aircraft: the printed rates of 2,750, 2,380, 1,810 and 850 ft/min times 1 + (V/g) dV/dh at 105 kt calibrated. Calibrated stall speeds use its airspeed calibration, extrapolated below 120 kt.",
        "rated_bhp": 937.0,
        "tail_profile": None,
        "tolerances": {"stall_kt": 4.0, "climb_fpm": 350.0, "cruise_ktas": 10.0, "cruise_gph": 40.0, "cruise_pct_bhp": 10.0},
        "static_runup": None,
        "stalls": [stall("Gear and flaps up, power off", 0.0, False, 78), stall("Gear and flaps down, power off", fm.FLAP_DEG, True, 69)],
        "climb_points": [climb(alt, energy_height_rate(alt, printed), held) for alt, printed, held in PRINTED_CLIMB],
        "cruise_points": [
            level(0.0, 270, 35.0), level(5000.0, 287, 35.0), level(10000.0, 305, 35.0), level(16000.0, 326, 35.0, round(90000 / 937, 1)),
            level(20000.0, 321.5, None), level(25000.0, 315, None), level(30000.0, 306, None)],
        "empirical_segments": []}


def performance():
    """Flight card, speeds and pitot-static correction."""
    put("performance/poh_benchmarks.json", card())
    put("performance/airspeed_envelope.json", {
        "type_designator": "A6M2",
        "reference_document": f"{IIS}: stalling speeds, 85 mph approach glide. Never-exceed 340 kt and load factor 7 from the Japanese Wikipedia type table and specification. Flap, climb, glide, rotation, manoeuvring and cruise limit speeds are ESTIMATES.",
        "reference_mass_kg": round(TEST_KG, 2), "positive_limit_g": 7.0, "negative_limit_g": -3.5,
        "vs0_kt": 62.4, "vs1_kt": 70.6, "vfe_kt": 120.0, "vfe_takeoff_kt": 140.0, "vr_kt": 68.0, "vx_kt": 85.0, "vy_kt": CLIMB_KCAS,
        "vg_kt": 95.0, "va_ref_kt": 179.0, "vref_kt": round(85 * KT, 1), "vno_kt": 272.0, "vne_kt": 340.0})
    line = [{"kias": s, "kcas": round(KCAS(s), 1)} for s in (0.0, 60.0, 120.0, 240.0, 300.0, 360.0)]
    put("performance/pitot_static_calibration.json", {
        "type_designator": "A6M2",
        "reference_document": "Technical Aviation Intelligence Brief No. 3 (US Navy, 4 November 1942), airspeed indicator calibration chart of c/n 4593, 120 to 240 kt indicated. EXTRAPOLATED outside that range; the same line is ASSUMED with flaps down.",
        "curves": [{"flap_deg": 0.0, "flap_norm": 0.0, "points": line}, {"flap_deg": fm.FLAP_DEG, "flap_norm": 1.0, "points": line[:3]}]})
    put("a6m2-set.xml", """<?xml version="1.0" encoding="UTF-8"?>
<PropertyList>
  <sim>
    <description>Mitsubishi A6M2 Model 21, c/n 4593</description>
    <author>Simulate Reference Flight Dynamics</author>
    <status>beta</status>
    <flight-model>jsb</flight-model>
    <aero>fdm/a6m2</aero>
    <variant-of>a6m2</variant-of>
    <model>
      <livery>
        <file type="string">us_test</file>
      </livery>
    </model>
    <flaps>
      <setting>0.000</setting>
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
    base = frd(fm.CG, 0, 0)
    rel = lambda s, y, z: [round(a - b, 5) for a, b in zip(frd(s, y, z), base)]
    part = lambda key, name, at, dry=0.0, fluid=0.0, load=0.0, inertia=None, parent="airframe": {
        "key": key, "name": name, "parent": parent, "translation_m": at, "rotation_xyzw": [0.0, 0.0, 0.0, 1.0], "dry_mass_kg": dry,
        "dry_inertia_body": inertia or zero, "initial_fluid_mass_kg": fluid, "initial_payload_mass_kg": load, "attached": True,
        "thermal_capacity_j_k": 0.0, "nominal_power_w": 0.0}
    radii = ((0.25, 12.0), (0.38, shape.LENGTH), (0.39, (12.0 + shape.LENGTH) / 2))
    spin = [round(fm.EMPTY * (r * d / 2) ** 2, 1) for r, d in radii]
    components = [part("airframe", "Airframe, engine and propeller", base, dry=fm.EMPTY, parent=None, inertia=[[spin[0], 0.0, 0.0], [0.0, spin[1], 0.0], [0.0, 0.0, spin[2]]])]
    for key, (y, s, _, litres) in zip(("left_wing_tank", "right_wing_tank", "fuselage_tank"), fm.TANKS):
        components.append(part(key, key.replace("_", " ").capitalize(), rel(s, y, -0.20 if y else 0.05), fluid=round(litres * fm.GASOLINE, 3)))
    for key, (name, kg, s, z) in zip(("pilot", "oil", "ammunition", "other_load"), fm.LOADS):
        components.append(part(key, name, rel(s, 0, z), load=kg))
    components += [part("imu_mount", "Inertial unit mount", rel(fm.CG, 0, 0)), part("baro_mount", "Barometer mount", rel(3.0, 0, 0)),
                   part("fpv_camera_mount", "Forward camera mount", rel(2.6, 0, 0.75))]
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
    tip = shape.section(4.75, -1)[16]
    pitot = [round(a - b, 5) for a, b in zip((tip[1] + 0.42, tip[0], -tip[2]), base)]
    pack = open(os.path.join(ROOT, "..", "..", "instruments", "ijn-1941-fighter", "syspack.json"), "rb").read()
    put("syspack.json", {
        "schema_version": 3, "id": "a6m2", "name": "Mitsubishi A6M2 Zero", "version": "0.1.0", "kind": "FixedWing",
        "instrument_pack": {"id": "ijn-1941-fighter", "version": json.loads(pack)["version"], "manifest_sha256": hashlib.sha256(pack).hexdigest()},
        "assets": dict(sorted(assets.items())), "components": components,
        "dynamics": {"JsbsimXml": {"aircraft_dir": "aircraft", "model_name": "a6m2", "entry_asset": "fdm/a6m2.xml", "virtual_path": "aircraft/a6m2/a6m2.xml", "additional_assets": []}},
        "controls": {"has_magnetos": True, "has_starter": True, "has_mixture": True, "has_prop_pitch": True, "has_fuel_cutoff": True,
                     "has_flaps": True, "has_retractable_gear": True, "has_wheel_brakes": True},
        "devices": [
            {"id": "imu", "site": "imu_mount", "kind": {"Icm42688": {"seed": 4593}}},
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
