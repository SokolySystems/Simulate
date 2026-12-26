"""Section 6 baggage stations. All dimensions are in cabin axes, in metres."""

import numpy as np
from cabin_stations import BAGGAGE_FLOOR, FLOOR, INCH, station, to_survey
from surfaces import X, Y, Z

REAR = station(108)
END = station(142)
FRONT = station(90) - .010
BOTTOM = BAGGAGE_FLOOR
LEDGE = FLOOR + .700
HALF = 14 * INCH
AFT = 10.75 * INCH
RISE = 10.25 * INCH


def side_width(z):
    """Turn from the 28-inch floor to the 33½-inch lower window line."""
    return np.interp(z, [BOTTOM, .065], [HALF, .42545])


def jamb(part, rim):
    """Turn the metal opening onto the port lining without a wall across the hatch."""
    throat = rim + .004 * X
    # The inboard edge of the lower reveal rolls up onto the raised carpet.
    # The thin hatch flange itself stays on the outer skin.
    inside = throat.copy()
    inside[:, 0] = np.maximum(-side_width(inside[:, 2]), throat[:, 0] + .012)
    inside[:, 2] = np.interp(inside[:, 2], [rim[:,2].min(), 0.], [BOTTOM+.012, 0.]) + np.maximum(inside[:,2], 0.)
    inset = inside - .005 * X
    inset[:, 1:] += .014 * (inside[:, 1:] - inside[:, 1:].mean(0))
    part("Carpet", "Jamb").loft([inset, inside, throat, throat + .035 * (inset - inside) - .001 * X], closed=True)
    part("WindowTaupe", "Binding").sweep(inside, .003, X, 8, closed=True)
    # Turn the upper binding under the lip of the jamb. The return
    # covers the seam above the hatch lining without moving the flange.
    head = inside[inside[:,2] > rim[:,2].max()-.004]
    part("Carpet", "Jamb").loft([
        [p+.001*Z, p-.006*X, p-.006*X-.012*Z, p-.010*Z] for p in head])
    edge = inside.copy()
    # Follow the four straight runs out to the edges of the well. Leave
    # the clear opening full size even on the sloping bottom return.
    y, z = edge[:, 1:].T
    cy = .5 * (y.min() + y.max())
    cz = .5 * (z.min() + z.max())
    u = (y - cy) / (.5 * np.ptp(y))
    v = (z - cz) / (.5 * np.ptp(z))
    r = np.maximum(abs(u), abs(v))
    y[:] = .5 * (REAR + FRONT + (FRONT - REAR) * u / r)
    z[:] = .5 * (BOTTOM + LEDGE + (LEDGE - BOTTOM) * v / r)
    edge[:, 0] = -side_width(edge[:, 2])
    # A second bend directly above the top edge of the hatch carries
    # the trim out to the clear width before the lower window line.
    inset, inside = to_survey([inset, inside])
    turn = .62*inside + .38*edge
    upper = (edge[:, 2] > .26) & (inside[:, 2] > .12)
    turn[upper, 0] = -side_width(turn[upper, 2])
    part("Carpet", "PortWall").loft(
        [inset, turn - .005 * X, edge - .005 * X, edge, turn, inside], closed=True)


def aft_box(part):
    """The low extension is accessible through the foot of the FS108 partition."""
    top = BOTTOM + RISE
    wall = part("Carpet", "Partition")
    wall.loft([[ (x, y, z) for x, z in ((-side_width(top), top),
                (side_width(top), top), (side_width(.065), .065),
                (side_width(LEDGE), LEDGE), (-side_width(LEDGE), LEDGE), (-side_width(.065), .065))]
               for y in (REAR, REAR - .010)])
    box = part("Carpet", "Extension")
    for side in (-1, 1):
        wall.loft([[(side*x, y, z) for x, z in ((AFT, BOTTOM), (HALF, BOTTOM),
                    (side_width(top), top+.001), (AFT, top+.001))[::side]] for y in (REAR, REAR - .010)])
        box.loft([[(side * (AFT + .003) + dx, y, BOTTOM + dz + offset) for dx, dz in
                   ((-.003, 0.), (.003, 0.), (.003, RISE), (-.003, RISE))]
                  for y, offset in ((REAR, 0.), (END, .118))])
    # The vertical cheeks follow the same ramp as the floor and roof.
    # Rise gently with the cone, with the end section at the published
    # clear height. The shallow floor is continuous across the partition.
    for z in (BOTTOM - .003, top + .003):
        box.brow([[(x, y, z + dz + offset) for x, dz in
                   ((-AFT-.001, -.003), (AFT+.001, -.003),
                    (AFT+.001, .003), (-AFT-.001, .003))]
                  for y, offset in ((REAR, 0.), (END, .118))], hard_sides=True)
    box.box((0, END - .0025, BOTTOM + .118 + RISE / 2),
            (2 * AFT + .012, .006, RISE))


def rings(part):
    """Six eyes. Assumed 30 mm outside diameter and 4 mm wire, no close survey."""
    eyes = part("FramePaint", "TieDownEyes")
    t = np.arange(12) * np.pi / 6
    for side in (-1, 1):
        for y, height in ((FRONT-.015, BOTTOM), (station(107), BOTTOM), (station(107), LEDGE-.015)):
            center = np.array([side * .303, y, height])
            sign = 1 if height < 0 else -1
            eyes.box(center + sign * .002 * Z, (.038, .018, .004), .003, 1)
            path = center + .013 * np.outer(np.cos(t), X)
            path += sign * np.outer(.015 + .013 * np.sin(t), Z)
            eyes.sweep(path, .002, Y, 5, closed=True)


def facing_panel(hatch, rim):
    """Press the inner cover into the rounded hatch rebate, including the tapered foot."""
    facing = hatch("CardVinyl", "Facing")
    # Use sections parallel to the sloping lower edge at the foot.
    # Gradually level them toward the top, so the ribs stay horizontal.
    y, z = rim[:, 1:].T
    h = z + .065*(y-y.mean()) * np.clip(-z/.25, 0., 1.)
    loops = []
    ribs = []
    for level in (h.min()+.005, h.min()+.011, h.min()+.022, h.min()+.039,
                  -.216, -.175, -.08, .034, .095, .207, .224, .236, .244, h.max()-.005):
        i = np.flatnonzero((h > level) != (np.roll(h, -1) > level))
        j = (i+1) % len(rim)
        t = (level-h[i]) / (h[j]-h[i])
        ends = rim[i]+t[:, None]*(rim[j]-rim[i])
        rear, front = ends[np.argsort(ends[:, 1])]
        # A turned lip on each end lands on the metal inner pressing.
        edge = min(level-h.min(), h.max()-level)
        rise = np.clip((edge-.005)/.01, 0., 1.)*.004
        length = front[1]-rear[1]
        # The metal return lies 11 mm outside the flange line and
        # sweeps in rapidly under the lower corners. Keep a bond line.
        foot = np.clip((-.195-level)/.060, 0., 1.)
        backing = -.010 + .0046*foot
        crown = np.clip((level-.10)/.11, 0., 1.)
        bow = .003*crown + .002*foot

        def land(u, lift):
            return rear + (front-rear)*(u/length) + lift*X
        loops.append([land(u, lift) for u, lift in (
            (.005, backing), (.5*length, backing+bow), (length-.005, backing),
            (length-.005, .001),
            (length-.010, .003+rise), (length-.025, .005+rise),
            (.025, .005+rise), (.010, .003+rise), (.005, .001))])
        if level in (.034, .095):
            ribs.append((loops[-1][6], loops[-1][5]))
    facing.loft(loops[::-1])
    door_fittings(hatch, loops)
    # Two broad ribs over the flat central field, visible in 0465.
    for rear, front in ribs:
        spans = []
        for u, half in ((.07,.003),(.11,.009),(.89,.009),(.93,.003)):
            p = rear + u*(front-rear)
            spans.append([p + dx*X + dz*half*Z for dx,dz in
                          ((-.002,-1),(.003,-1),(.006,-.7),(.006,.7),(.003,1),(-.002,1))])
        facing.loft(np.array(spans)[:,::-1])


def stowed_chain(hatch, head):
    """Closed-door check chain, IPC 52-30-00 Fig. 1 item 13, S1194-1-17."""
    # The illustrated chain is folded here, wholly on the inside of
    # the leaf. This represents its stowage only, not a moving tether.
    chain = hatch("Brushed", "CheckChain")
    origin = head + .012*X - .010*Y - .008*Z
    # A free bight with two vertical runs against the hinge cover.
    radius = .016
    for offset in (0., 2*radius):
        p = origin - offset*Y
        chain.revolve(p, X, [(-.015,.006),(-.002,.006),(.001,.004)], 8, seated=True)
    theta = np.arange(10)*np.pi/5
    for i in range(19):
        s = (i-9)*.0105
        a = np.clip(s/radius, -np.pi/2, np.pi/2)
        axis = -np.cos(a)*Y + np.sin(a)*Z
        bend = radius*(np.sin(a)*Y + np.cos(a)*Z)
        centre = origin - radius*Y - .073*Z - bend + (s-radius*a)*axis
        across = X if i%2 else bend/radius
        link = centre + .0069*np.outer(np.cos(theta),axis) + .0032*np.outer(np.sin(theta),across)
        chain.sweep(link, .00084, np.cross(axis,across), 5, closed=True)


def door_fittings(hatch, loops):
    """Eight cover clips, hinge cover and lock backing, IPC 25-10 and 52."""
    clips = hatch("DoorTrim", "CoverClips")
    for i in (3, 5, 8, 10):
        for p in (loops[i][5], loops[i][6]):
            clips.revolve(p, X, [(-.002,.0044),(.0017,.0035)], 5, seated=True)
    # The cover follows the forward edge, on the leaf side of the hinge.
    hinge = hatch("CardVinyl", "HingeShroud")
    runs = []
    for row in loops[3:11]:
        p = row[5]
        runs.append([p+a*X+b*Y for a,b in
                     ((-.004,0.),(.002,0.),(.007,.004),(.007,.014),(.003,.018),(-.006,.018))])
    hinge.loft(runs)
    stowed_chain(hatch, loops[9][5])
    # The key centre is at Y -1546, Z -78. The moving tongue and fixed
    # strike are on the exterior assembly. Only the inner shield moves here.
    p = loops[6][6] + .060*(loops[6][5]-loops[6][6])
    shield = hatch("FramePaint", "LatchShield")
    shield.box(p+.001*X, (.044,.007,.040), .005, 1, axes=(Y,X,-Z), seated=True)
    shield.revolve(p, X, [(.004,.011),(.010,.009)], 8, seated=True)
    for dy in (-.016,.016):
        q = p+.004*X+dy*Y
        hatch("Brushed", "ShieldScrews").revolve(q, X, [(0.,.0026),(.002,.002)], 5, seated=True)


def build(assembly, rim):
    """Lined baggage space behind the bench, with a shelf under the rear glazing."""
    part = assembly.group("Cabin/Baggage")
    jamb(part, rim)
    facing_panel(assembly.group("Airframe/Doors/Baggage/Cabin"), rim)
    carpet = part("Carpet")
    mid = (REAR + FRONT) / 2
    # The carpet wraps over a thin pan. Relieve the underside near FS108
    # without narrowing the published flat width at the walking surface.
    carpet.brow([[(x,y,BOTTOM+z) for x,z in ((-HALF-.002,0.), (HALF+.002,0.),
                  (HALF-.008,-depth), (-HALF+.008,-depth))]
                 for y,depth in ((REAR,.003), (mid,.006), (FRONT,.006))], hard_sides=True)
    wall = [(side_width(z) + dx, z) for dx, z in
            ((0., BOTTOM), (.004, BOTTOM), (.007, .065),
             (.007, LEDGE), (0., LEDGE), (0., .065))]
    carpet.brow([[(x, y, z) for x, z in wall[1:] + wall[:1]] for y in (FRONT, REAR)], hard_sides=True)
    # Carry the bulkhead carpet all the way to the flared hatch jamb.
    # The floor is narrower than the shelf by 2 3/4 inches per side.
    carpet.loft([[(x, y, z) for x, z in (
        (-HALF-.002, BOTTOM), (-.427, .065), (-.427, LEDGE),
        (.427, LEDGE), (.427, .065), (HALF+.002, BOTTOM))]
        for y in (FRONT-.0005, FRONT+.0075)])
    # Terminate in a thin tongue under the forward lip of the parcel
    # deck at Y -1365. No second top face under the rear window.
    liner = part("Liner")
    rows = []
    for y, half, h in ((FRONT, .42545, .300), (-1.295, .42545, .300),
                       (-1.36, .414, .298), (-1.365, .413, .298),
                       (-1.367, .413, .291), (-1.373, .413, .290),
                       (REAR, .42545, .290)):
        rows.append([(u, y, z) for u, z in (
            (-half, h-.004), (.004-half, h), (half-.004, h), (half, h-.004),
            (half, .285), (-half, .285))])
    liner.loft(rows[::-1])
    # The rear lip holds the cargo eyes at the partition.
    liner.box((0, REAR + .009, LEDGE - .004), (2 * HALF, .018, .012), .004)
    aft_box(part)
    rings(part)
    restraints(part)
    cargo_net(part)


def restraints(part):
    """Secure the empty hold with the perimeter tapes on the six net eyes."""
    tapes = part("Webbing","CargoTapes")
    block = part("AnodizedBlack","BeltSockets")
    # Empty stowage. Keep the low tunnel accessible. The two returns
    # climb the bulkhead either side of the opening, IPC 25-20-20.
    for side in (-1, 1):
        x = side*.303
        path = [(x, FRONT-.015, BOTTOM+.018), (x, FRONT-.034, BOTTOM+.008),
                (x, FRONT-.091, BOTTOM+.002), (x, station(107)+.042, BOTTOM+.002),
                (x, station(107), BOTTOM+.018), (x, station(107), BOTTOM+.056),
                (x, station(107)+.013, .045), (x, station(107), LEDGE-.031)]
        tapes.sweep(path, .001, X, section=[(-10,-1),(10,-1),(10,1),(-10,1)])
        # The upper belt turns through a lined slot on the forward shelf lip.
        p = np.array([side*.338, FRONT-.013, .302])
        block.box(p,(.069,.029,.007),.003,1)
        tapes.sweep([p, p+.014*Y+.003*Z, p+.024*Y+.006*Z,
                     side*.338*X-1.155*Y+(FLOOR+.536+.174)*Z],
                    .001,X,section=[(-19,-1),(19,-1),(19,1),(-19,1)])
        for dx in (-.028,.028):
            q = p+dx*X
            part("Brushed","Fasteners").bar(q,q+.004*Z,.0032,8)
    for y in (FRONT-.091,station(107)+.042):
        tapes.sweep([(-.303,y,BOTTOM+.004),(.303,y,BOTTOM+.004)],
                    .001,Y,section=[(-8,-1),(8,-1),(8,1),(-8,1)])


def cargo_net(part):
    """Lay the unloaded diamond net between the tapes of IPC 25-20-20."""
    front, rear = FRONT-.091, station(107)+.042
    length = front-rear
    mesh = part("Webbing", "BaggageNet")
    # Clip both cord families to the same rectangle, weave one over
    # the other and bury their ends in the four perimeter bindings.
    for sign in (-1, 1):
        for a in np.arange(-.303-length+.023, .303, .047):
            lo, hi = max(0., -.303-a), min(length, .303-a)
            if hi-lo < .010:
                continue
            path = [(sign*(a+t), rear+t, BOTTOM+.003+sign*.00065) for t in (lo, hi)]
            # The ends disappear into the bindings. Use a shared rim
            # on the cords so the hidden ends need no extra vertices.
            transverse = .00095*np.array([1., -sign, 0.])
            corners = np.array([transverse, -.00135*Z, -transverse, .00135*Z])
            mesh.add(np.array(path)[:, None, :] + corners, [
                (0,1,5),(0,5,4),(1,2,6),(1,6,5),(2,3,7),(2,7,6),(3,0,4),(3,4,7),
                (0,2,1),(0,3,2),(4,5,6),(4,6,7)])
    for x in (-.10, .10):
        mesh.box((x, (rear+front)/2, BOTTOM+.005), (.014, .0016, length), axes=(X,Z,-Y), seated=True)
