"""Engine cowling, duct lips and rotating propeller. See IMG_0436–41, 0457 and 0459–62."""

import csv
import json
from pathlib import Path

import numpy as np
from skin_body import cheek, crown, firewall, FW
from skin_bowl import level_chin
from skin_mesh import fair_rim, Cast, chain, grid, joint, patch, stud
from surfaces import X, Y, Z, circle, frame, rounded, unit, catmull_rom
from stations import INCH

SPLIT = 0.026
BOWL = 1.885


def section(y, upper):
    """Fair the wide deck and lower keel independently. Both end at the same split."""
    t = (y - FW) / (BOWL - FW)
    r = crown() if upper else firewall(min(1., t*2))
    w = 0.533 - 0.041 * t - 0.077 * t**2
    r[:, 0] *= w / 0.533
    split = 0.002 + t * (SPLIT - 0.002)
    r[:, 1] = y
    if upper:
        r[:, 2] = split + (r[:, 2] - 0.002) * (1 - 0.132 * t - 0.236 * t**3)
        # At the oil hatch the deck falls away inboard of the rolled shoulder.
        # Blend to zero at the firewall, the nose joint and both access panels' outer edges.
        deck = np.exp(-((t - 0.227) / 0.36)**2) * np.sin(np.pi * min(t * 2.2, 0.5))
        out = np.clip((r[:, 0] - 0.185) / 0.16, 0, 1)
        out *= np.clip((0.490 - r[:, 0]) / 0.13, 0, 1)
        r[:, 2] -= 0.021 * deck * out**2 * (3 - 2 * out) * (1 - t**3)
    else:
        r[:, 0] /= cheek(FW, r[:, 2])
        v = (0.002 - r[:, 2]) / (0.002 - r[0, 2])
        r[:, 2] = split - (0.551 - 0.025 * t + 0.005 * t**3) * v
        r[:, 0] *= 1 - (0.261 * t + 0.182 * t**3) * v**2
        r[:, 1] -= 0.19 * t**3 * v**3
        r[:, 0] *= cheek(r[:, 1], r[:, 2])
        r[:, 2] -= (0.028 - 0.038 * t**3) * v**2 * np.maximum(0, 1 - (r[:, 0] / 0.45)**2) * np.sin(t * np.pi)
    # Both stripe tips pick out the same turn of the cheek in 0436/0437.
    # Keep the firewall, bowl rim and top of the deck on their datums.
    shoulder = np.exp(-((y - 1.653) / .205)**2 - ((r[:, 2] + .021) / .185)**2)
    fade = np.clip((BOWL - y) / .245, 0, 1) * np.clip((y - FW) / .1, 0, 1)
    r[:, 0] -= .008 * shoulder * fade**2 * (3-2*fade) * np.clip((r[:, 0] - .300) / .09, 0, 1)
    return r


def outlet_panel(points):
    """Fair the apron over the pipe. Local cubic fit to the surrounding lower loft."""
    x, y = points[:, :2].T
    u, v = (x-.226)/.1, (y-1.61)/.1
    h = (-.494615+.056192*u+.045774*v+.039090*u*u+.005572*v*v+.024557*u*v
         +.009929*u**3-.001289*v**3+.003216*u*u*v-.002314*v*v*u)
    # The skew follows the oblique top of the exit, bounded inside the patch.
    r = np.hypot((x-.247)/.062, (y-1.603+.98*(x-.247))/.070)
    w = np.clip((1.61-r)/.58, 0, 1)
    return points[:, 2] + w*w*(3-2*w)*(h-points[:, 2])


def replace(rows, section_range, ring, shell, axis, side, host):
    """Keep the original tessellation beyond the local chart around a hatch."""
    i, j, k, last = section_range
    r = rows[i : j + 1, k : last + 1]
    edge = np.vstack((r[0, :-1], r[:-1, -1], r[-1, :0:-1], r[:0:-1, 0]))
    # Repeat the original shoulder curvature over the entire panel. The boundary
    # alone leaves long diagonals from the top of the oil-check panel to the seam.
    patch(shell, edge, [ring], ((axis + 1) % 3, (axis + 2) % 3), side < 0,
          fill=lambda u, v: host.point((u, v), side), pitch=0.018)
    shell.normals[-1] = np.array([host.seat(uv, side)[1] for uv in shell.points[-1][:, host.pair]])


OPENINGS = json.loads(
    (Path(__file__).resolve().parents[1] / "design/cowl_openings.json").read_text()
)


def split_edge(side, stations):
    """Locate the opening on the lower sheet, preserving the two end joints."""
    from airframe_map import map_point

    key = "port_yz_mm" if side < 0 else "starboard_yz_mm"
    yz = .001 * np.array(OPENINGS["split"][key])
    a, b = stations[:, -1], stations[:, -2]
    start = map_point("Airframe/NoseCowlingStripe", a)
    z = np.interp(start[:, 1], *yz.T)
    z[[0, -1]] = start[[0, -1], 2]
    end = map_point("Airframe/NoseCowlingStripe", b)
    t = (z - start[:, 2]) / (end[:, 2] - start[:, 2])
    return a + (b - a) * t[:, None]


def latch(part, host, centre):
    """Flush push button with a narrow dark annular clearance, as seen in 0459."""
    p, n = host.seat(centre, 1)
    part("Oxide").revolve(p, n, [(-.003, .01175), (.0008, .01175), (.001, .0114)], 40)
    part("Enamel").revolve(p, n, [(.0006, .01025), (.0014, .01025), (.0019, .0098)], 40)


def plating(assembly, side, upper, rows, shell):
    from surfaces import Mesh

    temp = Mesh()
    reverse = (side < 0) == upper
    grid(temp, rows, reverse)
    part = assembly.group("Airframe/CowlHardware", "nose_cowling")
    if upper and side > 0:
        assembly.bonnet_panel = len(shell.points), rows.shape
        grid(shell, rows, reverse)
        return
    if upper:
        axis, out = 0, -1
        box = (0, 5, 12, 32)
        host = Cast(temp, axis)
        oval = OPENINGS["oval"]
        def rim(margin):
            size = .001 * np.array(oval["size_mm"]) - 2 * margin
            line = rounded(*size, size[0] / 2, 12) + .001 * np.array(oval["center_yz_mm"])
            # Split both straight runs as well as the arcs. A single
            # chord across the rolled shoulder breaks the reflection
            # on both sides of the seal even when the ends are seated.
            stations = np.vstack([np.linspace(a, b, 6 if abs(b[1]-a[1]) > .03 else 1,
                                               endpoint=False)
                                  for a,b in zip(line, np.roll(line, -1, axis=0))])
            return np.array([host.point(q, out) for q in stations])
        outer, inner = rim(0), rim(.0011)
        # Keep the two cut edges common to the door and skin. The
        # return is formed after rolling the shoulder on the final jig.
        seal = part("DoorSeal")
        assembly.cover_return = len(seal.points)
        grid(seal, [outer, (outer+inner)*.5+.00024*X, inner], True, True)
        patch(part("Enamel", "ServiceDoor"), inner, axes=(1, 2), flip=True,
              fill=lambda a,b: host.point((a,b),out), pitch=.018)
    elif side == 1:
        axis, out, box = 2, -1, (6, 16, 1, 16)
        host = Cast(temp, 2)
        # 0441. Jig XY ellipse, oblique to the cheek, in metres.
        u, v = circle(44)
        outer = np.column_stack((.247+.0615*u, 1.603+.070*v-.061*u, u))
        outer[:, 2] = outlet_panel(outer)
        exhaust(part, outer)
    else:
        grid(shell, rows, reverse)
        return
    i, j, k, last = box
    for r in (rows[: i + 1], rows[j:], rows[i : j + 1, : k + 1], rows[i : j + 1, last:]):
        if min(r.shape[:2]) > 1:
            grid(shell, r, reverse)
    replace(rows, box, outer, shell, axis, out, host)
    if not upper:
        q = shell.points[-1]
        x, y = q[:, :2].T
        local = np.hypot((x-.247)/.062, (y-1.603+.98*(x-.247))/.070) < 1.61
        # The first loop in patch() is also the neighbouring panel's
        # boundary. Do not refit that loop, even at the forward tangent.
        local[:2*(j-i+last-k)] = False
        q[local, 2] = outlet_panel(q[local])


def apron_normals(assembly):
    """Carry highlight lines through the exit patch and across the panel boundary."""
    mesh = assembly.meshes["Airframe/NoseCowlingStripe"]
    # Fit local quadratics in the final aircraft frame. Both copies of
    # the weld use the same neighbourhood. Keep the cut edge sharp.
    for side in (-1, 1):
        points = np.unique(np.vstack(mesh.points), axis=0)
        x, y, z = points.T
        body = points[(x*side>.015) & (x*side<.405) & (y>1.27) & (z<-.31)]
        for q, norms in zip(mesh.points, mesh.normals):
            r = np.hypot((q[:,0]*side-.214)/.155, (q[:,1]-1.616)/.177)
            for i in np.flatnonzero((r<1.22) & (q[:,2]<-.338)):
                dx, dy, dz = ((body-q[i])/.058).T
                w = np.exp(-.55*(dx*dx+dy*dy+dz*dz))
                terms = np.column_stack((dx,dy,dx*dx,dx*dy,dy*dy,np.ones_like(dx)))
                a,b = np.linalg.lstsq(w[:,None]*terms, w*dz, rcond=None)[0][:2]
                t = np.clip((1.22-r[i])/.46, 0, 1)
                norms[i] = unit((1-t)*norms[i] + t*unit(np.array([a,b,-1.])))


def exhaust(part, rim):
    """Flared exit, rolled nozzle and visible dark bore on the starboard side."""
    from skin_fittings import FIXTURES
    end = .001 * np.array(FIXTURES["exhaust"]["end_jig_mm"])
    from airframe_map import map_point
    # Correct the rake about the measured outlet centre. Convert the
    # installed axis back through the local jig before forming the pipe.
    axis = unit(np.array([.482, -.285, -.786]))
    root = end-.340*axis
    for _ in range(5):
        root += map_point("body", end)-.340*axis-map_point("body", root)
    n = unit(end-root)
    # Return the sheet into a burnished sleeve. Keep the inside open
    # around the nozzle, with the closed engine bay in shadow behind it.
    center = rim.mean(0)
    roll = rim + .0016*Z + .017*(center-rim)
    neck = rim + .0045*Z - .0028*X + .0015*Y + .021*(center-rim)
    back = rim + .036*Z - .030*X + .013*Y
    grid(part("LipAlloy", "Heat"), [rim, roll, neck, back], True, True)
    part("HardRubber").cap(back[::-1])
    u, v, w = frame(n)
    c, s = circle(36)
    radial = np.outer(c, u) + np.outer(s, v)

    def ring(offset, radius):
        return end + .001*(np.outer(np.broadcast_to(offset,c.shape),w) + radius*radial)

    # Heat tint runs along the draw of the tube. The oxide boundary
    # retreats at each streak. Share the edges of each facet exactly.
    wave = 16*s + 9*np.sin(5*np.arctan2(s,c)) + 6*c
    start = ring(-340, 37)
    rim = ring(-3, 41)
    edge = ring(0, 41)
    bands = [start, ring(-161+wave,37), ring(-91+wave,37.5),
             ring(-41+wave*.77,38),ring(-8,40),rim]
    colors = [part("Tailpipe","ExhaustSteel"),part("BlueOxide"),part("StrawOxide")]
    for j in range(len(c)):
        lane = (0,1,1,0,2,0,0,1,0,1,0,0,2,0,1,1,0,0)[j%18]
        for k, finish in enumerate((0,lane,1 if lane==1 else 0,lane,2 if lane!=1 else 0)):
            ids = [j, (j+1) % len(c)]
            grid(colors[finish], [row[ids] for row in bands[k:k+2]])
            colors[finish].normals[-1] = np.tile(radial[ids], (2, 1))
    grid(part("RolledSteel"), [rim, edge], wrap=True)
    grid(part("Carbon"), [edge, ring(0,39), ring(-10,37), ring(-45,35),
                          ring(-340,34), start], wrap=True)
    part("HardRubber").bar(end - 0.17 * n, end - 0.16 * n, 0.035, 16)


def face_y(x, z):
    # The bowl stands proud at the hub and rolls away under the chin.
    face = 2.009 - 0.075 * (x / 0.426)**2 - 0.18 * ((z - 0.049) / 0.42)**2
    face += 0.008 * np.exp(-((x / 0.21)**4 + ((z - 0.064) / 0.17)**4))
    # Recede at the outboard split screw and carry the crown forward above
    # each duct. These are separate bends in sections through 0437 and 0440.
    edge = np.exp(-((np.abs(x) - 0.399) / 0.068)**2 - ((z - 0.039) / 0.141)**2)
    head = np.exp(-((np.abs(x) - 0.232) / 0.079)**2 - ((z - 0.186) / 0.055)**2)
    face += 0.0138 * head - 0.0261 * edge
    # Ease into the inclined induction flange, including the two straight sides.
    w = np.clip((0.188 - np.abs(x)) / 0.073, 0, 1) * np.clip((-0.226 - z) / 0.09, 0, 1)
    face += w*w*(3 - 2*w) * (1.795 + 0.518 * (z + 0.391) - face)
    # The paired 0437 / 0441 chin fasteners sit on the convex section
    # above the filter. Taper the rise to zero at the screen frame.
    return face + .0196*np.exp(-((z+.284)/.054)**2 - (x/.131)**4)


with (Path(__file__).resolve().parents[1] / "design/bowl_seats.csv").open() as stream:
    BOWL_SEATS = {r["id"]: r for r in csv.DictReader(stream)}


def bowl_seat(side, name, chart):
    """Read the fractional duct section or millimetre offsets from the local tooling."""
    prefix = "" if side == 0 else ("P." if side < 0 else "S.")
    row = BOWL_SEATS[prefix + name]
    if row["chart"] != chart:
        raise ValueError(f"Wrong chart for {name}")
    a = float(row["a"])
    return a if chart == "return" else .001 * a, .001 * float(row["b"])


def inlet(part, side):
    """Wide opening with a scooped inner cheek and a nearly straight upper edge."""
    outline = [
        (0.162, 0.145),
        (0.183, 0.169),
        (0.259, 0.163),
        (0.326, 0.145),
        (0.359, 0.118),
        (0.358, 0.054),
        (0.328, -0.003),
        (0.279, -0.031),
        (0.185, -0.029),
        (0.162, -0.020),
        (0.178, 0.053),
    ]
    line = catmull_rom(outline, 6, closed=True) - [0.004, 0.014]
    center = np.array([0.264, 0.054])
    # The outside shoulder in 0440 rolls over a smaller radius than the inner return.
    outboard = np.clip((line[:, 0] - 0.270) / 0.086, 0, 1) ** 2
    rings = []
    for k, d in [
        (1.16, 0),
        (1.10, 0.001),
        (1.045, -0.002),
        (1, -0.009),
        (0.951, -0.023),
        (0.914, -0.044),
        (0.91, -0.061),
    ]:
        rings.append(
            np.array([(side * x, face_y(x, z) + d, z) for x, z in center + (k + outboard[:, None] * min(0.064, 0.50 * (1.16 - k))) * (line - center)])
        )
    # Section through the three fasteners, with the return tucked behind the
    # rolled edge. Blend the measured inset into the upper and lower radii.
    profile = [(159, 2013, 43), (162.7, 2018, 44.8), (164, 2009, 44),
               (167.4, 1987.4, 42.9), (170.7, 1970, 42.6),
               (174, 1955.5, 42.5), (176, 1938, 42)]
    for row, station in zip(rings, profile):
        weight = np.exp(-((np.arange(len(line)) - 60) / 4.0)**2)
        # Use cyclic distance around the inner corner of the opening.
        weight = np.maximum(weight, np.exp(-((np.arange(len(line)) + 6) / 4.0)**2))
        row += np.outer(weight, np.array(station) * [side, 1, 1] * 0.001 - row[60])
    # Displacements at the duct throat in mm. Share the radial fit of
    # both cheeks, fading it through the roll to retain the outer tooling.
    correction = catmull_rom([
        (-3.3, -.6, 11.1), (-7.6, 2.5, 7.4), (-2.3, 3.9, 3.2),
        (-3.5, 13, -.5), (-13.8, 22.6, -3.9), (-14.7, 14, -3.7),
        (-1.1, 5.4, -5.6), (3.1, 3.4, -9.5), (-.4, .5, -8.5),
        (-5.2, 2, -8.2), (.5, -1, .1)
    ], 6, closed=True) * .001
    for row, fraction in zip(rings, (0, .08, .2, .34, .55, .78, 1)):
        radial = .48 + .52 * fraction
        row += correction * [side * radial, fraction, radial]
    # Ease the curvature across the inner return without enlarging the throat.
    for row in rings[1:-1]:
        weight = .27 * np.clip((.25 - abs(row[:, 0])) / .06, 0, 1)
        row += weight[:, None] * (np.roll(row, -1, 0) + np.roll(row, 1, 0) - 2 * row)
    # Stud centres constrain the inner cheek in the oblique and front
    # views. Keep the outer joint ring connected to the bowl patch.
    for j, row in enumerate(rings):
        inset = np.interp(j, [0, 1, 2, 4, 6], [12, 15, 15.2, 11.4, 11.3])
        d = (np.arange(len(line)) - 60 + 33) % 66 - 33
        row[:, 0] -= side * .001 * inset * np.exp(-(d/4.9)**2)
        # The lower quadrant of the back ring recedes below the studs.
        # Match the inner split and the lower corner in 0437–0440.
        arc = np.arange(len(line))
        shape = np.interp(arc, [46, 50, 54, 56, 58, 59, 60], [0, -4, -9, 0, 7, 6, 0])
        recess = np.interp(arc, [45, 50, 54, 57, 58, 59, 60], [0, 16, 29, 26, 24, 17, 0])
        row[:, 0] += side * .001 * shape * (j/6)**2
        row[:, 1] -= .001 * recess * (j/6)**3
        row[:, 2] -= .009 * (j/6)**2 * np.exp(-((arc-54)/3.8)**2)
        # Open the bottom of the throat up to the rolled lower edge.
        row[:, 2] -= .001 * min(j*1.45, 6) * np.exp(-((d+15)/8)**2)
        if side > 0:
            # 0440. Broaden the upper outboard bend of the return.
            # Retain the bottom, split and back wall of the duct.
            lift = np.exp(-((arc-20)/4.1)**2) * (1-(j/6)**2)
            row[:, 0] += .0031 * lift
            row[:, 2] += .0042 * lift
    # Tangent corrections from 0437-40 at the upper corners, split,
    # low point and inboard return. Apply one fair shift through the
    # roll, attenuating it before the last three surveyed fasteners.
    poles = [(9,4), (21,4), (31,3), (40,5), (54,3), (58,1.4)]
    delta = ([(-1.3,-3.5,.05),(-2.3,4,-.15),(-2.57,1,-.62),
              (-2.85,1.38,3.2),(-1.44,.8,.98),(.15,-1.46,-.33)] if side < 0 else
             [(.02,.16,1.35),(.58,-.14,.89),(.95,-.14,-.31),
              (-.2,-.04,.26),(-.25,.34,-.19),(.35,-.35,.11)])
    weights = np.column_stack([np.exp(-((arc-i)/w)**2) for i,w in poles])
    for row in rings:
        row += weights @ (.001*np.array(delta))
    if side < 0:
        # Port duct ceiling, constrained by 0437, 0438 and 0439.
        # The last course also carries the start of the black baffle.
        # Roll the inner tangent forward while preserving the side split,
        # all three screw seats and the lower quadrant.
        poles = [2, 6, 9, 12, 15, 18, 21, 25]
        rise = np.interp(arc, poles, [0,5.4,8.50,11.13,18.1,19.8,10.1,0])
        reach = np.interp(arc, poles, [0,7.2,21,31,25,12,1,0])
        # Lift the outside of the roll with its throat. Without this
        # shoulder the first two courses cross the return at the elbow.
        back = np.interp(arc, [7,9,11,13,15,17,18,20,22,24],
                          [0,1,3.5,7.2,11.6,14,14.3,11,5.5,0])
        for row,gauge in zip(rings,[1,.76,.50,.27,.095,0,0]):
            row[:,2] += .001*gauge*back
        for j,row in enumerate(rings[1:]):
            row[:,1] += .001*reach*[.013,.065,.22,.48,.76,1][j]
            row[:,2] += .001*rise*[.25,.54,.78,.94,1,1.03][j]
        # The two close, oblique views constrain both height and depth.
        # Shorten the return over the inner half without moving the face.
        crown = [5,7,9,11,13,15,17,19,22]
        tuck = np.interp(arc,crown,[0,.05,.16,.33,.51,.51,.31,.18,0])
        drop = np.interp(arc,crown,[0,-.55,-.69,.18,1.32,.94,-1.26,-.82,0])
        for row,weight in zip(rings[1:],[.12,.33,.67,.92,1,1]):
            row[:,1] += tuck*(rings[1][:,1]-row[:,1])
            row[:,2] -= .001*weight*drop
            # Ease the inner crown between the opposed 0438 and 0439 rays.
            u = row[:,0]
            row[:,2] += .001*weight*(.54*np.exp(-((u+.256)/.011)**2)
                                      -.48*np.exp(-((u+.281)/.010)**2))
    import skin_roll
    rings = skin_roll.form(rings)
    grid(part("WhitePaint"), rings, side < 0, True)
    for inner, height, radius in [(True, SPLIT, .00074), (False, SPLIT-.003, .00078)]:
        # The split curves down to the face ahead of the outer stud.
        # Follow the roll itself on the way back into the duct.
        if not inner:
            height -= .0058 if side < 0 else .0118
        seam = [skin_roll.split(r, height, inner) for r in rings[int(inner):]]
        part("LapEdge", "DuctJoint").sweep(seam, radius, Z, 6)
    back = rings[-1].copy()
    back[:, 1] = 1.767
    grid(part("Baffle"), [rings[-1], back], side < 0, True)
    part("HardRubber").cap(back[::side])
    cylinder_bank(part, side)
    for ring, rake in ((1, 0.15), (3, 0.19), (5, 0.18)):
        # The three fasteners straddle the split, on its raised edge.
        # Follow the throat between stations so the heads stay seated.
        station, dz = bowl_seat(side, f"stud{(ring + 1) // 2}", "return")
        station = np.interp(station, [0,2,3,6], [0,2,4,7])
        j = int(station)
        tangent = rings[j + 1][100] - rings[j][100]
        p = rings[j][100] + (station - j) * tangent
        along, up = .0013, .0003
        if side < 0:
            # Port centre screw lies further down the duct, last one
            # slightly nearer the lip. Shared by 0438 and 0439.
            along, up = {1: (.0013, .0003), 3: (.00186, .00055), 5: (.0006, -.0001)}[ring]
        p = p + along * unit(tangent) + (up + dz) * Z
        stud(part("Fasteners"), p, unit(side * X + rake * Y), 0.0049)
    return rings[0]


def cylinder_bank(part, side):
    """Folded shield with a separate lower return and a recessed fin bank."""
    x0, x1, front, top = ((0.204, 0.354, 1.893, 0.030) if side < 0
                          else (0.282, 0.353, 1.888, 0.055))
    plate = part("Shield")
    span = x1 - x0
    p = np.array([side * (x0 + x1) / 2, front, top])
    plate.box(p - 0.054 * Z, (span, 0.004, 0.108), 0.003, 3)
    plate.box(p - 0.006 * Y, (span, 0.015, 0.002), 0.00070, 1)
    if side < 0:
        # The return in 0437 steps behind the face at the first head.
        plate.box((-.190, 1.886, -.020), (.029, .002, .105), .003, 3)
        plate.box((-.204, 1.890, -.020), (.002, .009, .105))
        part("Baffle", "Fold").bar((-.179,1.858,.001),(-.179,1.898,.001),.0084,12)
        part("OldZinc", "UnionNut").bar((-.179,1.896,.001),(-.179,1.900,.001),.0058,6)
        # Rivet line along the folded edge and vertical joint in 0437.
        first = np.array(bowl_seat(side, "shieldTop", "shield"))
        pitch = np.array(bowl_seat(side, "shieldPitch", "shield"))
        for i in range(6):
            x, z = first + i * pitch
            stud(part("Rivet", "ShieldButtons"), [-x, front + .002, z], Y, .0018)
        # Lower return steps inward towards the harness. The vertical
        # joint on its outboard edge catches the light in 0437.
        plate.box((-.224, front + .0038, -.051), (.050, .004, .058), .002, 2)
        part("Baffle", "Fold").box((-.224, front + .0059, -.022), (.049, .0006, .0016))
        part("Baffle", "Fold").box((-.249, front + .0059, -.048), (.0016, .0006, .052))
        for name, depth in (("shieldUpper", .002), ("shieldLower", .0058)):
            x, z = bowl_seat(side, name, "shield")
            stud(part("Fasteners"), np.array([-x, front + depth, z]), Y, 0.005)
        # The lower line turns down just inside the shield. Two short
        # metal collars stand out against the hose in the port opening.
        path = np.array([[-.161, 1.862, -.053], [-.152, 1.849, -.034],
                         [-.151, 1.845, -.013], [-.155, 1.842, .011],
                         [-.165, 1.835, .025], [-.188, 1.821, .029]])
        part("HardRubber", "ReturnLine").sweep(path, .010, Y, 14)
        for a, b in ((0, 1), (2, 3)):
            u, v = path[[a, b]]
            part("Brushed", "LineFerrules").bar(.75*u + .25*v, .4*u + .6*v, .0116, 14)
    else:
        # The inboard tab ends above the alternator in 0440. The belt
        # passes behind the turned rim and stays clear of the drive nut.
        plate.box((.257, front-.002, .041), (.057,.002,.030), .006, 3)
        stud(part("Fasteners"), np.array([.291, front+.002, .023]), Y, .004)
        hub = np.array([.189, 1.862, -.058])
        part("Heat").bar(hub-.052*Y, hub, .030, 28)
        part("HardRubber","DriveBelt").bar(hub-.013*Y,hub-.002*Y,.034,20)
        part("BareAlloy","DriveLip").revolve(hub,Y,[
            (-.003,.030),(-.002,.035),(.001,.034),(.001,.025),(-.003,.024)],20,True)
        part("LipAlloy","UnionNut").bar(hub,hub+.007*Y,.010,6)
        part("DullAlloy","Stay").bar(hub+.03*Z, (.289,1.853,.021), .009, 10)
    # Thin folded inboard end and the dark joint against the cylinder.
    # The front face remains behind the screws on the shield in 0437.
    tab = part("Baffle", "DuctReturn")
    tab.box(p-.053*Z-side*(span/2-.001)*X-.013*Y,
            (.0018,.026,.103))
    tab.box(p-.103*Z-.008*Y, (span,.017,.002))
    # Keep the ribs and backing together at the depth recovered from
    # the two opposed views through the lips (0437 and 0440).
    cooler = np.array([side * .263 - .0015, 1.7721, .089])
    part("Oxide").box(cooler, (.172, .028, .146), .012)
    # Parallel fins visible above the folded baffle in the port inlet.
    for i in range(26):
        x = side * (-.063 + i * .0051)
        bank = part("WellShadow", "CoolingFinsInner" if i < 12 else "CoolingFins")
        bank.box(
            cooler + [x, .019, -.004], (.0019, .019, .139), .0006, 1
        )
    lead = np.array([[.203, 1.842, -.052], [.186, 1.85, -.028],
                     [.193, 1.85, .025], [.199, 1.847, .079], [.194, 1.783, .14]])
    lead[:, 0] *= side
    part("HardRubber", "Harness").sweep(lead, .006, X, 9)
    part("WellShadow", "Hose").sweep(lead + [.012 * side, -.012, .013], .009, X, 10)
    for a, b in zip(lead, lead[1:]):
        for f in (.2, .5, .8):
            p = a + f * (b - a)
            part("ReturnPrimer", "HarnessWrap").bar(p, p + .003 * unit(b - a), .007, 7)
    tube = np.array([0.151 * side, 1.835, 0.131])
    part("WellShadow", "CrossPipe").bar(tube, tube + side * 0.204 * X, 0.009, 16)
    for x in (0.183, 0.250):
        part("ReturnPrimer", "Clips").bar(tube + side * (x - 0.151) * X, tube + side * (x - 0.145) * X, 0.012, 16)


def induction(part):
    """A recessed rectangular chin intake with an actual woven diagonal screen."""
    p = np.array([0, 1.797, -0.3892])
    n = unit(Y - 0.518 * Z)
    up = np.cross(X, n)
    loops = []
    dx, dh = bowl_seat(0, "induction", "frame")
    p += dx * X + dh * up
    # Measured from the top and bottom corners in 0437 and 0441. The front of
    # the frame overhangs the top edge of the mesh by another 8 mm.
    for width, top, bottom, depth, setback in [
        (0.215, 0.085, -0.086, -0.011, -.009),
        (0.212, 0.088, -0.086, .003, -.011),
        (0.207, 0.0845, -0.083, .008, -.011),
        (0.179, 0.046, -0.065, .007, -.007),
        (0.170, 0.042, -0.062, .004, -.006),
        (0.166, 0.0385, -0.059, -.003, 0.003),
        (0.166, 0.0385, -0.059, -0.020, 0),
    ]:
        u, v = chain(rounded(1, 1, 0.034, 40), 0.135, True).T
        row = p + np.outer(u * width, X) + np.outer(bottom + (v + 0.5) * (top - bottom), up)
        loops.append(row + np.outer(depth - setback * (v + 0.5), n))
    # Support the broad face between the small corner radii. Seat the
    # rear cover at the same four corners behind the diagonal screen.
    rows = [*loops[:2], *np.linspace(loops[2], loops[3], 5), *loops[4:]]
    grid(part("Enamel"), rows, True, True)
    guides = p + np.outer([-.076, .076, -.076, .076], X)
    guides += np.outer([-.052, -.052, .0315, .0315], up) - .020*n
    patch(part("Baffle"), loops[-1], axes=(0, 2), flip=True, guides=guides, chart_scale=4)
    for x in (-0.0637, 0.0637):
        dx, dh = bowl_seat(x, "rimScrew", "frame")
        # Two-view seat correction in the plane of the proud rim.
        dh += .00195 if x < 0 else .00055
        centre = p + (x + dx + .0022) * X + (.0664 + dh) * up + .0167 * n
        part("OldZinc","InductionCollars").bar(centre-.003*n,centre+.0006*n,.0076,18)
        stud(part("BrakeSteel","InductionBolts"), centre+.0005*n, n, .0062)
        lower = p + 1.09*x*X - .073*up + .008*n
        stud(part("BrakeSteel","InductionBolts"), lower, n, .0046)
    grid(part("DoorSeal","FilterReturn"),[loops[-2],loops[-2]-.006*n],True,True)
    # Clip wire centre lines against the rectangular throat and tuck ends into the wall.
    for direction in (-1, 1):
        for offset in np.arange(-0.114, 0.115, 0.0041):
            a = max(-0.0592 if direction > 0 else -0.0387, (-0.0833 - offset) * 1.77)
            b = min(0.0387 if direction > 0 else 0.0592, (0.0833 - offset) * 1.77)
            if b - a < 0.001:
                continue
            line = [
                p + (offset + t / 1.77) * X + t * direction * up - (0.007 + 0.00051 * direction) * n
                for t in np.linspace(a, b, 5)
            ]
            part("Brushed", "WireScreen").sweep(line, 0.00050, n, 5)
    return loops[0]


def shoulder_roll(start, end):
    """Blend the lap tangent into the front patch without moving the inlet tooling."""
    # Horizontal sections across the two shoulders. At the outboard
    # return the derivative of face_y is not zero (0437/0438).
    x, _, z = end.T
    dy = (face_y(x+.0001,z)-face_y(x-.0001,z))/.0002
    dz = (face_y(x,z+.0001)-face_y(x,z-.0001))/.0002
    v = end-start
    tangent = v.copy()
    tangent[:,1] = dy*v[:,0]+dz*v[:,2]
    approach = np.column_stack((-.23*np.sign(x), np.ones_like(x), -1.6*(z-SPLIT)))
    weight = np.clip((abs(x)-.205)/.153,0,1)
    weight *= np.clip((z+.265)/.155,0,1)
    weight = (weight**2*(3-2*weight))[:,None]
    rows = []
    for t in np.linspace(0., 1., 7):
        theta = t*np.pi/2
        ring = start+v*(1-np.cos(theta))
        ring[:,1] = start[:,1]+v[:,1]*np.sin(theta)
        bend = start + t*t*(3-2*t)*v
        bend += 1.46*t*(1-t)**2*v[:,1,None]*approach - 1.5*t*t*(1-t)*tangent
        rows.append(ring+weight*(bend-ring))
    return rows


def shoulder_normals(assembly):
    """Average the deck and side normals over the port and starboard rolls."""
    # Continue the longitudinal highlight across the upper and lower
    # panels. The lap and the bowl are separate sheets with their own edges.
    groups = [assembly.meshes['Airframe/NoseCowling'+name] for name in ('White','Stripe')]
    points = np.vstack([p for m in groups for p in m.points])
    normals = np.vstack([p for m in groups for p in m.normals])
    p, index = np.unique(points, axis=0, return_index=True)
    n = normals[index]
    mask = (p[:,1]>1.16)&(abs(p[:,0])>.105)&(p[:,2]>-.156)
    p,n = p[mask],n[mask]
    for m in groups:
        for q, ns in zip(m.points,m.normals):
            x,y,z = q.T
            w = np.clip((abs(x)-.20)/.115,0,1)*np.clip((y-1.25)/.22,0,1)
            w *= np.clip((z+.09)/.135,0,1)*np.clip((.37-z)/.12,0,1)
            for i in np.flatnonzero(w>0):
                r = (p-q[i])/[.045,.092,.045]
                a = np.exp(-.5*np.sum(r*r,axis=1))*np.clip((n@ns[i]-.60)/.30,0,1)
                if a.sum()>.01:
                    t = .89*w[i]**2*(3-2*w[i])
                    ns[i] = unit((1-t)*ns[i]+t*unit(a@n))


def bowl_normals(assembly):
    """Share highlight normals at the common perimeter, preserving the lip break."""
    shoulder_normals(assembly)
    mesh = assembly.meshes["Airframe/NoseBowl/WhitePaint"]
    ring = mesh.points[0].reshape(7,-1,3)
    normals = mesh.normals[0].reshape(ring.shape)
    p = ring[-1]
    # The front patch is in a separate chart with duplicated rim points.
    other = mesh.points[-1][:len(p)]
    if not np.allclose(p,other,atol=1e-8):
        raise ValueError("Bowl perimeter order changed")
    a = np.roll(ring,-1,axis=1)-np.roll(ring,1,axis=1)
    b = np.gradient(ring,axis=0)
    b[-1] = 1.5*b[-1]-.5*b[-2]
    n = unit(np.cross(a,b))
    n *= np.sign(np.sum(n*normals,axis=2))[:,:,None]
    normals[:] = n
    mesh.normals[-1][:len(p)] = n[-1]
    # The cut leaves an irregular fan on the curved land beside the
    # filter. Average the tangent field over the paint only. Keep the
    # outer roll, turned frame and lower lap on their own normals.
    face, shades = mesh.points[-1], mesh.normals[-1]
    x, _, z = face.T
    shoulder = np.clip((.086 - abs(abs(x)-.136))/.052, 0., 1.)
    weight = shoulder*np.clip((-.238-z)/.070, 0., 1.)
    weight[:len(p)] = 0.
    use = weight > 0
    gap = face[use,None,:] - face[None,:,:]
    # Broaden the reflection over both cheeks without averaging
    # normals from the inlet wall or the turned filter frame.
    kernel = np.exp(-np.sum(gap*gap,axis=2)/.00195)
    field = unit(kernel @ shades)
    mix = weight[use,None]
    shades[use] = unit(shades[use] + mix*(field-shades[use]))


def bowl(assembly):
    part = assembly.group("Airframe/NoseBowl", "nose_cowling")
    side = np.vstack((section(BOWL, False)[:-1], section(BOWL, True)[::-1]))
    start = np.vstack((side, side[-2:0:-1] * [-1, 1, 1]))
    end = start.copy()
    end[:, 0] *= 0.953
    end[:, 2] = SPLIT + (end[:, 2] - SPLIT) * 0.94
    end[:, 1] = face_y(end[:, 0], end[:, 2])
    sections = shoulder_roll(start, end)
    level_chin(sections)
    end = sections[-1]
    grid(part("WhitePaint"), sections, True, True)
    holes = [inlet(part, s) for s in (-1, 1)] + [induction(part)]
    patch(part("WhitePaint"), end, holes, (0, 2), True,
          lambda x, z: (x, face_y(x, z), z), 0.016, chart_scale=4)
    front = Cast(part("WhitePaint"), 1)
    for s in (-1, 1):
        for name, x, z in (("lipBolt", .395, .0393), ("crownScrew", .2319, .1847),
                           ("topBolt", .152, .197)):
            dx, dz = bowl_seat(s, name, "face")
            p, n = front.seat((z + .0011 + dz, s * x - .0008 + dx), 1)
            stud(part("Fasteners"), p - .0012 * n, n, .005)
        edge = [front.point((SPLIT, s*x), 1, .00034) for x in np.linspace(.116, .1601, 17)]
        part("Seam").sweep(edge, .00084, Z, 6)


def outer_split(assembly, front):
    """Join the rolled intake split to the side panel on the finished cheek."""
    for s in (-1, 1):
        run = []
        for x in np.linspace(.359 if s < 0 else .3555, .429, 23):
            dip = np.clip((x-.3555)/.042, 0, 1)
            join = np.clip((.421-x)/.027, 0, 1)
            depth = (.0042 if s < 0 else .0099) + .0016*dip*dip*(3-2*dip)
            z = SPLIT - depth*join*join*(3-2*join)
            run.append(front.point((z, s*x), 1, .00025))
        assembly.meshes["Airframe/NoseBowl/Seam"].sweep(run, .00078, Z, 6)


def keel_returns(assembly):
    """Turned edges of the short ventral return, visible edge-on in 0442."""
    keel = Cast(assembly.meshes["Airframe/NoseCowlingStripe"], 2)
    edge = assembly.group("Airframe/CowlHardware","nose_cowling")("LapEdge","KeelReturns")
    for x in (.038, .055, .072):
        rows = [[keel.point((x+dx,y), -1, h) for y in np.linspace(1.316,1.546,11)]
                for dx,h in ((0.,.00014),(.00085,.00066),(.0014,.00012))]
        grid(edge, rows)


def chin_heads(assembly):
    """The three dark buttons below the spinner in 0437, on the finished bowl."""
    front = Cast(assembly.meshes["Airframe/NoseBowl/WhitePaint"], 1)
    outer_split(assembly, front)
    keel_returns(assembly)
    deck = Cast(assembly.meshes["Airframe/NoseCowlingWhite"])
    fastener = assembly.group("Airframe/CowlHardware", "nose_cowling")("BrakeSteel", "SplitHead")
    stud(fastener, *deck.seat((1.02379,.31124),1), .003)
    heads = assembly.group("Airframe/NoseBowl", "nose_cowling")("BrakeSteel", "ChinButtons")
    for x, z in ((.01171,-.16339), (-.00996,-.16437), (-.03009,-.16345)):
        p, n = front.seat((z,x),1)
        stud(heads, p, n, .0042)


def build(assembly):
    part = assembly.group("Airframe", "nose_cowling")
    seam = assembly.group("Airframe/CowlHardware", "nose_cowling")("DoorSeal")
    for side in (-1, 1):
        sign = [side, 1, 1]
        for upper in (False, True):
            shell = (
                part("WhitePaint", "NoseCowlingWhite")
                if upper
                else part("WhitePaint", "NoseCowlingStripe")
            )
            rows = np.array(
                [section(y, upper) * sign for y in np.linspace(FW + 0.00145, BOWL - 0.003, 18)]
            )
            if not upper:
                centre = split_edge(side, rows)
            rows[:, -1] = centre + (.00073 if upper else -.00073) * Z
            if not upper:
                lower_edge = rows[:, -1].copy()
            plating(assembly, side, upper, rows, shell)
            for row, y in [(rows[0], FW), (rows[-1], BOWL)]:
                rim = section(y, upper) * sign
                n = unit((rim - [0, y, -0.16]))
                n[-1] = side * X
                flip = ((side < 0) == upper) != (y == BOWL)
                joint_open(seam, rim, row, n, flip)
                if upper:
                    # Three recessed seams meet in one tiny floor triangle.
                    floor = np.array([rim[-1], row[-1], lower_edge[0 if y == FW else -1]]) - 0.004 * side * X
                    seam.add(floor, [[0, 1, 2]] if flip else [[2, 1, 0]])
            if upper:
                joint_open(seam, rows[:, -1], lower_edge, side * X, side > 0)
    bowl(assembly)


def joint_open(mesh, a, b, normal, flip):
    for start, end in [
        (a, a - 0.004 * normal),
        (a - 0.004 * normal, b - 0.004 * normal),
        (b - 0.004 * normal, b),
    ]:
        grid(mesh, [start, end], flip)


# Unformed cutout in the spinner flank, Y and Z in mm.
SPINNER_SCALLOP = np.array([
    (-12, 59), (-4, 60), (5, 59), (15, 55), (24, 50), (34, 43),
    (46, 32), (57, 19), (67, 4), (75, -12), (80, -26),
    (82, -39), (81, -50), (77, -61), (70, -71), (62, -79),
    (53, -83), (44, -84), (34, -81), (25, -76), (17, -70),
    (9, -65), (-2, -60), (-12, -59),
]) * .001


# Finished free edge, Y and Z in mm. 0440 sees the turn into the
# starboard heel. 0437 and 0457 constrain the opening from the other side.
# The narrower aft flank rolls in from the blank above.
SOCKET_RIM = np.array([
    (-12,61.6), (-4,62.64), (5,61.6), (15,57.42), (24,52.2), (34,44.89),
    (46,33.41), (57,19.84), (69.08,4.18), (77.84,-12.53), (83.95,-27.14),
    (85.4,-40.72), (85.5,-52.2), (84.74,-63.68), (78.93,-74.12),
    (66,-81.21), (54.5,-80.57), (44,-74.89), (34,-67.11), (25,-59.72),
    (17,-52.33), (9,-48.9), (-2,-46.65), (-12,-47.31),
]) * .001


def seat_heel(section, span, side):
    """Keep the heel inside the rolled socket until it clears the cone."""
    # Apply the same forming allowance as the shell and its returned edge.
    y, z = SPINNER_SCALLOP.T
    scale = 1.044
    y = y + .020
    centre = np.array([.042, -.016])
    rim = np.column_stack((y, z * scale)) - centre
    # Radial limit from each edge of the socket in the local YZ chart.
    normal = (np.roll(rim, -1, axis=0) - rim)[:, ::-1] * [1, -1]
    distance = (rim * normal).sum(axis=1)
    radial = section[:, 1:] * [1, side] - centre
    limit = (radial @ normal.T / distance).max(axis=1)
    blend = np.interp(span, [.126, .138, .153, .172], [1, .91, .57, 0])
    seat = centre + radial / np.maximum(1, limit * blend / .96)[:, None]
    # Blend into a flat seat 2 mm clear of the forward face of the backplate.
    section[:, 1] = .010 + .001 * np.logaddexp(0, (seat[:, 0] - .010) / .001)
    section[:, 2] = side * seat[:, 1]


    # Relieve the aft side of the heel at the inward turn of the lip.
    # Blend outboard before the first full airfoil section.
    depth = np.interp(span, [.083, .103, .120, .130, .150], [.75, 1., 1., .4, 0.])
    aft = np.clip((.075 - section[:, 1]) / .027, 0, 1)
    lower = np.clip((-side * section[:, 2] - .015) / .045, 0, 1)
    section[:, 2] += side * .0095 * depth * aft * lower


def spinner_shell(cone, socket, profile):
    """Rolled sockets in the spinner follow the skew of the two blade roots in 0437."""
    c, s = circle(96)
    direction = np.outer(c, X) - np.outer(s, Z)
    body = np.array([r * direction + y * Y for y, r in profile])
    rear = []
    cone.cap(body[-1])
    # Leave a separate YZ chart on either side of the first eleven rings.
    last = 11
    grid(cone, body[last:], wrap=True)
    for sign, start in ((1, 0), (-1, 48)):
        grid(cone, body[:last + 1, start + 14:start + 35])
        chart = body[:last + 1, (start + np.arange(-14, 15)) % 96]

        def flank(y, z):
            r = np.interp(y, profile[:, 0], profile[:, 1])
            return np.array([sign * np.sqrt(r * r - z * z), y, z])

        # The scallop runs off the aft edge. Its opposite ends meet the
        # backplate on different tangents because the root is twisted.
        rim = np.array([flank(y, sign * z) for y, z in fair_rim(SOCKET_RIM, turn_step=.044)])
        perimeter = np.vstack((chart[0, 0], rim, chart[:-1, -1],
                               chart[-1, :0:-1], chart[:0:-1, 0]))
        patch(cone, perimeter, (), (1, 2), sign < 0, flank, .010)
        back = rim.copy()
        back[:, 0] = sign * .074
        grid(socket, [rim, back], reverse=True)
        patch(socket, back, axes=(1, 2), flip=sign < 0)
        rear.extend([chart[0, 0], rim[0], back[0], back[-1], rim[-1]])
        rear.extend(body[0, start + 14:start + 34])
    patch(cone, rear, axes=(0, 2))


def accessories(assembly):
    """Belly exit behind the engine and spinner."""
    from skin_mesh import pierce

    hw = assembly.group("Airframe/CowlHardware", "nose_cowling")
    lower = assembly.meshes["Airframe/NoseCowlingStripe"]
    keel = Cast(lower, 2)
    for s in (-1, 1):
        # Oblique service slot on the belly beside the nose strut.
        # 0442 at (1140,329). Back-projecting both ends onto the
        # developed lower sheet puts the slot behind the old station.
        xy = [.20285 * s, 1.158]
        angle = 1.188 * s
        a, b = np.cos(angle), np.sin(angle)
        opening = rounded(.0505, .01475, .00705, 5) @ np.array([[a, -b], [b, a]])
        rim = np.array([keel.point(xy + q, -1) for q in opening])
        # Clearance for the inclined steering pushrod. Cut both
        # openings in one chart so their triangulations cannot overlap.
        rod = rounded(.041, .056, .018, 4) + [.092*s, 1.141]
        guide = np.array([keel.point(q, -1) for q in rod])
        pierce(lower, [.15*s, 1.153], [.084, .039], 2, -1, rim, other_holes=[guide])
        # Preserve the smooth cowl lighting over the new triangulation.
        lower.normals[-1][:] = [keel.seat(q[:2], -1)[1] for q in lower.points[-1]]
        boot = guide + .012 * Z - .007 * Y
        grid(hw("HardRubber"), [guide, boot], True, True)
        hw("HardRubber").cap(boot[::-1])
        # Rolled divider visible across the slot, with the inner face in shadow.
        a, b = .46*rim[5]+.54*rim[6], .54*rim[17]+.46*rim[18]
        hw("LipAlloy", "Heat").bar(a, b, .00125, 8)
        inner = rim + 0.05 * Z
        grid(hw("LipAlloy", "Heat"), [rim, inner], True, True)
        # Short non-reflective insert behind the rolled wall. Set
        # the divider across the liner as photographed in 0442.
        throat = .959*rim+.041*rim.mean(0)
        grid(hw("WellShadow", "SlotLining"), [throat+.0008*Z, throat+.016*Z], True, True)
        hw("HardRubber").cap(inner[::-1])
        lip = rim.copy()
        lip[:, 2] -= 0.0009 + 0.002 * (1.183 - rim[:, 1]) / .050
        grid(hw("Enamel"), [rim, lip], False, True)
    spinner = assembly.group("Powerplant/PropellerHub", "propeller_spinner")
    spinner("Heat", "DriveFlange").bar(-0.062 * Y, .016 * Y, 0.076, 20)
    cone = spinner("WhitePaint", "Spinner")
    # Finished meridian, mm in the spinner frame, with the aft lap at +8.
    # 0436/0437 nose and tangents, 0457 flanks, 0440 port of the socket.
    # Specify after station correction. Stretching the forward half alone
    # formerly put an inflection in both silhouettes.
    stations = .001 * np.array([
        (-12,139), (-10,141), (-6,141.5), (0,140.2), (8,137.9),
        (17,135), (27,131.8), (39,127.7), (52,123.3), (65,118.9),
        (79,114.1), (94,108.9), (120,99.9), (155,87.7), (190,75.4),
        (225,63), (260,50.4), (295,37.5), (322,27.3), (342,19.3),
        (354,13.6), (359,10), (361.9,6.4), (362.75,3.2),
    ])
    # Fair the small blunt nose independently of the formed fold at
    # the backplate. Preserve the measured length and end diameter.
    stations = np.vstack([stations[:19], fair_rim(stations[19:])])
    spinner_shell(cone, spinner("HardRubber", "SocketReturn"), stations)
    spinner("DoorSeal", "Backplate").revolve(
        np.zeros(3), Y, [(-.019, .076), (-.019, .139), (-.0123, .139), (-.0123, .076)], 64, True
    )
    for t in np.arange(10) * np.pi / 5 + np.pi / 10:
        if abs(np.sin(t)) < .38:
            # One of each pair belongs to the filler tongue below.
            if np.sin(t) * np.cos(t) < 0:
                continue
            t += .218
        if np.isclose(t, .7*np.pi):
            t = np.radians(118.85)
        if np.isclose(t, 3*np.pi/2):
            t = np.radians(-63.95)
        n = np.cos(t) * X + np.sin(t) * Z
        run = -.0037 if np.isclose(t, np.radians(118.85)) else (
            .0016 if np.isclose(t, np.radians(-63.95)) else .006)
        stud(spinner("Fasteners"), np.interp(run, *stations.T)*n + run*Y, n, .0042)
    for side in (-1, 1):
        # Sloping edge of the filler against the bulb. Roll it around
        # the cone with the shoulder of the tongue under the screw.
        yz = np.array([[-.012, -.080], [.003, -.081], [.017, -.079], [.025, -.076],
                       [.018, -.070], [.010, -.063], [.003, -.058], [-.005, -.056],
                       [-.012, -.056]])
        if side < 0:
            yz[4:,1] += [.012, .020, .023, .023, .023]
        yz[:, 1] *= 1.044
        r = np.interp(yz[:, 0], *stations.T)
        x = np.sqrt(r*r - yz[:, 1]**2)
        tongue = [np.c_[x + d, yz] * [side, 1, side] for d in (-.004, .001)]
        spinner("WhitePaint", "Filler").loft(tongue)
        # The screws do not form diametrically opposed pairs. Filler
        # and forward bulkhead seats measured with the prop stopped.
        for angle, run, radius in (
            (157.8, -.003, .0037) if side < 0 else (-25.0, .001, .0037),
            (123.2, .090, .0045) if side < 0 else (-61.4, .0978, .0045),
        ):
            radial = np.cos(np.radians(angle))*X + np.sin(np.radians(angle))*Z
            seat = np.interp(run, *stations.T) + (.0012 if run < .01 else 0.)
            n = radial if run < .01 else unit(radial + .42*Y)
            stud(spinner("Fasteners"), seat*radial + run*Y, n, radius)
    # 0437, 0457. The lip ends at the blade heel, ahead of the
    # mounting disc. Move the scallop and tongue with the backplate.
    # Keep the centre on the thrust axis through the entire revolution.
    for name in ("Spinner","SocketReturn","Filler","Fasteners","Backplate"):
        mesh = assembly.meshes["Powerplant/PropellerHub/"+name]
        for row in mesh.points:
            row[:,1] += .020
    prop = assembly.group("Powerplant/PropellerHub", "propeller_blades")
    for s in (-1, 1):
        blade = prop("PropBladeSatinBlack", "PropellerBlades")
        white = prop("PropTipWhite", "PropellerSafetyTips")
        rings = []
        theta = np.arange(28) * (2 * np.pi / 28)
        for span, chord, height in [
            (0.083, 0.148, 0.061),
            (0.098, 0.161, 0.071),
            (0.112, 0.169, 0.076),
            (0.126, 0.168, 0.073),
            (0.138, 0.159, 0.063),
            (0.153, 0.145, 0.050),
            (0.172, 0.132, 0.039),
            (0.193, 0.128, 0.033),
            (0.238, 0.129, 0.029),
            (0.32, 0.137, 0.025),
            (0.44, 0.134, 0.022),
            (0.57, 0.122, 0.018),
            (0.71, 0.113, 0.017),
            (0.80, 0.106, 0.015),
            (0.847, 0.103, 0.014),
            (0.858, 0.102, 0.014),
            (0.865, 0.101, 0.013),
            (0.902, 0.099, 0.012),
            (0.926, 0.096, 0.011),
            (0.947, 0.069, 0.009),
            (0.958, 0.044, 0.007),
            (0.963, 0.025, 0.005),
            (38 * INCH, 0.005, 0.002),
        ]:
            # Section angles measured normal to the stopped shaft in 0436,
            # 0437 and 0457. The advancing blade shows the narrow edge in 0436.
            stations = (.09, .16, 0.26, 0.39, 0.56, 0.83)
            pitch = np.radians(np.interp(span, stations, [-30, -31, -27, -23, -20, -13]))
            offset = np.interp(span, stations, [.038, .033, 0.027, 0.024, 0.024, 0.028])
            thick = Y * np.cos(pitch) - s * Z * np.sin(pitch)
            along = Y * np.sin(pitch) + s * Z * np.cos(pitch)
            # Space the samples more tightly around the underside of the heel.
            turn = theta - .45 * np.clip((.18 - span)/.045, 0, 1) * np.cos(theta)
            a, b = np.cos(turn), np.sin(turn)
            # The lower silhouette in 0440 is the return of the heel
            # outside the socket. Taper both ends of that roll into the airfoil.
            bulb = np.interp(span, [.083, .098, .112, .126, .138, .153, .193],
                             [0, .010, .0145, .014, .010, .004, 0])
            toe = np.interp(span, [.083, .112, .138, .172], [0, .0115, .008, 0])
            roll = np.interp(span, [.083, .112, .138, .172], [0, .024, .024, 0])
            lower = np.maximum(-b, 0)
            # The back face turns toward the filler sooner than the
            # advancing face. Leave a broad radius around the bottom.
            relief = np.maximum(-a - .06, 0) * lower**1.5
            # Broaden the aft flank under the tongue while rounding the
            # back of the section away from the nose bowl screw circle.
            heel = np.interp(span, [.083, .112, .137, .172], [0, .006, .005, 0])
            section = (
                s * span * X
                + (offset - heel) * Y
                - s * Z * np.interp(span, [.09, .133, .185, .26], [.014, .017, .010, 0])
                + np.outer(a * height * (1 + 0.29 * b + max(0, .26 - span) * b**2) / 2, thick)
                + np.outer(b * chord / 2, along)
                + np.outer(lower**2, toe * Y - bulb * along)
                + np.outer(a * lower**3, roll * Y)
                + np.outer(relief, s * roll * Z)
                + np.outer(np.maximum(a, 0)**2 * lower, .68 * roll * Y)
            )
            if span < .18:
                y = section[:, 1]
                section[:, 1] = -.010 + .010 * np.logaddexp(0, (y + .010) / .010)
            # Rake through the shoulder in 0437 and 0457. Both heels
            # and both tips stay on their original attachment stations.
            rake = np.interp(span, [.120,.155,.195,.26,.45,.63], [0,.3,.85,1,.85,0])
            section += rake*(.010*Y + s*.010*Z)
            # Draw the concave side into the heel. Preserve the wide
            # outer airfoil and the circular seat behind the backplate.
            draw = np.interp(span, [.13,.20,.28,.345,.445,.55], [0,.68,1,.82,.33,0])
            neck = np.interp(span, [.084,.12,.143,.181,.22], [0,.45,1,.68,0])
            root = np.interp(span, [.084,.11,.126,.153,.19], [0,1,1,.84,0])
            ordinate = s*section[:,2]
            under = np.clip((.008-ordinate)/.073, 0, 1)
            over = np.clip((.022+ordinate)/.066, 0, 1)
            section[:,1] += .012*draw + .012*root
            section[:,2] += s*(.015*neck*under + .004*root*over - .002*draw)
            # Open the advancing edge into the full chord by the end
            # of the heel. The return at the base stays inside the socket.
            weight = np.interp(span, [.126,.172,.238,.38,.51], [0,.23,1,.73,0])
            section[:,1] += weight*(.0175+.002*over)
            shoulder = np.interp(span, [.14,.172,.193,.255], [0,.85,1,0])
            rolloff = np.clip((.023-s*section[:,2])/.065,0,1)
            section[:,2] += s*(weight*(.0004-.0104*rolloff-.008*over)
                                + shoulder*(.0007-.0027*rolloff))
            # Bring the inner wall clear of the bright heel in 0457.
            section[:,1] += .006 * root * np.clip((.035-section[:,1])/.02,0,1)
            if span < .172:
                seat_heel(section, span, s)
            # Opposing views of the same blade separate axial rake
            # from clock angle. Fade the rake in beyond the ferrule.
            rake = np.clip((span-.192)/.395,0,1)
            section += (.022*Y+s*.0046*Z)*rake*rake*(3-2*rake)
            rings.append(section)
        # Fair successive airfoils and the shear across the rolled heel.
        # Keep the socket seat inside the original circular envelope.
        for _ in range(5):
            for j in range(1,8):
                q = rings[j]
                radial = (np.roll(q,1,0)+np.roll(q,-1,0))*.5
                left,right = rings[j-1],rings[j+1]
                f = (q[0,0]-left[0,0])/(right[0,0]-left[0,0])
                spanwise = (1-f)*left+f*right
                q[:,1:] += (.34*(spanwise-q)+.095*(radial-q))[:,1:]
        fitted_sections(rings, s)
        # Both silhouette edges in 0440 turn forward as they approach
        # the spinner. Blend out before the balance mark and key the
        # first three sections to the original socket. Millimetres.
        for row, (rake, sweep, gauge) in zip(rings[3:10], (
            (5.94, 1.17, -1.78), (8.09, 3.22, -2.52),
            (9.26, 4.72, -2.90), (5.72, 4.66, -2.87),
            (-1.37, 4.85, 5.49), (-1.18, -.02, 4.70),
            (-1.21, 1.05, .12),
        ), strict=True):
            row[:, 1] += .001*rake + gauge*(row[:, 1]-.045)/45
            row[:, 2] += s*.001*sweep
        for start, end, finish in [(0, 14, blade), (14, 15, white), (15, 16, blade), (16, 22, white)]:
            # Hermite spans preserve the socket, colour breaks, chord
            # and tip stations. Include the same intermediate airfoils
            # on the advancing and retreating edges.
            loft = []
            for j in range(start,end):
                a,b = rings[j:j+2]
                loft.append(a)
                if not 1 <= j < 14:
                    continue
                length = b[0,0]-a[0,0]
                u,v = rings[j-1],rings[j+2]
                m = (b-u)*length/(b[0,0]-u[0,0])
                n = (v-a)*length/(v[0,0]-a[0,0])
                for t in ((.25,.50,.75) if 6 <= j <= 10 else (.50,)):
                    loft.append(a+(b-a)*t*t*(3-2*t)+t*(1-t)*((1-t)*m-t*n))
            finish.loft([*loft,rings[end]],caps=False)
        blade.cap(rings[0][::-1])
        white.cap(rings[-1])
        from skin_wear import blade_wear
        blade_wear(prop, rings)
        badge(prop, rings, s)


def fitted_sections(rings, side):
    """Apply the common 0436/37, 0440 and 0457 blade solution before lofting.

    Station offsets in mm, rotation about local span in degrees, and
    change in projected chord per 120 mm. Leave the socket unchanged.
    """
    sections = [
        (0.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 0.0, 0.0),
        (-0.003, 0.004, -0.004, 0.003),
        (-0.403, 0.556, -0.551, 0.437),
        (-1.706, 2.27, -2.274, 1.816),
        (-4.223, 5.293, -5.399, 4.356),
        (-7.49, 8.529, -8.968, 7.359),
        (-13.207, 9.783, -12.116, 10.77),
        (-16.001, -0.563, -6.651, 9.111),
        (-6.811, -4.043, -4.327, 10.291),
        (2.611, -1.578, -4.494, 13.324),
        (4.75, -0.496, -3.928, 7.644),
        (4.044, 0.28, -4.444, 0.348),
        (3.763, 0.48, -4.63, -1.646),
        (3.746, 0.491, -4.641, -1.757),
        (3.745, 0.492, -4.641, -1.759),
        (3.745, 0.492, -4.641, -1.759),
        (3.745, 0.492, -4.641, -1.759),
        (3.745, 0.492, -4.641, -1.759),
        (3.745, 0.492, -4.641, -1.759),
        (3.745, 0.492, -4.641, -1.759),
        (3.745, 0.492, -4.641, -1.759),
    ]
    for j, (p, (dy, dz, twist, width)) in enumerate(zip(rings, sections, strict=True)):
        y = p[:,1] - p[:,1].mean()
        z = side*(p[:,2] - p[:,2].mean())
        c, s = np.cos(np.radians(twist)), np.sin(np.radians(twist))
        p[:,1] += .001*dy + (c-1)*y + s*z
        p[:,2] += side*(.001*dz + (c-1+width/120)*z - s*y)
        if 14 <= j <= 16:
            p[:,0] += side*.02679


def badge(prop, rings, side):
    """Plain white lozenge on a black oval at the two balance marks in 0437."""
    # Evaluate on the same ruled strips as the blade. Its front is curved
    # enough for a tangent disc to float at both ends.
    def on_blade(x, z, height):
        row = [np.array(ring)[np.r_[-4:5]] for ring in rings[9:12]]
        strip = np.stack([np.array([np.interp(z, side*r[:, 2], a) for a in r.T]) for r in row])
        return np.array([np.interp(x, side*strip[:, 0], a) for a in strip.T]) + height * Y

    a, b = circle(36)
    rim = np.array([on_blade(0.46484 + .045*x, .00679+.030*z, .0007) for x, z in zip(a, b)])
    plate = prop("BladeInk", "BladeMedallions")
    center = on_blade(.46484, .00679, .0007)
    for scale in (.52, .973, 1.0):
        inner = center + (rim - center) * scale
        inner = np.array([on_blade(side*p[0], side*p[2], .0007) for p in inner])
        if scale == .52:
            plate.cap(inner[::-1])
        elif scale == 1:
            grid(prop("DullAlloy", "BladeKeyline"), [previous, inner], False, True)
        else:
            grid(plate, [previous, inner], False, True)
        previous = inner
    corners = [(.43284, .00679), (.46484, .01379), (.49684, .00679), (.46484, -.00021)]
    prop("PropTipWhite", "BladeDiamonds").cap(np.array([on_blade(x, z, .0012) for x, z in corners]))
