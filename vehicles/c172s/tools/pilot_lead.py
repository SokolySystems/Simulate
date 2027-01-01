"""Exposed pilot column loom from the panel gland to the sliding collar.

The two sockets are coaxial below the wheel shaft. Both the outer winding
and the glimpses of the pale conductors follow the same two joints. The
number and lay of the visible ridges are estimates, not a wiring schedule.
"""

import numpy as np

from surfaces import X, Y, Z, resample_polyline, smooth_curve, unit


GLAND = np.array([-.231, .536, .015])
RETURN = GLAND - .093 * Y


def centreline():
    """Round the reverse bend without moving either fairlead, dimensions in mm."""
    # Shape from 0393, 0394 and 0420. In 1831 the bottom legs nearly
    # coincide in projection, so the loop runs predominantly fore and aft.
    controls = [
        # Start inside the rubber shank, four millimetres aft of its
        # datum. The first turn must clear the fairlead at full push.
        (0, -4, 0), (2, -18, -6), (4, -33, -18), (3, -43, -31),
        (-1, -47, -53), (4, -54, -82), (12, -68, -95),
        (22, -83, -101), (31, -105, -94), (36, -116, -79),
        (36, -118, -67), (34, -113, -51), (26, -103, -39),
        (9, -93, -25), (1, -93, -11), (0, -93, 0),
    ]
    path = smooth_curve(controls, 568, 42)
    # Round out the small local corners on the inside of the loop.
    for _ in range(2):
        kernel = np.full(27, 1./27.)
        q = np.column_stack([np.convolve(np.pad(v, 13, "edge"), kernel, "valid") for v in path.T])
        path = q - np.linspace(q[0]-path[0], q[-1]-path[-1], len(q))
    return resample_polyline(path, len(path))


def wind(path):
    """Transport a frame. Increase lead around the inside of the return bend."""
    tangent = unit(np.gradient(path, axis=0))
    u = np.empty_like(tangent)
    guide = X
    for j, direction in enumerate(tangent):
        guide = unit(guide - np.dot(guide, direction)*direction)
        u[j] = guide
    span = np.linalg.norm(np.diff(path, axis=0), axis=1)
    run = np.r_[0., np.cumsum(span)]
    angle = np.arccos(np.clip(np.sum(tangent[:-1]*tangent[1:], axis=1), -1., 1.))
    curvature = np.interp(run, (run[1:]+run[:-1])/2, angle/span)
    radius = np.interp(run, [0., 11., 28., run[-1]-15., run[-1]], [3.95, 4.6, 6.89, 6.89, 4.21])
    rate = (2*np.pi/5.65) * (1. - .73*curvature*radius)
    phase = np.r_[0., np.cumsum(span*rate[1:])]
    radial = u*np.cos(phase[:, None]) + np.cross(tangent, u)*np.sin(phase[:, None])
    return path + radius[:, None]*radial, radial, u, tangent, radius


def conductors(part, path, frame, tangent, radius):
    """One fluted envelope inside the open turns. Stop within the two boots."""
    indices = np.rint(np.linspace(0, len(path)-1, 44)).astype(int)
    p = path[indices]
    u = frame[indices]
    v = np.cross(tangent[indices], u)
    phase = np.arange(16)*np.pi/8
    ridge = np.tile([.71, .978, 1., .978], 4)
    sections = (np.outer(np.cos(phase), X) + np.outer(np.sin(phase), Y))*ridge[:, None]
    r = (radius[indices]-3.54)[:, None, None]
    ray = u[:, None]*sections[:, 0, None] + v[:, None]*sections[:, 1, None]
    part("LoomInsulation", "PilotLeads").loft(p[:, None] + .001*r*ray)


def collar(part, path):
    """Sleeve around the last turn, bent with the bundle. Follow the roll joint."""
    theta = np.arange(16)*np.pi/8

    def ring(index, diameter):
        forward = unit(path[index+1] - path[index-1])
        u = unit(np.cross(Y, forward))
        v = np.cross(forward, u)
        rim = np.outer(np.cos(theta), u) + np.outer(np.sin(theta), v)
        return GLAND + .001*(path[index] + .5*diameter*rim)

    part("BrownSteel", "LoomClamp").loft([
        ring(-22, 18.6), ring(-21, 19.4), ring(-9, 19.), ring(-8, 18.4),
        ring(-8, 15.2), ring(-22, 17.6)], closed=True)
    part("RimNickel", "LoomBand").loft([
        ring(-13, 19.1), ring(-12, 19.5), ring(-10, 19.48),
        ring(-9, 18.99), ring(-13, 18.98)], closed=True)


def build(assembly, slide, pitch, wheel_turn, *, parked=False):
    """A free sleeve on the column carries the second end, independent of roll."""
    part = assembly.group("Cabin/Controls/Pilot", "cockpit_control",
                          [pitch, ("roll", GLAND, Y, wheel_turn, False)])
    path = centreline()
    if parked:
        # Small change of drape for the gathered return in 0420.
        c, s = np.cos(np.radians(-3.5)), np.sin(np.radians(-3.5))
        path = path @ np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
    wire, radial, frame, tangent, radius = wind(path)
    wire = GLAND + .001*wire
    jacket = part("CoilVinyl", "PilotSpiral")
    jacket.sweep(wire, .00223, radial, 8)
    rings = jacket.points[0].reshape(-1, 8, 3)
    jacket.normals[0] = unit(rings-wire[:, None]).reshape(-1, 3)
    conductors(part, GLAND + .001*path, frame, tangent, radius)
    collar(part, path)
    # Rotating strain relief around the free pin. The link to the column
    # sits on the forward side of the elbow so that the leads swing past it.
    part("Spiral", "LoomElbow").revolve(RETURN, Y, [
        (-.0079, .0046), (-.006, .0073), (-.003, .00852), (.004, .00852),
        (.0076, .0066), (.0085, .0041), (.0085, .00252), (.00672, .00252)], 12)
    boot = slide("Spiral", "ColumnLoom")
    boot.revolve(GLAND, Y, [(-.009, .0067), (-.003, .0074), (0., .0061),
                            (.009, .0059), (.150, .0059)], 12)
    pin = RETURN + .014*Y
    boot.bar(RETURN + .0072*Y, pin, .00224, 12)
    boot.bar(pin - .003*Z, pin + .022*Z, .00365, 12)
    boot.revolve(pin + .034*Z + .002*X, Y, [
        (-.004, .0129), (-.004, .016), (-.003, .0175), (.003, .0175),
        (.004, .016), (.004, .0129)], 18, True)
