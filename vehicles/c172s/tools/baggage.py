"""Carpeted baggage well and the fixed inner return of the luggage opening."""

import numpy as np
from surfaces import X


def jamb(part, rim):
    """Turn the lining into the skin flange without closing the door opening."""
    # The metal flange ends 21 mm inboard. Follow its bow into the well,
    # then carry the cloth over a radiused bead. The upper edge of the
    # aperture sits below the rear glass, as in 0466 and 0467.
    throat = rim - .001 * X
    middle = np.array([-.378, -1.513, -.230])
    slope = throat - middle
    inset = middle + [0, .94, .882] * slope
    inside = inset + .004 * X
    part("Carpet", "Jamb").loft(
        [throat + .003 * X, inside, inset, throat], closed=True)
    part("WindowTaupe", "Binding").sweep(inside, .003, X, 8, closed=True)
    # Expand each direction from the centre to the box edge. Meet the
    # floor, rear wall and parcel shelf inside their respective overlaps.
    y, z = (inside - middle)[:, 1:].T
    scale = np.maximum(np.maximum(y / .266, -y / .264),
                       np.maximum(z / .349, -z / .244))
    edge = middle + np.column_stack((np.zeros_like(y), y / scale, z / scale))
    part("Carpet", "PortWall").loft([inset, edge - .005 * X, edge, inside], closed=True)


def build(assembly, rim):
    """A plain lined space behind the seat, with an open port-side hatch."""
    part = assembly.group("Cabin/Baggage")
    jamb(part, rim)
    liner = part("Liner")
    carpet = part("Carpet")
    carpet.box((0, -1.495, -.474), (.785, .582, .012), .005)
    carpet.box((.378, -1.495, -.182), (.010, .587, .612), .004)
    carpet.box((0, -1.776, -.182), (.779, .013, .610), .005)
    carpet.box((0, -1.236, -.182), (.775, .026, .613), .007)
    # The shelf stops below the split rear pane. Its raised lip hides
    # the rear bulkhead seam without covering the clear part of the glass.
    liner.box((0, -1.493, .120), (.786, .587, .016), .007)
    liner.box((0, -1.772, .131), (.769, .026, .028), .009)
