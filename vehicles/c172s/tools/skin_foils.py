"""Matched fixed and movable sections. All dimensions in aircraft metres."""

import csv
from pathlib import Path

import numpy as np
from surfaces import X, Y, Z, unit, triangles, catmull_rom
from stations import INCH
import wing_data as wd
import wing_survey as survey
import wing_motion
import skin_post
from wing_data import BREAK, CAP_EDGE, OUTER, ROOT, SPAN, TIP, TIP_STATION
from skin_mesh import fair_rim, grid, stud, Cast
from airframe_hardware import static_wick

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


def bead_shoulders(mesh, section, dies):
    """Keep flat foot normals and the tangent of each raised flank at its crown."""
    # The two crown vertices are only 4 mm apart. Averaging the
    # normal with that of the top halves the visible flank slope.
    normals = mesh.normals[-1].reshape(section.shape)
    for j, (_, height) in enumerate(dies):
        if height == 0:
            continue
        for i in (j - 1, j + 1):
            if 0 <= i < len(dies) and dies[i][1] == 0:
                across = section[j] - section[i]
                along = np.gradient(section[j], axis=0)
                flank = unit(np.cross(across, along))
                # Retain the roll at the nose and the taper into the hem.
                align = np.sum(flank * normals[j], axis=1)
                raised = (abs(across[:, 2]) > .001) & (abs(align) > .88)
                normals[j, raised] = flank[raised] * np.sign(align[raised, None])


def foil(mesh, rows, reverse=False, breaks=(), open_tip=False, coves=(), pressings=None, lining=None):
    """Bridge opposite sides at the ends. Keep the thin trailing face flat shaded."""
    rows = np.asarray(rows)
    start = 0
    for end in (*breaks, len(rows) - 1):
        section = rows[start : end + 1]
        if coves and (start,end) == coves[0]:
            survey.lower_band(mesh, section, reverse)
            grid(mesh, section[:,1:], reverse)
        elif pressings is not None:
            dies = pressings[start:end+1]
            wing_motion.pressing_grid(mesh, section, dies, reverse)
            bead_shoulders(mesh, section, dies)
        else:
            grid(mesh, section, reverse)
        if (start,end) in coves:
            survey.cove(mesh, section, (start,end)==coves[0], reverse, lining)
        elif open_tip and end == len(rows) - 1:
            tip_return(mesh, section, reverse)
        else:
            grid(mesh, section[:, [-1, 0]], reverse)
        start = end
    if coves:
        # Close the narrow end with the same vertex normals as the
        # upper and lower rolls. Only the trailing hem has a hard fold.
        roll_normals = mesh.normals[-2][-rows.shape[1]:]
    if reverse:
        rows = rows[::-1]
    n = rows.shape[1]
    a = np.arange(n // 2)
    b = n - 1 - a
    f = triangles(a[:-1], b[:-1], b[1:], a[1:])
    f = np.vstack((f, [a[-1], b[-1], a[-1] + 1]))
    mesh.add(rows[0], f)
    mesh.add(rows[-1], f[:, ::-1])
    if coves:
        cap = mesh.normals[-2 if reverse else -1]
        cap[:] = roll_normals[:] = unit(cap + roll_normals)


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
    if normal is not Z and x >= 1.37:
        # Spend the cap ordinates on the tight return ahead of the beacon.
        t = np.array([0,.004,.016,.038,.068,.103,.139,.175,.207,.237,
                      .267,.303,.360,.465,.64,.84,1.])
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
    """Chordwise bead centres. 0445/0454/0455 overlap on the flap, GLLCH spans the aileron."""
    if count == FLAP_BEADS:
        die = np.arange(count)
        span = wd.flap.first_pressing + die * wd.flap.pitch
        # Shared die layout on the two skins. Preserve the inboard
        # track slots and the unpressed land beside the outer hem.
        shift = np.interp(die, [0, 3, 9, 10, 12, 14, 16, 21, 22, 24, 25],
                          [-1, 0, 0, -2, -2, 0, 1, 1, 10, 10, 5])
        return span + .001 * shift
    if count == wd.aileron.pressings and a == wd.CONTROLS["Aileron"][0]:
        return wd.aileron.first_pressing + np.arange(count) * wd.aileron.pitch
    return np.linspace(a, b, count + 2)[1:-1]


def ribbed(a, b, count):
    """Pressed beads run through the skin and taper into the unfolded hems."""
    yield a, 0
    for center in stamps(a, b, count):
        for delta, depth in BEAD:
            yield center + delta, depth
    yield b, 0


def rolled_edge(part, rows, side, width=.00255):
    """Narrow rolled lock along the back of a moving surface, in the hinge frame."""
    top = np.asarray(rows)[:,-1]
    low = np.asarray(rows)[:,0]
    line = top + .00018*Z + .00152*Y
    part("LapEdge", "FoldSeam").sweep(line, .00048, Z, 6)
    # Incline the return so the white lower edge remains visible on a
    # grazing sight line. Tuck both edges inside the parent sheet.
    mid = top*.86 + low*.14
    part("Enamel", "FoldLip").loft(np.stack([
        mid+.00024*Y, mid-(width-.00173)*Y, mid-(width-.0007)*Y-.00038*Z,
        low-.00015*Z-width*Y,
        low-.00015*Z+.00024*Y],axis=1)[::side])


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
        return survey.jig(survey.tip_row((x-TIP_STATION)/(SPAN/2-TIP_STATION)))
    return survey.fixed(x,section)


def nose_rib(x):
    """The formed cap supplies the full leading radius up to the notch."""
    return wing_row(x, "Flap")


def leading_fillet(assembly, side):
    """Continue the nose radius inboard of the constant-chord wing panel."""
    root = assembly.group("Airframe/WingServices", "wing_structure")("WhitePaint", "RootNose")
    ribs = [CAP_EDGE, CAP_EDGE+.006, CAP_EDGE+.014, CAP_EDGE+.020, wd.plan.panel_start]
    rows = np.array([nose_rib(x) for x in ribs]) * [side, 1, 1]
    foil(root, rows, side < 0)
    # The vent sits on the rolled leading edge. Seat the entire
    # flange on the rib profile, including the three small fixings.
    vent = assembly.group("Airframe/WingServices", "wing_hardware")
    center = survey.jig(np.array(wd.survey.vent)*[side,1,1])
    def seat(offset, lift):
        p = center + offset
        # Interpolate on the very same leading-edge strips as the light aperture.
        for q in p.reshape(-1,3):
            flank = wing_row(abs(q[0]), "Flap")[10:23]
            q[1] = np.interp(q[2],flank[:,2],flank[:,1])+lift
        return p
    a = np.arange(20)*np.pi/10
    radial = np.outer(np.cos(a),X) + np.outer(np.sin(a),Z)
    # The rubber throat stands proud of the wrapped metal. Four independent
    # pictures locate the mouth rather than its footprint on the skin.
    lift = center[1]-seat(np.zeros(3),0)[1]
    lip = [seat(r*radial,h) for r,h in
           ((.017,-.0005),(.016,lift-.001),(.014,lift+.001),(.013,lift))]
    grid(vent("WhitePaint","RootVentLip"),lip,True,True)
    vent("InletDark","RootVent").add(
        np.vstack((lip[-1],seat(np.zeros(3),lift-.001))),
        [(20,(i+1)%20,i) for i in range(20)])
    for dx,dz in ((0,.024),(-.0165,-.015),(.0165,-.015)):
        p = seat([side*dx,0,dz],.0004)
        flank = wing_row(abs(p[0]), "Flap")[10:23]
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
        panels, coves = [], []
        for name, xs in wd.panels():
            rows = np.array([wing_row(x, name) for x in xs]) * [s, 1, 1]
            if name=='Flap':
                panels.append(rows[0].copy())
                rows[0] = wing_row(wd.plan.panel_start+.003, name)*[s,1,1]
            if name!='Tip':
                coves.append((len(panels),len(panels)+len(rows)-1))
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
            a,b,count = wd.CONTROLS[name]
            samples = [(a,0),(b,0)]+[(x+dx,h) for x in stamps(a,b,count)
                                      for dx,h in BEAD if abs(dx)<=.008]
            wing_motion.sections(part,name,samples,s,origin)
            wing_motion.carriages(part, origin, s, flap)
            if not flap:
                for x, label in ((4.25, "Inner"), (4.65, "Outer")):
                    static_wick(
                        part, np.array([s * x, wing_edges(x)[1], wing_control(x, False)[3]]) - origin, "StaticWick" + label
                    )
        liner = assembly.group("Airframe/WingServices", "wing_structure")
        foil(wing, panels, s < 0, np.ravel(coves), coves=coves,
             lining=liner("InletDark", "CoveReturn"))


# Open clevis pockets across the rolled nose. IMG_0474, 0476, 0477.
CLEVISES = (0.516, 0.825, 1.510)
# Starboard cutout corners and horn measured in 0451 and 0475.
TRIM_EDGES = (0.377, 1.222)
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
    return -0.364 + TRIM_SLOPE * (x - TRIM_EDGES[0])


def elevator_beads(left, right, side=1):
    """Narrow beads between flat lands on the main sheet and the tab."""
    yield left, 0
    # 0449, 0451 and 0475 resolve an extra full die inboard of the tab.
    centers = (*bead_stations(side), .346 if side > 0 else .328)
    for x in sorted(centers):
        if left < x < right:
            for dx, h in BEAD:
                if abs(dx) <= .008 and abs(h-.0023) > 1e-6:
                    yield x + dx, h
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
        # 0474. Open the outer cheek all the way to the rolled edge.
        # Keep the inboard limit 25.05 mm from the pin.
        return .00315, .0564, .0281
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
        # Do not interrupt an aft stamping where its nose crosses the
        # pocket. Sample the very same section at the cheek stations.
        t, heights = np.array(sorted(rows)).T
        for dx in (-width - .002, -width, width, width + .002):
            cheek = center + offset + dx
            if cheek > right-.00105:
                # Carry the outer fold through the remaining narrow
                # land in two equal pitches up to the balance rib.
                cheek = (center+offset+width+right)/2
            rows = [(x, h) for x, h in rows if x == right or abs(x-cheek) > .00105]
            rows.append((cheek, np.interp(cheek, t, heights)))
    for x, h in sorted(rows):
        center = min(CLEVISES, key=lambda c: abs(x-c))
        offset, span, _ = socket_rim(center)
        yield x, h, abs(x-center-offset) < span / 2 + .001


def inner_edge(aft):
    """Inboard cut from 0451 and 0475, with room for the swept rudder."""
    return np.interp(aft, [0, .038, .18, .26, .36, .434, .547],
                     [.077, .079, .126, .155, .198, .233, .273])


def rib_start(x):
    """Start the first complete pressings slightly inboard of their trailing ends."""
    return np.interp(x, [.284, .334, .375], [.020, .013, 0.])


def elevator(assembly, s, hand):
    part = assembly.group("ControlSurfaces/Elevator", "elevator")
    mesh = part("Enamel", "Surface")
    runs = [(0.194, HORN, False)]
    if s > 0:
        a, b = TRIM_EDGES
        # Give the two returned cheeks a small developed width. This
        # avoids a knife edge where the hinge recess meets the aft hem.
        runs = [(0.194, a - 0.0006, False), (a, b, True), (b + 0.0006, HORN, False)]
    rows = []
    cuts = []
    dies = []
    for left, right, trim in runs:
        if rows:
            cuts.extend([len(rows) - 1, len(rows)])
        first = len(rows)
        recessed = False
        for x, h, pocket in elevator_sections(left, right, s):
            y = trim_line(x) + 0.0016 if trim else elev_te_y(x)
            if recessed != pocket:
                cuts.extend([len(rows) - 1, len(rows)])
                recessed = pocket
            setback = socket_setback(x) if pocket else 0
            shape = wedge(s * x, -setback, 0, 0.031 if pocket else 0.032,
                          y, 0.009 if trim else 0.0125, h, 0.009 if trim else 0.0015)
            dies.append((x, h))
            if x == 0.194:
                shape[:, 0] = s * inner_edge(-shape[:, 1])
            elif x < .36:
                # Keep the tab hinge and both trailing edges fixed.
                center = min((*bead_stations(s), .346 if s > 0 else .328), key=lambda c: abs(c - x))
                end = -elev_te_y(x)
                shape[:, 0] -= s * rib_start(center) * np.clip(1 + shape[:, 1]/end, 0, 1)
            if pocket:
                # The crown starts behind the folded cheek.
                shape[[4, 14], 2] += np.array([1, -1]) * h * .45
                # Short return into the aperture. The bearing remains exposed
                # between folded cheeks even with the elevator on its stop.
                shape[6:13, 1] = -setback + 0.002 * np.cos(np.arange(-3, 4) * np.pi / 8)
            if x > HORN-.0022:
                # The 0474 outer land rolls into the balance rib.
                # Taper the return into the full land behind the hem.
                run = np.clip((shape[:, 1]+.056)/.038, 0., 1.)
                shape[:, 0] += s*.79*(HORN-x)*run**2*(3.-2.*run)
            rows.append(shape)
        if not trim:
            rolled_edge(part, rows[first:], s)
    foil(mesh, rows, s < 0, cuts, pressings=dies)
    # Extended tip ahead of the hinge axis. Its inboard face clears the stabilizer.
    tip = []
    # The last rib carries the moulding. A straight lip meets the
    # outboard flange with a 12 mm turn, the aft corner with a 25 mm turn.
    def corner(d, radius):
        return radius - np.sqrt(radius**2 - max(0., radius-d)**2)

    dies = []
    for d in (.1817, .171, .165, .161, .155, .129, .080, .048, .025, .016, .012, .007, .003, .0007, 0.):
        dies.append((d, .0033 if d in (.165, .161) else 0.))
        # 0449 / 0451 see the full moulded roll outboard of the
        # last rib. Its aft end returns nearly flush with the sheet.
        x = TAIL / 2 - d
        k = max(0., 1 - d/.034)
        tip.append(
            fixed(
                s * x,
                .161 - corner(d, .012),
                elev_te_y(x) + corner(d, .025),
                .032 - .003 * k,
                .0125,
                .027 * (1 - .39 * k**2),
                .0017,
            )
        )
    # The balance blends into the pressed sheet at the pin. The old
    # section added its full half thickness above the sheet reference.
    for row, (d, h) in zip(tip, dies):
        # The cup steps out behind the 136 in fixed tip. Recede into
        # the straight trailing fold over the last third of the chord.
        run = row[:, 1]
        roll = np.interp(run, [-.36, -.23, -.10, .04, .161],
                         [.009, .013, .011, .013, .012])
        row[:, 0] += s * roll * np.clip(1-d/.075, 0, 1)
        # Both views resolve the lower lip at the front and the raised
        # trailing roll, from opposite sides of the local chord.
        lift = np.interp(run, [-.36, -.28, -.17, -.06, .05, .161],
                         [.006, .014, .012, .008, -.001, -.007])
        row[:, 2] += lift * np.clip(1-d/.055, 0, 1)
        if s < 0 and d >= .155:
            # Rising diagonal adjacent to the outboard knuckle in
            # 0474. Return to the 0449 die line behind the pressed end.
            turn = np.interp(run, [-.35, -.13, -.025], [0, .006, -.006])
            row[:, 0] -= turn * min(1., (.1817-d)/.010)
        taper = np.clip((-row[:, 1]-.014)/.014, 0, 1)
        taper *= np.clip((row[:, 1]-row[0, 1])/.013, 0, 1)
        row[:, 2] += h * taper * np.sign(np.arange(len(row)) - len(row)//2)
        row[:, 2] -= np.interp(row[:, 1], [-.36, -.09, .02, .161], [.001, .027, .025, .006])
    # At the balance end the rear skin runs straight onto the last
    # rib. Seat the top tangent on the same section behind the pocket.
    edge = rows[-1][13:]
    for p in tip[0][len(tip[0])//2:]:
        if p[1] < -.031 and p[2] > .003:
            p[0] = s * HORN
            p[2] = np.interp(p[1], edge[::-1,1], edge[::-1,2])
    foil(part("WhitePaint", "BalanceHorn"), tip, s < 0, pressings=dies)
    cap_edge(part, s)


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
    z = .0165  # pin just below the rolled upper edges, metres
    pivot = np.array([mid, y, z])
    axis = unit(X + TRIM_SLOPE * Y)
    tab = assembly.group(
        "ControlSurfaces/Elevator/TrimTab", "elevator", [("trim_elevator", pivot, axis, -1.0, False)]
    )
    dies = list(elevator_beads(TRIM_EDGES[0] + .003, TRIM_EDGES[1] - .003))
    rings = [wedge(x, trim_line(x)-.008, .011, .006, elev_te_y(x), .0125, h)
             for x, h in dies]
    foil(tab("Enamel", "Surface"), rings, pressings=dies)
    rolled_edge(tab, rings, 1)
    # Full length hinge pin with interleaved rolled leaves, ~12 mm each.
    part = assembly.group("ControlSurfaces/Elevator", "elevator")
    lo, hi = TRIM_EDGES
    a, b = [np.array([x, trim_line(x), z]) for x in (lo+.005, hi-.005)]
    part("Brushed", "PianoPin").sweep(np.linspace(a, b, 7), .0015, Z, 8)
    ends = np.linspace(a, b, 69)
    for i, (p, q) in enumerate(zip(ends, ends[1:])):
        knuckle = tab("Enamel", "Hinge") if i % 2 else part("WhitePaint", "FixedKnuckles")
        knuckle.bar(p + .00045*axis, q - .00045*axis, .0028, 8)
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
        # 0451 and 0475 both expose the lip forward of the outer
        # hanger. Lengthen the fixed return, fading at the horn.
        shift -= np.interp(station,[1.09,1.34,1.45,1.53],[0,3.6,3.6,0])
        depth = np.interp(station, stations, [.001, .00595, .00635, .0040, .003])
        # Keep the turned edge outside the swept nose at 23 degrees down.
        depth -= np.interp(station, [.60, .846, 1.10, 1.36, 1.50, 1.56],
                           [0., .00065, .00165, .0015, .0008, .00065])
        # Invert the smooth return offset applied by _tailplane.
        runs = np.linspace(.008, .035, 201)
        t = (runs-.008)/.027
        edge = np.interp(.008 + .001*shift, runs+.007*t*t*(3-2*t), runs)
        # At the first bay the turned-down liner is visible behind the
        # short hem (0450). Carry the full overhang only at the hanger.
        t = np.clip((station-.210)/.268,0.,1.)
        edge += (.0356-edge)*(1-t*t*(3-2*t))
        section = np.array([[.042, .0349], [edge, .036-depth], [edge, .0348-depth], [.042, .0331]])
        rings.append(ELEV + np.column_stack((np.full(4, x * side), section)))
    rings = np.array(rings if side > 0 else rings[::-1])
    for i in range(4):
        grid(lip, rings[:, [i, (i + 1) % 4]])
    lip.cap(rings[0][::-1])
    lip.cap(rings[-1])
    # Bare primer on the fixed spar web. The fold tucks under the
    # enamel edge and leaves the moving leading radius uncovered.
    well = assembly.group("Airframe/TailServices","cabin_exterior")
    web = [(.091,.0344),(.21,.0344),(.313,.032),(.415,.027),(.481,.019)]
    grid(well("OldZinc","RootFold"), [
        [ELEV+[x*side,.03445,z] for z in (top-.0078,top)] for x,top in web
    ],side>0)
    if side < 0:
        # 0474. A small exposed patch of primer on the port return.
        # Use the rolled corner itself as a local tangent frame.
        corner = rings[0, 1]
        tip = rings[0, 0] - corner
        bare = assembly.group("Airframe/TailServices", "cabin_exterior")("BrakeCasting", "LipWear")
        outline = [(.00015, .015), (.008, .015), (.006, .062),
                   (.0041, .075), (.003, .138), (.00015, .181)]
        face = np.array([corner + x*X + t*tip for x, t in outline])
        bare.loft([face-.0001*Z, face+.00022*Z])


def stabilizer_section(x, cap=False):
    """Straight tapered panel, with a rounded moulding ahead of the balance."""
    from airframe_map import tail_station

    span = tail_station(x)
    start = tail_station(HORN-.001)
    u = min(span, start)
    roll = 1 - np.sqrt(max(0., 1-((span-u)/(TAIL/2-start))**4))
    # 0449 gives the sweep inboard of the last rib. Keep the
    # spar and chord datum. Round the tip earlier on the moulding.
    nose = .748 - .2113*(span-.170) - .036*roll
    # Full chord includes the neutral elevator. The cap is trimmed ahead
    # of the balance from the same parent section as the adjoining rib.
    t = np.array([0,.00045,.00185,.0045,.009,.016,.026,.047,.083,.136,.21,.30,.39,.48,.58,
                  .68,.78,.87,.94,1.])
    chord = nose + .545 - .123*(u-.211)
    aft = .042
    if cap:
        # 0449. The opening turns forward as it rolls under the
        # 136-inch tip. Both corners remain within the drawing span.
        cap_roll = np.clip((span-TAIL/2+.090)/.090, 0., 1.)
        aft = .194 + .048*cap_roll**2
    run = nose - t*(nose-aft)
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
    half = (half+(.034-half)*blend)*(1-.30*roll)
    # The centre of the rolled elevator nose sits 17 mm below the
    # bearing, while the neutral chord passes 13.9 mm below it.
    mid = -.0139+.01471*np.sin(np.pi*v**1.32)**2-.0031*v**4
    if cap:
        # The outboard jamb is the edge of the folded sheet. Let the
        # crown roll down into it in the last 28 mm (0449).
        turn = np.clip((span - TAIL/2 + .028)/.028, 0., 1.)
        half *= np.sqrt(1.-.994*turn**2)
    if cap:
        mid -= (.011*roll + .034*cap_roll**2)*t*t*(3-2*t)
    mid -= np.tan(np.deg2rad(3.5))*run
    # The root roll terminates short of the access plate in 0469.
    # Blend the fuller section back to the first clear bay before
    # intersecting the sheet with the cone and seating the rubber.
    reach = np.clip((.425-span)/.235, 0., 1.)
    reach *= reach*(3-2*reach)
    d = nose-run
    root = reach*np.exp(-(d/.210)**2)
    mid += root*(-.012+.0083*(1-np.exp(-d/.045)))
    half += root*.012*np.minimum(half/.030, 1.)
    run -= reach*.0164*np.exp(-(d/.120)**2)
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
        # Recess behind the rolled perimeter. The dark inner face
        # stops at the back of the moulding, clear of the balance.
        centre = np.mean(rows[-4][[0, -1]], axis=0)
        well = assembly.group("Airframe/TailServices", "cabin_exterior")
        well("Oxide", "TipSocket").bar(centre+.018*Y, centre+.019*Y, .021, 18)
        # Return down the fixed outboard jamb. The dark end grain
        # continues forward from the outer pocket along the balance.
        # 0474 sees the inside of this rib even with the elevator down.
        a = rows[18]
        rib = well("WellShadow", "BalanceReturn")
        for j in range(3):
            u,v = a[-1-j],a[-2-j]
            b,c = a[j],a[j+1]
            edge = np.array([b,c,v,u])
            edge[:,0] += s*.0003
            rib.loft([edge-.0005*s*X,edge] if s>0 else [edge,edge-.0005*s*X])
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
    # Run the dorsal into the cone at zero slope. The front station
    # tucks just below the cone, which trims both skins in skin_join.
    # 0447 and 0453 resolve the straight crest aft of the blade.
    # Continue that tangent forward, easing its first 140 mm into
    # the horizontal cone crown instead of depressing the whole fillet.
    lead = np.maximum(0.,-y-2.176)
    roll = np.clip(1.-lead/.23,0.,1.)**2
    stretch = .316*roll
    y += stretch
    rise = 2.176+lead-stretch-1.936
    turn = np.maximum(0.,.070-abs(rise))**2/.280
    z -= (.121*(stretch+np.minimum(0.,rise)-turn)+.00045*roll)*np.clip((z-.32)/.14,0,1)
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
    # Constant spar slope above the dorsal. Scale each symmetric
    # section about its centre, leaving the folded hinge lands intact.
    level = z[:, 21:22]
    target = np.interp(level, [.70, .78, 1.76, 1.86], [.062, .062, .043, .033])
    gain = target / np.maximum(abs(x).max(axis=1, keepdims=True), .001)
    # The end vertices are shared with the unscaled closing strip.
    end_x = x[:, [0, -1]].copy()
    x *= 1 + (fade((level-.64)/.09) * fade((1.81-level)/.082)
              * fade((run.max(axis=1, keepdims=True)-run)/.090) * (gain-1))
    # Port points on the lettering and leading stripe tips triangulate
    # at 78–82 mm from the centre (0448, 0449, 0473). Widen the two
    # cheeks together, leaving the folded spar, dorsal bolts and cap.
    rise = fade((level-.63)/.32) * fade((1.677-level)/.57)
    shoulder = fade((-y-4.285)/.221) * fade(run/.142)
    aft = run.max(axis=1, keepdims=True)-run
    x += np.sign(x)*rise*shoulder*fade((aft-.012)/.168)*(.024+.015*run)
    x[:, [0, -1]] = end_x
    # The near silhouette in 0473 crosses the radius before the seam.
    z -= .017*weight*fade((.190-run)/.160)
    from skin_foot import fair_fin, reform
    fair_fin(rings)
    # foil() gives the spar closure a separate normal island.
    mesh.points[1][:] = rings[:, [-1, 0]].reshape(-1, 3)
    reform(assembly)
    n = np.cross(np.gradient(rings,axis=1),np.gradient(rings,axis=0))
    n *= np.sign(np.sum(n*normals,axis=2,keepdims=True))
    n /= np.maximum(1.e-12,np.linalg.norm(n,axis=2,keepdims=True))
    active = ((level>.40) & (level<1.82)) | (roll>0) | (weight>0) | np.any(np.abs(np.gradient(weight))>0,axis=0)
    normals[active] = n[active]
    # At the lower lip the four millimetre return and the long flat
    # land have different tangents. Use only the exterior chord on the
    # painted side. The undercut must not pull a shadow across the fin.
    for points, shades in ((rings, normals), (rings[:, ::-1], normals[:, ::-1])):
        lip = points[:, 5]
        plane = np.cross(points[:, 6]-lip, np.gradient(lip, axis=0))
        plane *= np.sign(np.sum(plane*shades[:, 5], axis=1, keepdims=True))
        zone = (lip[:, 2] > .445) & (lip[:, 2] < .745)
        shades[zone, 5] = unit(plane[zone])
    _fin_heads(assembly, mesh)


def _fin_heads(assembly, mesh):
    """Seat the pre-mapped rows on the formed cheeks before the survey inserts."""
    from skin_mesh import Fasteners
    from surfaces import Mesh
    host = Cast(mesh)
    row = assembly.meshes["Airframe/Rivets/Tail"]
    points = np.vstack(row.points).reshape(-1, 25, 3)
    normals = np.vstack(row.normals).reshape(points.shape)
    new = Mesh()
    heads = Fasteners(new)
    for p, n in zip(points, normals):
        x, y, z = p[24] - .00012*n[24]
        if .63 < z < 1.677 and y < -4.285:
            heads.head(*host.seat((y,z), np.sign(x)))
            p[:], n[:] = new.points[-1], new.normals[-1]
    row.points[:] = [points.reshape(-1, 3)]
    row.normals[:] = [normals.reshape(-1, 3)]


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
    # Blend the short crown sections into the horizontal beacon seat.
    profile = np.vstack([profile[:-5],catmull_rom(profile[-5:], 4)])
    for z in np.union1d(profile[:, 0], np.r_[np.linspace(-0.40, 0.15, 8),
                                              .2585,.260,.262,.264,.266,.268,.270,.275,.279,.282,
                                              np.linspace(0.59, 1.175, 11),1.383,1.396,1.404]):
        y = np.interp(z, profile[:, 0], profile[:, 1])
        width = np.interp(z, profile[:, 0], profile[:, 2])
        row = fixed(z, y, fin_aft(z), 0, 0, width, 0.032, -X)
        if z == profile[-1, 0]:
            # The front cowl stands above the beacon shelf in both
            # 0448 and 0452. Roll back down ahead of the lens foot.
            t = np.clip((-row[:, 1]-5.254)/.078, 0., 1.)
            row[:, 2] += .004*(1-t)**2 + .003*np.sin(np.pi*t)**2
            row[:, 2] -= .004*(row[:,0]/.032)**2*(1-t)**2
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
        rows.append(skin_post.rolled(np.vstack((lip[::-1], row, lip * [-1, 1, 1])), z))
    foil(fin, rows)
    rudder(assembly)


def rudder_wick(part):
    """Bent upper discharger and the two screw heads on the starboard strap."""
    # The break at the edge of the strap is visible on both flanks.
    base = np.array([0, rudder_te(.964), .964]) - RUDDER
    knee = np.array([.014, -5.8274, .9746]) - RUDDER
    tip = np.array([-.0133, -5.965, .918]) - RUDDER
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


def rudder(assembly):
    """The lip rolls around the hinge clearance and into the raised tip cap."""
    part = assembly.group("ControlSurfaces/Rudder", "rudder")
    rows = []
    stations = [(-0.447, 0), (-0.432, 0), (-0.413, 0), (-0.35, 0)]
    stations.extend((z, 0) for z in np.union1d(
        np.linspace(-.31, 1.172, 29), [-.235, -.214, -.199, -.181, -.164, -.149]
    ))
    stations.extend((z, 0) for z in (1.19, 1.22, 1.30, 1.34, 1.36, 1.373, 1.39))
    stations.extend((z, 0) for z in skin_post.stations())
    for z, _ in sorted(stations):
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
        # Ease off the root pressing without the abrupt step in the
        # sightline from ahead. Straight taper from here to the cap.
        if z > .02:
            # The four common screws 0450.r13–16 constrain the broad
            # foot through z=.15, clear of the narrow upper spar.
            radius = np.interp(z, [.02, .15, .26, .40, 1.22, 1.39],
                               [.062, .063, .049, .040, .032, .031])
        # The port run below the flash is 59–61 mm off centre on
        # 0448, 0449, 0450 and 0473. Tuck the leading arc inside
        # the stationary return without narrowing the straight skin.
        relief = np.interp(z, [-.145, -.080, .02, .15, .23], [0, .011, .009, .033, 0])
        # The continuous sheet in 0448 and 0452 has two rows of heads across the rudder.
        yz = wedge(0, y - radius, 0, radius, te, 0, 0, .00165)
        yz[:, 1] -= relief * np.clip((yz[:, 1] - y + radius)/radius, 0, 1)
        # Leave the lug socket full width. Relieve the corner where
        # the radius passes under the fixed hem at full deflection.
        turn = np.interp(z, [-.08, .01, .08, .15, .23], [0, .002, .006, .007, 0])
        yz[:, 2] *= 1 - turn/radius * np.clip((yz[:, 1]-y+radius)/.012, 0, 1)
        height = np.full(len(yz), z, dtype=float)
        skin_post.leading(yz, height, z)
        if z > 1.373:
            # Nearly straight glass-fibre crown between the hinge split
            # and the lamp fairing. Both sight lines see the aft rise.
            height += np.interp(-yz[:, 1], [5.49, 5.69, 5.896], [.013, .013, .020])
        rows.append(np.column_stack((-yz[:, 2], yz[:, 1], height)) - RUDDER)
    foil(part("Enamel", "Surface"), rows)
    rudder_wick(part)
    static_wick(part, np.array([0, rudder_te(0.067), 0.067]) - RUDDER, "LowerWick", 0.113)
    # 0448/0452. End the folded edge ahead of the socket. The lens
    # establishes overall length, including the exposed glass aft of the bezel.
    lamp = np.array([0, -5.917, 1.363]) - RUDDER
    # The upper skirt runs into the crown. The return below the
    # reflector has a short ledge before the rubber dust boot.
    skirt = part("WhitePaint", "TailLightShroud")
    skirt.revolve(lamp, -Y, [(-.141, .006), (-.073, .021), (-.024, .030),
                              (-.014, .030), (-.012, .023)], 32, seated=True)
    for p in skirt.points:
        p[:, 2] += np.interp(lamp[1]-p[:, 1], [-.141, -.073, -.024, -.012],
                             [.021, .012, .009, .004])
    part("DoorSeal", "TailLightBoot").revolve(
        lamp, -Y, [(-.016, .022), (-.013, .023), (-.010, .021)], 92, seated=True
    )
    part("FinAlloy", "TailLightRim").revolve(
        lamp, -Y, [(-.011, .018), (-.009, .020), (-.006, .020), (-.005, .018)], 92, seated=True
    )
    # Lens retainer and the three small radial drive heads on the bezel.
    for angle in np.arange(3)*2*np.pi/3:
        n = np.cos(angle)*X+np.sin(angle)*Z
        q = lamp+.0075*Y+.019*n
        part("OldZinc", "TailFerrule").bar(q,q+.002*n,.0014,7)
    for t, radius in ((.007,.0136),(.012,.0123),(.016,.0095)):
        part("CoverGlass", "LensFlutes").revolve(lamp,-Y,
            [(t-.00046,radius-.00022),(t,radius+.00011),(t+.00046,radius-.00022)],92,closed=True)
    part("DoorSeal", "TailLightSeal").bar(lamp + 0.001 * Y, lamp - 0.002 * Y, 0.0155, 92)
    # The ring returns into the bowl. Leave the socket and bulb visible
    # through the fluted clear dome rather than capping the aperture.
    part("BrakeSteel", "TailLightReflector").revolve(
        lamp, -Y, [(.0016,.014),(.0048,.014),(.005,.0126),
                   (.0036,.010),(.0022,.006)],92,closed=True)
    # Clear dome over a short socket and a separate clear bulb.
    part("Brushed", "TailSocket").revolve(
        lamp,-Y,[(.0018,.0056),(.005,.0056),(.006,.004)],20)
    part("CoverGlass", "TailBulb").revolve(
        lamp,-Y,[(.0058,.003),(.009,.0045),(.011,.0038),(.0125,.0014)],36)
    # Keep a small luminous filament inside the glass envelope.
    part("LensClear", "Filament").bar(lamp-.009*Y-.002*X,
                                        lamp-.009*Y+.002*X,.00065,12)
    part("CoverGlass", "TailLight").revolve(
        lamp, -Y, [(0.003, 0.013), (0.008, 0.014), (0.014, 0.012),
                   (0.018, 0.008), (0.020, 0.003)], 92, seated=True
    )


def build(assembly, base):
    flight_surfaces(assembly, base)
    horizontal_tail(assembly)
    vertical_tail(assembly)


def tip_drip():
    """Follow the lower moulding lap on the triangles of the rolled cap."""
    rings = np.array([survey.tip_row(t/18) for t in range(19)])
    # Fractional span rows read at consecutive chord samples. Split at
    # grid and diagonal crossings to prevent the lap cutting across the roll.
    rows = [15,10,9,10,11,12,14.6,14.4,15.1,14.9,13.5,11.4,9.3,6.2,5.6]
    path = [rings[rows[0],0]]
    for i,(a,b) in enumerate(zip(rows,rows[1:])):
        steps = {1.}
        for end in (b,b-1):
            for j in range(int(min(a,end))+1, int(np.ceil(max(a,end)))):
                steps.add((j-a)/(end-a))
        for u in sorted(steps):
            v = a+u*(b-a)
            j = int(v)
            v -= j
            p = (1-max(u,v))*rings[j,i]+min(u,v)*rings[j+1,i+1]
            path.append(p+max(u-v,0)*rings[j,i+1]+max(v-u,0)*rings[j+1,i])
    # Keep the narrowest lap triangles below the sheet aspect limit.
    spans = [np.linspace(a,b,1+int(np.linalg.norm(b-a)/.095),endpoint=False)
             for a,b in zip(path,path[1:])]
    return np.vstack([*spans,path[-1]])


def form_tips(assembly):
    """Fit shoe fasteners after the WS 208 return has reached aircraft coordinates."""
    wing = assembly.meshes['Airframe/HighWingTrim']
    # The access seam aft of the shoe is distinct from the WS 208 splice.
    host = Cast(wing)
    from skin_rivets import lap
    part = assembly.group("Airframe/WingLights","wing_hardware")
    path = wd.survey.lamp + np.asarray(wd.tip.seam_mm)*.001
    for side in (-1,1):
        drip = tip_drip()*[side,1,1]
        part("PaintLap","TipDrip").sweep(drip,.00069,Z,4)
        # 0456 shows a hairline at the aft return. It disappears into
        # the socket lip instead of enclosing a second, larger lens.
        joint = fair_rim(path[5:14])
        for a,b in zip(joint,joint[1:]):
            lap(part("PaintLap","EndCapJoint"),host,side,a,b,.34,step=.006)
        for station in wd.tip.seam_fasteners:
            i = int(station)
            hit = path[i]+(station-i)*(path[i+1]-path[i])
            stud(part("Fasteners","EndCapScrews"),*host.seat(hit,side),.0036,recessed=True)
