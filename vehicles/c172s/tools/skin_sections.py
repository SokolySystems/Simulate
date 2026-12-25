"""Floor pan and interior clearance survey in metres in the aircraft frame."""

import numpy as np


def floor_pan(p):
    """Fair the keel inside the tangencies at the door sill and cowl.

    At the strut the lower edges in 0441 and 0442 constrain the centre.
    The sides in 0435 and 0457 constrain the turn under the longerons.
    Bring the displacement to zero before reaching the oil cooler frame.
    """
    x, y, z = p.T
    stations = [-1.84, -1.52, -1.30, -1, -.73, -.30, .27, .54, .75, .94,
                1.107, 1.28, 1.40, 1.48, 1.55, 1.64, 1.68]
    drop = np.interp(y, stations, [
        0, 43, 75, 73, 48, 49, 54, 48, 56, 64, 68, 53, 65, 55, 47, 16, 0,
    ])
    flat = np.interp(y, stations, [
        .05, .135, .18, .277, .335, .345, .325, .28, .162, .115,
        .105, .10, .08, .065, .05, .035, .02,
    ])
    turn = np.interp(y, stations, [
        .34, .36, .38, .445, .478, .482, .463, .451, .380, .327,
        .286, .246, .224, .194, .168, .107, .08,
    ])
    t = np.clip((turn - np.abs(x)) / (turn - flat), 0, 1)
    weight = t*t*(3 - 2*t) * np.clip((-z - .37)/.145, 0, 1)
    q = p.copy()
    q[:, 2] -= weight * drop * .001
    return q


def sample_widths(meshes):
    """Cast transverse rays through both sides of the closed exterior.

    Coordinates are in centimetres while rasterizing an individual triangle.
    Use the narrower half and keep 3 mm clear of the outer face on each side.
    """
    y0, y1, z0, z1 = -180, 100, -66, 60
    halves = np.zeros((2, y1 - y0 + 1, z1 - z0 + 1))
    leaves = {"CabinWhite", "CabinStripe", "CabinGlass", "CabinTrim", "HeaderBond", "DoorRebates",
              "GearStruts", "NoseCowlingWhite"}
    for key, mesh in meshes.items():
        if key.rsplit("/", 1)[-1] not in leaves:
            continue
        for tri in np.vstack(mesh.points)[np.vstack(mesh.faces)] * 100:
            a, b, c = tri
            yz = tri[:, 1:]
            start = np.maximum([y0, z0], np.ceil(yz.min(0) - 1e-5)).astype(int)
            stop = np.minimum([y1, z1], np.floor(yz.max(0) + 1e-5)).astype(int)
            if np.any(start > stop):
                continue
            basis = yz[1:] - yz[0]
            if abs(np.linalg.det(basis)) < 1e-8:
                continue
            y, z = np.mgrid[start[0]:stop[0]+1, start[1]:stop[1]+1]
            u, v = ((np.stack((y, z), -1) - yz[0]) @ np.linalg.inv(basis)).transpose(2, 0, 1)
            hit = (u >= -1e-5) & (v >= -1e-5) & (u + v <= 1.00001)
            x = a[0] + (b[0] - a[0])*u[hit] + (c[0] - a[0])*v[hit]
            cell = ((x > 0).astype(int), y[hit] - y0, z[hit] - z0)
            np.maximum.at(halves, cell, np.abs(x))
    return {
        f"{y/100:.2f}": [
            {"z": z/100, "x": round(max(float(x)/100 - .003, 0.), 5)}
            for z, x in enumerate(row, z0)
        ]
        for y, row in enumerate(halves.min(0), y0)
    }


def front_edges(screen):
    """Split the ordered rim at the ends of the two 65-point transverse arcs."""
    m = (len(screen) - 128) // 2
    return {
        "screen": screen,
        "sill": np.vstack((screen[:1], screen[:-65:-1])),
        "header": screen[m:m + 65],
        "postLeft": screen[:m + 1],
        "postRight": screen[m + 64:-63][::-1],
    }


def apertures(meshes, glass):
    """Ordered loops, in metres. Omit repeated closing points on closed edges."""
    loops = front_edges(glass["screen"])
    for hand, side in (("Left", -1), ("Right", 1)):
        for part in ("door", "rear", "back"):
            loops[part + hand] = glass[side, part]
    # Read the first and last ring of each joint before mesh compaction.
    reveals = meshes["Airframe/Jambs/DoorSeal"].points
    steps = meshes["Airframe/DoorRebates"].points
    for i, name in enumerate(("Left", "Baggage", "Right")):
        loops["opening" + name] = np.split(steps[i * 3], 2)[0]
        loops["leaf" + name] = np.split(steps[i * 3 + 2], 2)[1]
        loops["flange" + name] = np.split(reveals[i], 2)[1]
    loops["oil"] = np.split(meshes["Airframe/CowlHardware/OilFlange"].points[0], 3)[0]
    return {key: points.round(7).tolist() for key, points in loops.items()}


def write_sections(path, meshes, glass):
    """Preserve the numeric Y to Z/X grid contract used by the cabin interpolator."""
    import json

    data = sample_widths(meshes)
    # Additional fields on the first sample are safe for existing consumers
    # which convert every top-level key to a floating-point station.
    data["-1.80"][0]["openings"] = apertures(meshes, glass)
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(data, indent=1) + "\n")
    temporary.replace(path)


def section_offsets(p):
    """Lateral correction in metres, applied once to the sheet and its fittings."""
    x, y, z = p.T
    offset = np.zeros_like(x)
    fore = (y > -.70) & (y < 1.60) & (np.abs(x) > .24) & (z < .56)
    if fore.any():
        a, b, c = x[fore], y[fore], z[fore]
        # Half-breadth changes in mm. Opposite door skins in 0435/36 and
        # 0457/58 and the turn under the windshield in 0462.
        stations = [-.70, -.30, .0, .48, .61, .74, .82, .94, 1.09, 1.28, 1.46, 1.60]
        rows = (
            (-.64, [0]*12),
            (-.46, [0, 2, 7, 14, 20, 28, 38, 46, 42, 10, 1, 0]),
            (-.31, [0, 3, 9, 18, 21, 26, 27, 23, 13, 1, 0, 0]),
            (-.16, [0, 2, 8, 15, 15, 15, 12, 4, -4, -3, 0, 0]),
            (.02, [0, 0, 5, 10, 9, 5, -2, -11, -6, -4, 0, 0]),
            (.09, [0, 0, 5, 9, 9, 8, 2, -12, -5, -3, 0, 0]),
            (.16, [0, 0, 4, 7, 8, 10, 10, -3, -3, -3, 0, 0]),
            (.25, [0, 0, 3, 6, 15, 35, 41, 1, 0, -2, 0, 0]),
            (.28, [0, 0, 3, 6, 15, 40, 55, 2, 0, -2, 0, 0]),
            (.37, [0, 0, 3, 5, 10, 20, 21, 6, 0, 0, 0, 0]),
            (.56, [0]*12),
        )
        d = np.zeros_like(c)
        for (lo, low), (hi, high) in zip(rows, rows[1:]):
            sel = (c >= lo) & (c < hi)
            t = (c[sel] - lo) / (hi - lo)
            d[sel] = ((1-t)*np.interp(b[sel], stations, low)
                      + t*np.interp(b[sel], stations, high))
        # The upper and lower stringers meet the forward lap at
        # different depths. Interpolate to the paired rivet centres.
        shoulder = np.interp(b, [.4, .55, .74, .94, 1.08], [0, 5, 8, 9, 0])
        d -= (a > 0) * shoulder * np.interp(c, [-.11, .03, .09, .21], [0, 1, 1, 0])
        fade = np.interp(np.abs(a), [.24, .43, .58, .76], [0, 1, 1, 0])
        offset[fore] = np.sign(a) * fade * d
    tail = (y < -1.99) & (np.abs(x) < .47)
    if tail.any():
        a, b, c = x[tail], -y[tail], z[tail]
        # Both flanks show negative signed X residuals at the P. Move
        # the centre of the cone to port, then fair out the lower roll.
        shift = np.interp(b, [1.99, 2.6, 3.35, 3.83, 4.1, 4.38, 4.77],
                          [0, 4, 4, 5, 5, 2, 0])
        roll = np.interp(c, [-.47, -.39, -.32, -.26, -.18, -.06, .03, .09],
                         [0, 12, 21, 19, 0, 0, 11, 0])
        gain = np.interp(b, [3.2, 3.65, 3.96, 4.18, 4.47], [0, .9, 1, .35, 0])
        cone = shift + roll * gain * np.clip(-a/.12, 0, 1)
        # Port 0469 and starboard 0451/53 resolve different sections.
        # The N and 6 on the starboard flank turn in before the P station.
        cone += np.interp(b, [2.2, 2.6, 3.18, 3.65], [0, 20, 22, 0]) * np.clip(a/.16, 0, 1)
        # The port stripe sits low on the fin. Leave the title, hinge
        # line and lower control clearances independent of this bulge.
        fin = np.interp(c, [.10, .28, .40, .46, .51, .58, .73], [0, 13, 26, 15, 8, 0, 0])
        fin *= np.interp(b, [4.46, 4.73, 5.02, 5.45], [0, .54, 1, .76])
        # Taper the offset to the pin line on the moving nose and
        # recover it on the broad cheeks, without shifting the pivot.
        hinge = 4.86 + .2707 * (c + .447)
        fin *= np.interp(b - hinge, [-.05, .02, .05, .11], [1, .84, .74, 1])
        # Keep the top ridge and the antenna station in 0468 fixed.
        amount = cone * np.clip((.19-c)/.12, 0, 1) + fin
        # Dorsal seam between the antenna deck and fin root in 0473.
        seam = np.interp(b, [4.13, 4.28, 4.50, 4.79], [0, 23, 22, 0])
        amount += seam * np.interp(
            c,
            [-.02, .06, .19, .30, .40, .46, .57], [0, 1, 1, .35, -.09, -.25, 0]
        )
        offset[tail] = -amount * np.clip((.47 - np.abs(a))/.13, 0, 1)
    return offset * .001


def fair_sections(assembly, glass):
    """Carry aperture loops, normals and detail through the same section change."""
    from skin_foils import RUDDER
    from surfaces import unit

    for key, mesh in assembly.meshes.items():
        if not key.startswith(("Airframe/", "ControlSurfaces/Rudder/")):
            continue
        if not mesh.points or key in assembly.origins:
            continue
        origin = RUDDER if key.startswith("ControlSurfaces/") else 0
        p = np.vstack(mesh.points) + origin
        dx = section_offsets(p)
        if not dx.any():
            continue
        # Inverse transpose for the map (x + dx, y, z).
        grad = np.column_stack([(section_offsets(p + h) - section_offsets(p - h)) / .0002
                                 for h in .0001 * np.eye(3)])
        n = np.vstack(mesh.normals)
        n -= grad * (n[:, :1] / (1 + grad[:, :1]))
        p[:, 0] += dx
        cuts = np.cumsum([len(row) for row in mesh.points])[:-1]
        mesh.points = np.split(p - origin, cuts)
        mesh.normals = np.split(unit(n), cuts)
    fair_quarter_light(assembly)
    for key, loop in glass.items():
        q = loop.copy()
        q[:, 0] += section_offsets(loop)
        glass[key] = q


def fair_quarter_light(assembly):
    """Match the highlights across the three triangulations around the rear light."""
    from surfaces import unit

    # 0467 crosses both the cant rail and the cone station. Pool the
    # incident normals in a local neighbourhood. The glass, seal and lap
    # are separate meshes and the cut coordinates do not move.
    parts = [assembly.meshes["Airframe/" + key] for key in ("CabinWhite", "CabinTrim", "TailCone")]
    points = np.vstack([row for m in parts for row in m.points])
    normals = np.vstack([row for m in parts for row in m.normals])
    x, y, z = points.T
    region = (y < -1.1) & (y > -2.19) & (z > -.14)
    local = points[region]
    before = unit(normals[region])
    result = []
    for center in local:
        weights = np.exp(-np.sum(((local - center) / [.085, .113, .087])**2, axis=1))
        result.append(weights @ before)
    factor = np.interp(local[:, 1], [-2.19, -1.92, -1.38, -1.1], [0, 1, 1, 0])
    factor *= np.interp(local[:, 2], [-.14, .04], [0, 1])
    normals[region] = unit(before + factor[:, None] * (unit(np.asarray(result)) - before))
    offset = 0
    for m in parts:
        for i, row in enumerate(m.normals):
            m.normals[i] = normals[offset:offset + len(row)]
            offset += len(row)
