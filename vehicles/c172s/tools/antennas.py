"""The 172S wing-root COMM pair and fixed-fin NAV dipole. See design/canopy.md."""

import numpy as np
from exterior import Skin
from stations import FIREWALL_Y, INCH
from surfaces import X, Y, Z, circle, rounded, unit

# POH Fig. 6-9 equipment arms serve as the nominal installation stations.
# Span, rake and fairing shapes are fitted to photographs, in model metres.
COMM_Y = FIREWALL_Y - 61.2 * INCH
NAV_Y = FIREWALL_Y - 253.4 * INCH


def communication(parts, hardware, roof, side, name, reach=0.460, rise=0.340, splay=0, mount_y=COMM_Y, socket=(0.,0.,0.)):
    """Follow the local roof camber under the foot. Both whips sweep aft."""
    x = side * 0.543
    base = roof.point((x, mount_y), 1)
    u, v = circle(20)

    def sleeve(width, chord, aft, height):
        return np.array(
            [roof.point((x + width * a, mount_y + chord * b - aft), 1, height) for a, b in zip(u, v)]
        )

    # The flange intersects the wing-root skin. The swept boot blends from
    # this broad footprint down to an oval at the start of the straight whip.
    hardware("DoorSeal").loft([sleeve(0.028, 0.050, 0, h) for h in (-0.003, 0.0024)])
    fairing = parts("AntennaWhite", name + "Base")
    # Four screw / washer sets on each CI-128A flange (IPC 23-10-00).
    screw = [(0, 0.004), (0.002, 0.004), (0.003, 0.0035), (0.004, 0.0025)]
    for across in (-0.015, 0.015):
        for along in (-0.028, 0.028):
            foot = roof.point((x + across, mount_y + along), 1, 0.005)
            hardware("Brushed","FootScrews").revolve(foot,Z,[
                (-.001,.0046),(.0008,.0046),(.0013,.0042)],12)
            hardware("Fasteners").revolve(foot, Z, screw, 10)
    # The aft pair (0451/52) separates the axis of the port collar
    # from its mounting station. Keep the flange on the surveyed roof.
    offset = np.asarray(socket)
    start = base - 0.052 * Y + 0.051 * Z + offset
    # Fit the visible lengths above the wing as well as the two tip pixels.
    tip = base - reach * Y + rise * Z + side * splay * X
    axis = unit(tip - start)
    # 0445 resolves a white sheath from the port boot to the tip.
    rod = parts("WhipSteel" if side > 0 and splay else "AntennaWhite", name)
    length = np.linalg.norm(tip - start)
    if splay:
        # 0454 shows a long swollen boot and a thin upper element.
        # On the port side in 0445 the rod narrows just above the foot.
        fraction, foot, neck, radius = (
            (0.38, 0.014, 0.0083, 0.0025) if side > 0 else (0.085, 0.010, 0.006, 0.0047)
        )
    else:
        fraction, foot, neck, radius = 0.375, 0.0101, 0.0082, 0.005
    # The lower whip is broader than the generic boot in 0454. Sweep the
    # boot into the shaft in its own normal plane, with a short overlap.
    across = unit(np.cross(Y, axis))
    around = np.outer(u, across) + np.outer(v, np.cross(axis, across))
    fairing.loft([
        sleeve(.027, .049, 0, .001),
        sleeve(.027, .049, 0, .004),
        sleeve(.025, .044, .001, .0053),
        sleeve(.019, .032, .006, .0095),
        sleeve(foot+.0028, .025, .016, .024) + .42*offset,
        start - .012*axis + (foot+.0011)*around,
        start + .001*axis + foot*around,
    ])
    step = fraction * length
    collar = start + step * axis
    end = radius * 0.88
    # Subdivide the taper. Long, nearly parallel triangles along
    # the whip otherwise exceed the aspect limit at the small end.
    shaft = zip(np.linspace(step, length - .006, 4), np.linspace(radius, end, 4))
    rod.revolve(start, axis, [
        (0, foot), (step, neck), *shaft, (length - .001, end), (length + .001, .002)
    ], 16)
    if splay:
        # The narrow drawn element bows slightly between ferrule and
        # rounded end. Leave both seats on the measured straight chord.
        for points in rod.points:
            t = np.clip(((points-collar)@axis)/(length-step),0.,1.)
            bow = (.003*X+.0049*Y if socket[0] else 0.)
            points += (4*t*(1-t))[:,None]*(.00055*X+(.0009 if side<0 else -.0016)*Z+bow)
    inside, outside = radius - 0.0002, radius + 0.001
    hardware("Brushed").revolve(collar, axis, [
        (0.0001, inside), (0.0001, outside), (0.004, outside), (0.004, inside)
    ], 16, True)


def navigation(parts, hardware, fin, side, label, *, station_map=None):
    """Seat each insulator on the measured fin side, offset from the YZ plane."""
    # The catalogue does not dimension the boot. In the station-frame
    # skin locate the equipment arm at the element entry, keeping the
    # photographed rod tips and the original 21 mm screw offset.
    z = 1.319
    normal = side * X
    # IPC 34-50 dipole. The far tip is clear of the rudder in 0452.
    # 0448 resolves the port length. The hidden starboard depth uses
    # the same span and the independent starboard sight line of 0452.
    tip = np.array([side*.444, -5.817 if side < 0 else -5.797,
                    1.303 if side < 0 else 1.302])
    screw_y = NAV_Y
    for _ in range(5):
        centre = screw_y - 0.021
        origin = fin.point((centre - 0.018, z), side) + 0.007 * normal
        length = np.linalg.norm(tip - origin)
        axis = unit(tip - origin)
        if station_map is None:
            break
        entry = station_map("body", origin + .037 * axis)
        error = NAV_Y + .145 - entry[1]
        if abs(error) < .00001:
            break
        screw_y += error
    else:
        raise ValueError("VOR socket outside station tolerance")

    def plate(width, height, depth):
        return np.array(
            [
                fin.point((centre + u, z + side * v), side, depth)
                for u, v in rounded(width, height, 0.009, 2)
            ]
        )

    # The single dipole sits within the fin. Only its two side boots and
    # the elements emerge through the skin (IPC 34-50-00, items 75–77).
    hardware("DoorSeal").loft([plate(0.063, 0.024, d) for d in (-0.002, 0.002)])
    mount = parts("HardRubber", "VorMount" + label)
    mount.loft([plate(0.061, 0.022, 0.001), plate(0.061, 0.022, 0.007),
                plate(0.058, 0.020, 0.009)])
    screw = fin.point((screw_y, z), side, 0.008)
    hardware("Brushed").bar(screw, screw + 0.003 * normal, 0.004, 10)
    mount.revolve(origin, axis, [(0, 0.010), (0.010, 0.010), (0.029, 0.007)], 12)
    hardware("Fasteners").bar(origin + 0.026 * axis, origin + 0.042 * axis, 0.006, 8)
    rod = parts("BrakeSteel", "VorElement" + label)
    shaft = zip(np.linspace(.037, length - .002, 4), np.linspace(.0034, .0023, 4))
    rod.revolve(origin, axis, shaft, 12)
    rod.revolve(tip, axis, [(-.006, .0025), (-.003, .0037), (0, .0041),
                             (.0028, .003), (.004, .001)], 10)


def conformal_oval(skin, x0, y0, side, rx, ry, offset, n=24, aft=0.0):
    """Project an oval ring directly onto the fuselage skin at normal offset."""
    u, v = circle(n)
    ring = np.array(
        [skin.point((x0 + rx * a, y0 + ry * b - aft), side, offset) for a, b in zip(u, v)]
    )
    return ring[::-1] if side < 0 else ring


def conformal_blade(skin, mesh, hardware, x0, y0, side, chord, height, sweep, thick, mat_name):
    """Conformal teardrop base flange + gasket + screws + airfoil-section swept blade."""
    # Rubber perimeter gasket + painted mounting flange conformed to fuselage skin.
    hardware("DoorSeal").loft(
        [conformal_oval(skin, x0, y0, side, thick * 2.035, chord * 0.69, h, 20) for h in (-0.002, 0.0011)]
    )
    mesh.loft(
        [
            conformal_oval(skin, x0, y0, side, thick * 2.0, chord * 0.68, 0.001, 20),
            conformal_oval(skin, x0, y0, side, thick * 1.9, chord * 0.65, 0.005, 20),
            conformal_oval(skin, x0, y0, side, thick * 1.3, chord * 0.56, 0.009, 20),
        ]
    )
    screw = [(0, 0.0032), (0.0018, 0.0032), (0.0028, 0.0024)]
    for dy in (-chord * 0.45, chord * 0.45):
        foot = skin.point((x0, y0 + dy), side, 0.005)
        hardware("Fasteners").revolve(foot, side * Z, screw, 8)
    # Airfoil-section swept blade extending smoothly from the base flange.
    root = skin.point((x0, y0), side, 0.004)
    u, v = circle(20)
    # Symmetrical NACA-like foil: thick near leading edge (+Y), sharp trailing edge (-Y).
    foil_y = 0.5 * v
    foil_x = 0.5 * u * (0.72 + 0.36 * v)
    rings = []
    for t in (0.0, 0.14, 0.45, 0.80, 0.94, 1.0):
        c_t = chord * (1.0 - 0.36 * t)
        th_t = thick * (1.0 - 0.32 * t)
        if t == 1.0:
            c_t *= 0.82
            th_t *= 0.55
        centre = root + side * (height * t) * Z - (sweep * t) * Y
        ring = centre + np.outer(foil_x * th_t, X) + np.outer(foil_y * c_t, Y)
        if side < 0:
            ring = ring[::-1]
        rings.append(ring)
    mesh.loft(rings)


def gps_and_oat(parts, hardware, roof, probe_y=-.15, gps_y=-.20):
    """Low-profile roof WAAS/GPS teardrop dome puck and radiation-shielded OAT probe."""
    # WAAS/GPS antenna puck at (0.15, -0.20) with gasket, flange, dome and 4 corner screws.
    gx, gy = 0.15, gps_y
    hardware("DoorSeal").loft(
        [conformal_oval(roof, gx, gy, 1, 0.048, 0.062, h, 28) for h in (-0.002, 0.0025)]
    )
    gps = parts("AntennaBeige", "GpsAntenna")
    gps.loft(
        [
            conformal_oval(roof, gx, gy, 1, 0.046, 0.060, 0.001, 28),
            conformal_oval(roof, gx, gy, 1, 0.046, 0.060, 0.006, 28),
            conformal_oval(roof, gx, gy, 1, 0.042, 0.055, 0.013, 28),
            conformal_oval(roof, gx, gy, 1, 0.032, 0.042, 0.019, 28),
            conformal_oval(roof, gx, gy, 1, 0.015, 0.020, 0.022, 28),
        ]
    )
    screw = [(0, 0.0032), (0.0018, 0.0032), (0.0026, 0.0022)]
    for sx in (-0.032, 0.032):
        for sy in (-0.036, 0.036):
            foot = roof.point((gx + sx, gy + sy), 1, 0.006)
            hardware("Fasteners").revolve(foot, Z, screw, 8)

    # Davtron-style stainless outside-air-temperature probe at (0.05, -0.15).
    op = roof.point((0.05, probe_y), 1)
    hardware("DoorSeal").bar(op - 0.002 * Z, op + 0.003 * Z, 0.0115, 16)
    hardware("Brushed").revolve(op + 0.002 * Z, Z, [(0, 0.0095), (0.0055, 0.0095), (0.007, 0.008)], 6)
    oat = parts("Chrome", "OatProbe")
    oat.revolve(
        op + 0.008 * Z,
        Z,
        [
            (0.0, 0.0055),
            (0.014, 0.0052),
            (0.016, 0.0072),
            (0.040, 0.0072),
            (0.044, 0.0058),
            (0.046, 0.0028),
        ],
        20,
    )
    hardware("HardRubber").bar(op + 0.026 * Z, op + 0.036 * Z, 0.0074, 16)


def dorsal_elt(parts, hardware, spine):
    """ELT blade on the starboard shoulder, opposite the receiver in 0447."""
    blade = parts("AntennaBeige", "EltAntennaBlade")
    # Four-view result from the two root corners and the two at the narrow end.
    # Carry the local fore-and-aft slope through the base of the blade.
    x, y = 0.142, -2.060
    u, v = circle(36)

    def footprint(width, length, rise):
        return np.array([
            spine.point((x + width * a, y + length * b), 1, rise) for a, b in zip(u, v)
        ])

    hardware("DoorSeal").loft([
        footprint(0.037, 0.126, -0.002), footprint(0.037, 0.126, 0.0018)
    ], caps=False)
    flange = [
        footprint(0.037, 0.126, 0.0018), footprint(0.036, 0.125, 0.004),
        footprint(0.033, 0.12, 0.005), footprint(0.031, 0.119, 0.01),
        footprint(0.029, 0.116, 0.012),
    ]
    blade.loft(flange, caps=False)
    blade.cap(flange[-1])
    for dy in (-0.11, 0.11):
        hardware("Fasteners").revolve(
            spine.point((x, y + dy), 1, 0.011), Z,
            [(0, 0.0038), (0.0015, 0.0038), (0.0025, 0.0028)], 12,
        )
    sections = []
    for t, radius in ((0, 0.016), (0.06, 0.013), (0.18, 0.012),
                      (0.88, 0.010), (0.98, 0.009), (1, 0.007)):
        loop = []
        for a, b in zip(u, v):
            px = x + radius * a * (1 + 0.19 * b)
            # 0453 fixes the rake. The end views 0449 and 0451
            # limit the height of the short, flat-topped fairing.
            py = y - .013 - .015*t + (.097 - .018*t)*b
            root = spine.point((px, py), 1, 0.006)
            root[2] += t * (.309 + .003 * b - root[2])
            loop.append(root)
        sections.append(np.array(loop))
    blade.loft(sections)


def belly_antennas(parts, hardware, belly):
    """Conformal belly transponder rod, KA 44B ADF canoe, traffic, marker and ADS-B blades."""
    # CI-105 belly transponder ball-and-rod stub at (0.0, 0.55).
    xp = belly.point((0.0, 0.55), -1)
    hardware("DoorSeal").loft(
        [conformal_oval(belly, 0.0, 0.55, -1, 0.018, 0.030, h, 18) for h in (-0.002, 0.002)]
    )
    xpdr = parts("AntennaBeige", "TransponderAntenna")
    xpdr.loft(
        [
            conformal_oval(belly, 0.0, 0.55, -1, 0.016, 0.027, 0.001, 18),
            conformal_oval(belly, 0.0, 0.55, -1, 0.015, 0.025, 0.006, 18),
            conformal_oval(belly, 0.0, 0.55, -1, 0.009, 0.014, 0.012, 18),
        ]
    )
    hardware("Chrome").bar(xp - 0.010 * Z, xp - 0.082 * Z, 0.0032, 14, tip=0.0024)
    hardware("Chrome").revolve(
        xp - 0.082 * Z,
        -Z,
        [(0, 0.0024), (0.0025, 0.0055), (0.0065, 0.0055), (0.009, 0.0022)],
        16,
    )

    # Bendix/King KA 44B belly ADF loop/sense canoe fairing at (0.0, 0.05).
    hardware("DoorSeal").loft(
        [conformal_oval(belly, 0.0, 0.05, -1, 0.105, 0.275, h, 32) for h in (-0.002, 0.0025)]
    )
    adf = parts("AntennaBeige", "AdfAntenna")
    adf.loft(
        [
            conformal_oval(belly, 0.0, 0.05, -1, 0.100, 0.268, 0.001, 32),
            conformal_oval(belly, 0.0, 0.05, -1, 0.096, 0.258, 0.010, 32),
            conformal_oval(belly, 0.0, 0.05, -1, 0.082, 0.232, 0.023, 32),
            conformal_oval(belly, 0.0, 0.05, -1, 0.052, 0.180, 0.034, 32),
            conformal_oval(belly, 0.0, 0.05, -1, 0.018, 0.100, 0.038, 32),
        ]
    )
    screw = [(0, 0.0032), (0.0018, 0.0032), (0.0026, 0.0022)]
    for sx in (-0.078, 0.078):
        for sy in (-0.15, 0.05, 0.25):
            foot = belly.point((sx, sy), -1, 0.006)
            hardware("Fasteners").revolve(foot, -Z, screw, 8)

    # Belly L-band traffic shark-fin blade at (-0.15, -0.85).
    conformal_blade(
        belly,
        parts("AntennaWhite", "TrafficAntenna"),
        hardware,
        x0=-0.15,
        y0=-0.85,
        side=-1,
        chord=0.068,
        height=0.072,
        sweep=0.026,
        thick=0.010,
        mat_name="AntennaWhite",
    )

    # Low-profile boat-shaped belly marker beacon fairing at (0.0, -2.30).
    hardware("DoorSeal").loft(
        [conformal_oval(belly, 0.0, -2.30, -1, 0.036, 0.140, h, 28) for h in (-0.002, 0.0025)]
    )
    marker = parts("AntennaBeige", "MarkerBeaconAntenna")
    marker.loft(
        [
            conformal_oval(belly, 0.0, -2.30, -1, 0.034, 0.134, 0.001, 28),
            conformal_oval(belly, 0.0, -2.30, -1, 0.031, 0.125, 0.008, 28),
            conformal_oval(belly, 0.0, -2.30, -1, 0.023, 0.104, 0.018, 28),
            conformal_oval(belly, 0.0, -2.30, -1, 0.010, 0.064, 0.024, 28),
        ]
    )

    # Countersunk retainers on the narrow landing of the marker fairing.
    for dy in (-.102, .102):
        p = belly.point((0., -2.30+dy), -1, .0179)
        hardware("Fasteners").revolve(p, -Z, screw, 10)

    # Aft blade under the number in 0453. The flange is hidden behind the keel.
    conformal_blade(
        belly,
        parts("AntennaWhite", "AdsbAntenna"),
        hardware,
        x0=.095,
        y0=-2.577,
        side=-1,
        chord=.102,
        height=.114,
        sweep=.051,
        thick=0.010,
        mat_name="AntennaWhite",
    )


def build(assembly, base):
    parts = assembly.group("Airframe", "cabin_exterior")
    hardware = assembly.group("Airframe/AntennaHardware", "cabin_exterior")
    roof = Skin(base, ["CabinTrim", "HighWingTrim"], 2)
    spine = Skin(base, ["CabinTrim", "HighWingTrim", "CabinWhite"], 2)
    belly = Skin(base, ["GearStruts", "CabinWhite", "CabinTrim"], 2)
    fin = Skin(base, ["CabinWhite", "CabinTrim"], 0)
    for side, name, label in ((1, "Com1Whip", "Right"), (-1, "Com2Whip", "Left")):
        communication(parts, hardware, roof, side, name)
        navigation(parts, hardware, fin, side, label)
    gps_and_oat(parts, hardware, spine)
    dorsal_elt(parts, hardware, spine)
    belly_antennas(parts, hardware, belly)
