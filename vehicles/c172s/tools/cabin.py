"""Cabin furniture, aperture reveals, upholstery and the interior side of each door."""

from collections import Counter

from seat_trim import seat_pair
import canopy
import footwell
import headliner
import numpy as np
from pxr import UsdGeom
from surfaces import Mesh, X, Y, Z, catmull_rom, retaining_screw, rounded, unit


def glazing(assembly, base):
    """Trace seals from actual aperture edges rather than an unrelated window outline."""
    glass_path = "/C172/Airframe/CabinGlass"
    glass = UsdGeom.Mesh(base.GetPrimAtPath(glass_path))
    vertices, ids = np.unique(np.array(glass.GetPointsAttr().Get()), axis=0, return_inverse=True)
    original = ids[np.array(glass.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)]
    # The generic cabin contains coincident inward and outward triangles.
    # Use a single double-sided sheet so rain and transmission apply once.
    faces = np.unique(np.sort(original, axis=1), axis=0)
    surface = Mesh()
    edges = Counter(tuple(sorted((i, j))) for face in faces for i, j in zip(face, np.roll(face, 1)))
    rim = [pair for pair, n in edges.items() if n == 1]
    cabin = assembly.group("Cabin/WindowReveals")
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
    while rim:
        loop = list(rim.pop())
        while loop[-1] != loop[0]:
            e = next(e for e in rim if loop[-1] in e)
            loop.append(e[1] if loop[-1] == e[0] else e[0])
            rim.remove(e)
        path = vertices[loop[:-1]]
        # The front wraparound pane meets the curved windshield header.
        if path[:, 1].max() > 0.8:
            canopy.windscreen(assembly, surface, path)
            continue
        inset_window(surface, outer, cabin, path)
    mesh = UsdGeom.Mesh.Define(assembly.stage, glass_path)
    surface.write(mesh)
    mesh.CreateDoubleSidedAttr(True)


def inset_window(glass, outer, cabin, rim):
    """Rounded inset opening with a continuous molded internal return."""
    normal = unit(np.cross(rim, np.roll(rim, -1, axis=0)).sum(0))
    if normal @ (rim.mean(0) - [0, -0.25, 0.22]) < 0:
        rim = rim[::-1]
        normal = -normal
    path = []
    for a, b, c in zip(np.roll(rim, 1, axis=0), rim, np.roll(rim, -1, axis=0)):
        d1, d2 = a - b, c - b
        start = b + d1 * min(0.43, 0.044 / np.linalg.norm(d1))
        end = b + d2 * min(0.43, 0.044 / np.linalg.norm(d2))
        # Straight or nearly straight sections need no extra samples.
        bend = np.dot(unit(d1), unit(d2))
        if bend < -0.97:
            path.append(b)
            continue
        samples = 8 if bend > -0.60 else 4
        for t in np.linspace(0, 1, samples):
            path.append((1 - t) ** 2 * start + 2 * t * (1 - t) * b + t * t * end)
    path = np.asarray(path)
    ids = np.arange(len(path))
    faces = np.stack((ids, np.roll(ids, -1), np.full_like(ids, len(path))), 1)
    glass.add(np.vstack((path, path.mean(0))), faces)
    tangent = unit(np.roll(path, -1, axis=0) - np.roll(path, 1, axis=0))
    inward = unit(np.cross(normal, tangent))
    normals = np.broadcast_to(normal, path.shape)

    def band(mesh, profile):
        canopy.surround(mesh, path, inward, normals, profile, closed=True)

    band(outer("WhitePaint"), [(-0.012, -0.005), (0.001, -0.005), (0.001, 0.002), (-0.011, 0.001)])
    band(
        outer("DoorSeal"),
        [(-0.004, -0.006), (0.006, -0.005), (0.007, 0.001), (0.004, 0.004), (-0.004, 0.003)],
    )
    band(
        cabin("WindowTaupe"),
        [
            (-0.013, -0.039),
            (-0.002, -0.039),
            (0.004, -0.035),
            (0.006, -0.025),
            (0.006, -0.008),
            (-0.012, -0.008),
        ],
    )
    # The three beads of the interior glazing rubber turn together round
    # the door corners. Leave the exterior bead and glass edge on the rim.
    if path[:, 1].max() > 0.:
        profile = []
        for offset in (-.009, .001, .011):
            for t in np.linspace(0., np.pi, 6, endpoint=False):
                profile.append((offset - .005 * np.cos(t), -.072 - .0048 * np.sin(t)))
        # The ledge reaches X 469 mm. Run the beads inboard of the
        # ledge and the folding latch, then return through the trim.
        profile.extend([(.016, -.072), (.006, -.031), (-.014, -.031)])
        band(cabin("GlazingRubber", "WindowRubber"), profile)
    band(
        cabin("DoorSeal"),
        [(0, -0.012), (0.008, -0.014), (0.009, -0.004), (0.006, -0.003), (0, -0.003)],
    )


def door_rails(part, side):
    """Fit the upper and lower door mouldings between the two pillars."""
    # The top roll blends into the liner above the slanted window.
    upper = catmull_rom(
        [
            (-0.654, 0.442, 0.526),
            (-0.577, 0.45, 0.565),
            (-0.510, 0.472, 0.580),
            (0.045, 0.524, 0.667),
            (0.115, 0.528, 0.677),
            (0.207, 0.488, 0.665),
            (0.271, 0.482, 0.648),
        ],
        samples_per_seg=4,
    )

    # The trim screws and the vent lip have different depths in 0399
    # and 0405. Taper the retaining strip inwards at the front post.
    marks = [(-.5725, .4859, .4949), (-.346, .4884, .5068),
             (-.0713, .449, .5068), (.094, .4227, .4988)]
    stations, lateral, heights = np.transpose(marks)
    strip, shoulder = [], []
    for y, low, high in upper:
        centre = np.interp(y, stations, heights)
        width = np.interp(y, stations, lateral) + .0023
        blend = np.interp(y, [-.654, -.5725, .094, .191], [0, 1, 1, 0])
        z = (1 - blend) * (low + .013) + blend * centre
        x = (1 - blend) * .477 + blend * width
        profile = [(.525, z - .008), (x + .005, z - .010), (x, z - .007),
                   (x, z + .009), (x + .006, z + .011), (.525, z + .011)]
        strip.append([(side * u, y, h) for u, h in profile])
        # Sweep around the side outlet, leaving the face of the black
        # nozzle clear of the dome. Turn inwards above it at the roof.
        bell = np.exp(-((y + .506) / .088)**2)
        h = max(high, z + .098) + .053 * bell
        inner = x - .006 - .005 * bell
        profile = [(.519, z + .010), (x + .001, z + .010), (x - .001, z + .014),
                   (inner, .55 * z + .45 * h), (inner - .004, h - .032),
                   (min(inner - .014, .410), h - .010), (.384, h + .008),
                   (.393, h + .016), (.519, h + .016)]
        shoulder.append([(side * u, y, zz) for u, zz in profile])
    canopy.section(part("DoorTrim"), strip)
    canopy.section(part("Liner"), shoulder)
    for y, x, z in marks:
        retaining_screw(part, [side * (x + .0023), y, z], -side * X, .0032)
    lower = catmull_rom(
        [
            (-0.641, 0.085),
            (-0.558, 0.085),
            (-0.480, 0.065),
            (-0.162, 0.09),
            (0.25, 0.142),
            (0.316, 0.148),
            (0.416, 0.153),
            (0.557, 0.148),
            (0.66, 0.120),
        ],
        samples_per_seg=4,
    )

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

    canopy.section(part("DoorTrim"), [ledge(*sample) for sample in lower])
    # Close the slanted front of the door and leave a slim dark kerf to
    # separate the moving door trim from the upholstered fixed post.
    jamb = []
    section = rounded(0.040, 0.047, 0.009, 4)
    jamb_pts = catmull_rom(
        [(0.306, 0.134), (0.310, 0.181), (0.276, 0.255), (0.193, 0.477), (0.177, 0.516)],
        samples_per_seg=3,
    )
    for y, z in jamb_pts:
        jamb.append([(side * (0.509 + x), y + v, z) for x, v in section])
    canopy.section(part("DoorTrim"), jamb)


def moulding(part, side):
    """Draw the folds and the latch recess into the vinyl below the fixed rails."""
    loops = []
    # The diagonal creases continue forward all the way under the dashboard.
    for y in np.r_[np.linspace(-.59, .35, 30, endpoint=False), np.linspace(.35, .972, 18)]:
        top = np.interp(y, [-.59, -.47, -.162, .31, .58, .832], [.064, .045, .069, .127, .128, .088])
        # End behind the carpet upstand. Below this line the fuselage
        # turns under the floor more sharply than the edge of the trim.
        bottom = np.interp(y, [.49, .60, .70, .85], [-.569, -.553, -.524, -.539])
        z = np.r_[np.linspace(bottom, -.30, 5, endpoint=False), np.linspace(-.30, top, 31)]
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
        x -= .506 - outer_x
        # Leave a continuous rebate for the curved kick plate. Its
        # stations are coarser than the moulding at the turn of the sill.
        rebate = np.clip((y - .275) / .033, 0, 1) * np.clip((-.249 - z) / .032, 0, 1)
        x += rebate * np.maximum(0, outer_x - .011 - x)
        inner = np.column_stack([side * x, np.full_like(z, y), z])
        outer = inner[::-1].copy()
        outer[:, 0] = side * outer_x[::-1]
        loops.append(np.vstack([inner, outer])[::side])
    part("DoorTrim", "DoorCards").brow(loops, hard_sides=True)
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
    forward_trim(part, side)
    for y in (-.445, -.215, .089, .284, .568):
        x = .495 if y > .55 else (.485 if y > .31 else .476)
        retaining_screw(part, [side * x, y, -.020 + .063 * y], -side * X, .0028)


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
    for x, y, z in ((.495, .452, .005), (.476, .308, -.151), (.478, .301, -.013)):
        retaining_screw(part, [side * x, y, z], -side * X, .0036)
    # Narrow return against the lower seal at the front edge of the door.
    path = [(side * .480, .290, .124), (side * .483, .288, -.012),
            (side * .484, .296, -.149), (side * .477, .304, -.349),
            (side * .465, .323, -.557)]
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
    part("Liner").box((side * .458, -.972, -.238), (.719, .029, .687), .042, 6, axes, .011)
    # The lower moulding sweeps down over the wheel of the seat belt.
    lip = []
    for y in np.linspace(-1.081, -.618, 25):
        u, v = rounded(.021, .018, .007, 3).T
        z = -.139 - .191 * ((y + .61) / .46)**2
        lip.append([side * .443, y, z] + np.outer(u, X) - np.outer(v, Z))
    part("Liner", "PocketFold").loft(lip)

    def edge(y):
        t = (y + .976) / .311
        floor = -.067 + .022 * t
        return floor, floor + .010 + .099 * np.sin(1.39 * t)

    loops = []
    for y in np.linspace(-.976, -.665, 26):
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
    # Turn the liner down to the upper edge of the quarter light.
    rings = []
    for y, w, low, high in ((-1.21, .405, .392, .482), (-1.06, .440, .401, .532),
                            (-.86, .46, .418, .581), (-.628, .47, .437, .618)):
        u, v = rounded(.043, high - low, .013, 4).T
        rings.append([side * w, y, .5 * (high + low)] + np.outer(u, X) - np.outer(v, Z))
    part("Liner", "QuarterRail").loft(rings)


def side_walls(part, side):
    axes = (Y, -X, Z)
    moulding(part, side)
    quarter_panel(part, side)
    # Centre pillars and upper door trim. The front posts belong to the screen.
    part("DoorTrim").box(
        (side * 0.505, -0.612, 0.071), (0.069, 0.027, 0.972), 0.028, 4, axes, 0.007
    )
    door_rails(part, side)
    # Hinged-window latch base, rotary chrome handle and safety catch.
    part("AnodizedBlack").revolve(
        (side * 0.508, -0.379, 0.085),
        -side * X,
        [(0, 0.0185), (0.014, 0.0175), (0.024, 0.0135), (0.026, 0.010)],
        20,
    )
    part("Chrome").bar((side * 0.484, -0.379, 0.085), (side * 0.482, -0.318, 0.090), 0.005, 12)
    part("Yoke").box((side * 0.481, -0.314, 0.091), (0.024, 0.011, 0.012), 0.004, 3, axes, 0.002)


def interior(assembly, deployed):
    part = assembly.group("Cabin/Lining")
    footwell.build(assembly, part)
    headliner.build(assembly, part, deployed)
    for side in (-1, 1):
        side_walls(part, side)


def build(assembly, base, pilot_advance=0., deployed=False):
    glazing(assembly, base)
    interior(assembly, deployed)
    seat_pair(assembly, True, pilot_advance)
    seat_pair(assembly, False)
