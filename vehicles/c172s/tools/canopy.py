"""Curved windscreen, sill and header, in the same metres as the 172S panel."""

import numpy as np
import arm_rest
import coaming
from surfaces import X, Y, Z, unit


def fair(knots, steps):
    """Interpolate open sections with shared first derivatives at each knot."""
    p = np.array(knots)
    tangent = np.gradient(p, axis=0)
    t = np.linspace(0, 1, steps, endpoint=False).reshape((1, steps) + (1,) * (p.ndim - 1))
    a = p[:-1, None]
    b = p[1:, None]
    slope = (1 - t) * tangent[:-1, None] - t * tangent[1:, None]
    values = a + t * t * (3 - 2 * t) * (b - a) + t * (1 - t) * slope
    return np.concatenate((values.reshape((-1,) + p.shape[1:]), p[-1:]))


def mirror(rows):
    """Return a continuous port-to-starboard curve from a centre-to-tip profile."""
    return np.concatenate((np.asarray(rows)[:0:-1] * [-1, 1, 1], rows))


def section(mesh, rings):
    """Join a sequence of convex sections in either direction of travel."""
    rings = np.asarray(rings)
    cross = np.cross(rings, np.roll(rings, -1, axis=1)).sum(axis=1)
    along = np.gradient(rings.mean(axis=1), axis=0)
    if np.sum(cross * along) < 0:
        rings = rings[:, ::-1]
    mesh.loft(rings)


def surround(part, path, up, normal, profile, closed=False):
    """Sweep a molded reveal. The section is in the local glass tangent frame."""
    width, height = np.asarray(profile).T
    rings = [p + np.outer(width, u) + np.outer(height, n) for p, u, n in zip(path, up, normal)]
    if closed:
        part.loft(rings, closed=True)
    else:
        section(part, rings)


def sill(inside, edge, up, normal):
    """Join the panel top and sidewalls to the windscreen in one contoured return."""
    coaming.shelf(inside, edge, up, normal)
    # At the sides only the thin folded seal is visible above the moulding.
    inside("HardRubber", "FootSeal").sweep(edge - .005*normal - .005*up, .0017, Z, 8)
    surround(inside("HardRubber", "FootSeal"), edge[14:-14], up[14:-14], normal[14:-14],
             [(-.012, -.017), (.001, -.016), (.003, -.012), (.003, -.002), (-.010, -.002)])


def windscreen(inside, rims):
    """Keep the ledge and lower outlets in the panel frame."""
    edge = rims["sill"]
    up = unit(rims["sillTangent"] - edge)
    sill(inside, edge, up, unit(np.cross(up, np.gradient(edge, axis=0))))


def outlets(inside):
    """Draw both lower air outlets in a single fixture, independent of finish names."""
    copilot_outlet(inside)
    outlet(inside, arm_rest.VENT, X - .24 * Y + .078 * Z)


def valve_seat(part, center, axis):
    """Turn the edge of the moulding into the bore behind the valve bezel."""
    part("DoorTrim").revolve(center, axis, [
        (-.008, .028), (-.003, .032), (-.0003, .031), (.0008, .029),
        (-.001, .027), (-.007, .025)], 32, True)


def copilot_outlet(part):
    """0393 and 0398 separate the angled silver valve from its fixed outer rim."""
    # 0393, 0397 and the near-tangent 0398 separate the crown
    # of the moulding from the axis of the silver dish.
    rim = np.array([.48255, .53258, .07182])
    valve_seat(part, rim, -X - .4 * Y)
    seat = unit(-X - .40035 * Y - .00292 * Z)
    part("AnodizedBlack").revolve(rim, seat, [
        (-.020, .028), (-.001, .0286), (.0012, .0281), (.00175, .026),
        (.001, .0235), (-.002, .0225), (-.011, .021), (-.019, .021),
    ], 40, True)
    part("HardRubber").bar(rim - .022 * seat, rim - .017 * seat, .025, 40)
    throat = np.array([.47623, .52021, .07661])
    axis = unit(-X - 1.109 * Y + .519 * Z)
    part("Yoke").revolve(throat, axis, [
        (-.022, .0175), (-.017, .0205), (-.008, .0215), (-.003, .0206),
        (-.0004, .0198), (.0008, .0187), (.0008, .0178), (-.001, .0176),
        (-.021, .017),
    ], 40, True)
    part("ValvePearl").revolve(throat, axis, [
        (-.018, .018), (-.0005, .018), (0., .017), (-.001, .0165),
        (-.008, .0163), (-.012, .015), (-.014, .010), (-.0155, .004),
    ], 40)
    part("ValvePearl").revolve(throat, axis, [
        (-.016, .0046), (-.0145, .0046), (-.0138, .0038), (-.0136, .002),
    ], 24)


def outlet(part, center, facing):
    """Recessed directional eyeball air vent in a tapered molded surround."""
    axis = unit(facing)
    # The retainer and cup share the same spherical centre. The outer
    # skirt covers the edge of the pressing. The front bearing touches
    # the port card on its flat annulus.
    hub = center - .004*axis
    part("AnodizedBlack","PortVentRing").revolve(center, axis, [
        (-.0016,.0292), (.0007,.0299), (.0039,.0296), (.0065,.0285),
        (.0075,.026), (.0072,.0235), (.0052,.0222), (.002,.0218),
        (-.0016,.0224)], 64, True)
    part("HardRubber","PortVentSeat").revolve(hub, axis, [
        (-.0072,.0206), (-.001,.0213), (.001,.02148), (.0015,.02275),
        (.0024,.0235), (.0024,.0218), (.0061,.0213),
        (.0074,.0207), (.0072,.0192), (.0062,.01912), (.003,.01998),
        (-.001,.0202), (-.0045,.01974), (-.0072,.0198)], 40, True)
    # In 1831 the closed plate returns light almost along its axis.
    # 1834 sees the same plate obliquely across the black bezel.
    ball = unit(.737*X - .667*Y + .111*Z)
    part("BootResin","PortVentBall").revolve(hub, ball, [
        (-.011,.01617), (-.008,.01792), (-.004,.01922), (0.,.01965),
        (.004,.01922), (.0075,.01813), (.00975,.01705), (.0103,.01664),
        (.0101,.0163), (.009,.0161), (-.008,.0159), (-.011,.0156)],
        40, True)
    part("ShutPlate","PortVentPlate").revolve(hub, ball, [
        (.0046,.01581), (.00872,.01584), (.0089,.01577), (.00867,.0151),
        (.00796,.01486), (.00774,.012), (.00751,.006), (.00738,.00536),
        (.00724,.00503)], 40)
    part("SocketSteel","PortVentButton").revolve(hub, ball, [
        (.00724,.00462), (.00815,.00456), (.00834,.00403), (.00832,.00358)], 20)
