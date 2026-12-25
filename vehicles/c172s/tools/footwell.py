"""Floor coverings, pockets and extinguisher common to both 172S cabins."""

import numpy as np
from surfaces import X, Y, Z, retaining_screw, rounded, smooth_curve


def pocket(part, side):
    """The pouch opens away from a flat kick plate. Both ends are turned in."""
    axes = (Y, -X, Z)
    part("Pocket", "KickPlate").box((side * .464, .628, -.431), (.638, .013, .300),
                                     .026, 5, axes, .004)
    loops = []
    for y in np.linspace(.327, .650, 52):
        t = (y - .327) / .323
        bow = max(0, np.sin(np.pi * t))
        top = -.305 - .044 * bow
        depth = top + .535
        u, v = rounded(.006, depth, .002, 3).T
        drape = (.024 + .046 * (.5 - v / depth)) * bow**.7
        x = .455 - drape - .003 * np.sin(44 * v + 13 * t) * bow
        loops.append(np.column_stack((side * x + u, np.full_like(v, y), top - depth / 2 - v)))
    part("Pocket", "MapPockets").loft(loops)
    for y in (.331, .646):
        part("Pocket").box((side * .452, y, -.418), (.025, .016, .234), .009, 4, axes, .004)
        for z in (-.314, -.523):
            p = np.array([side * .445, y, z])
            part("Alloy").revolve(p, -side * X, [(0, .007), (.002, .007), (.003, .005)], 16)
            part("Brass").bar(p - .003 * side * X, p - .0035 * side * X, .003, 16)
    for y, z in ((.668, -.300), (.921, -.319), (.806, -.514)):
        retaining_screw(part, np.array([side * .458, y, z]), -side * X, .0026)
    # Black outlet below the pocket.
    part("HardRubber").box((side * .452, .669, -.560), (.148, .021, .044), .005, 3, axes)
    for y in np.linspace(.614, .724, 7):
        part("Scuffed").box((side * .441, y, -.560), (.005, .006, .032), .002, 2, axes)


def extinguisher(assembly):
    """Longitudinal bottle clamped between the inboard seat rails (0418–0419)."""
    part = assembly.group("Cabin/Extinguisher")
    c = np.array([0., -.005, -.536])
    part("FuelCapRed", "Bottle").revolve(c, Y, [
        (-.076, .028), (-.075, .034), (-.070, .038), (-.067, .039), (.095, .039),
        (.111, .037), (.122, .031), (.128, .022), (.132, .014), (.143, .014)
    ], 40)
    part("Ivory").revolve(c, Y, [(-.024, .0393), (.051, .0393), (.051, .038),
                                  (-.024, .038)], 32, True)
    part("Retainer").box(c + .024 * Y - .041 * Z, (.054, .216, .010), .003, 3)
    p = c + .068 * Y
    part("Alloy").revolve(p, Y, [(-.009, .041), (.009, .041), (.009, .038), (-.009, .038)], 32, True)
    latch = p - .037 * X + .024 * Z
    part("Brushed").box(latch, (.016, .023, .006), .002, 2, bevel=.001)
    part("Retainer").bar(latch, latch + .005 * Z, .003, 8)
    for edge in (-.007, .007):
        part("Alloy").bar(p + edge * Y + .041 * Z - .012 * X,
                          p + edge * Y + .041 * Z + .012 * X, .002, 10)
    # Narrow wire bail and rolled foot, visible between the rails in 0419.
    p = c - .069 * Y
    part("Alloy").revolve(p, Y, [(-.004, .04), (.004, .04), (.004, .037),
                                (-.004, .037)], 32, True)
    bail = [p + .041 * (np.cos(a) * X + np.sin(a) * Z) for a in np.linspace(0, np.pi, 23)]
    for side, end in ((-1, -1), (1, 0)):
        q = bail[end] + .009 * side * X + .021 * Y
        part("Brushed").bar(bail[end], q, .0016, 8)
        part("Brushed").bar(q, q + .010 * side * X, .0016, 8)
    part("Brushed").sweep(bail, .0016, Y, 8)
    bottle_print(assembly, c)
    valve = c + .152 * Y
    part("Alloy").bar(valve - .016 * Y, valve + .019 * Y, .014, 20)
    part("Brushed").bar(valve, valve - .027 * X + .009 * Y + .003 * Z, .009, 6, tip=.007)
    part("Brushed").bar(valve - .026 * X + .009 * Y + .003 * Z,
                        valve - .036 * X + .013 * Y + .004 * Z,
                        .007, 16, tip=.0065)
    part("Alloy").bar(valve, valve + .028 * Z, .009, 16)
    gauge = valve + .029 * Z + .0005 * Y
    part("Brushed").revolve(gauge, Z, [(0, .019), (.009, .019), (.011, .017),
                                      (.011, .015), (0, .015)], 32, True)
    part("RedJewel").bar(gauge, gauge + .008 * Z, .015, 32)
    part("Red").bar(gauge + .008 * Z, gauge + .009 * Z, .014, 32)
    for t in np.linspace(-2.6, 2.6, 18):
        r = np.cos(t) * X + np.sin(t) * Y
        part("Ivory").bar(gauge + .0091 * Z + .011 * r, gauge + .0091 * Z + .013 * r, .00036, 5)
    part("Brass").bar(gauge + .009 * Z, gauge + .010 * Z, .006)
    part("Selector").bar(gauge + .010 * Z, gauge + .010 * Z + .006 * X + .011 * Y, .0007, 7)
    part("Retainer").sweep(smooth_curve([valve + .022 * X + .030 * Z,
        valve + .035 * X + .029 * Z + .008 * Y, valve + .025 * X + .031 * Y,
        valve + .019 * X + .024 * Y], 16), .001, Z, 7)
    # The cast handle flares around the pivot and bends away from the shell.
    grip = (
        (-.012, .027, .0064, .013, .010), (-.010, .027, .005, .016, .012),
        (.017, .024, .005, .024, .012), (.031, .025, .003, .015, .010),
        (.058, .037, .000, .012, .009), (.064, .039, .0006, .013, .010))
    part("Brushed").loft([valve + x * X + np.outer(y + a, Y) + np.outer(z + b, Z)
                           for x, y, z, w, h in grip for a, b in [rounded(w, h, .003, 2).T]])
    pin = valve + .012 * X + .024 * Y + .011 * Z
    part("Alloy").bar(pin - .007 * Z, pin + .014 * Z, .004, 12)
    part("Alloy").sweep(smooth_curve([valve + .015 * X + .015 * Y + .009 * Z,
        valve + .024 * X + .013 * Z, valve + .045 * X - .021 * Y + .010 * Z,
        c + .046 * X + .067 * Y], 14), .005, Z, 8)


def bottle_print(assembly, c):
    """Wrap the legible parts of the two operating lines in 0419 around the neck."""
    for i, words in enumerate(("AIM AT BASE OF FIRE", "SQUEEZE LEVER\nSWEEP SIDE TO SIDE")):
        path = f"Cabin/Extinguisher/Instructions{i}"
        assembly.metadata[path] = "Ivory", "display_surface", (), words
        points, uv, faces = [], [], []
        # Both rim endpoints lead each strip for the atlas aspect ratio.
        order = [(0, 0), (16, 0), (16, 1), (0, 1)]
        order.extend((col, end) for col in range(1, 16) for end in (0, 1))
        for col, edge in order:
            angle = (col - 8) * .116
            radial = np.cos(angle) * Z - np.sin(angle) * X
            points.append(c + .0399 * radial + (.037 - .026 * i - .019 * edge) * Y)
            uv.append((col / 16, 1 - edge))
        for col in range(16):
            a, b, d, e = (order.index(pair) for pair in
                          ((col, 0), (col + 1, 0), (col + 1, 1), (col, 1)))
            faces.extend([(a, b, d), (a, d, e)])
        assembly.meshes[path].add(points, faces)
        assembly.uvs[path] = uv


def linkage(part):
    """Visible above the pilot's pedals in 0406, forward of the switch bank."""
    for branch in (0, 1):
        u = np.linspace(0, 1, 84)
        path = smooth_curve([(-.383, .934, -.247), (-.388 - .045 * branch, .898, -.215),
                             (-.399 - .046 * branch, .856, -.154),
                             (-.405 - .041 * branch, .798, -.115)], len(u))
        part("HardRubber", "Ducts").sweep(path, .020 + .0014 * np.cos(2 * np.pi * 20 * u), X, 14)
    hub = np.array([-.202, .883, -.207])
    part("Retainer").revolve(hub, -Y, [(-.008, .047), (.004, .047), (.006, .046),
                                      (.006, .031), (.009, .029)], 32)
    part("Alloy").bar(hub, hub - .014 * Y, .004)
    part("BluedSteel").bar(hub - .011 * Y, hub - .047 * X - .011 * Y - .042 * Z, .010)
    for dx in (-.096, -.044, -.021):
        p = hub + dx * X + .025 * Y
        part("BluedSteel").bar(p - .104 * Z, p + .103 * Z, .007)
        part("Brushed").bar(p - .024 * Z, p + .033 * Z, .009)
    part("Brass").box(hub - .073 * X, (.052, .009, .019), .003)
    part("Alloy").bar(hub - .047 * Z, hub - .059 * Z + .183 * X, .0016, 8)


def quilting(part):
    """Padded horizontal courses sweep from the toe board up the firewall."""
    loops = []
    for x in np.linspace(-.475, .475, 21):
        face = []
        for z in np.linspace(-.585, -.096, 56):
            rib = np.sin(np.pi * (z + .585 + .002 * np.sin(32 * x)) / .083)**2
            pad = rib**.45 * (.015 + .002 * np.cos(51 * x + z * 29))
            face.append((x, .967 - pad, z))
        loops.append([(x, .980, z) for _, _, z in face] + face[::-1])
    part("Quilt", "Firewall").brow(loops, hard_sides=True)
    for x in (-.334, -.164, 0, .164, .334):
        part("Quilt", "ToeBoard").box((x, .846, -.582), (.176, .019, .221), .021, 6, (X, Z, -Y), .010)


def build(assembly, part):
    part("Carpet").box((0, -.260, -.594), (.961, 2.224, .026), .010)
    part("Carpet").box((0, -1.371, -.218), (.796, .046, .746), .024)
    part("Liner").box((0, -1.530, .129), (.727, .397, .021), .009)
    quilting(part)
    linkage(part)
    for side, x in ((-1, -.238), (1, .238)):
        pocket(part, side)
        part("Scuffed", "HeelMats").box((x, .656, -.578), (.216, .009, .156), .022, 5,
                                        (X, Z, -Y), .003)
        for y in np.linspace(.590, .720, 10):
            part("Tread", "MatRibs").box((x, y, -.573), (.192, .006, .003), .0014, 3, bevel=.001)
    extinguisher(assembly)
