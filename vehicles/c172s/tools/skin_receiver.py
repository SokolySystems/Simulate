"""Skyhawk dorsal antenna housing, screws and maintenance marking from 0447 and 0468."""

import numpy as np
from skin_mesh import grid, patch, stud
from surfaces import circle, unit


def warning(ink, point):
    """Faded 3.2 mm caps in the tangent plane of the housing. No trade dress."""
    # Coordinates in tenths of cap height. Each loop after the first is a counter.
    letters = {
        "D": [
            [(0, 0), (4, 0), (6.5, 1), (8, 3), (8, 7), (6.5, 9), (4, 10), (0, 10)],
            [(1.4, 1.3), (4, 1.3), (5.7, 2.1), (6.5, 3.6), (6.5, 6.4),
             (5.7, 7.9), (4, 8.7), (1.4, 8.7)],
        ],
        "N": [[(0, 0), (1.4, 0), (1.4, 7.4), (6.6, 0), (8, 0), (8, 10),
               (6.6, 10), (6.6, 2.6), (1.4, 10), (0, 10)]],
        "T": [[(3.3, 0), (4.7, 0), (4.7, 8.7), (8, 8.7), (8, 10), (0, 10), (0, 8.7), (3.3, 8.7)]],
        "P": [
            [(0, 0), (1.4, 0), (1.4, 4), (5, 4), (7, 5), (7.5, 7),
             (7, 9), (5, 10), (0, 10)],
            [(1.4, 5.3), (4.8, 5.3), (6, 6), (6, 8), (4.8, 8.7), (1.4, 8.7)],
        ],
        "A": [
            [(0, 0), (1.6, 0), (2.3, 2.4), (5.7, 2.4), (6.4, 0), (8, 0), (4.8, 10), (3.2, 10)],
            [(2.7, 3.7), (5.3, 3.7), (4, 8)],
        ],
        "I": [[(0, 0), (1.4, 0), (1.4, 10), (0, 10)]],
    }
    c, s = circle(16)
    letters["O"] = [np.column_stack((4.2 + x * c, 5 + y * s)) for x, y in ((4.2, 5), (2.8, 3.7))]
    # Align the three words on the baseline measured on the face in 0468.
    starts = (-16.75, -13.56, -8.2, -5.00, -1.51, 3.22, 6.04, 9.16, 10.49, 13.48)
    widths = (2.28, 2.66, 2.38, 2.72, 2.18, 2.28, 2.44, 0.46, 2.41, 2.27)
    for ch, left, width in zip("DO NOT PAINT".replace(" ", ""), starts, widths):
        rings = []
        for loop in letters[ch]:
            scale = width / np.max(np.asarray(letters[ch][0])[:, 0])
            coords = np.asarray(loop) * [scale, 0.286] + [left, 18.02]
            coords[:, 1] += 0.011 * coords[:, 0]
            rings.append(point(coords, 12.52))
        patch(ink, rings[0], rings[1:])
    c, s = circle(64)
    ring = np.column_stack((c, s))
    grid(ink, [point(r * ring + [-0.305, -1.47], 12.52) for r in (12.17, 11.97)], wrap=True)


def dorsal_receiver(part, hardware, cone):
    """Fit a rolled radome to a level flange and turn the lower seal down to the cone."""
    # Resolve the mounting plane from the broad view as well as the macro.
    normal = unit(np.array([-0.035760, -0.075240, 0.996524]))
    lateral = unit(np.cross([-.028773, .996826, .074230], normal))
    basis = np.stack((lateral, np.cross(normal, lateral)))
    # Tangential adjustment from 0447 and 0468. Recast the flange below.
    origin = np.array([-0.110593, -2.229463, 0.223875])
    # The local drawing uses a half hole pitch of 19.21 units. The paired
    # projections give a 43.1 mm forward pitch in aircraft space.
    unit_m = 0.00112277

    def point(xy, height):
        return origin + unit_m * (xy @ basis + height * normal)

    # The housing narrows aft. Inset the rolled sections along the plan
    # normals to keep the corner radius independent of local width.
    c, s = circle(72)
    width = 33.85 + s * (10.365 + s * (-0.55 + s * (2.72 + 2.67 * s)))
    base = np.column_stack((c * width + 0.04 - 0.49 * s, 55.95 * s - 7.88))
    d = np.roll(base, -1, axis=0) - np.roll(base, 1, axis=0)
    inward = np.column_stack((-d[:, 1], d[:, 0])) / np.linalg.norm(d, axis=1)[:, None]
    rolls = [(0, 1.8), (0.4, 6), (1.4, 9), (2.8, 10.8), (4.6, 12.05), (5.45, 12.4)]
    rings = [point(base + inward * inset, z) for inset, z in rolls]
    foot = [cone.point(p[:2], 1, -0.0008) for p in rings[0]]
    hardware("DoorSeal").loft([foot, rings[0]], caps=False)
    dome = part("Enamel", "DorsalReceiver")
    dome.loft(rings, caps=False)
    c, s = circle(24)
    holes = []
    for sign in (-1, 1):
        for x, y in ((19.21, 28.35), (19.61, -13.57)):
            centre = np.array([sign * x, y])
            radial = np.column_stack((c, s))
            rim = point(centre + 4.91 * radial, 12.4)
            recess = point(centre + 4.63 * radial, 11.94)
            grid(dome, [rim, recess], wrap=True)
            seat = point(centre + 4.55 * radial, 10.22)
            grid(hardware("DoorSeal"), [recess, seat], wrap=True)
            hardware("DoorSeal").cap(seat)
            stud(hardware("Fasteners"), point(centre, 10.30), normal, 4.42 * unit_m)
            holes.append(rim)
    patch(dome, rings[-1], holes, axes=basis.T)
    warning(hardware("Seam", "PaintWarning"), point)
