"""Door binding and pre-split roof support. No lower upholstery passes through this module."""

import numpy as np

import airframe_map
from cabin_stations import RISE, station
from surfaces import X, Y, Z, unit


def ramp(x, start, end):
    """Smooth transition over a plain sheet, away from pressed fittings."""
    u = np.clip((x - start) / (end - start), 0., 1.)
    return u*u*(3 - 2*u)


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


def roof_land(points):
    """Use the cant rail datum, before the exterior tail shortening at the quarter light."""
    x, y, z = points.T
    land = airframe_map.map_point("Cabin", points)
    front = ramp(z, .468, .625)
    aft = ramp(z, .415, .695)
    w = ramp(y, -1.43, -1.08)*ramp(y, .85, .47)*(front + (aft-front)*ramp(-y, .27, .77))
    body_y, _ = airframe_map._body(y, z)
    roof_y, _ = airframe_map._cabin_roof(x, y, z)
    land[:, 1] = body_y + w*(roof_y-body_y)
    return land


def fit_liner(points):
    """Keep the pressed fields and turn each shoulder down onto its door channel."""
    x, y, z = points.T
    y -= .041 * ramp(y, .109, .204) * ramp(abs(x), .467, .36)
    edge = ramp(abs(x), .36, .48)
    body = roof_land(points)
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
        points[:] = roof_land(points)
        if name == 'QuarterRail':
            points[:, 0] -= np.sign(x)*.023*ramp(-points[:, 1], .67, 1.13)
    elif name == 'DoorTrim' and y < -.5:
        points[:, 2] += np.interp(points[:, 2], [-.406, .50], [.026, .119])
    else:
        lining(key, points)


def lining(key, points):
    """Upper lamp carrier and roof hardware only. Removed with the old headliner."""
    name = key.split('/')[2]
    x, y, z = points.mean(axis=0)
    if name == "Console":
        points[:, 2] += np.interp(points[:, 1], [-.818, -.785, -.710, -.57],
                                  [-.034, -.004, -.004, .0188])
    elif name in ("FloodLeft", "FloodRight", "Speaker", "SpeakerFlange",
                  "SpeakerWasher", "AnchorBase", "BeltAnchor", "Dome") or (
                      abs(x) < .14 and z > .49):
        # The rear dome has its own seating face on the downslope.
        points[:, 2] += -.004 if name == 'Dome' else (-.034 if y < -.66 else .0188)
    points[:, 2] += RISE


def pieces(blocks):
    """Keep separate normal islands of a casting together, including both end caps."""
    parent = list(range(len(blocks)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    seen = {}
    for i, block in enumerate(blocks):
        for vertex in block.round(8):
            neighbour = seen.setdefault(tuple(vertex), i)
            if neighbour != i:
                parent[root(i)] = root(neighbour)
    groups = {}
    for i in range(len(blocks)):
        groups.setdefault(root(i), []).append(i)
    return groups.values()


def reshape(mesh, transform, *, by_piece=False):
    """Recalculate normals only for deformed sections. Keep hard splits on returns."""
    from surfaces import weighted_normals

    blocks = mesh.points
    groups = pieces(blocks) if by_piece and len(blocks) > 1 else ([i] for i in range(len(blocks)))
    starts = np.cumsum([0] + [len(block) for block in blocks])
    for group in groups:
        whole = np.concatenate([blocks[i] for i in group])
        transform(whole)
        start = 0
        for i in group:
            points = blocks[i]
            new = whole[start:start + len(points)]
            deformed = np.ptp(new - points, axis=0).max() > 1.e-8
            points[:] = new
            if deformed:
                mesh.normals[i] = weighted_normals(points, mesh.faces[i] - starts[i])
            start += len(points)


def install_upper(assembly):
    """Compatibility with the pre-split roof. Lower trim is authored independently."""
    for key, mesh in assembly.meshes.items():
        if key.startswith("Cabin/Lining/"):
            reshape(mesh, lambda p, key=key: fit_lining(key, p), by_piece=True)
        elif key.startswith("Cabin/WindowReveals/Windscreen/"):
            reshape(mesh, lambda p, key=key: fit_post(key, p), by_piece=True)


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
