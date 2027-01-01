"""Mechanical panel joints. The game ships only the exposed sides of these controls."""

import csv
from pathlib import Path

import numpy as np

PANEL = "Cabin/InstrumentPanel/"
BREAKER = PANEL + "Breakers/"
FORE = np.array((0., 1., 0.))
# Estimated witness-band stroke. Only the latched faces are seen in the survey.
STROKE = .0046
BANK = ("flap", "inst", "avn1", "avn2", "turn", "lights", "standby", "field", "warn", "elt")
GLASS = (("pfd", "att", "eis", "usb"),
         ("sp1", "adapter", "sp2", "second", "navigator", "com1", "xpdr", "sp3", "sp4", "sp5"))
EARLY = ("gps", "nav1", "nav2", "adf", "old_xp")
TOGGLES = ("boost", "bcn", "land", "taxi", "nav", "strobe", "pitot")
AP = ("ap", "trim", "gateway")
MASTERS = {"MasterBattery": "battery", "MasterAlternator": "alternator", "AvionicsSwitch": "avionics"}


def contacts():
    entries, rest = {}, {}
    with (Path(__file__).resolve().parents[1] / "design/contacts.csv").open(newline="") as source:
        for row in csv.DictReader(source):
            slot = int(row["slot"])
            key = row["kind"], row["name"]
            channel = f"contact_{slot}"
            if (not 0 <= slot < 64 or row["rest"] not in ("0", "1") or key in entries
                    or channel in rest or key[0] not in ("switch", "breaker")):
                raise ValueError(f"invalid contact {row}")
            entries[key] = channel
            rest[channel] = float(row["rest"])
    return entries, rest


CHANNEL, REST = contacts()


def toggle(assembly, key, anchor, axis, excursion):
    """Axis and signs are in the survey fixture. The attachment carries them to the airframe."""
    joint = CHANNEL["switch", key], anchor, axis, excursion, False
    return assembly.group(PANEL + "Switches", joints=(joint,))("SwitchBat", key)


def rocker(assembly, name, center, axis, radians):
    path = PANEL + "Surround/" + name
    joint = CHANNEL["switch", MASTERS[name]], center, axis, -radians, False
    attach(assembly, path, (joint,))


def attach(assembly, path, joints):
    material, role, _, legend = assembly.metadata[path]
    assembly.metadata[path] = material, role, joints, legend


def breaker(assembly, name, base, inset, radius=.00376):
    """Plunger and witness band share the slide. The threaded socket stays on the sheet.

    'base' is the bore centre on the seat side. 'inset' is the end of the cap skirt,
    measured towards the pilot. The pale shank remains captured throughout its stroke.
    """
    joint = CHANNEL["breaker", name], base, -FORE, STROKE, True
    moving = assembly.group(BREAKER + name, joints=(joint,))
    moving("Witness", "Band").revolve(base, -FORE, [
        (inset - STROKE - .0010, radius), (inset + .00012, radius),
        (inset + .00023, radius - .00013)], 14, seated=True)
    return moving, (joint,)


def socket(part, p, dark=False):
    """Serrated washer, nickel sleeve and two annular crests visible around the ivory buttons."""
    tooth = np.arange(48) * np.pi / 24
    rim = np.column_stack((np.cos(tooth), np.zeros_like(tooth), np.sin(tooth)))
    knurl = .00764 + .00019 * np.cos(24*tooth)
    part("Retainer" if dark else "Oxide", "SeatKnurls").loft(
        [p - y*FORE + rim * np.asarray(r)[..., None] for y, r in (
            (.0015, knurl), (.00345, knurl), (.00363, .00732),
            (.00363, .00608), (.0015, .00608))], True)
    part("SteelNut", "BreakerSeats").revolve(p, -FORE, [
        (.0024, .00635), (.0036, .00652), (.0042, .00620), (.00422, .00504),
        (.0024, .00504)], 16, True)
    for y in (.00415, .00469):
        part("SteelNut", "SeatKnurls").revolve(p, -FORE, [
            (y, .00575), (y+.00016, .00589), (y+.00046, .00547),
            (y+.0005, .00505), (y-.00017, .00505)], 16, True)


def autopilot(assembly, part, i):
    """Two red breaker rings and the adjacent FS 210 cap, sighted in 0394, 0408 and 0410."""
    x, face, z = .001 * np.array(((-210.45, 582.48, -92.48), (-190.19, 582.69, -93.37),
                                  (-174.60, 585.34, -92.94))[i])
    p = np.array((x, .595, z))
    reach = p[1] - face
    part("Retainer", "ApSocket").revolve(p, -FORE, [
        (0.,.00716), (.00596,.00712), (.00661,.00693), (.00683,.00517),
        (.0012,.00517)], 20, True)
    moving, joints = breaker(assembly, AP[i], p, .00655)
    moving("BreakerCap", "Cap").revolve(p, -FORE, [
        (.00646, .00491), (reach-.00027, .00487), (reach, .00437),
        (reach, .00367), (reach-.00027, .00369)], 20, seated=True)
    if i < 2:
        moving("Red", "Ring").revolve(p, -FORE, [
            (.00775, .00658), (.00812, .0076), (.00931, .00808), (reach-.0004, .00792),
            (reach+.00055, .00742), (reach+.00095, .00665), (reach+.001, .00536),
            (reach+.00083, .00455), (reach+.00035, .00432), (reach+.00003, .00432),
            (reach-.00019, .00493), (.00775, .00494)], 24, True)
    else:
        part("Brushed", "ApSocketTrim").revolve(p, -FORE, [
            (.0063, .00733), (.0073, .00734), (.00798, .00675), (.00802, .00506),
            (.006, .00506)], 20, True)
    key = PANEL + f"Placards/APRating{i}"
    assembly.display(key, p - (reach+.00008)*FORE, .006, .005, ("5", "1", "1")[i])
    attach(assembly, key, joints)
