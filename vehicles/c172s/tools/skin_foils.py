"""Matched fixed and movable sections. All dimensions in aircraft metres."""

import csv
from pathlib import Path

import numpy as np
from surfaces import X, Y, Z, unit, triangles
from stations import INCH
import wing_data as wd
import wing_survey as survey
import wing_motion
from wing_data import BREAK, CAP_EDGE, OUTER, ROOT, SPAN, TIP, TIP_STATION
from skin_mesh import grid, stud, Cast
from airframe_hardware import static_wick, elev_z_bounds

TAIL = 136 * INCH
HORN = 1.544
FLAP_BEADS = wd.flap.pressings  # Distinct ends visible across the port flap, IMG_0445.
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


def fixed(x, nose, aft, z, end, thick, lip, normal=Z, shape=None):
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
    if shape is not None:
        t = np.array(shape.fixed_fractions)
    slope, scale, camber = ((shape.arch_slope, shape.arch_scale, shape.camber)
                             if shape else (.48, .334, .12))
    u = t * (nose - aft)
    arch = np.sqrt(t) * (1 - t) * (1 - slope * t)
    half = thick * arch / scale + lip * t**2
    c = z + (end - z) * t + (camber if normal is Z else 0) * thick * np.sin(np.pi * t)
    axis = X if normal is Z else Z
    rings = [x * axis + (nose - u[:, None]) * Y + (c + s * half)[:, None] * normal for s in (-1, 1)]
    return np.vstack((rings[0][:0:-1], rings[1]))


# Short flat shoulders isolate the slope of the stamping from the broad sheet.
BEAD = wd.loft.pressing


def stamps(a, b, count):
    """Flap hem centres from the overlapping leading and trailing rows in 0445/0454/0455."""
    if count == FLAP_BEADS:
        return wd.flap.first_pressing + np.arange(count) * wd.flap.pitch
    return np.linspace(a, b, count + 2)[1:-1]


def ribbed(a, b, count):
    """Pressed beads run through the skin and taper into the unfolded hems."""
    yield a, 0
    for center in stamps(a, b, count):
        for delta, depth in BEAD:
            yield center + delta, depth
    yield b, 0


def wedge(x, y, z, r, aft, trailing, bead, end=0.0014, loft=None):
    """Circular hinge nose followed by thin skins, ending at a folded trailing edge."""
    t = np.array(loft.moving_fractions if loft else [0, 0.07, 0.33, 0.66, 0.94, 1])
    taper = loft.moving_taper if loft else .19
    if loft:
        end = loft.hem_depth
    half = r * (1 - t) * (1 - taper * t) + t * end + bead * np.array([0, 1, 1, 1, 1, 0])
    c = z + t * (trailing - z)
    runs = [X * x + (y + (aft - y) * t[:, None]) * Y + (c + s * half)[:, None] * Z for s in (-1, 1)]
    theta = np.arange(-3, 4) * np.pi / 8
    arc = [x * X + (y + r * np.cos(a)) * Y + (z + r * np.sin(a)) * Z for a in theta]
    return np.vstack((runs[0][::-1], arc, runs[1]))


def wing_edges(x):
    a,b = survey.jig(survey.surface(x,[0,1]))
    return a[1],b[1]


def wing_control(x,flap):
    return survey.control(x,flap)


def aileron_pin(x):
    return survey.jig(survey.pin(x,False))-x*X


def wing_row(x, section):
    """Use one section for the wing, windshield notch and root cover."""
    if x > TIP_STATION+1e-6:
        # Temporary shoe for lamp fittings. form_tips finishes it after transport.
        return rolled_tip(x, *wing_edges(x), wd.raw_height(x))
    return survey.fixed(x,section)


def rolled_tip(x, nose, te, z):
    """Pre-registration lamp seat and cap blank. Finish at the measured end rib."""
    c = wd.tip
    t = max(0, (x - TIP_STATION) / (SPAN / 2 - TIP_STATION))
    roll = 1 - np.sqrt(max(0, 1 - t * t))
    row = fixed(x, nose - c.nose_retreat * roll, te + c.hem_retreat * roll,
                z - c.nose_drop*t*t, c.trailing_z - c.hem_drop*t*t,
                c.half_depth * (1 - c.roll_loss * roll), c.lip, shape=wd.section)
    shoulder = np.clip((row[:, 1] - c.bezel_y) / c.bezel_width, 0, 1)
    row[:, 2] -= c.bezel_drop * t**3 * shoulder**2 * (3 - 2 * shoulder)
    return row


def flap_root(assembly, side):
    """Fixed continuation of the root behind the rear spar beside the first bead in 0454."""
    fairing = assembly.group("Airframe/WingServices", "wing_structure")("Enamel", "RootCover")
    rows = []
    c = wd.root
    end = c.cover_x[-1]
    for x in c.cover_x:
        # Keep every wing-side station from the wing survey. Blend into
        # the swept cabin return inside the closing rib. Clip the sweep
        # at the first rail so the hidden tip cannot enter the headliner.
        t = np.clip((end-x)/c.roll_width, 0, 1)
        curl = 1 - np.sqrt(1 - t*t)
        u = np.clip((x-c.bend_x)/(c.cap_edge-c.bend_x), 0, 1)
        mix = u*u*(3-2*u)
        sweep = ((end-x)/c.roll_y)**2
        rib = wing_row(x, "Flap")
        lo, hi = rib[[0, -1], 2]
        radius = (hi-lo)*c.radius_factor
        # Roll the closing rib into the pillar. At the flap use the same
        # wedge as the surveyed wing and preserve its running clearance.
        y = rib[0,1] - radius - .001
        z = (hi+lo)*.5
        roll = (hi-lo)*sweep
        hem = c.aft_y + (y-c.aft_y)*.32*sweep
        section = wedge(side*x, y, z-.48*roll, radius, hem, c.aft_z-1.18*roll, 0, loft=wd.loft)
        section[:6,2] -= roll*np.array([0, .24, .37, .28, .15, 0])
        surveyed = wedge(side*x, y, z-max(c.bend_x-x,0)*c.bend_slope, radius,
                         c.aft_y+c.roll_y*curl, c.aft_z-c.roll_z*curl, 0, loft=wd.loft)
        rows.append((1-mix)*section + mix*surveyed)
    foil(fairing, rows, side < 0)


def nose_rib(x):
    """Rolled inner end of the nose cap, returning to the survey before the vent."""
    rib = wing_row(x, "Flap").copy()
    span = np.clip((x-CAP_EDGE)/.020, 0., 1.)
    roll = (1-span)**2*(1+2*span)
    # N24221 and N405CE show the cap projecting forward at the
    # glass. Preserve the upper and lower tangencies to the roof and rail.
    nose = rib[16].copy()
    for flank in (rib[10:17], rib[22:16:-1]):
        y = flank[:,1]
        t = np.clip((y-y[0])/(nose[1]-y[0]), 0., 1.)
        h = flank[:,2]-nose[2]
        flank[:,2] += roll*np.where(h>0, .46*h*t*t, .24*h*t*t)
        y += .019*roll*t*t
    return rib


def leading_fillet(assembly, side):
    """Continue the nose radius inboard of the constant-chord wing panel."""
    root = assembly.group("Airframe/WingServices", "wing_structure")("WhitePaint", "RootNose")
    ribs = [CAP_EDGE, CAP_EDGE+.006, CAP_EDGE+.014, CAP_EDGE+.020, wd.plan.panel_start]
    rows = np.array([nose_rib(x) for x in ribs]) * [side, 1, 1]
    foil(root, rows, side < 0)
    # The vent sits on the rolled leading edge. Seat the entire
    # flange on the rib profile, including the three small fixings.
    vent = assembly.group("Airframe/WingServices", "wing_hardware")
    center = rows[-1,16].copy()
    center[0] = side*(CAP_EDGE + wd.root.vent_dx)
    center[2] += wd.root.vent_dz
    flank = rows[-1,10:23]
    def seat(offset, lift):
        p = center + offset
        p[...,1] = np.interp(p[...,2],flank[:,2],flank[:,1]) + lift
        return p
    a = np.arange(20)*np.pi/10
    radial = np.outer(np.cos(a),X) + np.outer(np.sin(a),Z)
    lip = [seat(r*radial,h) for r,h in
           ((.017,-.0005),(.016,.0018),(.014,.0027),(.013,.0011))]
    grid(vent("WhitePaint","RootVentLip"),lip,True,True)
    vent("InletDark","RootVent").add(
        np.vstack((lip[-1],seat(np.zeros(3),.0005))),
        [(20,(i+1)%20,i) for i in range(20)])
    for dx,dz in ((0,.024),(-.0165,-.015),(.0165,-.015)):
        p = seat([side*dx,0,dz],.0004)
        normal = unit(np.array([0,1,-np.interp(p[2],flank[:,2],np.gradient(flank[:,1],flank[:,2]))]))
        stud(vent("Fasteners","VentScrews"),p,normal,.00255)
    # The joining line turns right round the leading edge on both caps.
    hardware = assembly.group("Airframe/WingServices", "wing_hardware")
    rim = wing_row(wd.root.seam_x, "Flap")[8:26] * [side, 1, 1]
    n = unit(np.cross(np.gradient(rim, axis=0), X))
    hardware("Seam", "RootSeam").sweep(rim + .00035*n, .00112, X, 8)
    for j in (3, 6, 10, 13):
        stud(hardware("Fasteners", "CapScrews"), rim[j] - side*.011*X, n[j], .0026)


def flight_surfaces(assembly, base):
    wing = assembly.group("Airframe", "wing_structure")("WhitePaint", "HighWingTrim")
    for s, hand in ((-1, "Left"), (1, "Right")):
        leading_fillet(assembly, s)
        panels = []
        for name, xs in wd.panels():
            rows = np.array([wing_row(x, name) for x in xs]) * [s, 1, 1]
            panels.extend(rows)
            if name == "Flap":
                survey.lip(assembly, s, rows)
            if name == "Tip":
                continue
            path = "ControlSurfaces/" + name + hand
            origin = np.array(
                base.GetPrimAtPath("/C172/" + path).GetAttribute("xformOp:translate").Get()
            )
            part = assembly.group(path, name.lower() + "_" + hand.lower())
            flap = name == "Flap"
            samples = ribbed(*wd.CONTROLS[name])
            rows = [row-origin for row in wing_motion.sections(name,samples,s)]
            foil(part("Enamel", "Surface"), rows, s < 0)
            axis = survey.mount(path)[1]
            for x in wd.HINGES[name]:
                p = survey.pin(s*x,flap)
                def barrel(label,material,length,radius):
                    a,b = survey.jig([p-length*axis,p+length*axis])-origin
                    part(material,label).bar(a,b,radius,12)
                barrel("FlapHangers" if flap else "Hinges","Forging",.021,.008)
                if flap:
                    barrel("FlapRollers","Chrome",.024,.005)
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
with (Path(__file__).resolve().parents[1] / "design/elevator_beads.csv").open() as stream:
    BEAD_ROWS = list(csv.DictReader(stream))
ELEV_BEADS = tuple(.001 * float(row["die_mm"]) for row in BEAD_ROWS)


def bead_stations(side):
    """Measured centres, shared by the embossing and its shoulder fasteners."""
    column = "port_mm" if side < 0 else "starboard_mm"
    return tuple(.001 * float(row[column]) for row in BEAD_ROWS)


def elev_te_y(x):
    """Aft fold in the local hinge frame, traced in 0449, 0451 and 0475."""
    return -.545 + .123 * (x - .211)


def trim_line(x):
    """Piano hinge between the two measured forward tab corners."""
    return -0.3585 + TRIM_SLOPE * (x - TRIM_EDGES[0])


def elevator_beads(left, right, side=1):
    """Narrow beads between flat lands on the main sheet and the tab."""
    yield left, 0
    for x in bead_stations(side):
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
    return .0175 if x > 1.4 else .0152 if x > .65 else .0144


def socket_rim(x):
    """Offset from pin, clear width and hem height on the rotating sheet (m).

    Measured at the two aft corners in 0451/0475/0476/0477 and 0449/0474.
    The stepped cheek fold leaves the bearing off centre in its window.
    """
    if x > 1.4:
        return .0022, .0545, .0281
    if x > .65:
        return .0017, .0435, .029
    return -.004, .0445, .0315


def elevator_sections(left, right, s):
    """Break the surface normals at each cheek while retaining a continuous aft sheet."""
    rows = list(elevator_beads(left, right, s))
    for center in CLEVISES:
        if not left < center < right:
            continue
        offset, span, _ = socket_rim(center)
        width = span / 2 + .0005
        rows = [(x, h) for x, h in rows if abs(abs(x-center-offset)-width) > .0021]
        rows.extend((center + offset + dx, 0) for dx in (-width - .002, -width, width, width + .002))
    for x, h in sorted(rows):
        center = min(CLEVISES, key=lambda c: abs(x-c))
        offset, span, _ = socket_rim(center)
        yield x, h, abs(x-center-offset) < span / 2 + .001


def inner_edge(aft):
    """Inboard cut from 0451 and 0475, with room for the swept rudder."""
    return np.interp(aft, [0, .038, .18, .36, .547], [.077, .079, .130, .199, .273])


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
        for x, h, pocket in elevator_sections(left, right, s):
            y = trim_line(x) + 0.0016 if trim else elev_te_y(x)
            if recessed != pocket:
                cuts.extend([len(rows) - 1, len(rows)])
                recessed = pocket
            setback = socket_setback(x) if pocket else 0
            shape = wedge(s * x, -setback, 0, 0.031 if pocket else 0.032,
                          y, 0.009 if trim else 0.0125, h, 0.009 if trim else 0.0015)
            if h:
                # The hat ends flatten and flare where the skin meets the nose.
                center = min(bead_stations(s), key=lambda c: abs(c - x))
                shape[[4, 14], 0] += s * .45 * (x - center)
                shape[[4, 14], 2] += np.array([1, -1]) * .35 * h
            if x == 0.194:
                shape[:, 0] = s * inner_edge(-shape[:, 1])
            elif x < .32:
                # Keep the tab hinge and both trailing edges fixed.
                center = min(bead_stations(s), key=lambda c: abs(c - x))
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
        # 0474 has a narrow running gap on the inboard balance face.
        x = HORN + .0015 + (TAIL / 2 - HORN - .0015) * np.sin(t)
        k = 1 - np.cos(t)
        tip.append(
            fixed(
                s * x,
                0.161 - 0.010 * k**3,
                elev_te_y(x) + 0.022 * k**4,
                0.032 - 0.006 * k,
                0.0125,
                0.027 * (1 - 0.78 * k**2),
                0.0017,
            )
        )
    # The balance blends into the pressed sheet at the pin. The old
    # section added its full half thickness above the sheet reference.
    for row in tip:
        row[:, 2] -= np.interp(row[:, 1], [-.36, -.09, .02, .161], [.001, .027, .025, .006])
    foil(part("WhitePaint", "BalanceHorn"), tip, s < 0)
    cap_edge(part, s)
    # The inboard starboard wick moves with the trim tab.
    if s < 0:
        static_wick(part, np.array([-1.16, elev_te_y(1.16), 0.0125]), "StaticWickInboard", 0.158)
    static_wick(part, np.array([s * 1.60, elev_te_y(1.60) + 0.004, 0.0125]), "StaticWick" + hand, 0.157)


def cap_edge(part, side):
    """The removable tip crosses the balance behind the outer bearing."""
    horn = Cast(part("WhitePaint", "BalanceHorn"), 2)
    for y in (-.014, .034, .082):
        stud(part("Rivet", "HornButtons"), *horn.seat((side*1.556, y), 1), .0028)
    for x, y in ((1.566, .123), (1.689, .116), (1.636, -.026), (1.636, .057)):
        stud(part("Fasteners", "BalanceBolts"), *horn.seat((side*x, y), 1), .0031)
    # The open channel at the far clevis looks onto the inside of the
    # balance. This return rolls inboard, leaving the bearing accessible.
    cheek = part("Oxide", "HornReturn")
    cheek.box((side*1.547, .026, .005), (.0026, .132, .034))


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
        tab("Brushed", "Hinge").bar(q - 0.012 * axis, q - 0.0005 * axis, 0.0042, 9)
        part = assembly.group("ControlSurfaces/Elevator", "elevator")
        part("Enamel", "FixedKnuckles").bar(q, q + 0.0125 * axis, 0.004, 9)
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
    # 0451/0475 with 0476/0477 and 0449 with 0474. The forward
    # lip is continuous across each opening. The moving hem stays put.
    from airframe_map import tail_station
    rings = []
    for x in np.linspace(.087, 1.539, 51):
        station = tail_station(x)
        # Oblique wide views distinguish the turned-down return from
        # an apparent change in fore-aft position in the close views.
        stations = [.18, .55, .846, 1.505, 1.553]
        shift = np.interp(station, stations, [22, 22.1, 17.3, 10.5, 8.8])
        depth = np.interp(station, stations, [.001, .00595, .00635, .0040, .003])
        # Keep the turned edge outside the swept nose at 23 degrees down.
        depth -= np.interp(station, [.60, .846, 1.10, 1.36, 1.50, 1.56],
                           [0., .00065, .00165, .0015, .0008, .00065])
        # Invert the smooth return offset applied by _tailplane.
        runs = np.linspace(.008, .035, 201)
        t = (runs-.008)/.027
        edge = np.interp(.008 + .001*shift, runs+.007*t*t*(3-2*t), runs)
        section = np.array([[.042, .0349], [edge, .036-depth], [edge, .0348-depth], [.042, .0331]])
        rings.append(ELEV + np.column_stack((np.full(4, x * side), section)))
    rings = np.array(rings if side > 0 else rings[::-1])
    for i in range(4):
        grid(lip, rings[:, [i, (i + 1) % 4]])
    lip.cap(rings[0][::-1])
    lip.cap(rings[-1])


def stabilizer_section(x, cap=False):
    """Straight tapered panel, with a rounded moulding ahead of the balance."""
    from airframe_map import tail_station

    span = tail_station(x)
    start = tail_station(HORN-.001)
    u = min(span, start)
    roll = 1 - np.sqrt(max(0., 1-((span-u)/(TAIL/2-start))**4))
    nose = .748 - .20726*(span-.170) - .02765*roll
    # Full chord includes the neutral elevator. The cap is trimmed ahead
    # of the balance from the same parent section as the adjoining rib.
    t = np.array([0,.00045,.00185,.0045,.009,.016,.026,.047,.083,.136,.21,.30,.39,.48,.58,
                  .68,.78,.87,.94,1.])
    chord = nose + .545 - .123*(u-.211)
    run = nose - t*(nose-(.203 if cap else .042))
    v = (nose-run)/(nose-.042)
    q = (nose-run)/chord*(.30/.3487)
    # The round tangent in 0469 and N864AU decays into a thin shoulder.
    # Vary the leading sqrt coefficient locally, leaving the rear web at 68 mm.
    thickness = .112 - .03876*(u-.170)/1.39
    form = 2.969*np.sqrt(q)-1.26*q-3.516*q**2+2.843*q**3-1.015*q**4
    half = .5*thickness*form*(1+.3245/(1+q/.018)**1.5)
    blend = np.maximum(0., (v-.64)/.46)
    end = .36/.46
    blend = blend**2*(3-2*blend)/(end**2*(3-2*end))
    half = (half+(.034-half)*blend)*(1-.56*roll)
    # The centre of the rolled elevator nose sits 17 mm below the
    # bearing, while the neutral chord passes 13.9 mm below it.
    mid = -.0139+.01471*np.sin(np.pi*v**1.32)**2-.0031*v**4
    mid += .011*roll*t*t*(3-2*t)
    mid -= np.tan(np.deg2rad(3.5))*run
    rows = [x*X + run[:, None]*Y + (mid+s*half)[:, None]*Z for s in (-1,1)]
    return np.vstack((rows[0][:0:-1],rows[1])) + ELEV


def horizontal_tail(assembly):
    stab = assembly.group("Airframe", "cabin_exterior")("WhitePaint", "Stabilizer")
    for s, hand in ((-1, "Left"), (1, "Right")):
        rows = []
        for x in np.linspace(0.074, HORN - 0.005, 19):
            rows.append(stabilizer_section(x) * [s, 1, 1])
        # Rounded leading portion of the tip, separated from the elevator horn.
        for t in np.linspace(0, np.pi / 2, 10):
            x = HORN - 0.001 + (TAIL / 2 - HORN + 0.001) * np.sin(t)
            rows.append(stabilizer_section(x, cap=True) * [s, 1, 1])
        foil(stab, rows, s < 0, (18, 19), open_tip=True)
        stabilizer_lip(assembly, s)
        elevator(assembly, s, hand)
    trim_tab(assembly)


def fin_aft(z):
    """Sheet break, including the notch under the swept balance at the crown."""
    # This is the edge of the fairing. The inherited hinge axis stays inside it.
    return np.interp(z, [-0.447, -0.214, -0.060, 0.66, 1.22, 1.30, 1.406],
                     [-4.820, -4.858, -4.906, -5.267, -5.550, -5.438, -5.488])


def rudder_te(z):
    """Slope break at the ground tab, then a rolled corner alongside the lamp."""
    return np.interp(z, [-0.447, -0.355, -0.230, 0.065, 0.965, 1.34, 1.373, 1.39],
                     [-5.404, -5.482, -5.476, -5.48, -5.78, -5.911, -5.908, -5.896])


def dorsal_turn(assembly):
    """Form the dorsal nose through the four mirrored fillet bolt lands."""
    mesh = assembly.meshes["Airframe/Fin"]
    rings = mesh.points[0].reshape(-1,43,3)
    normals = mesh.normals[0].reshape(rings.shape)
    x,y,z = np.moveaxis(rings,2,0)
    # The cast cheeks flatten aft of a round nose. The shield broadens
    # below the first bolt, returning to the airfoil above the last one.
    def fade(t):
        u = np.clip(t,0,1)
        return u*u*(3-2*u)
    weight = fade((z-.570)/.195)*fade((1.045-z)/.135)
    weight *= fade((-y-3.640)/.42)*fade((4.600+y)/.285)
    run = np.maximum(0,y[:,21:22]-y)
    width = .066*np.sqrt(1-np.maximum(0,1-run/.103)**2)
    x[:] = np.sign(x)*((1-weight)*abs(x)+weight*width)
    # The near silhouette in 0473 crosses the radius before the seam.
    z -= .017*weight*fade((.190-run)/.160)
    n = np.cross(np.gradient(rings,axis=1),np.gradient(rings,axis=0))
    n *= np.sign(np.sum(n*normals,axis=2,keepdims=True))
    n /= np.maximum(1.e-12,np.linalg.norm(n,axis=2,keepdims=True))
    active = (weight>0) | np.any(np.abs(np.gradient(weight))>0,axis=0)
    normals[active] = n[active]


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
        (0.285, -2.901, 0.042), (0.316, -3.332, 0.040),
        (0.325, -3.801, 0.040), (0.330, -3.956, 0.041),
        (0.336, -4.068, 0.042), (0.345, -4.153, 0.044),
        (0.370, -4.250, 0.048), (0.405, -4.331, 0.051),
        (0.446, -4.392, 0.053), (0.481, -4.436, 0.054),
        (0.895, -4.804, 0.051), (1.220, -5.080, 0.043),
        (1.300, -5.140, 0.039), (1.340, -5.171, 0.037),
        (1.370, -5.196, 0.035), (1.390, -5.221, 0.033),
        (1.401, -5.238, 0.031), (1.406, -5.254, 0.029),
    ])
    for z in np.union1d(profile[:, 0], np.r_[np.linspace(-0.40, 0.15, 8),
                                              np.linspace(0.59, 1.175, 11)]):
        y = np.interp(z, profile[:, 0], profile[:, 1])
        width = np.interp(z, profile[:, 0], profile[:, 2])
        row = fixed(z, y, fin_aft(z), 0, 0, width, 0.032, -X)
        if z == profile[-1, 0]:
            # The front cowl stands above the beacon shelf in both
            # 0448 and 0452. Roll back down ahead of the lens foot.
            row[:, 2] += np.interp(-row[:, 1], [5.254, 5.303, 5.323, 5.337],
                                   [.010, .029, .030, 0.])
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
        radius = np.interp(z, [-.447, -.28, -.21, -.145, -.080, .02, .15, .23, .4, .6],
                           [.033, .028, .032, .060, .060, .062, .064, .049, .035, .032])
        # The port run below the flash is 59–61 mm off centre on
        # 0448, 0449, 0450 and 0473. Tuck the leading arc inside
        # the stationary return without narrowing the straight skin.
        relief = np.interp(z, [-.145, -.080, .02, .15, .23], [0, .011, .009, .033, 0])
        # 0448 and 0452 show a continuous flat sheet across the rudder.
        yz = wedge(0, y - radius, 0, radius, te, 0, 0, .00165)
        yz[:, 1] -= relief * np.clip((yz[:, 1] - y + radius)/radius, 0, 1)
        # Leave the lug socket full width. Relieve the corner where
        # the radius passes under the fixed hem at full deflection.
        turn = np.interp(z, [-.08, .01, .08, .15, .23], [0, .002, .006, .007, 0])
        yz[:, 2] *= 1 - turn/radius * np.clip((yz[:, 1]-y+radius)/.012, 0, 1)
        height = np.full(len(yz), z, dtype=float)
        if z > 1.373:
            height += .013*np.clip((yz[:, 1]+5.770)/.245, 0., 1.)
        rows.append(np.column_stack((-yz[:, 2], yz[:, 1], height)) - RUDDER)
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
    c = wd.tip
    y = np.array(c.y_mm)
    lower, upper = c.lower_mm, c.upper_mm
    t = np.clip((y-c.inset_y_mm)/c.inset_run_mm,0,1)
    x = SPAN/2-c.forward_inset*t*t*(3-2*t)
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
    path = np.asarray(wd.tip.shoe_seam_yz_mm)*.001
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
