"""Fit the cabin soft trim between the published station planes and opening lips."""

import numpy as np

from airframe_map import map_point, rigid_matrix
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
    """The seal is already in glass coordinates. The post caps follow the old tooling."""
    part = key.rsplit('/', 1)[-1]
    # The black inserts share the seal material. Seat them in the
    # moving nozzle frame, leaving the glazing seals on their rings.
    if part == "HardRubber" and np.ptp(points, axis=0).max() < .10:
        points += (.002*Y + .094*Z if points[:, 2].mean() > .37 else .077716*Y + RISE*Z)
        return
    if part in ('Shroud', 'HardRubber', 'HeaderReturn', 'HeaderSeal'):
        return
    if part in ('PostCover', 'PostFlange'):
        return
    # Carry complete vent bodies without stretching their circular mouths.
    z = points[:, 2].mean()
    points += (.002*Y + .094*Z if z > .37 else .077716*Y + RISE*Z)
    if part == 'VentFlanges':
        x = points[:, 0]
        x -= np.sign(x)*.018*ramp(abs(x), .461, .512)


def fit_liner(points):
    """Keep the pressed fields and turn each shoulder down onto its door channel."""
    x, y, z = points.T
    y -= .041 * ramp(y, .109, .204) * ramp(abs(x), .467, .36)
    edge = ramp(abs(x), .36, .48)
    body = map_point("body", points)
    x += edge*(body[:, 0] - x)
    y += edge*(body[:, 1] - y)
    z += RISE + edge*(body[:, 2] - z - RISE)
    # Continue the last draw to the front edge of the rear glass.
    aft = ramp(-y, .91, 1.20)
    y += aft*(-.20 + .055*edge)
    z += .062*aft*(1 - edge)
    # The upper aft corners are tucked under the rear glass retainer.
    y += .055 * ramp(-y, 1.26, 1.42) * ramp(abs(x), .36, .42)
    x -= np.sign(x)*.018*ramp(-y, .92, 1.30)*ramp(abs(x), .33, .415)
    y += .022*ramp(-y, 1.28, 1.40)
    # The backing is hidden. Its upper surface only needs to clear the
    # tray and folded return, including the rolled forward corners.
    # Clearance for the port and starboard round bezels in the shoulders.
    relief = ramp(abs(x), .355, .425)*ramp(abs(x), .483, .445)
    relief *= ramp(abs(y+.506), .093, .036)
    z += .023*relief*ramp(z, .635, .68)
    # Press the central lamp recess up between the belt guide and FS76.
    tray = ramp(abs(x), .165, .063)
    # Retain a transverse course on the height datum between the dome
    # and the rear fixing, so the pocket cannot lift the whole station.
    course = tray * ramp(abs(y+.840), .044, .002)
    y += (station(76) + .840)*course
    z -= .0031*course
    z += .030*tray*ramp(abs(y+.75), .068, .035)
    upper = np.interp(y, [-1.205, -1., -.70, -.5, -.2, .04, .12, .20, .25],
                      [.674, .675, .739, .774, .797, .795, .772, .747, .725])
    upper -= np.interp(abs(x), [.30, .4, .45, .49, .52], [0, .012, .028, .057, .084])
    # Compress the backing smoothly under the skin. A hard clamp leaves
    # a row of zero-area faces when the hidden flange turns vertical.
    z -= .006 * np.logaddexp(0., (z - upper)/.006)

    # Fit the lip of the shoulder to the rail and the quarter apron.
    # These offsets apply below the pressed fields, at both door tops.
    rail = ramp(abs(x), .354, .412)*ramp(z, .689, .638)*ramp(y, .188, .155)
    aft = np.interp(y, [-1.347, -1.32, -1.298, -1.246, -1.176, -1.10, -1.015, -.94, -.88, -.66, -.60],
                    [-.005, -.011, -.016, -.015, -.010, -.009, -.017, -.009, -.006, -.004, 0.])
    nose = np.interp(y, [.016, .039, .058, .080, .100, .125, .151],
                     [0., .006, .011, .010, .007, .002, -.002])
    nose += np.interp(y, [.089, .112, .124, .133, .14, .15], [0., .002, 0., -.002, -.001, .001]) * (x < 0)
    x += np.sign(x)*rail*(aft + nose)
    z += rail*np.interp(y, [-1.35, -1.30, -1.246, -1.176, -1.10, -1.015, -.94, -.59,
                             -.50, -.45, -.43, .059, .095, .107, .122, .132, .142, .15],
                         [0., .002, .005, -.002, -.003, -.004, 0., 0.,
                          .002, .002, 0., 0., -.004, -.005, -.001, -.003, -.008, -.009])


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
    if name == 'Headliner':
        fit_liner(points)
    elif (name in ("Liner", "AnodizedBlack", "Yoke") and .42 < abs(x) < .495
          and abs(y + .506) < .016 and abs(z - .582) < .018):
        # The black side outlets are circular. The 0399/0400/0405 rays
        # meet higher than the roof shoulder allows for the full mouth.
        points += np.array([-.020*np.sign(x), 0., .102])
    elif name in ('VisorRail', 'SunVisors', 'VisorHinges') or (
            z > .43 and y > .14 and (abs(x) < .392 or name == 'DoorTrim')
            and name not in ('JambRoll', 'JambWelt', 'SealBead', 'DoorFrame', 'SealStitch', 'FrameRivets')):
        points += .002*Y + .101*Z
    elif name in ('JambRoll', 'JambWelt', 'SealBead', 'DoorFrame', 'SealStitch', 'FrameRivets'):
        # The vinyl stays on the post as the window swings out. Keep
        # the welt, domed heads and stitches on the same curved land.
        px, py, pz = points.T
        t = ramp(py, -.14, .089)
        slide = np.interp(pz, [.16, .235, .36, .415, .49],
                          [.065, .084, .072, .061, .068])
        slide += .025*ramp(.40-pz, .05, .22) if x > 0 else 0.
        py += t*slide - (1-t)*.041
        px += np.sign(px)*.025
        # Return the fixed welt just inboard of the moving seal.
        pinch = np.maximum(abs(px)-.494, 0.)
        px -= np.sign(px)*pinch*.88*ramp(pz, .391, .469)
        if name == 'DoorFrame':
            py += .024*ramp(py, .132, .197)
            px -= np.sign(px)*np.maximum(abs(px)-.496, 0.)*.84*ramp(pz, .22, .305)
        pz += .115
    elif name == 'QuarterRail' or (abs(x) > .26 and z > .42 and y < .189):
        points[:] = map_point('body', points)
        if name == 'QuarterRail':
            points[:, 0] -= np.sign(x)*.023*ramp(-points[:, 1], .67, 1.13)
    elif name == 'DoorTrim' and y < -.5:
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
    elif z > .46 and y > .10:
        points += .002*Y + .101*Z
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
