"""Fit the cabin soft trim between the published station planes and opening lips."""

import numpy as np

from cabin_map import map_point, rigid_matrix
from cabin_stations import RISE, lining, station
from surfaces import X, Y, Z, unit


def ramp(x, start, end):
    """Smooth transition over a plain sheet, away from pressed fittings."""
    u = np.clip((x - start) / (end - start), 0., 1.)
    return u*u*(3 - 2*u)


def floor_rise(points):
    """The forward deck is level. Turn up from the bench into the cargo floor."""
    points[:, 2] += RISE + (.157 - RISE)*ramp(points[:, 1], -.88, station(90))


def fit_leaf(key, points):
    """Keep the latch and pull rigid on each upholstered moving leaf."""
    part = key.rsplit('/', 1)[-1]
    if part in ('DoorSeal', 'WindowRubber') or (
            part == 'WindowTaupe' and points[:, 2].min() > .18):
        return
    side = np.sign(points[0, 0])
    if part in ('AnodizedBlack', 'Chrome', 'Yoke', 'Latch', 'BluedSteel'):
        pivot = (side*.49, -.379, .138) if part in ('AnodizedBlack', 'Chrome', 'Yoke') else (
            side*.457, .191, -.090)
        motion = rigid_matrix("body", pivot)
        points[:] = points @ motion[:3, :3].T + motion[:3, 3]
        points[:, 0] += side*.0068
        return
    course = points[:, 1].copy()
    points[:] = map_point('body', points)
    x, y, z = points.T
    x += side * .0068
    # Trim both upholstered ends on one plane. A pointwise skin
    # transform here would drive the curved ledge through the fixed one.
    if part in ('WindowLedge', 'DoorCards'):
        y += ramp(course, .222, .310)*(course - .103 - y)
    # The rear edge of the card must clear the fixed B trim.
    y += .010 * ramp(-y, .494, .557)
    if part == 'WindowLedge':
        x += side * .0132 * ramp(.505 - abs(x), 0., .016)
        z -= .012*ramp(.24 - z, 0., .06)
    if part == 'DoorCards':
        # The back of the card is behind its decorative surface.
        inner = abs(x) < .522
        x[inner] = side * np.minimum(abs(x[inner]), .50165)
    if part == 'WindowLedge':
        # The metal sill follows WL zero. Turn down to cover the card at the aft end.
        z += (.277 - np.interp(y, [-.56, -.461, -.24, .015, .216],
                               [.249, .266, .266, .263, .259])) * ramp(z, .162, .247)


def fit_post(key, points):
    """Only the panel-side outlet hardware travels with the lower ledge."""
    part = key.rsplit('/', 1)[-1]
    if part != 'Shroud' and (part != 'HardRubber' or np.ptp(points, axis=0).max() < .10):
        points += .077716*Y + RISE*Z


def quarter(points):
    """Rear upholstery spans at the window line, including the woven pieces."""
    x, y, z = points.T
    width = np.interp(y, [-1.334, station(90), -1.019, station(73), -.613],
                      [.422, .4445, .464, .48895, .47625])
    old = np.interp(y, [-1.334, -1.28, -1.171, -1.019, -.613],
                    [.400, .417, .430, .439, .444])
    # The insert is inset in the vinyl, flush at the width datum.
    rise = ramp(z, .032, .078)
    x += np.sign(x)*(width - old + (.0016 - .00135*rise) *
                     ramp(y, -1.01, -.9)*ramp(y, -.613, -.715))
    floor_rise(points)


def ledge_joint(points, name):
    """Seat the vinyl and shelf on one section along the fixed side of the door."""
    x, y, z = points.T
    if name == "KickWall":
        end = ramp(y, .310, .56)
        y += -.101 + (.101 + .077716)*end
        z += RISE - .035 * (1 - end) * ramp(z, -.16, .095)
        # The top of the kick wall follows the underside of the shelf.
        # Keep a millimetre of engagement through the curved sections.
        lift = np.interp(y, [.209, .261, .322, .3905, .462, .530, .590, .635, .670, .704, .745],
                         [.040, .036, .026, .010, -.016, -.0145, -.005, .003, .009, .016, 0.])
        z += lift*ramp(z, .114, .204)
        return

    # Take up the extra run between the jamb split and the foot of
    # the post. Keep the nose directly under the post.
    z += .016*ramp(y, .364, .310) + RISE - .035*(1 - ramp(y, .310, .56))*ramp(z, -.16, .095)
    x += np.sign(x)*.02065*ramp(y, .505, .33)
    # Pick up the extra width of the copilot outlet surround at the firewall.
    x += .006*ramp(x, .511, .526)*ramp(y, .504, .560)
    y[:] = np.interp(y, [.310, .340, .402, .560, .605], [.209, .394, .470, .637716, .682716])


def fit_lining(key, points):
    """Transport fixed hardware by its parent and trim the moving/fixed parting line."""
    name = key.split('/')[2]
    x, y, z = points.mean(axis=0)
    if name == 'DoorTrim' and y < -.5:
        points[:, 2] += np.interp(points[:, 2], [-.406, .50], [.026, .119])
    elif y < -.61 and abs(x) > .285 and z < .32:
        quarter(points)
    elif name in ('SillRiser', 'Sills', 'SillsMetal', 'Welt', 'Threshold'):
        y0 = points[:, 1].copy()
        points[:, 1] += np.interp(y0, [-.59, -.385, .33], [-.004, -.026, .031])
        points[:, 2] += np.interp(points[:, 2], [-.55, -.503, -.478, -.395],
                                  [RISE, .104, .083, .012])
        if name == 'SillRiser':
            # Sink the carpet return into the sloping section, below
            # the bright threshold, without pulling the sill down.
            foot = ramp(points[:, 2], -.414, -.432)
            points[:, 2] -= foot*np.interp(y0, [-.59, -.39, .052, .329],
                                            [.002, .004, .014, .009])
            # Follow the radiused front of the carpet lip into the firewall.
            turn = foot * np.interp(y0, [-.38, .052, .329], [0., .002, .0045])
            turn *= np.interp(abs(points[:, 0]), [.44, .45], [1., -.74])
            points[:, 0] += np.sign(x)*turn
            points[:, 2] -= .65*turn
    elif name in ('KickWall', 'ForwardLedge', 'SillBead'):
        ledge_joint(points, name)
    else:
        lining(key, points)
        floor_rise(points)


def door_returns(assembly, rims):
    """Bridge the skin flange to the upholstery, leaving the parting gap on the leaf."""
    for side, tag in ((-1, 'Left'), (1, 'Right')):
        # All coordinates below are taken directly from the new skin rings.
        path = rims['flange'+tag]
        outward = side * X
        normal = unit(np.cross(path, np.roll(path, -1, axis=0)).sum(0))
        tangent = unit(np.roll(path, -1, axis=0) - np.roll(path, 1, axis=0))
        radial = unit(np.cross(normal, tangent))
        # Turn towards the aperture, regardless of path winding.
        if np.mean(np.sum(radial*(path.mean(0)-path), axis=1)) < 0:
            radial = -radial
        from canopy import surround
        part = assembly.group("Cabin/Frame")
        surround(part("WindowTaupe", "DoorBinding"), path, radial,
                 np.broadcast_to(outward, path.shape),
                 [(-.009, .001), (.002, .001), (.004, -.004), (0., -.010),
                  (-.007, -.012), (-.012, -.006)][::-1 if normal @ outward > 0 else 1], closed=True)
