"""Floor coverings, pockets and extinguisher common to both 172S cabins."""

import numpy as np
from surfaces import X, Y, Z, retaining_screw, rounded


def pocket(part, side):
    """The pouch opens away from a flat kick plate. Both ends are turned in."""
    axes = (Y, -X, Z)
    part("Pocket", "KickPlate").box((side * .464, .556, -.339), (.548, .013, .261),
                                     .026, 5, axes, .004)
    loops = []
    for y in np.linspace(.290, .558, 28):
        t = (y - .290) / .268
        bow = max(0, np.sin(np.pi * t))
        top = -.209 - .023 * bow
        depth = top + .426
        u, v = rounded(.006, depth, .002, 3).T
        drape = (.017 + .035 * (.5 - v / depth)) * bow**.7
        x = .455 - drape - .003 * np.sin(44 * v + 13 * t) * bow
        loops.append(np.column_stack((side * x + u, np.full_like(v, y), top - depth / 2 - v)))
    part("Pocket", "MapPockets").loft(loops)
    for y in (.297, .552):
        part("Pocket").box((side * .452, y, -.307), (.025, .016, .234), .009, 4, axes, .004)
        for z in (-.205, -.404):
            p = np.array([side * .445, y, z])
            part("Alloy").revolve(p, -side * X, [(0, .007), (.002, .007), (.003, .005)], 16)
            part("Brass").bar(p - .003 * side * X, p - .0035 * side * X, .003, 16)
    for y, z in ((.591, -.227), (.801, -.241), (.809, -.398)):
        retaining_screw(part, np.array([side * .458, y, z]), -side * X, .0026)
    # Black outlet below the pocket.
    part("HardRubber").box((side * .452, .492, -.450), (.148, .021, .044), .005, 3, axes)
    for y in np.linspace(.437, .547, 7):
        part("Scuffed").box((side * .441, y, -.450), (.005, .006, .032), .002, 2, axes)


def extinguisher(assembly):
    """Longitudinal bottle clamped between the inboard seat rails (0418–0419)."""
    part = assembly.group("Cabin/Extinguisher")
    c = np.array([0., -.005, -.432])
    part("FuelCapRed", "Bottle").revolve(c, Y, [
        (-.154, .028), (-.153, .034), (-.148, .038), (-.141, .039), (.095, .039),
        (.111, .037), (.122, .031), (.128, .022), (.132, .014), (.143, .014)
    ], 40)
    part("Ivory").revolve(c, Y, [(-.103, .0393), (.049, .0393), (.049, .038),
                                  (-.103, .038)], 32, True)
    part("Retainer").box(c - .041 * Z, (.054, .282, .010), .003, 3)
    for y in (-.122, .056):
        p = c + y * Y
        part("Alloy").revolve(p, Y, [(-.009, .041), (.009, .041), (.009, .038), (-.009, .038)], 32, True)
        part("Brushed").box(p + .041 * Z, (.031, .022, .005), .002, 3, bevel=.001)
    valve = c + .158 * Y
    part("Alloy").bar(valve - .016 * Y, valve + .019 * Y, .014, 20)
    part("Brushed").bar(valve, valve + .039 * X, .009, 14, tip=.007)
    part("Retainer").bar(valve + .038 * X, valve + .043 * X, .007)
    part("Alloy").bar(valve, valve + .024 * Z, .009, 16)
    gauge = valve + .024 * Z
    part("Brushed").revolve(gauge, Z, [(0, .019), (.009, .019), (.011, .017),
                                      (.011, .015), (0, .015)], 32, True)
    part("RedJewel").bar(gauge, gauge + .009 * Z, .015, 32)
    part("Selector").bar(gauge + .009 * Z, gauge + .009 * Z - .012 * X, .001, 8)
    part("Brushed").box(valve + .022 * Y - .032 * X, (.083, .017, .014), .004, 3, bevel=.003)
    part("Alloy").sweep([valve - .025 * X, valve - .047 * X - .016 * Y,
                         c - .048 * X + .064 * Y], .004, Z, 10)


def quilting(part):
    """Padded horizontal courses sweep from the toe board up the firewall."""
    loops = []
    for x in np.linspace(-.475, .475, 54):
        face = []
        for z in np.linspace(-.474, -.096, 78):
            rib = np.sin(np.pi * (z + .474 + .002 * np.sin(32 * x)) / .083)**2
            pad = rib**.45 * (.015 + .002 * np.cos(51 * x + z * 29))
            face.append((x, .814 - pad, z))
        loops.append([(x, .835, z) for _, _, z in face] + face[::-1])
    part("Quilt", "Firewall").brow(loops, hard_sides=True)
    for x in (-.334, -.164, 0, .164, .334):
        part("Quilt", "ToeBoard").box((x, .736, -.470), (.173, .022, .166), .021, 6, (X, Z, -Y), .010)


def build(assembly, part):
    part("Carpet").box((0, -.318, -.490), (.961, 2.006, .026), .010)
    part("Carpet").box((0, -1.371, -.166), (.796, .046, .641), .024)
    part("Liner").box((0, -1.530, .129), (.727, .397, .021), .009)
    quilting(part)
    for side, x in ((-1, -.232), (1, .268)):
        pocket(part, side)
        part("Scuffed", "HeelMats").box((x, .477, -.474), (.258, .009, .264), .022, 5,
                                        (X, Z, -Y), .003)
        for y in np.linspace(.369, .585, 13):
            part("Tread", "MatRibs").box((x, y, -.469), (.224, .006, .003), .0014, 3, bevel=.001)
    extinguisher(assembly)
