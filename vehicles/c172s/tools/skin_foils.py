"""Matched fixed and movable sections. All dimensions in aircraft metres."""

import numpy as np
from surfaces import X, Y, Z, unit, triangles
from stations import WING_Y, INCH
from skin_mesh import grid, stud, Cast
from airframe_hardware import static_wick, elev_z_bounds

SPAN = 433 * INCH
TAIL = 136 * INCH
CAP_EDGE = .544
ROOT_RIB = .575
ROOT = 64 * INCH
TIP = 44 * INCH
BREAK = 100.5 * INCH
OUTER = 5.12
TIP_STATION = 208 * INCH
HORN = 1.544
FLAP_BEADS = 26  # Distinct ends visible across the port flap, IMG_0445.
RUDDER = np.array([0, -4.86, -0.447])
ELEV = np.array([0, -4.85, -0.22])


def tip_return(mesh, rows, reverse):
    """Fold the fixed end around the open horn recess seen from aft."""
    # The first and last bays close the two jambs. Turn the remaining
    # perimeter forward into the hollow cap, with a narrow rolled edge.
    grid(mesh, rows[:2, [-1, 0]], reverse)
    grid(mesh, rows[-2:, [-1, 0]], reverse)
    ring = np.vstack((rows[1:-1, 0], rows[-2:0:-1, -1]))
    if reverse:
        ring = ring[::-1]
    mid = ring.mean(axis=0)
    lip = mid + (ring - mid) * [.966, 1., .90] + .0016 * Y
    back = mid + (lip - mid) * [.978, 1., .88] + .020 * Y
    grid(mesh, [ring, lip, back], wrap=True)
    mesh.cap(back)


def foil(mesh, rows, reverse=False, breaks=(), open_tip=False):
    """Bridge opposite sides at the ends. Keep the thin trailing face flat shaded."""
    rows = np.asarray(rows)
    start = 0
    for end in (*breaks, len(rows) - 1):
        section = rows[start : end + 1]
        grid(mesh, section, reverse)
        if open_tip and end == len(rows) - 1:
            tip_return(mesh, section, reverse)
        else:
            grid(mesh, section[:, [-1, 0]], reverse)
        start = end
    if reverse:
        rows = rows[::-1]
    n = rows.shape[1]
    a = np.arange(n // 2)
    b = n - 1 - a
    f = triangles(a[:-1], b[:-1], b[1:], a[1:])
    f = np.vstack((f, [a[-1], b[-1], a[-1] + 1]))
    mesh.add(rows[0], f)
    mesh.add(rows[-1], f[:, ::-1])


def fixed(x, nose, aft, z, end, thick, lip, normal=Z):
    """Round leading edge and a cambered back blending into the hinge spar."""
    t = np.array(
        [
            0,
            0.002,
            0.009,
            0.023,
            0.047,
            0.083,
            0.136,
            0.21,
            0.30,
            0.39,
            0.48,
            0.58,
            0.68,
            0.78,
            0.87,
            0.94,
            1,
        ]
    )
    u = t * (nose - aft)
    arch = np.sqrt(t) * (1 - t) * (1 - 0.48 * t)
    half = thick * arch / 0.334 + lip * t**2
    c = z + (end - z) * t + (0.12 if normal is Z else 0) * thick * np.sin(np.pi * t)
    axis = X if normal is Z else Z
    rings = [x * axis + (nose - u[:, None]) * Y + (c + s * half)[:, None] * normal for s in (-1, 1)]
    return np.vstack((rings[0][:0:-1], rings[1]))


# Short flat shoulders isolate the slope of the stamping from the broad sheet.
BEAD = ((-0.014, 0), (-0.008, 0), (-0.005, 0.0023), (-0.002, 0.0033),
        (0.002, 0.0033), (0.005, 0.0023), (0.008, 0), (0.014, 0))


def stamps(a, b, count):
    """Flap hem centres from the overlapping leading and trailing rows in 0445/0454/0455."""
    if count == FLAP_BEADS:
        return 0.63935 + np.arange(count) * 0.075135
    return np.linspace(a, b, count + 2)[1:-1]


def ribbed(a, b, count):
    """Pressed beads run through the skin and taper into the unfolded hems."""
    yield a, 0
    for center in stamps(a, b, count):
        for delta, depth in BEAD:
            yield center + delta, depth
    yield b, 0


def wedge(x, y, z, r, aft, trailing, bead, end=0.0014):
    """Circular hinge nose followed by thin skins, ending at a folded trailing edge."""
    t = np.array([0, 0.07, 0.33, 0.66, 0.94, 1])
    half = r * (1 - t) * (1 - 0.19 * t) + t * end + bead * np.array([0, 1, 1, 1, 1, 0])
    c = z + t * (trailing - z)
    runs = [X * x + (y + (aft - y) * t[:, None]) * Y + (c + s * half)[:, None] * Z for s in (-1, 1)]
    theta = np.arange(-3, 4) * np.pi / 8
    arc = [x * X + (y + r * np.cos(a)) * Y + (z + r * np.sin(a)) * Z for a in theta]
    return np.vstack((runs[0][::-1], arc, runs[1]))


def wing_edges(x):
    t = np.clip((x - BREAK) / (TIP_STATION - BREAK), 0, 1)
    leading = WING_Y - 0.105 * t
    return leading, leading - (ROOT + t * (TIP - ROOT))


def wing_control(x, flap):
    """Nose Y/Z, radius, trailing height and cove Y. The USD joint stays at its datum."""
    if flap:
        t = (x - 0.564) / 2.012
        return -0.885, 0.672 + 0.001 * t, 0.033, 0.6441 + 0.0006 * t, -0.846 + 0.010 * t
    # The constant-chord wing changes to a swept aileron seam in 0443 and 0455.
    # Leave room for the leading tube on both sides of the inherited X axis.
    t = (x - BREAK) / (OUTER - BREAK)
    edge = -0.897 + 0.310 * t
    radius = 0.025 - 0.010 * t
    gap = 0.008 + 0.014 * max(0, 1 - 1.8 * t)
    return edge - radius - gap, 0.690 + 0.065 * t, radius, 0.653 + 0.095 * t, edge


def aileron_pin(x):
    """Bearing at the lower side of the aileron nose, in the wing frame."""
    y, z, radius, _, _ = wing_control(x, False)
    return y * Y + (z - radius) * Z


def wing_camber(row, x):
    """Set crown height from the common upper tangencies in 0443–45 and 0454–55.

    Fit the lower arc through the pitot flange in 0432–34. The fixed part
    ends ahead of the hinge so measure chord fractions to the moving hem.
    """
    fore, aft = wing_edges(x)
    # Surveyed fastener rows constrain the underside at 6–12% chord.
    # Ease out at the spar, cabin root and outer panel.
    underside = row[:len(row) // 2]
    fraction = (fore - underside[:, 1]) / (fore - aft)
    depth = np.interp(fraction, [0, .014, .04, .06, .085, .12, .16, .21, .32],
                      [0, .001, .0038, .0056, .005, .0031, .0014, 0, 0])
    underside[:, 2] -= depth * np.interp(x, [0.75, 1.37, 1.93, BREAK], [0, 1, 1, 0])
    upper = row[len(row) // 2:]
    # 0432/33 and 0432/34 see the same curved return. The median heights
    # turn sharply in the last 25 mm. Keep the flange and cove stations.
    blend = np.interp(x, [.48, 1.03, 1.26, 1.92, 2.42], [0, .54, 1, 1, 0])
    if blend:
        # Set the return height relative to the local leading tangent.
        y = [.179, .274, .342, .390, .420, .437, .446, fore]
        z = [.622, .628, .637, .645, .648, .653, .663, .692]
        arc = row[len(underside) - 7:len(underside) + 1, 1:]
        # Move the photographed nose return with the leading tangent.
        z = np.array(z) + row[len(underside),2] - .692
        arc += blend * (np.column_stack((y, z)) - arc)
        # Keep the published datum at the leading tangent.
        upper[1:4, 2] -= blend * np.array([.018, .007, .001])
    t = (fore - upper[:, 1]) / (fore - aft)
    blend = np.clip((t - 0.005) / 0.132, 0, 1)
    recover = np.clip((0.763 - t) / 0.50, 0, 1)
    outboard = np.clip((x - BREAK) / (OUTER - BREAK), 0, 1)
    lower = (0.0256 + 0.0083 * outboard) * np.clip((5.32 - x) / 0.20, 0, 1)
    upper[:, 2] -= (lower * blend**2 * (3 - 2 * blend)
                     * recover**2 * (3 - 2 * recover))
    return row


def wing_row(x, section):
    nose, te = wing_edges(x)
    z = 0.702 + 0.018 * (x - 0.55)
    if section != "Tip":
        flap = section == "Flap"
        _, end, radius, _, aft = wing_control(x, flap)
        row = fixed(x, nose, aft, z, end, 0.106 - 0.023 * (x - 0.48) / (OUTER - 0.48),
                    radius + 0.001)
        row = wing_camber(row, x)
        if x < .575:
            # The closing rib has the same profile as the panel beside it.
            row = wing_row(.575, section)
            row[:, 0] = x - (.575-x) * np.clip((.075-row[:, 1])/.32, 0, 1)
            return row
        if not flap:
            # IMG_0455. The rotating nose comes closest to the lower lip
            # near midspan. Fit the two edges separately to the hinge sweep.
            t = (x - BREAK) / (OUTER - BREAK)
            blend = np.clip((OUTER - x) / 0.075, 0, 1)
            row[-1, 1] -= blend * np.interp(
                t, [0, 0.30, 0.48, 0.56, 0.65, 1], [0.021, 0.014, 0.005, 0.004, 0.006, 0.006]
            )
            row[0, 1] -= blend * np.interp(
                t, [0, 0.28, 0.65, 0.83, 1], [0.009, 0, 0, 0.003, 0.003]
            )
        return row
    # The cap wraps down around the end rib, with a rounded corner at each chord end.
    t = max(0, (x - TIP_STATION) / (SPAN / 2 - TIP_STATION))
    roll = 1 - np.sqrt(max(0, 1 - t * t))
    row = fixed(
        x,
        nose - 0.107 * roll,
        te + 0.071 * roll,
        z - 0.060 * t * t,
        0.753 - 0.042 * t * t,
        0.083 * (1 - 0.91 * roll),
        0.0017,
    )
    # The lamp shoe replaces the crest of the roll. Ease down ahead of the end rib
    # so the lower bezel stays proud of the sheet without changing the planform.
    shoulder = np.clip((row[:, 1] + 0.03) / 0.16, 0, 1)
    row[:, 2] -= 0.036 * t**3 * shoulder**2 * (3 - 2 * shoulder)
    return wing_camber(row, x)


def cove_lap(assembly, side, rows):
    """Rolled 1.4 mm sheet over the flap nose, with a return clear of the hinge arc."""
    strip = assembly.group("Airframe/WingServices", "wing_structure")("Enamel", "FlapLip")
    sections = []
    for row in rows:
        x, y, z = row[-1]
        # First bend let into the fixed skin, rear fold just over the round spar.
        h = np.interp(y + 0.074, row[-1:-4:-1, 1], row[-1:-4:-1, 2])
        top = np.array([[x, y + 0.074, h + 0.0008], [x, y, z + 0.0020],
                        [x, -0.861, z + 0.0019], [x, -0.869, z + 0.0013]])
        sections.append(np.vstack((top - 0.0014 * Z, top[::-1])))
    # The cap connects upper and lower edges across each bend.
    sections = np.array(sections)
    if side > 0:
        sections = sections[::-1]
    for i in range(8):
        grid(strip, sections[:, [i, (i + 1) % 8]])
    for pts, reverse in ((sections[0], True), (sections[-1], False)):
        faces = np.array([[j, j + 1, 6 - j] for j in range(3)] +
                         [[j, 6 - j, 7 - j] for j in range(3)])
        strip.add(pts, faces[:, ::-1] if reverse else faces)


def flap_root(assembly, side):
    """Fixed continuation of the root behind the rear spar beside the first bead in 0454."""
    fairing = assembly.group("Airframe/WingServices", "wing_structure")("Enamel", "RootCover")
    rows = []
    # The inboard sweep tucks into the roof. Pick up the actual rear
    # spar thickness and the neutral flap fold, including a section change.
    start, end = .373, 22.875*INCH-.004
    for u in np.linspace(0.,1.,8):
        x = start+(end-start)*u
        rib = wing_row(x, "Flap")
        lo, hi = rib[[0,-1],2]
        radius = (hi-lo)*.49
        _, _, _, fold, cove = wing_control(x,True)
        aft = wing_edges(x)[1]
        sweep = (1-u)**2
        y = cove-.22*radius
        hem = aft+(cove-aft)*.32*sweep
        z = (hi+lo)*.5
        # Roll the inboard end down into the shoulder, including the lower lip.
        # The outboard section remains the neutral control profile.
        roll = (hi-lo)*sweep
        section = wedge(side*x, y, z-.48*roll, radius, hem, fold-1.18*roll, 0)
        # The return below the fold fills the root fillet down to the post.
        # It feathers out before the moveable flap starts.
        section[:6,2] -= roll*np.array([0, .24, .37, .28, .15, 0])
        rows.append(section)
    foil(fairing, rows, side < 0)


def leading_fillet(assembly, side):
    """Continue the nose radius inboard of the constant-chord wing panel."""
    root = assembly.group("Airframe/WingServices", "wing_structure")("WhitePaint", "RootNose")
    ribs = [CAP_EDGE, ROOT_RIB]
    rows = np.array([wing_row(x, "Flap") for x in ribs]) * [side, 1, 1]
    foil(root, rows, side < 0)
    # Small round fitting on the cap, inboard of the joint (VHVTD and N112PZ).
    lamp = assembly.group("Airframe/WingServices", "wing_hardware")
    center = rows[0, 16] + side*.024*X - .003*Z
    lamp("DoorSeal", "RootLampRim").revolve(center, Y, [(-.004,.015),(.002,.014)], 16)
    lamp("InletDark", "RootLamp").revolve(center, Y, [(.002,.012),(.004,.009)], 16)
    # The joining line turns right round the leading edge on both caps.
    hardware = assembly.group("Airframe/WingServices", "wing_hardware")
    rim = wing_row(.608, "Flap")[8:26] * [side, 1, 1]
    n = unit(np.cross(np.gradient(rim, axis=0), X))
    hardware("Seam", "RootSeam").sweep(rim + .00035*n, .00112, X, 8)
    for j in (3, 6, 10, 13):
        stud(hardware("Fasteners", "CapScrews"), rim[j] - side*.011*X, n[j], .0026)


def flight_surfaces(assembly, base):
    wing = assembly.group("Airframe", "wing_structure")("WhitePaint", "HighWingTrim")
    for s, hand in ((-1, "Left"), (1, "Right")):
        leading_fillet(assembly, s)
        panels = []
        for name, xs in (
            ("Flap", np.r_[np.sort(np.r_[np.linspace(.575, 1.366, 10), 39*INCH]), np.linspace(1.4, 1.89, 15),
                           np.linspace(1.925, BREAK, 8)]),
            (
                "Aileron",
                np.r_[
                    np.linspace(BREAK + 0.004, 2.605, 3),
                    np.linspace(2.66, 2.945, 7),
                    np.linspace(3.015, OUTER, 22),
                ],
            ),
            (
                "Tip",
                np.r_[
                    OUTER + 0.004,
                    5.21, 207 * INCH,
                    TIP_STATION + (SPAN / 2 - TIP_STATION) * np.sin(np.linspace(0, np.pi / 2, 10)),
                ],
            ),
        ):
            rows = np.array([wing_row(x, name) for x in xs]) * [s, 1, 1]
            panels.extend(rows)
            if name == "Flap":
                cove_lap(assembly, s, rows)
            if name == "Tip":
                continue
            path = "ControlSurfaces/" + name + hand
            origin = np.array(
                base.GetPrimAtPath("/C172/" + path).GetAttribute("xformOp:translate").Get()
            )
            part = assembly.group(path, name.lower() + "_" + hand.lower())
            flap = name == "Flap"
            rows = []
            for x, h in ribbed(
                22.875 * INCH if flap else BREAK + 0.005,
                100 * INCH if flap else OUTER - 0.004,
                FLAP_BEADS if flap else 32,
            ):
                y, z, r, trailing, _ = wing_control(x, flap)
                rows.append(wedge(s * x, y, z, r, wing_edges(x)[1], trailing, h) - origin)
            foil(part("Enamel", "Surface"), rows, s < 0)
            for x in (39 * INCH, 85.875 * INCH) if flap else (2.82, 3.74, 4.96):
                # The aileron nose follows the swept spar. A pin on the
                # unswept control datum pierces the top skin in 0444.
                hinge = origin[2] * Z - .885 * Y if flap else aileron_pin(x)
                p = s * x * X - origin + hinge
                part("Forging", "FlapHangers" if flap else "Hinges").bar(
                    p - 0.021 * X, p + 0.021 * X, 0.009, 8
                )
                if flap:
                    part("Chrome", "FlapRollers").bar(p - 0.023 * X, p + 0.023 * X, 0.005, 8)
            if not flap:
                for x, label in ((4.25, "Inner"), (4.65, "Outer")):
                    static_wick(
                        part, np.array([s * x, wing_edges(x)[1], wing_control(x, False)[3]]) - origin, "StaticWick" + label
                    )
        foil(wing, panels, s < 0)
        flap_root(assembly, s)


# Open clevis pockets across the rolled nose. IMG_0474, 0476, 0477.
CLEVISES = (0.516, 0.825, 1.510)
# Starboard cutout corners and horn measured in 0451 and 0475.
TRIM_EDGES = (0.339, 1.227)
TRIM_SLOPE = 0.068
# Centrelines from transverse profiles at 10–28% and 32–57% chord in
# both 0451 and 0475, brought back to the neutral elevator. The stamp
# continues onto the tab. A pocket interrupts only the leading land.
ELEV_BEADS = (0.211, 0.295, 0.381, 0.471, 0.550, 0.632, 0.714, 0.795, 0.880,
              0.958, 1.036, 1.113, 1.191, 1.268, 1.345, 1.422, 1.499)


def elev_te_y(x):
    """Aft fold in the local hinge frame, traced in 0449, 0451 and 0475."""
    return -.545 + .123 * (x - .211)


def trim_line(x):
    """Piano hinge between the two measured forward tab corners."""
    return -0.3585 + TRIM_SLOPE * (x - TRIM_EDGES[0])


def elevator_beads(left, right):
    """Narrow beads between flat lands on the main sheet and the tab."""
    yield left, 0
    for x in ELEV_BEADS:
        if left < x < right:
            for dx, h in ((-8, 0), (-5, 0), (-2.8, 0.0017), (-1, 0.0023),
                          (1, 0.0023), (2.8, 0.0017), (5, 0), (8, 0)):
                # A doubled shoulder keeps normals on the flat web level.
                # The cheek stations already supply the shoulder at the pocket.
                if abs(dx) == 8 and min(abs(x + dx / 1000 - c) for c in (.803, 1.478)) < .003:
                    continue
                yield x + dx * 0.001, h
    yield right, 0


def socket_setback(x):
    """Return depth behind the pivot for inner, middle and outer clevis pockets."""
    return .0206 if x > 1.4 else .020 if x > .65 else .017


def elevator_sections(left, right):
    """Break the surface normals at each cheek while retaining a continuous aft sheet."""
    rows = list(elevator_beads(left, right))
    for center in CLEVISES:
        if not left < center < right:
            continue
        width = 0.030 if center > 1 else 0.022
        rows.extend((center + dx, 0) for dx in (-width - 0.002, -width, width, width + 0.002))
    for x, h in sorted(rows):
        d = min(abs(x - center) for center in CLEVISES)
        yield x, h, d < (0.031 if x > 1.4 else 0.023)


def inner_edge(aft):
    """Inboard cut from 0451 and 0475, with room for the swept rudder."""
    return np.interp(aft, [0, .038, .18, .36, .547], [.077, .079, .108, .153, .201])


def rib_start(x):
    """Start the first complete pressings slightly inboard of their trailing ends."""
    return np.interp(x, [.211, .295, .32], [.012, .009, 0.])


def elevator(assembly, s, hand):
    part = assembly.group("ControlSurfaces/Elevator", "elevator")
    mesh = part("Enamel", "Surface")
    runs = [(0.194, HORN, False)]
    if s > 0:
        a, b = TRIM_EDGES
        # Give the two returned cheeks a small developed width. This
        # avoids a knife edge where the hinge recess meets the aft hem.
        runs = [(0.194, a - 0.008, False), (a, b, True), (b + 0.006, HORN, False)]
    rows = []
    cuts = []
    for left, right, trim in runs:
        if rows:
            cuts.extend([len(rows) - 1, len(rows)])
        recessed = False
        for x, h, pocket in elevator_sections(left, right):
            y = trim_line(x) + 0.0016 if trim else elev_te_y(x)
            if recessed != pocket:
                cuts.extend([len(rows) - 1, len(rows)])
                recessed = pocket
            setback = socket_setback(x) if pocket else 0
            shape = wedge(s * x, -setback, 0, 0.031 if pocket else 0.032,
                          y, 0.009 if trim else 0.0125, h, 0.009 if trim else 0.0015)
            if h:
                # The hat ends flatten and flare where the skin meets the nose.
                center = min(ELEV_BEADS, key=lambda c: abs(c - x))
                shape[[4, 14], 0] += s * .45 * (x - center)
                shape[[4, 14], 2] += np.array([1, -1]) * .35 * h
            if x == 0.194:
                shape[:, 0] = s * inner_edge(-shape[:, 1])
            elif x < .32:
                # Keep the tab hinge and both trailing edges fixed.
                center = min(ELEV_BEADS, key=lambda c: abs(c - x))
                end = -elev_te_y(x)
                shape[:, 0] -= s * rib_start(center) * np.clip(1 + shape[:, 1]/end, 0, 1)
            if pocket:
                # Short return into the aperture. The bearing remains exposed
                # between folded cheeks even with the elevator on its stop.
                shape[6:13, 1] = -setback + 0.002 * np.cos(np.arange(-3, 4) * np.pi / 8)
            rows.append(shape)
    foil(mesh, rows, s < 0, cuts)
    # Extended tip ahead of the hinge axis. Its inboard face clears the stabilizer.
    tip = []
    for t in np.linspace(0, np.pi / 2, 13):
        x = HORN + 0.004 + (TAIL / 2 - HORN - 0.004) * np.sin(t)
        k = 1 - np.cos(t)
        tip.append(
            fixed(
                s * x,
                0.150 - 0.027 * k**3,
                elev_te_y(x) + 0.022 * k**4,
                0.022 - 0.009 * k,
                0.0125,
                0.027 * (1 - 0.78 * k**2),
                0.0017,
            )
        )
    foil(part("WhitePaint", "BalanceHorn"), tip, s < 0)
    cap_edge(part, s)
    # The inboard starboard wick moves with the trim tab.
    if s < 0:
        static_wick(part, np.array([-1.16, elev_te_y(1.16), 0.0125]), "StaticWickInboard", 0.158)
    static_wick(part, np.array([s * 1.60, elev_te_y(1.60) + 0.004, 0.0125]), "StaticWick" + hand, 0.157)


def cap_edge(part, side):
    """The removable tip crosses the balance behind the outer bearing."""
    horn = Cast(part("WhitePaint", "BalanceHorn"), 2)
    edge = part("LapEdge", "CapSeam")
    # The outboard run turns in toward the bearing, then forward around
    # the cheek. Keep the jog on the moving metal all the way to the lip.
    run = [(1.621, y) for y in np.linspace(elev_te_y(1.621) + .004, -.022, 26)]
    run += [(u, -.022) for u in np.linspace(1.614, 1.551, 10)]
    run += [(1.551, y) for y in np.linspace(-.016, .134, 21)]
    run += [(x, .134) for x in np.linspace(1.558, 1.696, 18)]
    line = [horn.point((side*x, y), 1, .00025) for x, y in run]
    edge.sweep(line, .00068, Z, 6)
    for y in (-.014, .034, .082):
        stud(part("Rivet", "HornButtons"), *horn.seat((side*1.556, y), 1), .0028)
    for x, y in ((1.566, .123), (1.689, .116), (1.636, -.026), (1.636, .057)):
        stud(part("Fasteners", "BalanceBolts"), *horn.seat((side*x, y), 1), .0031)
    # The open channel at the far clevis looks onto the inside of the
    # balance. This return rolls inboard, leaving the bearing accessible.
    cheek = part("Oxide", "HornReturn")
    cheek.box((side*1.547, .026, .005), (.0026, .132, .034), .001, 2)


def trim_tab(assembly):
    # Extend the cut along the original axis, keeping the authored pivot and channel.
    mid = 0.475
    y = trim_line(mid)
    z = np.mean(elev_z_bounds(mid, y))
    pivot = np.array([mid, y, z])
    axis = unit(X + TRIM_SLOPE * Y)
    tab = assembly.group(
        "ControlSurfaces/Elevator/TrimTab", "elevator", [("trim_elevator", pivot, axis, -1.0, False)]
    )
    rings = [
        wedge(x, trim_line(x) - 0.0068, z, 0.006, elev_te_y(x), 0.0125, h)
        for x, h in elevator_beads(TRIM_EDGES[0] + 0.003, TRIM_EDGES[1] - 0.003)
    ]
    foil(tab("Enamel", "Surface"), rings)
    static_wick(tab, np.array([1.144, elev_te_y(1.144), 0.0125]), "StaticWickInboard", 0.158)
    for x in np.arange(0.362, 1.213, 0.026):
        q = np.array([x, trim_line(x), z])
        tab("Brushed", "Hinge").bar(q - 0.012 * axis, q - 0.0005 * axis, 0.0042, 12)
        part = assembly.group("ControlSurfaces/Elevator", "elevator")
        part("Enamel", "FixedKnuckles").bar(q, q + 0.0125 * axis, 0.004, 12)
    for name, d, r in (("HornBase", 0.006, 0.009), ("Horn", 0.026, 0.005)):
        p = np.array([0.474, trim_line(0.474) - 0.037, z])
        tab("Forging", name).bar(p, p - d * Z, r, 8)
    tab("Chrome", "ClevisPin").bar(p - 0.026 * Z - 0.009 * X, p - 0.026 * Z + 0.009 * X, 0.002, 8)
    part = assembly.group("ControlSurfaces/Elevator", "elevator")
    part("Chrome", "TrimPushrod").bar(p - 0.026 * Z, p - 0.029 * Z + 0.159 * Y, 0.003, 8)
    # Form an open U around the pushrod. The hem beds either side of the
    # slot, with an unobstructed tunnel to the exposed clevis at the tab.
    shroud = part("WhitePaint", "TrimActuatorShroud")
    arc = np.linspace(0, np.pi, 11)
    rows = []
    for y, depth in [(.088,.015),(.104,.018),(.166,.018),(.182,.013),(.198,.004)]:
        section = np.column_stack((.0165*np.cos(arc),np.full_like(arc,y),
                                   -.013-depth*np.sin(arc)))
        rows.append(p + section)
    grid(shroud,rows)


def stabilizer_lip(assembly, side):
    """Aluminium return above the hinge tube. The aft hem stands clear of its sweep."""
    lip = assembly.group("Airframe/TailServices", "cabin_exterior")("Enamel", "StabilizerLip")
    # Positive winding in YZ as the loft advances along X.
    section = np.array([[0.040, 0.0349], [0.009, 0.0347], [0.009, 0.0333],
                        [0.040, 0.0331]])
    rings = [ELEV + np.column_stack((np.full(len(section), x), section)) for x in
             np.linspace(0.087 * side, 1.539 * side, 25)]
    rings = np.array(rings if side > 0 else rings[::-1])
    for i in range(4):
        grid(lip, rings[:, [i, (i + 1) % 4]])
    lip.cap(rings[0][::-1])
    lip.cap(rings[-1])


def stabilizer_section(x):
    """Turn the leading edge aft at the cone while holding the hinge spar."""
    t = np.clip((.62 - x) / .45, 0, 1)
    turn = t*t*(3-2*t)
    # Follow the extra sweep out of the fillet in 0473. Fade into the
    # outer panel before the balance cut so the horn clearance stays put.
    blend = np.clip((x - .175) / 1.28, 0, 1)
    setback = .043 + .009 * np.clip((x - .404) / .275, 0, 1)
    nose = .746 - .211*x - setback * 6.75 * blend * (1 - blend)**2
    return fixed(x, nose, .035, .0445 - .0215*x + .040*turn,
                 0, .059 - .014*x, .034) + ELEV


def horizontal_tail(assembly):
    stab = assembly.group("Airframe", "cabin_exterior")("WhitePaint", "Stabilizer")
    for s, hand in ((-1, "Left"), (1, "Right")):
        rows = []
        for x in np.linspace(0.074, HORN - 0.005, 19):
            rows.append(stabilizer_section(x) * [s, 1, 1])
        # Rounded leading portion of the tip, separated from the elevator horn.
        for t in np.linspace(0, np.pi / 2, 10):
            x = HORN - 0.001 + (TAIL / 2 - HORN + 0.001) * np.sin(t)
            k = 1 - np.cos(t)
            rows.append(
                fixed(
                    s * x,
                    0.411 - 0.047 * k - 0.066 * k**2,
                    0.162 - 0.005 * k**3,
                    0.011,
                    0.008,
                    0.038 * (1 - 0.86 * k),
                    0.021 * (1 - 0.80 * k),
                )
                + ELEV
            )
        foil(stab, rows, s < 0, (18, 19), open_tip=True)
        stabilizer_lip(assembly, s)
        elevator(assembly, s, hand)
    trim_tab(assembly)


def fin_aft(z):
    """Sheet break, including the notch under the swept balance at the crown."""
    # This is the edge of the fairing. The inherited hinge axis stays inside it.
    return np.interp(z, [-0.447, -0.214, -0.060, 0.66, 1.22, 1.30, 1.406],
                     [-4.820, -4.858, -4.906, -5.267, -5.550, -5.413, -5.458])


def rudder_te(z):
    """Slope break at the ground tab, then a rolled corner alongside the lamp."""
    return np.interp(z, [-0.447, -0.355, -0.230, 0.065, 0.965, 1.34, 1.373, 1.39],
                     [-5.404, -5.482, -5.476, -5.48, -5.78, -5.911, -5.908, -5.896])


def vertical_tail(assembly):
    fixed_part = assembly.group("Airframe", "cabin_exterior")
    fin = fixed_part("WhitePaint", "Fin")
    rows = []
    # Leading-edge rays from both flanks (0448, 0452) agree with the
    # forward-looking 0473. 0453 carries the dorsal seam up to the aerial.
    profile = np.array([
        (-0.447, -4.680, 0.088), (-0.214, -4.200, 0.088),
        (-0.060, -3.720, 0.078), (0.020, -2.750, 0.067),
        (0.085, -2.218, 0.059), (0.200, -2.218, 0.050),
        (0.257, -2.218, 0.045), (0.272, -2.534, 0.043),
        (0.293, -2.901, 0.042), (0.327, -3.332, 0.040),
        (0.344, -3.801, 0.040), (0.358, -3.956, 0.041),
        (0.368, -4.068, 0.042), (0.381, -4.153, 0.044),
        (0.414, -4.250, 0.048), (0.455, -4.331, 0.051),
        (0.496, -4.392, 0.053), (0.536, -4.436, 0.054),
        (0.895, -4.755, 0.051), (1.220, -5.045, 0.043),
        (1.300, -5.115, 0.039), (1.340, -5.147, 0.037),
        (1.370, -5.176, 0.035), (1.390, -5.201, 0.033),
        (1.401, -5.231, 0.031), (1.406, -5.268, 0.029),
    ])
    for z in np.union1d(profile[:, 0], np.r_[np.linspace(-0.40, 0.15, 8),
                                              np.linspace(0.59, 1.175, 11)]):
        y = np.interp(z, profile[:, 0], profile[:, 1])
        width = np.interp(z, profile[:, 0], profile[:, 2])
        row = fixed(z, y, fin_aft(z), 0, 0, width, 0.032, -X)
        # Wrapped aft return. The narrow flat between the two rolled
        # corners is recessed from the sides of the fin in 0450.
        turn = np.clip((.18 - z) / .24, 0, 1)
        depth = .003 + .015 * turn
        row[[0, -1], 1] += depth
        row[[1, -2], 1] += depth * .7
        row[[2, -3], 1] += depth * .40
        theta = np.linspace(.23, 1.425, 5)
        lip = np.column_stack((.032 * np.cos(theta), fin_aft(z) + depth *
                               (1 - np.sin(theta)), np.full_like(theta, z)))
        rows.append(np.vstack((lip[::-1], row, lip * [-1, 1, 1])))
    foil(fin, rows)
    rudder(assembly)


def rudder_wick(part):
    """Bent upper discharger and the two screw heads on the starboard strap."""
    # The break at the edge of the strap is visible on both flanks.
    base = np.array([0, rudder_te(.964), .964]) - RUDDER
    knee = np.array([0, -5.817, .964]) - RUDDER
    tip = np.array([0, -5.917, .917]) - RUDDER
    part("BrakeSteel", "StaticWickBase").box(
        base + .037 * Y + .005 * X, (.004, .085, .011), .0015, 2, (X, Y, Z)
    )
    for y in (.031, .068):
        p = base + y * Y + .007 * X
        part("Fasteners", "StaticWickRivets").bar(p, p + .001 * X, .0025, 10)
    rod = part("HardRubber", "StaticWick")
    rod.bar(base + .006 * Y, knee, .0025, 10, tip=.002)
    rod.bar(knee, tip, .002, 10, tip=.00145)
    part("Brushed", "StaticWickTip").bar(tip + .009 * (Y + .4 * Z), tip, .00165, 10)


def ground_tab(part):
    """Folded trailing corner and seven fixings below the wick in 0448."""
    edge = np.array([[-5.471, .0479], [-5.468, -.2357], [-5.4944, -.1984],
                     [-5.5030, -.1922], [-5.5063, -.1825], [-5.4742, .0431]])
    flap = part("Enamel", "GroundTrimTab")
    loops = [np.column_stack((np.full(len(edge), x), edge)) - RUDDER for x in (.002, .005)]
    flap.loft([ring[::-1] for ring in loops])
    # The bent flange is riveted over the rudder skin.
    a, b = loops[-1][:2]
    part("LapEdge", "GroundTrimFlange").bar(a, b, .0013, 8)
    for t in np.linspace(.034, .96, 7):
        center = a + t * (b - a) - .008 * Y
        stud(part("Fasteners", "GroundTrimRivets"), center, X, .003)
        stud(part("Fasteners", "GroundTrimRivets"), center - .003 * X, -X, .003)


def rudder(assembly):
    """The lip rolls around the hinge clearance and into the raised tip cap."""
    part = assembly.group("ControlSurfaces/Rudder", "rudder")
    rows = []
    stations = [(-0.447, 0), (-0.432, 0), (-0.413, 0), (-0.35, 0)]
    stations.extend((z, 0) for z in np.union1d(
        np.linspace(-.31, 1.172, 29), [-.235, -.214, -.199, -.181, -.164, -.149]
    ))
    stations.extend((z, 0) for z in (1.19, 1.22, 1.30, 1.34, 1.36, 1.373, 1.39))
    for z, _ in stations:
        # Room for the rolled nose through 16 degrees. Increase the recess
        # towards the upper hinge as the fairing departs from the pin axis.
        gap = np.interp(z, [-0.447, -0.214, 0.04, 0.65, 1.19, 1.22, 1.30],
                        [.006, .006, .005, .009, .015, .020, .013])
        # The relieved corner steps aft above the elevator bearing (0450).
        notch = np.interp(z, [-.235, -.214, -.199, -.181, -.164, -.149],
                            [0, .002, .012, .013, .003, 0])
        y = fin_aft(z) - gap - notch
        te = rudder_te(z)
        # The lower rolled nose swells over the bearing, then tapers
        # rapidly to the narrow lower hem at the elevator cutout.
        radius = np.interp(z, [-.447, -.28, -.21, -.145, -.080, .02, .23, .4, .6],
                           [.033, .028, .032, .061, .086, .087, .049, .035, .032])
        # 0448 and 0452 show a continuous flat sheet across the rudder.
        yz = wedge(0, y - radius, 0, radius, te, 0, 0, .00165)
        rows.append(np.column_stack((-yz[:, 2], yz[:, 1], np.full(len(yz), z))) - RUDDER)
    foil(part("Enamel", "Surface"), rows)
    ground_tab(part)
    rudder_wick(part)
    static_wick(part, np.array([0, rudder_te(0.067), 0.067]) - RUDDER, "LowerWick", 0.113)
    # 0448/0452. End the folded edge ahead of the socket. The lens
    # establishes overall length, including the exposed glass aft of the bezel.
    lamp = np.array([0, -5.917, 1.363]) - RUDDER
    part("WhitePaint", "TailLightShroud").revolve(
        lamp, -Y, [(-0.098, 0.008), (-0.067, 0.017), (-0.021, 0.020),
                   (-0.005, 0.019), (0, 0.016)], 24
    )
    part("Brushed", "TailLightRim").revolve(
        lamp, -Y, [(-.011, .018), (-.009, .020), (-.006, .020), (-.005, .018)], 24
    )
    part("DoorSeal", "TailLightSeal").bar(lamp + 0.001 * Y, lamp - 0.002 * Y, 0.0155, 24)
    part("Chrome", "TailLightReflector").bar(lamp - 0.0018 * Y, lamp - 0.004 * Y, 0.014, 24)
    part("LensClear", "TailLight").revolve(
        lamp, -Y, [(0.003, 0.013), (0.008, 0.014), (0.014, 0.012),
                   (0.018, 0.008), (0.020, 0.003)], 24
    )


def build(assembly, base):
    flight_surfaces(assembly, base)
    horizontal_tail(assembly)
    vertical_tail(assembly)


def cap_section():
    """Terminal section in the aircraft frame, indexed like the end rib.

    Intersections at the port lamp land from N24221 and N405CE. The outer
    lens is the span datum forward. The trailing corner reaches full span.
    """
    y = np.array([367,365,357,342,316,277,219,138,40,-59,-157,-266,-375,-485,-590,-671,-742])
    lower = [903,895,884,874,869,868,871,875,880,884,889,894,899,905,916,922,928]
    upper = [903,912,923,935,947,959,970,978,982,982,979,973,965,955,947,939,932]
    t = np.clip((y+290)/385,0,1)
    x = SPAN/2-.035*t*t*(3-2*t)
    return np.column_stack((np.r_[x[:0:-1],x],
                            .001*np.r_[y[:0:-1],y], .001*np.r_[lower[:0:-1],upper]))


def form_tips(assembly):
    """Replace the old sharp roll with the full depth end section after transport."""
    from surfaces import Mesh, weighted_normals

    wing = assembly.meshes['Airframe/HighWingTrim']
    for p in wing.points:
        mask = abs(p[:,0])>TIP_STATION+.00001
        if not mask.any():
            continue
        sign = np.sign(p[mask][0,0])
        end = cap_section()*[sign,1,1]
        if len(p)==33:
            p[:] = end
        else:
            # Main loft and folded trailing face share the same end stations.
            rows = p.reshape(-1,2 if len(p[mask])==18 else 33,3)[-10:]
            target = end[[-1,0]] if rows.shape[1]==2 else end
            t = np.linspace(0,np.pi/2,10)[1:,None]
            a = np.sin(t)
            w = np.sin(t)**2
            rows[1:,:,0] = rows[0,:,0]+a*(target[:,0]-rows[0,:,0])
            rows[1:,:,1:] = rows[0,:,1:]+w[:,:,None]*(target[:,1:]-rows[0,:,1:])
    # Earlier apertures leave unattached samples at the landing light.
    # Recompute on referenced faces only, avoiding zero-length normals.
    vertices = np.vstack(wing.points)
    ids,faces = np.unique(np.vstack(wing.faces),return_inverse=True)
    normals = np.vstack(wing.normals)
    normals[ids] = weighted_normals(vertices[ids],faces.reshape(-1,3))
    cursor = 0
    for p,n in zip(wing.points,wing.normals):
        mask = abs(p[:,0])>TIP_STATION+.00001
        n[mask] = normals[cursor:cursor+len(p)][mask]
        cursor += len(p)
    # The access seam encircles the shoe, distinct from the WS 208 splice.
    host = Cast(wing)
    assembly.meshes["Airframe/WingLights/EndCapJoint"] = Mesh()
    screws = assembly.meshes["Airframe/WingLights/EndCapScrews"]
    mounts = np.vstack(screws.points).reshape(-1,52,3).mean(1)
    assembly.meshes["Airframe/WingLights/EndCapScrews"] = Mesh()
    from skin_rivets import lap
    part = assembly.group("Airframe/WingLights","wing_hardware")
    path = [(332,903),(329,920),(313,940),(286,952),(243,962),(195,966),
            (159,961),(128,945),(106,922),(102,902),(112,889),(139,883),
            (190,880),(262,876),(301,877),(323,887),(332,903)]
    path = np.asarray(path)*.001
    for side in (-1,1):
        for a,b in zip(path,path[1:]):
            lap(part("LapEdge","EndCapJoint"),host,side,a,b,.60,step=.008)
        # Carry the original fastener pattern to its closest seam stations.
        d = np.diff(path,axis=0)
        for uv in mounts[mounts[:,0]*side>0,1:]:
            t = np.sum((uv-path[:-1])*d,1)/np.sum(d*d,1)
            q = path[:-1]+np.clip(t,0,1)[:,None]*d
            hit = q[np.argmin(np.linalg.norm(q-uv,axis=1))]
            stud(part("Fasteners","EndCapScrews"),*host.seat(hit,side),.0038)
