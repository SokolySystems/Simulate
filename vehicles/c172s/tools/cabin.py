"""Cabin furniture, aperture reveals, upholstery and the interior side of each door."""

import json
from pathlib import Path

from seat_trim import seat_pair
import coaming
import side_trim
import baggage
import canopy
import footwell
import headliner
import numpy as np
from surfaces import X, Y, Z, catmull_rom, retaining_screw, rounded, unit


def door(assembly, side):
    """Keep the complete movable trim below the exterior hinge root."""
    name = "Left" if side < 0 else "Right"
    return assembly.group(f"Airframe/Doors/{name}/Cabin")


def glazing(assembly, openings):
    """The inner seals follow the surveyed glass edges, in outward winding."""
    canopy.windscreen(assembly.group("Cabin/WindowReveals/Windscreen"), openings)
    cabin = assembly.group("Cabin/WindowReveals/QuarterLights")
    for side, name in ((-1, "Left"), (1, "Right")):
        for pane in ("rear", "back"):
            inset_window(cabin, openings[pane + name], wrap=pane == "back")
        path = openings["door" + name]
        inset_window(door(assembly, side), path, hinged=True)


def inset_window(cabin, path, hinged=False, wrap=False):
    """Sweep glazing rubber round the same stations as the metal opening."""
    normal = unit(np.cross(path, np.roll(path, -1, axis=0)).sum(0))
    tangent = unit(np.roll(path, -1, axis=0) - np.roll(path, 1, axis=0))
    inward = unit(np.cross(normal, tangent))
    normals = np.broadcast_to(normal, path.shape)
    if wrap:
        from cabin_returns import wrap_normals
        normals = wrap_normals(path)
        inward = unit(np.cross(normals, tangent))
        # Narrow the lip through the concave corner under the side post.
        relief = np.interp(abs(path[:, 0]), [.25, .297, .344, .397], [1., .62, .56, .14])
        shoulder = np.interp(path[:, 2], [.48, .58, .65, .705], [0., .36, .36, 1.])
        relief += (1. - relief)*shoulder
        inward *= relief[:, None]

    def band(mesh, profile):
        canopy.surround(mesh, path, inward, normals, profile, closed=True)

    band(
        cabin("WindowTaupe"),
        [
            (-0.013, -0.039),
            (-0.002, -0.039),
            (0.004, -0.035),
            (0.006, -0.025),
            (0.006, -0.008),
            (-0.012, -0.008),
        ],
    )
    # The three beads of the interior glazing rubber turn together round
    # the door corners. Leave the exterior bead and glass edge on the rim.
    if hinged:
        profile = []
        for offset in (-.009, .001, .011):
            for t in np.linspace(0., np.pi, 5, endpoint=False):
                profile.append((offset - .005 * np.cos(t), -.072 - .0048 * np.sin(t)))
        # The reveal flares between the glass and the smaller opening
        # in the door card. In particular the lower corner in 0399 is
        # much further aft inside than on the outer sheet.
        side = np.sign(path[0, 0])
        lip = path + .006 * inward
        # Narrow the flexible lip round the fixed doorpost and roof welt.
        front = np.interp(path[:, 1], [.035, .13], [0., 1.])
        upper = np.interp(path[:, 2], [.536, .59], [0., 1.])
        lip[:, 0] = side * (.498 + .012*np.maximum(upper, front))
        tangent = unit(np.roll(lip, -1, axis=0) - np.roll(lip, 1, axis=0))
        radial = unit(np.cross(normal, tangent))
        rings = []
        for u, v in profile[:-2]:
            rings.append(lip + u * radial + (v + .072) * normals)
        rings.extend((path + .005 * inward - .024 * normals,
                      path - .012 * inward - .024 * normals,
                      lip - .019 * radial + .004 * normals))
        cabin("GlazingRubber", "WindowRubber").loft(np.stack(rings, axis=1), closed=True)
    band(
        cabin("DoorSeal"),
        [(0, -0.012), (0.008, -0.014), (0.006 if wrap else 0.009, -0.004), (0.006, -0.003), (0, -0.003)],
    )


def forward_jamb(part, side):
    """The welt stays on the airframe when the door and its glazing swing out."""
    # Inside edge of the rolled vinyl in 0404. The other side is seen
    # along the cabin in 0399 and from below in 0403 and 0405.
    left = [(-140, 489), (23, 492), (65, 493), (81, 490), (101, 487),
            (117, 480), (136, 467), (149, 449), (157, 433), (164, 414),
            (178, 360), (221, 233), (259, 174)]
    right = [(-140, 496), (20, 494), (85, 490), (122, 487), (149, 479),
             (163, 462), (173, 438), (176, 414), (184, 356), (205, 233), (214, 162)]
    yz = canopy.fair(left if side < 0 else right, 4)
    x = np.interp(yz[:, 1], [160, 245, 420, 495], [478, 467, 458, 453])
    path = .001 * np.column_stack([side * x, yz])
    tangent = unit(np.gradient(path, axis=0))
    up = unit(np.cross(side * X, tangent)) * side
    out = np.broadcast_to(side * X, path.shape)
    # Return of the pillar, then the piping, then the painted land
    # between the seal and the jamb. All offsets are in mm.
    def fold(material, name, profile):
        # Feather the top run into the existing rail behind the pillar.
        # Keep the rolled lip full depth around the forward radius.
        blend = np.clip((path[:, 1] + .140) / .148, 0., 1.)
        blend = blend**2 * (3 - 2 * blend)
        width, height = .001 * np.array(profile).T
        rings = []
        for p, u, n, t in zip(path, up, out, blend, strict=True):
            land = p + .014 * u + .027 * n
            lip = p + np.outer(width, u) + np.outer(height, n)
            rings.append(land + (.09 + .91 * t) * (lip - land))
        canopy.section(part(material, name), rings)

    fold("DoorTrim", "JambRoll", [(5, 10), (5, -1), (7, -6), (11, -10), (16, -12),
                                 (23, -12), (35, -7), (45, 1), (46, 18), (15, 20)])
    fold("WindowTaupe", "JambWelt", [(-8, 12), (-8, 7), (-7, 3), (-6, 1),
                                     (-4, -1), (1, -1), (5, 1), (7, 4), (9, 14)])
    if side > 0:
        # Door closed, the inner glass retainer lies against the welt.
        fold("GlazingRubber", "SealBead", [(-20, 14), (-18, 5), (-16, 2), (-13, 3),
                                          (-11, 6), (-10, 4), (-8, 2), (-6, 3), (0, 12)])
        return
    fold("Liner", "DoorFrame", [(-34, 40), (-34, 29), (-33, 25), (-30, 23),
                                (-16, 12), (-9, 6), (1, 6), (8, 19), (6, 37)])
    # The stitches follow arc length, including through the top radius.
    seam = path + .0037 * up - .00015 * out
    lengths = np.r_[0., np.cumsum(np.linalg.norm(np.diff(seam, axis=0), axis=1))]
    for t in np.arange(.13, lengths[-1] - .003, .0052):
        ends = np.array([np.interp([t, t + .00235], lengths, q) for q in seam.T]).T
        part("Ivory", "SealStitch").bar(*ends, .00030, 5)
    # Domed heads on the painted return, located on the frame along
    # the four sight lines at the bend and the rivet below the strip.
    for xyz, direction in [((-457, 111, 473.5), (1, -.45, -.35)),
                           ((-463, 134, 449.5), (1, -.7, -.45)),
                           ((-466, 146.4, 426.3), (1, -.8, -.28)),
                           ((-470, 140, 425), (1, -.8, -.28)),
                           ((-459, 88.3, 477.9), (1, -.2, -.6))]:
        part("DoorTrim", "FrameRivets").revolve(.001 * np.array(xyz), unit(np.array(direction)),
            [(-.001, .0023), (0, .0023), (.0009, .0019), (.0014, .0011)], 12)


def door_rails(part, leaf, side):
    """Fit the upper and lower door mouldings between the two pillars."""
    # The shoulder belongs to the headliner surface. Only the thin
    # screw channel remains here, tucked under its last course.
    strip = []
    for y in np.linspace(-.626, .161 if side < 0 else .185, 27):
        x, z = headliner.rail_land(y, side)
        profile = [(.525, z - .008), (x + .005, z - .010), (x, z - .007),
                   (x, z + .009), (x + .006, z + .011), (.525, z + .011)]
        strip.append([(side * u, y, h) for u, h in profile])
    canopy.section(part("DoorTrim"), strip)
    # Screw centres seen in 0399, 0403 and 0405. Compensate the rail
    # station change in the tooling frame, then sit each head on the strip.
    for y in (-.542, -.314, -.024, .155):
        x, z = headliner.rail_land(y, side)
        retaining_screw(part, [side * x, y, z], -side * X, .0032)


def quarter_rail(part, side):
    # Turn the liner down to the upper edge of the quarter light.
    rings = []
    for y, w, low, high in ((-1.21, .405, .392, .482), (-1.06, .440, .401, .532),
                            (-.86, .46, .418, .581), (-.628, .47, .437, .618)):
        u, v = rounded(.043, high - low, .013, 4).T
        rings.append([side * w, y, .5 * (high + low)] + np.outer(u, X) - np.outer(v, Z))
    part("Liner", "QuarterRail").loft(rings)


def side_walls(part, leaf, side):
    axes = (Y, -X, Z)
    quarter_rail(part, side)
    # Centre pillars and upper door trim. The front posts belong to the screen.
    part("DoorTrim").box(
        (side * .49225, -.589602, .059), (.075, .032, .930), 0.028, 4, axes, 0.007
    )
    forward_jamb(part, side)
    door_rails(part, leaf, side)
    # The hinged glass latch remains on the moving door, clear of its upholstery.
    leaf("AnodizedBlack").revolve(
        (side*.527, -.416, .254), -side*X,
        [(0, .0185), (.014, .0175), (.024, .0135), (.026, .010)], 20)
    leaf("Chrome").bar((side*.503, -.416, .254), (side*.501, -.355, .259), .005, 12)
    leaf("Yoke").box((side*.500, -.351, .260), (.024, .011, .012), .004, 3, axes, .002)


def interior(assembly, deployed):
    part = assembly.group("Cabin/Lining")
    headliner.build(assembly, part, deployed)
    for side in (-1, 1):
        leaf = door(assembly, side)
        side_walls(part, leaf, side)
    from cabin_fit import install_upper
    install_upper(assembly)
    footwell.build(assembly, part)
    side_trim.build(assembly)
    for side in (-1, 1):
        side_trim.quarter_panel(part, side)


def build(assembly, pilot_advance=0., deployed=False):
    path = Path(__file__).resolve().parents[1] / "design/station_openings.json"
    openings = {k: .001 * np.array(v) for k, v in json.loads(path.read_text()).items()}
    glazing(assembly, openings)
    baggage.build(assembly, openings["baggage"])
    interior(assembly, deployed)
    from cabin_fit import door_returns
    door_returns(assembly, openings)
    import cabin_returns
    cabin_returns.build(assembly, openings)
    for side in (-1, 1):
        coaming.ledge(assembly.group("Cabin/Lining"), side, openings["sill"])
    seat_pair(assembly, True, pilot_advance)
    seat_pair(assembly, False)
