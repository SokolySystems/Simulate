"""Shared switch banks and fittings from the owner's 0393–0413 details."""

from contextlib import contextmanager

import numpy as np
import switchgear
import panel_sheet
import panel_metal
from drive import recessed
import static_source
from flap_gate import switch_bank
from pxr import UsdGeom
from skin_mesh import patch
from surfaces import X, Y, Z, knurl_grip, retaining_screw, rounded

FACE = .595
# 0407 rays intersect the 0411 and 0410 dimmer legends respectively
# 1.14 and 1.42 mm proud of the common strip. The toggles sit on
# their own backing. Keep the shaft stops and the master bank fixed.
DIMMER_FACE = FACE - .00123
DIMMER_INK = DIMMER_FACE - .00035
AVIONICS = -.23355, -.0734  # Middle of the avionics switch, across and up.
PATH = "Cabin/InstrumentPanel/Placards/"


@contextmanager
def inclined_fascia(assembly, lid_angle=0.):
    """Rotate the lower bank, lettering and slides together about the throttle row.

    0411–13 locate the top and bottom flap fasteners at Y=611 and
    604 mm, 51 mm apart vertically. The grey sheet stays vertical.
    """
    start = {name: len(mesh.points) for name, mesh in assembly.meshes.items()}
    yield
    angle = np.arctan2(7.5, 51)
    along = Y * np.cos(angle) - Z * np.sin(angle)
    basis = np.array([X, along, np.cross(X, along)])
    origin = FACE * Y - .066 * Z
    offset = origin + .015 * Y - origin @ basis

    def mount(points):
        # Centre the formed rail on the dimmer and throttle mounts (0407).
        # End brackets pick up the breaker bank (0394/0408/0410) and the
        # flap gate (0396/0409). Use the same fixture for joint origins.
        x = np.asarray(points)[..., 0]
        stations = [-.15, -.12, 0., .062, .10, .145, .20, .28, .46]
        shift = .001 * np.stack([
            np.interp(x, stations, [-.24, -.47, -.47, -.47, -.71, .11, 1.31, .37, 19.56]),
            np.interp(x, stations, [1.38, 2.08, 2.08, 2.08, 1.92, 2.95, 4.55, 5.95, 10.95]),
            np.interp(x, stations, [-1.75, .38, 1.59, 1.59, .34, -.78, -.79, -.42, .06]),
        ], axis=-1)
        return (points + shift) @ basis + offset

    for name, mesh in assembly.meshes.items():
        first = start.get(name, 0)
        if first == len(mesh.points):
            continue
        for points, normals in zip(mesh.points[first:], mesh.normals[first:], strict=True):
            points[:] = mount(points)
            normals[:] = normals @ basis
        material, role, joints, text = assembly.metadata[name]
        if joints:
            aligned = []
            for key, anchor, axis, scale, slide in joints:
                vector = axis @ basis
                if key == "glove_box":
                    pin = mount(anchor + .071*X) - mount(anchor - .071*X)
                    vector = pin / np.linalg.norm(pin)
                    if lid_angle:
                        # Inspection layers use the same rigid motion as the runtime.
                        preview_lid(mesh, mount(anchor), vector, lid_angle + .087)
                        continue
                aligned.append((key, mount(anchor), vector, scale, slide))
            assembly.metadata[name] = material, role, aligned, text


def preview_lid(mesh, pivot, axis, angle):
    """Rotate the diagnostic copy about the mounted pin, not the unraked pattern."""
    x, y, z = axis
    cross = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    turn = np.eye(3) + np.sin(angle)*cross + (1-np.cos(angle))*(cross @ cross)
    for points, normals in zip(mesh.points, mesh.normals, strict=True):
        points[:] = (points-pivot) @ turn.T + pivot
        normals[:] = normals @ turn.T


def washer(part, x, z, radius=.0057, y=.6064, boss=0.):
    centre = np.array([x, y + panel_sheet.setback(x, z), z])
    if boss:
        # Raised seat underneath the cup on the two starboard returns.
        part("Panel", "WasherSeats").bar(centre, centre+boss*Y, radius*1.13, 16)
    # Frosted nylon with a countersunk steel head below the top rim.
    profile = [(0, 1.08), (.0012, 1.09), (.0019, .97), (.0019, .63),
               (.0008, .48), (0, .48)]
    part("Cup", "Washer").revolve(centre, -Y, [(d, radius * r) for d, r in profile], 18, True)
    angle = np.remainder(.711+467*x-356*z,np.pi/2)
    recessed(part,centre,angle,.567*radius,"TurnedSteel","CupHeads",flush=True)


def label(assembly, name, text, x, z, w, h=.007, y=FACE - .00035):
    assembly.display(PATH + name, (x, y, z), w, h, text)


def centre_outlet(part):
    """The two unequal sockets and domed fasteners on the centre sheet, 0411–13."""
    c = np.array([-.04464, panel_sheet.FRONT, .04094])
    part("BlackGloss").revolve(c, -Y, [
        (-.00025, .01227), (.00155, .01227), (.00218, .01195), (.00242, .01131),
    ], 40)
    # The light of a vertex is traced along rays of its own number. A part that turns is written
    # next to the mesh it was cut from, so that all that follow keep theirs.
    part("BlackGloss", "PanelDimmer")
    for sign, width, height, corner in ((1, .0113, .0049, .0023), (-1, .0148, .0067, .0009)):
        p = c + sign * .00462 * Z - .00242 * Y
        part("Blue").box(p, (width + .0011, .00042, height + .0011), corner + .0005, 4)
        part("Brushed").box(p - .00018 * Y, (width, .00025, height), corner, 4)
        part("HardRubber").box(p - .00030 * Y, (width - .001, .00018, height - .001),
                               corner - .00044, 4)
        shelf = p - .00043 * Y - (.00145 if sign < 0 else 0.) * Z
        part("Alloy" if sign > 0 else "Blue").box(
            shelf, (width - .0016, .00016, .0009 if sign > 0 else .002), .00036)
    for u in (-1, 1):
        for v in (-1, 1):
            p = c + (.01114 * u + .00022 * v) * X + (.01130 * v - .0001 * u + .00011) * Z
            part("Charcoal" if u == v == -1 else "Fasteners").revolve(
                p, -Y, [(-.0001, .00252), (.00046, .00246), (.00103, .00184), (.00131, .00084)], 16)


def usb(part, x, z, spacing=.008):
    c = np.array([x, .6064 + panel_sheet.setback(x, z), z])
    # The chromed socket inserts project 5 mm behind the escutcheon.
    part("BlackGloss").bar(c, c - .005 * Y, .015)
    for i, w in enumerate((.010, .014)):
        p = c + (.5 - i) * spacing * Z - .005 * Y
        part("Brushed").box(p, (w + .002, .001, .006), .002)
        part("HardRubber").box(p - .0006 * Y, (w, .001, .0048), .0015)
        part("Blue").box(p - .0012 * Y, (w * .85, .0006, .0015), .0005)
    for u in (-1, 1):
        for v in (-1, 1):
            retaining_screw(part, c + .012 * (u * X + v * Z), -Y, .0014, seated=True)


def fittings(assembly, part):
    # Black folded return and large nylon screw at the end of the two strips.
    # The washer sits on the rolled edge. The return then tapers
    # outboard to clear the left end of the breaker legend (0394).
    sections = []
    for z, face in ((-143, -479), (-28, -476), (-12, -475.8), (10, -476),
                    (17, -482), (20, -488), (173, -488)):
        section = [(-496, 590), (-495, 587), (-493, 586.5), (face - 3, 586.5),
                   (face - 1, 587), (face, 589), (-489 if z >= 20 else -483, 608), (-487 if z >= 20 else -484, 617),
                   (-494, 617), (-496, 615)]
        sections.append([(x, y, z) for x, y in section])
    edge = part("Crackle", "LeftReturn")
    edge.loft(.001 * np.array(sections))
    # Vertical reveal behind the moulded air outlet. The rolled
    # inner edge overlaps the flat panel, just clear of the breaker bank.
    edge.box((-.492, .594, .065), (.008, .016, .105), .0035, 3, bevel=.0015)
    part("Panel", "PortReveal").box((-.486, .610, .067), (.013, .006, .110), .0008, 3)
    # The exposed screw through the short corner strap in 0393.
    edge.box((-.494, .580, .119), (.021, .014, .044), .003, 3)
    retaining_screw(part, np.array([-.491, .573, .119]), -Y, .005, seated=True)
    # The trailing edge of the fold turns under the sheet.
    # Keep the longitudinal web behind the sheet. A broad forward
    # flange hides the S of SPARE in the oblique view of 0394.
    edge.box((-.490, .613, .015), (.010, .006, .316), .0015, 2)
    part("Crackle", "LeftReturn").box((-.479, .611, -.087), (.029, .022, .115), .004)
    washer(part, -.48265, -.0121, radius=.0050, y=.5836)
    part("Crackle", "LeftReturn").box((-.476, .590, -.146), (.040, .038, .020), .008, 4, bevel=.005)
    for x in (-.3679, -.2392, -.11332, -.00374):
        washer(part, x, np.interp(x, [-.36788, -.2392, -.11332, 0], [-.0196, -.02085, -.02075, -.02137]))
    for x, z in ((.18168, -.01992), (.22814, -.02113), (.24206, -.02060),
                 (.32825, -.01911), (.41552, -.01905)):
        washer(part, x, z)
    for x in (-.328, -.229, -.113, .0):
        washer(part, x, .291 if abs(x) < .32 else .283, .004)
    for x, z in ((.181, .294), (.288, .291), (.393, .2758)):
        if x > .38:
            washer(part, x, z, .00525, y=.6064 - panel_sheet.setback(x, z), boss=.011)
        else:
            washer(part, x, z, .00485, y=.6044 + .007*(x-.393) - panel_sheet.setback(x, z), boss=.004)
    for x, z in ((-.0065, .180),
                 (-.0017, .085), (.181, .181), (.18122, .06013), (.18156, .04434)):
        washer(part, x, z)
    washer(part, .484, .1829, .0053, .6031 - panel_sheet.setback(.484, .1829), boss=.010)
    # The folded end rises outboard. The flange and the round-over are
    # different surfaces, with the two screw heads on the recessed land.
    # The fold ends level with the washer under the falling cowl shoulder.
    flange = part("Crackle", "RightReturn")
    spine = np.array([[.4959, .616, -.140], [.4989, .616, -.078],
                      [.499, .61892, -.004], [.505, .6214, .045],
                      [.493, .618, .08712], [.489, .612, .134],
                      [.485, .608, .167], [.483, .605, .180]])
    flange.sweep(spine + [-.001, .007, 0], 1., Y, section=rounded(.014, .036, .003, 3))
    flange.sweep(spine + [.008, -.0015, 0], 1., Y, section=rounded(.019, .010, .004, 4))
    # The top fastening sits on a short ear turned aft over the
    # outlet shoulder, well clear of the lower pair on the main fold.
    ear = np.array([[.495, .609, .140], [.490, .591, .134],
                    [.487, .577, .124], [.487, .575, .107], [.492, .593, .094]])
    # Solid return into the jamb behind the ear. The open channel
    # otherwise shows as two prongs against the light vacuum forming.
    flange.loft([[(x, y, z) for y, z in [(.575, .108), (.577, .124),
                  (.591, .134), (.611, .140), (.618, .093), (.595, .095)]]
                 for x in (.496, .487)])
    flange.sweep(ear, 1., X, section=rounded(.013, .005, .002, 2))
    retaining_screw(part, np.array([.4875, .569, .109]), radius=.003, seated=True)
    washer(part, .50127, -.00304, .0038,
           .61687 - panel_sheet.setback(.50127, -.00304), boss=.004)
    washer(part, .504, .08985, .0038, .614 - panel_sheet.setback(.504, .08985))
    # Butt joints below the column cups, measured at both ends on the
    # curved sheet. The port pair straddles the cable exit.
    for x, top in ((-.247, .013), (-.2211, .014), (.2377, .0065)):
        zs = np.linspace(panel_sheet.BOTTOM, top, 6)
        path = [(x, panel_sheet.FRONT + panel_sheet.setback(x, z) - .00033, z) for z in zs]
        part("Retainer").sweep(np.array(path), .0002, Y, 6)
    service_panel(assembly, part)


def service_panel(assembly, part):
    """The three accessories have distinct mounting depths on the curved end sheet."""
    # The two columns of plate centres line up only in a straight-on view.
    # Fit the label and four plate screws from 0411–13. Reserve 0393/97 for checks.
    trim = np.array([.44001, .613145, .1795])
    along = np.array([1., .053, -.0145])
    along /= np.linalg.norm(along)
    normal = np.array([-.053, 1., 0.])
    normal /= np.linalg.norm(normal)
    part("PaintedIvory", "ServiceLabel").box(trim + .00045 * normal, (.0559, .0009, .02626),
                                       .002, 4, (along, normal, np.cross(along, normal)))
    # Back the tag to the curved panel rather than leaving its outboard edge floating.
    part("PaintedIvory", "ServiceMount").box(trim + .0031*normal, (.055, .0046, .0254),
                                        .0018, 3, (along, normal, np.cross(along, normal)))
    # Generic inspection tag on the tilted sheet. Leave equipment IDs off.
    up = np.cross(along, normal)
    for i, (line, w) in enumerate((("SERVICE RECORD", .035), ("INSPECTION COMPLETE", .042),
                                   ("CHECK BEFORE USE", .031), ("SEE LOG FOR DETAILS", .041))):
        path = PATH + "ServiceLine" + str(i)
        origin = trim + (.008 - i*.0054)*up - .00012*normal
        assembly.meshes[path].add([
            origin + u*w*along + v*.003*up
            for u,v in ((-.5,-.5),(.5,-.5),(.5,.5),(-.5,.5))
        ], [(0, 1, 2), (0, 2, 3)])
        assembly.metadata[path] = "PaintedIvory", "display_surface", (), line
    centre_outlet(part)
    usb(part, .43764, .04511, .0095)
    c = np.array([.44008, .61439, .13962])
    part("HardRubber").box(c + .0008 * Y, (.033, .003, .0505), .002)
    part("Blue").box(c - .0006 * Y, (.031, .0008, .049), .002)
    for sign in (-1, 1):
        for level in (-1, 1):
            screw = c + sign * (.01314 * X - .00053 * Y) + .02206 * level * Z
            retaining_screw(part, screw, radius=.002, seated=True)
    part("BlackGloss").revolve(c, -Y, [(.001, .012), (.008, .012), (.012, .010)])
    part("HardRubber").box(c - .013 * Y, (.009, .006, .024), .003)

    # Keep the remote's indicator lenses and the spring toggle distinct.
    c = np.array([.43583, .61465, .09080])
    along = np.array([1., .0365, 0.])
    along /= np.linalg.norm(along)
    part("AnodizedBlack").box(c + .0016 * Y, (.03954, .0032, .03166),
                               .0015, 3, (along, np.cross(Z, along), Z))
    for sign in (-1, 1):
        retaining_screw(part, c + .0237 * sign * along, radius=.0026, seated=True)
    pivot = c - .009 * X + .00175 * Z
    part("Chrome").bar(pivot, pivot - .0022 * Y, .0039, 6)
    part("RedJewel").bar(pivot - .002 * Y, pivot - .006 * Y, .0022, 16)
    for i in range(7):
        a = 2 * np.pi * i / 7
        p = c + .010 * X + .002 * Z + .004 * (np.cos(a) * X + np.sin(a) * Z)
        part("Alloy").bar(p + .001 * Y, p - .00015 * Y, .00086, 8)
    for x, paint in ((.43284, "WhiteJewel"), (.43854, "AlertGreen")):
        p = np.array([x, .6152, .08551])
        part(paint).bar(p, p - .002 * Y, .00225, 16)
    label(assembly, "BeaconRemote", "ALERT STATUS", .43584, .07961, .029, .0046, .61392)


def sleeve(mesh, front, outside, opening, radius, depth):
    """A plate of `depth` with an opening through it, its land at `front`."""
    land = (outside[0] - opening[0]) / 2
    outer, inner = [front + np.outer(u, X) - np.outer(v, Z) for u, v in (
        rounded(*outside, radius, 3).T, rounded(*opening, radius - land, 3).T)]
    back, well = outer + depth * Y, inner + depth * Y
    for bands in ((outer, back), (back, well), (well, inner), (inner, outer)):
        mesh.loft(bands, caps=False)


def pierced_box(mesh, center, size, radius, axes, bevel, opening):
    """A box with a rolled front edge and `opening`, a loop on its face, cut through."""
    x, y, z = axes
    w, d, h = size
    rings = [center + depth * y + np.outer(u, x) - np.outer(v, z) for depth, (u, v) in (
        (-d / 2, rounded(w - 2 * bevel, h - 2 * bevel, radius - bevel, 3).T),
        (-d / 2 + bevel, rounded(w, h, radius, 3).T), (d / 2, rounded(w, h, radius, 3).T))]
    behind = opening + d * y
    mesh.loft(rings, caps=False)
    mesh.loft((behind, opening), caps=False)
    patch(mesh, rings[0], [opening], (0, 2))
    patch(mesh, rings[-1], [behind], (0, 2), flip=True)


def rocker(assembly, part, name, x, z, w, h, paint):
    """A switch as a part of its own, drawn on, with its upper end pressed in."""
    paddle = part(paint, name)
    master = name != "AvionicsSwitch"
    pivot = np.array([x, .5961 if master else .593, z])
    switchgear.rocker(assembly, name, pivot, X, np.deg2rad(20 if master else 8))
    # The bank has a recessed master pair. Leave a clear throat
    # above the paddles when the upper faces tilt into the housing.
    if x < -.39:
        sign = np.sign(x + .4)
        frame = part("BlackGloss")
        frame.box((x, .597, z), (w + .0036, .006, h + .005), .002, 3)
        frame.box((x + sign * .0051, .593, z), (.0022, .008, h + .005), .001, 3)
        for edge in (-1, 1):
            frame.box((x, .591, z + edge * (h / 2 + .0015)),
                      (.0104, .008, .002), .0008, 3)
    else:
        frame = part("BlackGloss")
        frame.box((x, .5953, z), (w + .003, .0016, h + .0044), .001, 3)
        sleeve(frame, (x, .592, z), (w + .0036, h + .005), (w + .0006, h + .002), .002, .0035)
        # The white rocker has a raised upper land and a ribbed,
        # recessed lower thumb pad, seen edge-on in 0408.
        profile = [(.599, -.015), (.599, .015), (.592, .015),
                   (.5897, .0138), (.5883, .010), (.58745, .006),
                   (.5871, .0012), (.58725, -.001), (.5904, -.0027),
                   (.59106, -.014), (.5917, -.015)]
        paddle.loft([[(x + s*w, y, z + dz) for y, dz in profile] for s in (-.5,.5)])
        for dz in np.linspace(-.0128, -.0032, 10):
            q = np.array([x, .59019 - .064*dz, z + dz])
            paddle.bar(q - .46*w*X, q + .46*w*X, .00043, 6)
        return
    angle = np.deg2rad(10)
    y = np.cos(angle) * Y - np.sin(angle) * Z
    up = np.sin(angle) * Y + np.cos(angle) * Z
    p = np.array([x, .5961, z])
    paddle.box(p, (w, .017, h), .00085, 3, (X, y, up), .0004)
    for dz in np.linspace(-h * .411, h * .411, 20):
        q = p + dz * up - .0084 * y
        paddle.bar(q - .44 * w * X, q + .44 * w * X, .00032, 5)


def ignition(assembly, part):
    # The face is 23.4 mm proud, measured on the two concentric rims
    # in 0394 and 0408. Leave the printed collar on the bank.
    p = np.array([-.44898, FACE, -.07245])
    part("HardRubber").revolve(p, -Y, [(0, .0267), (.0009, .0267),
                                         (.0011, .0263), (.0011, .016)], 40)
    part("RimNickel", "KeyNut").bar(p - .001 * Y, p - .0064 * Y, .0155, 6)
    # Thin dished washer between the ignition hex and the knurled collar.
    part("Alloy").revolve(p, -Y, [(.0059, .0152), (.0069, .0154),
                                   (.0076, .0146), (.0076, .013), (.0059, .013)], 32, True)
    knurl_grip(part("SatinNickel", "Knurls"), p - .0064 * Y, -Y, .0137, .0115, teeth=34, rows=4)
    part("Brushed").revolve(p, -Y, [
        (.0174, .0136), (.0186, .0136), (.0204, .0131), (.0216, .0123),
        (.0226, .0109), (.0227, .0095), (.0221, .0091), (.0174, .0091)], 40, True)
    part("Retainer").bar(p - .018 * Y, p - .022 * Y, .0092, 28)
    part("RimNickel", "KeyFace").bar(p - .022 * Y, p - .0234 * Y, .0082, 28)
    part("HardRubber").box(p - .0236 * Y, (.002, .0006, .011), .0007)
    for text, angle in zip(("OFF", "R", "L", "BOTH", "START"), (165, 130, 87, 58, 17)):
        a = np.radians(angle)
        radial = np.cos(a) * X + np.sin(a) * Z
        along = np.sin(a) * X - np.cos(a) * Z
        key = PATH + "Ignition" + text
        # The two words sit closer to the flats than the single letters.
        dx, dr, span, height = {"BOTH": (.00010, -.00140, .0097, .00425),
                                "START": (.00039, -.00173, .0124, .0042)}.get(
                                    text, (0., 0., .00245*len(text)+.001, .004))
        assembly.display(key, np.zeros(3), span, height, text)
        points = assembly.meshes[key].points[0]
        line = p - .0013*Y + (.01845 + dr)*radial - .00152*Z
        points[:] = line + np.outer(points[:, 0]+dx, along) + np.outer(points[:, 2], radial)


def bank_face(z):
    """Depth of the tilted switch strip in lower fascia axes, measured in 0408 and 0410."""
    return .59233 + .046 * (z + .078)


def bank_text(assembly, name, text, x, z, width, height):
    """Ink lies on the shallowly raked overlay, independent of cap travel."""
    label(assembly, name, text, x, z, width, height)
    points = assembly.meshes[PATH + name].points[0]
    points[:, 1] = bank_face(points[:, 2])


def switches(assembly, part):
    ignition(assembly, part)
    # Lettered ALT and BAT below, from the left.
    for name, x in (("MasterAlternator", -.40082), ("MasterBattery", -.39182)):
        rocker(assembly, part, name, x, -.06978, .0083, .02895, "Orange")
    label(assembly, "Master", "MASTER", -.39804, -.04952, .0214, .005)
    bank_text(assembly, "Battery", "ALT  BAT", -.39812, -.09978, .0227, .0045)
    label(assembly, "MasterOn", "ON", -.41831, -.06672, .012)
    # Match the label plane separately from the ends of the switches.
    # The printed strip projects slightly more at the bottom.
    up = (Z + .046 * Y) / np.hypot(1., .046)
    # The avionics rocker sinks through the strip, within the plate around it.
    x, z = AVIONICS
    u, v = rounded(.0160, .0335, .0012, 3).T
    opening = np.stack((x + u, bank_face(z - v) + .00024, z - v), axis=1)
    pierced_box(part("Crackle", "SwitchStrip"), (-.2573, bank_face(-.073) + .00424, -.073),
                (.2586, .008, .093), .001, (X, np.cross(up, X), up), .00035, opening)
    # Drill centres and front faces in the inclined rail frame, mm.
    # G5 is a taller black plunger. The far-right ELT seat drops 2 mm.
    caps = ((-374.52, 588.06, -52.75), (-353.93, 587.96, -52.82), (-332.6, 588.38, -53.16),
              (-311.78, 588.5, -53.56), (-291.31, 588.93, -53.57), (-270.7, 589.28, -53.18),
              (-251.27, 585.29, -52.54), (-210.26, 588.46, -53.74), (-189.88, 587.96, -53.96),
              (-169.72, 587.93, -55.43))
    titles = ((-373.86, -41.64), (-353.32, -41.8), (-334.5, -39.67),
              (-312.96, -39.45), (-292.78, -39.46), (-271.74, -39.14),
              (-251.86, -38.33), (-210.23, -39.44), (-190.91, -41.3),
              (-169.4, -41.95))
    names = ("FLAP", "INST", "AVN\nBUS 1", "AVN\nBUS 2", "TURN\nCOORD",
             "INST\nLTS", "G5", "ALT\nFLD", "WARN", "ELT")
    for i, (text, amps) in enumerate(zip(names, ("10", "5", "15", "15", "5", "5", "5", "5", "5", "1"))):
        x, face, z = .001 * np.array(caps[i])
        p = np.array([x, bank_face(z) + .0017, z])
        switchgear.socket(part, p, i == 6)
        length = p[1] - face - .00016
        moving, joints = switchgear.breaker(assembly, switchgear.BANK[i], p, .0041)
        moving("Yoke" if i == 6 else "Bone", "Cap").revolve(p, -Y, [
            (.00399, .00472), (length - .00098, .00477),
            (length - .00028, .00471), (length, .00440), (length, .00391),
            (length - .00019, .00398)], 16)
        key = PATH + f"Breaker{i}"
        assembly.display(key, p - (length + .0002) * Y, .00555, .00495, amps)
        if i != 6:
            assembly.metadata[key] = "Bone", "display_surface", (), amps
        switchgear.attach(assembly, key, joints)
        title_x, height = titles[i]
        bank_text(assembly, f"Bus{i}", text, (title_x - .3) * .001, (height + .2) * .001,
                  .0166 if i in (3, 5) else .017, .0107 if "\n" in text else .0053 if i==0 else .0059)
    lighting_switches(assembly, part)
    bank_text(assembly, "AvionicsOn", "ON", -.25082, -.06472, .009, .005)
    rocker(assembly, part, "AvionicsSwitch", *AVIONICS, .0145, .030, "Ivory")
    bank_text(assembly, "Avionics", "AVIONICS", -.2328, -.04968, .025, .005)
    bank_text(assembly, "AvionicsMaster", "MASTER", -.23162, -.09986, .0227, .0047)
    for i, text in enumerate(("A/P", "A/P TRIM", "FS 210")):
        switchgear.autopilot(assembly, part, i)
        bank_text(assembly, f"AP{i}", text, (-.208, -.191, -.173)[i], -.0805,
                  (.013, .020, .015)[i], .0058)


def lighting_switches(assembly, part):
    """Toggle bodies, levers and separately printed legends on the lower bank."""
    studs = ((-374.13, 589.59, -93.57), (-353.98, 590.22, -93.24), (-333.38, 590.44, -92.61),
              (-313.42, 590.46, -92.62), (-292.84, 590.56, -93.11), (-271.69, 590.27, -93.16),
              (-251.47, 589.85, -93.12))
    tips = ((-374.97, 574.35, -98.21), (-353.78, 574.83, -88.11), (-333.77, 574.46, -98.03),
              (-313.11, 574.52, -97.72), (-292.97, 575.06, -98.33), (-272.37, 575.06, -97.88),
              (-251.54, 574.9, -98.66))
    # Printed baselines on the inclined bank, from 0408 with 0410
    # as the second sightline. TAXI and NAV share the LAND baseline.
    legends = ((-374.09, -79.46), (-353.78, -82.49), (-333.05, -82.39),
               (-313.52, -82.17), (-293.00, -81.85), (-273.57, -81.92),
               (-252.00, -79.65))
    off = ((-374.77, -107.61), (-354.39, -107.66), (-334.11, -107.70),
           (-313.42, -107.31), (-293.58, -107.18), (-271.98, -107.16),
           (-252.32, -107.28))
    bank_text(assembly, "Lights", "LIGHTS", -.31310, -.07643, .021, .0058)
    for i, text in enumerate(("FUEL\nPUMP", "BCN", "LAND", "TAXI", "NAV", "STROBE", "PITOT\nHEAT")):
        centre = .001 * np.array(studs[i])
        panel_metal.seat(part,centre,i)
        # The beacon alone is thrown upwards in 0408 and 0410.
        tip = .001 * np.array(tips[i])
        axis = tip - centre
        throw = -2 * np.arctan2(abs(axis[2]), -axis[1])
        lever = switchgear.toggle(assembly, switchgear.TOGGLES[i], centre, X, throw)
        panel_metal.bat(lever,centre,axis,"10" if i in (2,3) else "5")
        paired = i in (0, 6)
        bank_text(assembly, f"Light{i}", text, *(.001 * np.array(legends[i])),
                  .018, .0108 if paired else .0058)
        bank_text(assembly, f"Off{i}", "OFF", *(.001 * np.array(off[i])), .011, .0056)
    for x in (-.3432, -.286):
        part("Ivory").box((x, .59207, -.07557), (.039, .0002, .00077))
    for x in (-.3626, -.2666):
        part("Ivory").box((x, .59198, -.07673), (.0005, .0002, .0035))
    bank_text(assembly, "PumpOn", "ON", -.37888, -.06523, .011, .006)


def utility(assembly, part):
    knobs = (
        (-.05325, -.0671, None),
        (-.05286, -.11476, None),
        (.28009, -.04485, "CABIN HT"),
        (.27658, -.08604, "CABIN AIR"),
    )
    for i, (x, z, text) in enumerate(knobs):
        p = np.array([x, FACE, z])
        if i < 2:
            part("Brushed").bar(p, p - .006 * Y, .010, 6)
        else:
            part("Alloy").revolve(p, -Y, [(0, .0103), (.001, .0103), (.002, .009)], 24)
            # The bright castellated ring sits proud of a flat washer.
            t = np.arange(36) * (np.pi / 18)
            radial = np.outer(np.cos(t), X) + np.outer(np.sin(t), Z)
            teeth = np.where(np.arange(36) % 3, .0088, .0081)[:, None]
            part("TurnedCollar", "Collars").loft([p - d * Y + radial * r for d, r in
                                                  ((.002, teeth), (.0048, teeth), (.0056, .0079))])
            part("Chrome").revolve(p, -Y, [(.005, .0072), (.006, .0072), (.007, .0058)], 24)
        tip = p - (.0177, .01818, .0257, .03699)[i] * Y
        part("TurnedCollar", "Spindles").bar(p, tip, .0032)
        if i < 2:
            # Recessed silver end and radiused skirt, seen obliquely
            # in 0407. Keep the inner spindle on the measured axis.
            # A hand turns the end and the skirt of the upper knob apart.
            end, skirt = ("RadioDimmer", "PanelDimmer") if i == 0 else ("KnobCaps", None)
            part("BlackGloss", skirt).revolve(tip, -Y, [
                (-.004, .0121), (-.002, .01291), (.001, .01341), (.003, .01304),
                (.006, .0118), (.0105, .0101), (.0128, .0087), (.013, .0065)], 32)
            part("SatinNickel", end).revolve(tip, -Y, [(.012, .0073), (.014, .0071),
                                               (.0153, .00655), (.0156, .00595)], 24)
            part("SatinNickel", "KnobCaps")
        else:
            part("BlackGloss").revolve(tip, -Y, [
                (-.016, .0066), (-.012, .0079), (0., .0083), (.0005, .0132),
                (.002, .0146), (.005, .0143), (.008, .011), (.010, .0083)], 20)
            part("SatinNickel", "KnobCaps").revolve(tip, -Y, [
                (.0098, .0075), (.0145, .0075), (.0157, .0067),
                (.0157, .0059), (.01535, .0055)], 20)
        if i == 0:
            # Exposed locating pin below the upper skirt in 0407.
            stop = np.array([-.05256, DIMMER_FACE, -.0789])
            part("Brushed").bar(stop, stop - .0004*Y, .00162, 12)
            part("Brass").bar(stop-.0004*Y, stop-.00065*Y, .00118, 12)
        if i < 2:
            # A dot before the upper legend and a ring before the lower, as a small and a
            # large mark in figure 7-2 of 172SPHUS05: the end of the knob and its skirt.
            centre = np.array([-.07222, DIMMER_INK, -.04696]) if not i else np.array([-.08278, DIMMER_INK, -.09208])
            part("Ivory").bar(centre, centre - .0002 * Y, .00084, 14)
            part("Ivory").revolve(centre - .0049 * Z, -Y,
                                  [(0, .0014), (.0002, .0014), (.0002, .00084), (0, .00084)], 16, True)
            label(assembly, f"Bright{i}", "B\nR\nT", x - (.01796 if not i else .01727),
                  z + (-.00174 if not i else .00130), .005, .014, DIMMER_INK)
            for sign in (-1, 1):
                # The arc runs almost to the letters at both ends.
                arc = np.linspace(.396, .844, 10)
                path = p - (FACE - DIMMER_INK) * Y + .019 * (np.outer(np.sin(arc) * sign, Z)
                                                 - np.outer(np.cos(arc), X))
                path += (.00070 * X + .00066 * Z if i else .001 * X - .00006 * Z)
                part("Ivory").sweep(path, .00027, Y, 5)
                tip = path[-1]
                if sign > 0:
                    part("Ivory").bar(tip - .0021 * (X + Z), tip, .00122, 8, tip=.0001)
        else:
            # Stacked, flush-left legends behind the shafts in 0396.
            for row, (suffix, (cx, cz, width, words)) in enumerate(zip(("", "Pull", "On"), (
                ((261.4, -36.4, 20.9, text), (256.7, -40.6, 11.4, "PULL"),
                 (254.2, -44.8, 6.4, "ON")) if i == 2 else
                ((262.5, -74.5, 22.6, text), (256.9, -78.7, 11.2, "PULL"),
                 (254.6, -82.9, 6.4, "ON"))
            ), strict=True)):
                legend(assembly, f"Vents{i}" + suffix, words, cx + (1.32 if i == 2 else 1.14),
                       cz - (.09 if i == 2 else .39), width + 2., 4.0, horizontal=(.205, .192, .224)[row])
    base = np.array([-.09977, FACE, -.09683])
    part("SatinNickel", "GoAroundRing").revolve(base, -Y, [(0, .007), (.0016, .007), (.0038, .0058),
                                      (.0044, .0041), (.0044, .0024), (0, .0024)], 24, True)
    part("BluedSteel", "GoAroundPlunger").bar(base - .002 * Y, base - .012 * Y, .0024)
    part("HardRubber", "GoAroundCap").bar(base - .009 * Y, base - .013 * Y, .00255)
    part("HardRubber").box((-.09834, .5938, -.1124), (.023, .0024, .0112), .001)
    label(assembly, "GoAround", "GO\nAROUND", -.09834, -.1124, .0205, .01005, .59237)
    static_source.install(part)
    power_legends(assembly)
    starter_plate(assembly, part)


def power_legends(assembly):
    """Left edges and baselines on the fascia in the rectified 0407 and 0411 views."""
    label(assembly, "Speed", "MANEUVERING SPEED - 105 KIAS", -.05960, -.03821, .069, .0064, DIMMER_INK)
    label(assembly, "Dimmer0", "RADIO LT\nPANEL LT", -.05471, -.05001, .0235, .01035, DIMMER_INK)
    for name, x, top, step, lines in (
        ("Dimmer1", -74.89, -92.88, 4.25, (("GLARESHIELD LT", 38.6, .154), ("PEDESTAL LT", 29.9, .147))),
        ("Alternate", -26.73, -110.15, 4.25, (("ALT", 8., .138), ("STATIC AIR", 25., .088),
                                            ("PULL ON", 19.5, .145))),
        ("Power", -24.87, -64.53, 4.19, (("THROTTLE", 22.42, .15), ("PUSH", 12., .17),
                                         ("OPEN", 12.25, .17))),
        ("Mixture", 32.93, -65.01, 4.27, (("MIX", 8., .137), ("PULL", 10.4, .116),
                                          ("LEAN", 11.6, .165))),
    ):
        for i, (words, width, margin) in enumerate(lines):
            key = name + (str(i) if i else "")
            legend(assembly, key, words, x + width / 2, top - step * i, width + 2, 4.18,
                   y=DIMMER_INK, horizontal=margin)


def legend(assembly, name, words, x, z, width, height, y=.59465, inset=.13, horizontal=.025):
    """Single line in millimetres. Trim the atlas margin independently of the plate."""
    label(assembly, name, words, .001 * x, .001 * z, .001 * width, .001 * height, y)
    u = horizontal
    assembly.uvs[PATH + name] = [(u, 1 - inset), (1 - u, 1 - inset), (1 - u, inset), (u, inset)]


def starter_plate(assembly, part):
    """0396 and 0409. The safety plate has nine lines in three sizes."""
    first = {key: len(m.points) for key, m in assembly.meshes.items()}
    part("HardRubber").box((.1135, .5946, -.070), (.063, .0006, .042))
    # The exclamation marks are separate strokes to the right of the cap boxes.
    for i, (txt, z, width, height) in enumerate((
        ("PROTECT YOUR STARTER", -55, 54, 4.9),
        ("THIS AIRCRAFT IS EQUIPPED WITH A", -61.6, 39., 2.58),
        ("HIGH PERFORMANCE SKY-TEC STARTER.", -64.45, 43.6, 2.58),
        ("DO NOT CRANK STARTER", -68.45, 54.8, 4.25),
        ("FOR MORE THAN", -72.85, 37.9, 4.1),
        ("10 SECONDS", -77.15, 26.8, 4.1),
        ("ALLOW 20 SECONDS TO COOL DOWN", -80.95, 39., 2.55),
        ("BETWEEN ATTEMPTS. REPEAT UP TO 6 TIMES.", -84.0, 49., 2.68),
        ("THEN LET STARTER COOL FOR 30 MINUTES.", -87.05, 47., 2.55),
    )):
        z -= (.47, .44, .44, .43, .41, .38, .31, .28, .18)[i]
        cx = 113.83
        if i in (0, 5):
            cx -= .6
            mark = np.array([.001 * (cx + width / 2 + .65), .59385, .001 * z])
            part("Ivory").box(mark + .00055 * Z, (.00055, .00016, .00215))
            part("Ivory").box(mark - .00124 * Z, (.00055, .00016, .00055))
        # Allow the measured right word ends to project past the type
        # measure without clipping the artwork against the texture tile.
        tile = width + (1.6 if i in (3, 5, 6, 7) else 0.)
        legend(assembly, "Starter" + (str(i) if i else ""), txt, cx, z, tile, height, .5941,
               inset=(.076 if i == 0 else .13),
               horizontal=(.095, .083, .10, .177, .194, .174, .083, .078, .085)[i])
    for z, w, h in ((-.070, .0618, .040), (-.0551, .059, .0078)):
        for sign in (-1, 1):
            part("Ivory").box((.1135, .5939, z + sign * h / 2), (w, .00025, .0005))
            part("Ivory").box((.1135 + sign * w / 2, .5939, z), (.0005, .00025, h))

    # IMG_0068 resolves the abrasion at the left rule, the long scoring
    # from its top edge and the lifted lower corner. Apply the same rail
    # transform to ink, substrate and scratches.
    for path in (
        ((91.8,-49.1),(98.2,-57.56),(103.4,-61.3),(104.2,-63.81)),
        ((93.8,-51.84),(102.29,-60.81),(106.24,-61.9),(108.1,-64.4)),
        ((102.6,-58.74),(104.4,-62.92),(103.3,-67.2)),
        ((108.68,-59.53),(112.74,-64.96),(116.19,-71.34)),
        ((82.65,-80.91),(85.09,-85.26),(89.22,-88.57),(89.65,-86.95)),
        ((89.72,-86.9),(91.62,-88.43),(93.51,-90.1)),
        ((92.51,-90.5),(100.08,-83.63)),
        ((95.43,-76.01),(102.31,-89.17)),
        ((132.06,-76.2),(132.54,-80.),(130.22,-89.61)),
        ((142.98,-52.49),(140.81,-55.53)),
        ((82.13,-65.4),(82.39,-76.8),(82.61,-83.8)),
    ):
        strip = [[.001*x,.59378,.001*z] for x,z in path]
        for a,b in zip(strip[:-1],strip[1:],strict=True):
            part("RubbedFilm","StarterWear").bar(a,b,.000105,5,tip=.000042)

    # The placard sits square on its own substrate. Compensate for the
    # curved fascia underneath it, preserving the top border in 0409.
    for key, mesh in assembly.meshes.items():
        for points in mesh.points[first.get(key, 0):]:
            x = points[:, 0] - .1135
            points[:, 0] += .00036 - .009 * x - .035 * (points[:, 2] + .070)
            points[:, 2] += .032 * x - .00122


def glovebox(assembly, part):
    """0395–96 shut, 0398 and 0409 open. Rotate the lid and its catch about the piano hinge."""
    # Reveal and folded liner behind the opening in the inclined fascia.
    shell = part("DoorTrim", "Glovebox")
    shell.box((.372, .675, -.071), (.148, .003, .075), .004)
    for x in (.298, .446):
        shell.box((x, .635, -.071), (.003, .080, .075))
    for z in (-.0335, -.106):
        shell.box((.372, .635, z), (.148, .080, .003))
    # Double return of the upper lip. The black flange laps the
    # shut door and the pale inner edge turns towards the liner.
    shell.box((.372, .606, -.032), (.147, .009, .003), .0012, 1)
    part("Bone", "BoxLip").box((.372, .600, -.033), (.145, .003, .0019), .0008, 2)
    # Fold the inner surface down from the front bead. The long
    # horizontal undercut behind a square lip casts a spurious dark band.
    header = [(598, -34.1), (598, -35.1), (598.6, -35.4), (599.2, -35.4),
              (603, -39.6), (609, -42), (673, -42), (675, -35)]
    shell.loft([[(x, .001*y, .001*z) for y, z in header] for x in (.299, .445)])
    rebate = part("Crackle", "BoxRebate")
    rebate.box((.372, .594, -.0289), (.151, .003, .002), .0007, 2)
    part("HardRubber", "LidSeal").box((.372, .594, -.0306), (.146,.002,.0025), .0008, 2)
    rebate.box((.372, .597, -.033), (.148, .001, .0013), .00035, 1)
    for x in (.298, .446):
        rebate.box((x, .5945, -.070), (.004, .0025, .070), .0007, 2)
    rebate.box((.372, .5935, -.1055), (.15,.002,.006), .0008)
    # Both spring clips have a narrow heel reaching into the box.
    # The right ear is set into the jamb. It comes forward to the
    # opening before turning back along the side of the liner.
    for x, sign in ((.300, 1), (.446, -1)):
        reach = 9.4 if sign < 0 else 2.
        section = [(0, 595), (reach, 595), (reach, 598), (reach-.8, 601),
                   (reach-.8, 605), (0, 606), (-.6, 603), (-.6, 597)]
        part("Retainer", "LinerClips").loft([
            [(x+.001*sign*u, v*.001, z) for u,v in section[::sign]]
            for z in (-.103, -.040)])
        for z in (-.051, -.091):
            retaining_screw(part, np.array([x+sign*(reach-.9)*.001, .595, z]), radius=.002, seated=True)

    # The exposed hinge leaf stands ahead of the folded lower edge in
    # both open and closed views. The lock end of the lid sits flush.
    hinge = np.array([.3745, .5845, -.1058])
    # Leave space under the 2.36 mm knuckles, including the open stop.
    part("Crackle").box(hinge + .008 * Y - .0048 * Z, (.148, .011, .004), .00125, 3)
    path = "Cabin/InstrumentPanel/GloveBoxLid"
    UsdGeom.Xform.Define(assembly.stage, "/C172/" + path)
    # inclined_fascia maps the endpoints rather than just rotating X. An
    # open inspection layer has no additional runtime motion.
    joints = [("glove_box", hinge, X, np.deg2rad(98.) + .087, False)]
    moving = assembly.group(path, "cockpit_control", joints)
    angle = -.069
    through = Y * np.cos(angle) + Z * np.sin(angle)
    up = np.cross(X, through)
    axes = (X, through, up)
    moving("Crackle", "Lid").box(hinge + .037 * up - .0025 * X - .0023 * through, (.148, .0046, .069),
                               .003, 4, axes, .0008)
    # The alternating leaves rotate about a common pin, on the
    # lower fold of the bin. Only the odd leaves travel with the lid.
    part("Alloy", "HingePin").bar(hinge - .071 * X, hinge + .071 * X, .0011, 10)
    for j in range(7):
        a = hinge + (.020 * j - .070) * X
        knuckle = moving("SocketSteel", "LidHinge") if j % 2 else part("Brushed", "BoxHinge")
        # The bore's apothem must clear the 1.10 mm pin even between flats.
        knuckle.revolve(a, X, [(0., .00123), (0., .00236),
                                (.0195, .00236), (.0195, .00123)], 10, True)
        if j % 2:
            knuckle.box(a + .00975 * X + .0054 * up + .00037 * through,
                        (.0195, .001, .0071), axes=axes)
        else:
            knuckle.box(a + .00975 * X + .005 * Y - .0016 * Z, (.0195, .008, .001))
    part("Alloy", "Keeper").box((.390, .604, -.037), (.015, .012, .003), .001, 2)
    lock = hinge + .0523 * up - .0023 * through
    moving("BlackGloss", "Catch").bar(lock - .003 * through, lock, .009, 24)
    moving("BlackGloss", "Catch").box(lock - .005 * through, (.008, .007, .016), .0025, 4, axes, .002)
    # The nickel flange bears on the inner skin, 2.3 mm from the mid-plane.
    moving("SatinNickel", "Lock").bar(lock + .002 * through, lock + .0032 * through, .0107, 24)
    moving("BlackGloss", "Catch").bar(lock + .002 * through, lock + .021 * through, .0038, 16)
    moving("BlackGloss", "Catch").sweep([lock + .020 * through, lock + .022 * through + .009 * X,
                              lock + .017 * through + .015 * X, lock + .017 * through + .021 * X],
                             .0026, up, 10)


def knee_roll(part, side, pattern):
    """Fold a broad flat face between two narrow rolled seams, ending in a mitre."""
    loops = []
    for span, aft, top, bottom, mitre in pattern:
        # The top of the mitre runs in under the sheet. The cut returns
        # outboard across the front face and the narrow lower welt.
        # The pilot pad turns up at the back above the firewall (0406).
        rear = (623, bottom+4) if side < 0 else (629, bottom)
        crease = 6.4 if side < 0 else 0.
        section = [(629, top), (596, top), (aft+3, top-1.7),
                   (aft+.8, top-2.9), (aft, top-3.7-crease), (aft, top-4.4-crease),
                   (aft+.6, bottom+4.1), (aft+1, bottom+3.1),
                   (aft+2.2, bottom+2.4), (aft+3.5, bottom+2.2),
                   (aft+4.2, bottom+.55), (aft+5.6, bottom), rear]
        loops.append(.001*np.array([
            (side*(span+mitre*np.clip((top-z-1.7)/(top-bottom-4.), 0., 1.)), y, z)
            for y, z in section
        ])[::-side])
    part("RollHide", "PaddedLip").loft(loops)
    for row, start, length in ((0, .14, .20), (0, .46, .09), (2, .05, .055)):
        edge = 4 if side > 0 else 8
        a, b = loops[row][edge], loops[row+1][edge]
        p = a + start * (b-a)
        part("Alloy", "LipScuffs").bar(p, p + length * (b-a), .0004, 5, tip=.00014)


def lower_fairleads(part):
    """Return below the glove-box mitre in 0395, 0396 and 0409."""
    # Inboard run under the panel, down around the sheave, then
    # out below the bracket. The fork hides the outboard rim.
    hub = np.array([.139, .658, -.152])
    part("SheaveMetal", "Fairlead").revolve(hub, -Y, [
        (-.006,.021), (-.003,.021), (-.002,.019), (.002,.019),
        (.003,.021), (.0055,.021), (.006,.0205), (.006,.0165),
        (.005,.016), (.004,.015)], 24)
    fork = hub + .017*X - .008*Y - .003*Z
    # Reliefs on the lower edge of the stamped fork. Loft each
    # station separately so the cap does not bridge a notch.
    foot = [(-13, -18), (-12, -21), (-8, -21), (-6, -18), (-4, -18),
            (-1, -21), (7, -21), (9, -19), (11, -21), (13, -20)]
    loops = [fork + .001*np.array([(x, -2, z), (x, 2, z),
                                    (x, 2, 21), (x, -2, 21)]) - Z*.001 for x, z in foot]
    part("ForkSteel", "SheaveFork").loft(loops)
    pin = hub - .011*Y
    part("Alloy", "FairleadPin").bar(pin, pin+.018*Y, .004, 10)
    part("ForkSteel", "SheaveFork").bar(pin+.002*Y, fork+.013*Z,
                                        .005, 8)
    a = np.linspace(2.31, 1.46, 10)
    arc = [hub+.020*(np.cos(t)*X-np.sin(t)*Z) for t in a]
    # Cable enters from above the opposite edge, tangent to the
    # forward groove, then leaves under the bracket.
    cable = [arc[0]-.065*X+.059*Z, *arc, arc[-1]+.031*X+.00345*Z]
    wire = part("HelixWire", "ControlCable")
    wire.sweep(cable, .00131, Y, 6)
    # 0396 and 0409 see the second run at different elevations.
    # The tangent lines intersect well forward of the visible wheel.
    wire.bar((.210, .728, -.186), (.039, .885, -.231), .00138, 6)


def lower_panel(assembly, part):
    # The underside is a continuous double curve, not a second plate
    # forward of the pedestal. X and Z are measured on the flat pattern.
    panel = part("Crackle")
    stations = [(-471,-122), (-124,-124), (-120,-124), (-107,-124),
                (-99,-125), (-93,-128), (-81,-138.4), (-74,-142),
                (-66,-143.5), (61,-143.5), (65,-143.5), (74,-143.3),
                (82,-141.5), (90,-137.9), (101,-128.6), (106,-126),
                (111,-124.4), (117,-123.5), (145,-123), (200,-123), (297,-123.5)]
    loops = []
    for x, z in stations:
        y = DIMMER_FACE if -120 <= x <= 61 else FACE
        loops.append(np.array([[x*.001, y, z*.001], [x*.001, .629, z*.001],
                               [x*.001, .629, -.0265], [x*.001, y, -.0265]]))
    switch_bank(panel, loops)
    panel.box((.3805, .612, -.0285), (.167, .034, .004), .002)
    panel.box((.3805, .612, -.1165), (.167, .034, .016), .002)
    panel.box((.4565, .612, -.071), (.016, .034, .076), .001)
    glovebox(assembly, part)
    knee_roll(part, -1, [
        (464, 586.4, -121, -144, 0), (370, 586.8, -122, -147.7, 0),
        (264, 587.1, -123, -149, 0), (158, 587.2, -123, -149, 0),
        (132, 585.4, -123.6, -150, 0), (110, 585, -124, -150, 19),
        (102, 588, -124.6, -150, 23)])
    knee_roll(part, 1, [
        (463, 575, -124, -146.4, 0), (420, 576.6, -124, -146.4, 0),
        (345, 579.3, -123, -146.6, 0), (260, 578.8, -122.5, -147, 0),
        (186, 579.8, -122.5, -146, 0), (143, 581.5, -122.8, -145.5, 0),
        (119, 583, -123.2, -145.5, 16), (112, 585, -123.5, -145.5, 19)])
    lower_fairleads(part)
    part("Crackle", "EdgeStrip").sweep(
        [(.474, .588, -.025), (.472, .584, -.031),
         (.473, .589, -.085), (.472, .586, -.109), (.471, .584, -.117),
         (.470, .582, -.124), (.468, .580, -.132), (.465, .578, -.138),
         (.461, .578, -.142), (.456, .579, -.144), (.448, .581, -.145)],
        1., Y, section=rounded(.023, .017, .005, 5))
    part("BluedSteel", "ReturnBracket").box((.461, .5928, -.1344), (.022, .024, .020), .006, 3, bevel=.003)
    retaining_screw(part, np.array([.460, .5693, -.1385]), radius=.00355, seated=True)
    part("Crackle", "EdgeWeb").box((.465, .608, -.071), (.029, .032, .102), .005, 3)
    parking_brake(part)
    for x, z in ((-468, -34), (-468, -113), (-424.15, -33.53), (-423.85, -110.49),
                 (-230.35, -35.92), (-230.38, -113.22), (-135.56, -35.5), (-135, -114)):
        p = .001 * np.array([x, 595, z])
        seat = p - (.595-bank_face(p[2]))*Y if -385 < x < -128 else p
        part("BlackGloss","Recess/Washer").revolve(seat,-Y,[
            (-.0006,.00642),(.0006,.00672),(.0019,.00643),(.00265,.0057),
            (.00281,.00482),(.00241,.0039),(.00064,.0031),(-.0006,.0031)],24,True)
        recessed(part,seat-.00088*Y,np.remainder(x*.347-z*.735,np.pi/2),
                 .0039,"DarkChrome","BankHeads")
    switches(assembly, part)
    utility(assembly, part)


def parking_brake(part):
    """The grip flares towards the inboard end and tapers from the bend outboard."""
    for x in (-.32, -.239):
        part("BluedSteel").bar((x, .608, -.143), (x, .581, -.162), .005)
    loops = []
    # X, aft face, bottom, top and end bevel in mm (0393 and 0410).
    for x, y, bottom, top, inset in (
        (-339., 577., -162., -146., 2.), (-338.5, 577., -162., -146., .66),
        (-337., 577., -163., -146., 0.), (-300., 578., -171., -150., 0.),
        (-298., 578., -171., -150., 0.), (-229., 574., -170., -148., 0.),
        (-227., 574., -170., -148., .7), (-226., 574., -170., -148., 2.5),
    ):
        u, v = rounded(19 - 2 * inset, top - bottom - 2 * inset, 2.6, 4).T
        loops.append(.001 * (x * X + (y + 9.5) * Y + (top + bottom) * .5 * Z
                             + np.outer(u, Y) + np.outer(v, Z)))
    part("Scuffed", "ParkingBrake").loft(loops)
