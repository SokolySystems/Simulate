"""Cabin furniture, aperture reveals, upholstery and the interior side of each door."""

import json
from pathlib import Path

from seat_trim import seat_pair
import baggage
import canopy
import footwell
import headliner
import numpy as np
from surfaces import X, Y, Z, catmull_rom, retaining_screw, rounded, unit


def door(assembly, side):
    """Keep the complete movable trim below the exterior hinge root."""
    name = "Left" if side < 0 else "Right"
    return assembly.group(f"Airframe/Doors/{name}/Cabin")


def glazing(assembly, openings):
    """The inner seals follow the surveyed glass edges, in outward winding."""
    canopy.windscreen(assembly.group("Cabin/WindowReveals/Windscreen"), openings)


def door_rails(part, leaf, side):
    """Join the lower door moulding and the fixed shelf at the A post."""
    # The sill on the leaf stops at each jamb. Leave the forward shelf
    # and upper screw strip on the fuselage when the door swings out.
    lower = catmull_rom([
        (-.539, .115), (-.478, .121), (-.412, .142), (-.162, .159),
        (.105, .173), (.25, .181), (.310, .177),
    ], samples_per_seg=4)

    def ledge(y, z):
        return [
            (side * x, y, h)
            for x, h in [
                (0.520, z - 0.096),
                (0.471, z - 0.096),
                (0.471, z - 0.03),
                (0.469, z - 0.015),
                (0.474, z - 0.005),
                (0.486, z),
                (0.506, z + 0.001),
                (0.522, z),
            ]
        ]

    canopy.section(leaf("DoorTrim", "WindowLedge"), [ledge(*sample) for sample in lower])
    # Narrow front reveal follows the line behind the outlet. The
    # lower return used to run across the metal face of the valve.
    front = catmull_rom([(.310, .177), (.340, .172), (.402, .150),
                         (.481, .146), (.560, .157), (.605, .163)], samples_per_seg=3)
    shelf = []
    for y, z in front:
        section = [(.481, -.027), (.481, -.008), (.484, -.003), (.492, -.0005),
                   (.511, .001), (.526, -.002), (.526, -.026), (.512, -.028)]
        shelf.append([(side * x, y, z + h) for x, h in section])
    canopy.section(part("DoorTrim", "ForwardLedge"), shelf)
    part("Brushed", "SillBead").sweep([(side * .503, y, z) for y, z in front], .0019, Z, 10)
    retaining_screw(part, [side * .482, .556, .133], -side * X, .0038)


def card(part, side, stations, moving):
    """Separate vinyl returns along the hinge line and along the fixed sill."""
    loops = []
    # The diagonal creases continue forward all the way under the dashboard.
    for y in stations:
        top = np.interp(y, [-.59, -.47, -.162, .31, .58, .832], [.064, .045, .069, .127, .128, .088])
        # End behind the carpet upstand. Below this line the fuselage
        # turns under the floor more sharply than the edge of the trim.
        bottom = np.interp(y, [.49, .60, .70, .85], [-.541, -.541, -.524, -.539])
        if moving:
            bottom = -.392 + .022 * np.clip((-y - .487) / .052, 0., 1.)**2
        z = np.r_[np.linspace(bottom, -.30, 4, endpoint=False), np.linspace(-.30, top, 28)]
        slope = -.020 + .063 * y
        forward = np.clip((y - .302) / .045, 0, 1)
        x = .482 - .013 * forward
        # The forward kick panel is a separate moulding, fastened to the
        # jamb below the outlet. Leave space for the return on its face.
        recess = np.interp(y, [.265, .30, .465, .605], [0, 1, 1, 0])
        x += .030 * recess
        x -= .009 * np.exp(-((z - slope) / .019)**2)
        x -= .012 * np.exp(-((z - slope + .196) / .020)**2)
        x -= .008 * forward * np.exp(-((z + .146 - .47 * (y - .28)) / .028)**2)
        x -= .009 * forward * np.exp(-((z + .157 + .24 * (y - .30)) / .011)**2)
        x -= .007 * np.exp(-((z + .34) / .046)**2)
        # Pulled-in latch well and the parting line of the forward trim.
        x += .015 * np.exp(-((y - .157) / .083)**4 - ((z + .094) / .031)**4)
        x += .004 * np.exp(-((y - .310) / .009)**2)
        # Flare into the panel return. A flat continuation occludes the
        # two outboard breakers in the oblique 0394 view.
        clearance = np.interp(y, [.33, .49, .612, .664], [0, 1, 1, 0])
        clearance *= np.clip((z + .186) / .057, 0, 1)
        x += clearance * (.503 - x)
        outer_x = footwell.sill(y, z)
        x = np.minimum(x - (.506 - outer_x), outer_x - .003)
        if side > 0 and not moving:
            # Recess for the rolled end of the panel. The kick moulding
            # returns to the wider cabin section above the footwell.
            flare = np.interp(y, [.47, .571, .64, .69], [0., 1., 1., 0.])
            flare *= np.clip((z + .191) / .067, 0, 1)
            outer_x += flare * .026
            x += flare * .025
        # Leave a continuous rebate for the curved kick plate. Its
        # stations are coarser than the moulding at the turn of the sill.
        rebate = np.clip((y - .275) / .033, 0, 1) * np.clip((-.249 - z) / .032, 0, 1)
        x += rebate * np.maximum(0, outer_x - .011 - x)
        # The side walls stop at the specified cabin clear width. The
        # inboard trim masks the mounting flanges of the instrument sheet.
        x = np.minimum(x, .50165)
        inner = np.column_stack([side * x, np.full_like(z, y), z])
        outer = inner[::-1].copy()
        outer[:, 0] = side * outer_x[::-1]
        loops.append(np.vstack([inner, outer])[::side])
    part("DoorTrim", "DoorCards" if moving else "KickWall").brow(loops, hard_sides=True)


def moulding(part, side):
    """Pull recess, swinging latch and pressed arm shelf on the moving leaf."""
    card(part, side, np.linspace(-.539, .309, 26), True)
    axes = (Y, -X, Z)
    part("WindowTaupe").box((side * .489, .154, -.092), (.128, .008, .034), .014, 5, axes, .002)
    part("HardRubber").box((side * .483, .152, -.090), (.114, .005, .024), .010, 5, axes, .002)
    part("BluedSteel").bar((side * .489, .195, -.091), (side * .431, .195, -.091), .007, 16)
    part("Yoke", "Latch").box((side * .433, .169, -.089), (.066, .014, .016), .006, 4, axes, .004)
    # Sculpted shelf wraps around the base of the pull.
    loops = []
    for y, depth, height in ((-.530, .015, .020), (-.492, .036, .035), (-.389, .053, .048),
                              (-.035, .064, .055), (.154, .067, .060), (.218, .054, .053),
                              (.264, .022, .034), (.281, .012, .015)):
        u, v = rounded(depth, height, .014, 5).T
        loops.append([side * (.495 - depth / 2), y, -.147 + .040 * y] +
                     np.outer(u, X) - np.outer(v, Z))
    part("DoorTrim", "Armrest").loft(loops)
    for y in (-.445, -.215, .089, .284):
        retaining_screw(part, [side * .476, y, -.020 + .063 * y], -side * X, .0028)


def forward_trim(part, side):
    """0393, 0398. A shallow tapered ledge with two studs and a curved lower return."""
    loops = []
    for y, top, bottom, depth in ((.285, -.032, -.133, .021), (.293, -.030, -.139, .033),
                                  (.310, -.027, -.134, .040), (.352, -.022, -.116, .041),
                                  (.406, -.008, -.088, .031), (.453, .004, -.051, .019),
                                  (.492, .007, -.018, .011), (.516, .010, -.004, .006)):
        sx, sz = rounded(depth, top - bottom, min(.005, depth * .46), 3).T
        # Pull the lower corner back into the wall.
        roll = .24 * np.maximum(-sz, 0.) * (.5 - sx / depth)
        loops.append(np.column_stack([side * (.499 - depth / 2 + sx + roll),
                                      np.full_like(sx, y), (top + bottom) / 2 + sz]))
    canopy.section(part("DoorTrim", "KickPanel"), loops)
    for x, y, z in ((.4758, .353, -.022), (.4712, .329, -.025)):
        retaining_screw(part, [side * x, y, z], Z, .005)
    for x, y, z in ((.500, .448, .0026), (.476, .308, -.151), (.478, .301, -.013)):
        retaining_screw(part, [side * x, y, z], -side * X, .0036)
    # Narrow return against the lower seal at the front edge of the door.
    path = [(side * .480, .290, .124), (side * .483, .288, -.012),
            (side * .484, .296, -.149), (side * .477, .304, -.349),
            (side * .457, .323, -.533)]
    part("WindowTaupe").sweep(path, 1., X, section=rounded(.013, .013, .004, 3))
    part("Retainer").sweep(np.array(path) - .009 * Y, .003, X, 7)


def inlay(mesh, side, edge):
    """Dark cells in the woven insert. Each course is offset from the last."""
    rng = np.random.default_rng(400)
    for i in range(34):
        for j in range(13):
            y = -.968 + .0089 * i + .003 * (j % 2) + rng.uniform(-.0013, .0013)
            lo, hi = edge(y)
            z = lo + .007 + j * .0082 + rng.uniform(-.0016, .0016)
            if z > hi - .008:
                continue
            theta = rng.uniform(-.53, .37) + np.arange(5) * (2 * np.pi / 5)
            r = rng.uniform(.0029, .0048, len(theta))
            cell = np.column_stack([np.full(5, side * .4376),
                                    y + r * np.cos(theta), z + r * np.sin(theta)])
            mesh.loft([cell - .00035 * X, cell + .00035 * X])


def quarter_panel(part, side):
    """Rear moulding with a swept woven insert above a shallow shelf (0400)."""
    axes = (Y, -X, Z)
    # The aft end of the side trim rolls in over the rear wheel arch.
    rows = []
    for y, x, low in ((-1.334, .414, -.466), (-1.28, .431, -.477),
                      (-1.171, .444, -.483), (-1.019, .453, -.524),
                      (-.907, .458, -.532), (-.728, .458, -.543), (-.613, .458, -.541)):
        rows.append([(side * u, y, v) for u, v in
                     ((x + .014, low), (x - .022, low), (x - .014, low + .059),
                      (x - .014, .096), (x - .010, .106), (x + .014, .106))])
    part("Liner").loft(np.array(rows)[:, ::side])
    # The lower moulding sweeps down over the wheel of the seat belt.
    lip = []
    for y in np.linspace(-1.081, -.618, 25):
        u, v = rounded(.017, .013, .005, 3).T
        z = -.146 - .232 * ((y + .61) / .46)**2
        lip.append([side * .443, y, z] + np.outer(u, X) - np.outer(v, Z))
    part("Liner", "PocketFold").loft(lip)

    def edge(y):
        t = (y + .976) / .311
        floor = -.067 + .022 * t
        return floor, floor + .010 + .102 * np.sin(1.39 * t) * min(1., max(0., (-.645 - y) / .029))

    loops = []
    for y in np.linspace(-.976, -.645, 28):
        lo, hi = edge(y)
        u, v = rounded(.010, hi - lo, .004, 3).T
        loops.append([side * .443, y, (lo + hi) / 2] + np.outer(u, X) - np.outer(v, Z))
    part("Textile", "QuarterInsert").loft(loops)
    inlay(part("InlayYarn", "Weave"), side, edge)
    shelf = []
    for y in np.linspace(-.995, -.649, 15):
        u, v = rounded(.055, .031, .010, 5).T
        shelf.append([side * .434, y, edge(y)[0] - .016] + np.outer(u, X) - np.outer(v, Z))
    part("Liner", "ArmShelf").loft(shelf)
    for y in (-.713, -.747):
        p = np.array([side * .433, y, edge(y)[0] - .0005])
        part("Alloy").revolve(p, Z, [(-.004, .010), (.003, .010), (.005, .008)], 20)
        part("Brushed").bar(p + .005 * Z, p + .0056 * Z, .006, 16)


def side_walls(part, leaf, side):
    axes = (Y, -X, Z)
    moulding(leaf, side)
    card(part, side, np.r_[.310, .321, np.linspace(.35, .972, 19)], False)
    forward_trim(part, side)
    retaining_screw(part, [side * .495, .568, .0158], -side * X, .0028)
    quarter_panel(part, side)
    # Lower base of the B pillar below the window line.
    part("DoorTrim").box(
        (side * .49225, -.589602, -.150), (.075, .032, .512), 0.028, 4, axes, 0.007
    )
    door_rails(part, leaf, side)
    # Hinged-window latch base, rotary chrome handle and safety catch.
    leaf("AnodizedBlack").revolve(
        (side * 0.508, -0.379, 0.138),
        -side * X,
        [(0, 0.0185), (0.014, 0.0175), (0.024, 0.0135), (0.026, 0.010)],
        20,
    )
    leaf("Chrome").bar((side * 0.484, -0.379, 0.138), (side * 0.482, -0.318, 0.143), 0.005, 12)
    leaf("Yoke").box((side * 0.481, -0.314, 0.144), (0.024, 0.011, 0.012), 0.004, 3, axes, 0.002)


def interior(assembly):
    part = assembly.group("Cabin/Lining")
    footwell.build(assembly, part)
    for side in (-1, 1):
        leaf = door(assembly, side)
        side_walls(part, leaf, side)
        footwell.pocket(part, leaf, side)


def build(assembly, pilot_advance=0., deployed=False):
    path = Path(__file__).resolve().parents[1] / "design/station_openings.json"
    # Published station loops are in metres. Reconstruct the first glass
    # course from the same sill and jamb as the two halves of the skin.
    from skin_screen import wrap
    rims = json.loads(path.read_text())
    openings = {k: np.asarray(v) for k, v in rims.items() if isinstance(v, list)}
    sill = openings["sill"]
    tangent = []
    for side, hand in ((-1, "Left"), (1, "Right")):
        mirror = np.array([side, 1, 1])
        half = sill[len(sill)//2::side] * mirror
        tangent.append(wrap(half, openings["post"+hand]*mirror)[1]*mirror)
    openings["sillTangent"] = np.vstack((tangent[0][:0:-1], tangent[1]))
    glazing(assembly, openings)
    baggage.build(assembly, openings["flangeBaggage"])
    interior(assembly)
    from cabin_fit import door_returns
    door_returns(assembly, openings)
    seat_pair(assembly, True, pilot_advance)
    seat_pair(assembly, False)
    from cabin_stations import locate_furniture
    import windscreen_trim
    locate_furniture(assembly)
    windscreen_trim.build(assembly, openings, deployed)
    headliner.build(assembly)
    import cabin_frame
    cabin_frame.build(assembly, openings)
