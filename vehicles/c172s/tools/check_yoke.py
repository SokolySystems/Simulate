"""Validate the pilot wheel and column loom in both composed 172S packages, in panel millimetres."""

import numpy as np

from cabin_stations import PANEL_FRAME, direction, to_model, to_survey
from check_mic import nearest, turns
from check_pedestal import MOVING, PANEL, clipped, minimum_radius


ROOT = MOVING + "Pilot/"
PASSENGER = MOVING + "Copilot/ColumnLoom"
SUPPORTS = (PANEL+"Grommet", "/C172/Cabin/InstrumentPanel/Fascia/Panel",
            "/C172/Cabin/InstrumentPanel/Fascia/Shroud")
FLEX = ("PilotSpiral", "PilotLeads", "LoomElbow", "LoomClamp", "LoomBand")
PAD = ("HubLeather", "Bracket", "DisconnectCollar", "DisconnectLabel", "Red")
COLUMN = np.array([-229., 410., 49.])
GLAND = np.array([-231., 536., 15.])
ELBOW = GLAND - [0., 93., 0.]
ROLL = 1.46


def check(ok, text):
    """Reject missing joints, altered section thickness and lost running clearance."""
    if not ok:
        raise ValueError("pilot loom: " + text)


def collect(meshes, prim, points, faces):
    """Retain the actual sections as well as the triangle surfaces."""
    name = str(prim.GetPath()).removeprefix(ROOT)
    if name in (*FLEX, *PAD, "ControlWheel", "ColumnLoom", "Chrome", PASSENGER, *SUPPORTS):
        p = (to_survey(points) - PANEL_FRAME)*1000.
        meshes[name] = (p, p[faces])


def joints(stage, name):
    """Verify the two installed pivots before cancelling the common column slide."""
    prim = stage.GetPrimAtPath(ROOT + name)
    role = "display_surface" if name == "DisconnectLabel" else "cockpit_control"
    check(prim and prim.GetAttribute("sim:partRole").Get() == role, name)

    def verify(i, channel, origin, axis, travel):
        key = f"sim:control{i}:"
        for field, expected in (
            ("channel", channel), ("slides", channel == "pitch"),
            ("origin", to_model(PANEL_FRAME + .001*origin)),
            ("axis", direction(axis)), ("perUnit", travel), ("rest", 0.),
        ):
            actual = prim.GetAttribute(key + field).Get()
            if isinstance(expected, (str, bool)):
                check(actual == expected, name+" "+key+field)
            else:
                check(actual is not None and np.allclose(actual, expected, rtol=0, atol=1.e-6),
                      name+" "+key+field)

    verify(0, "pitch", COLUMN, [0., -1., 0.], .069)
    if name == "ColumnLoom":
        check(not prim.HasAttribute("sim:control1:channel"), "bearing rotates with jacket")
    else:
        verify(1, "roll", GLAND if name in FLEX else COLUMN, [0., 1., 0.], ROLL)


def wheel_sweep(wheel, moving):
    """Bound all intermediate roll angles. The two parallel axes differ by 34 mm."""
    # In wheel coordinates all the lead triangles translate together.
    # Their speed per radian is bounded by the distance between the axes.
    offset = GLAND-COLUMN
    a = np.linspace(-ROLL, ROLL, 65)
    c, s = np.cos(a)-1., np.sin(a)
    dx, _, dz = offset
    shifts = np.column_stack([dx*c-dz*s, np.zeros_like(c), dz*c+dx*s])
    allowance = 2.*np.hypot(dx, dz)*np.sin(ROLL/(2*(len(a)-1)))
    reach = 2.
    lo, hi = moving.min(axis=1), moving.max(axis=1)
    wheel = wheel[wheel[:, :, 1].max(axis=1) + reach >= lo[:, 1].min()]
    check(len(wheel), "lost wheel return")
    lower, upper = wheel.min(axis=1), wheel.max(axis=1)
    left, right = lower.min(0)-reach, upper.max(0)+reach
    margin = reach
    for shift in shifts:
        use = ((hi >= left-shift) & (lo <= right-shift)).all(1)
        batch = moving[use] + shift
        if len(batch):
            near = ((upper+reach >= batch.min((0, 1))) & (lower-reach <= batch.max((0, 1)))).all(1)
            margin = min(margin, nearest(wheel[near], batch, reach))
    return margin-allowance


def pivot(shaft, flex):
    """Compare the turned pin envelope with the actual blind bore and outer clamp."""
    q = (shaft-ELBOW)[:, :, [1, 0, 2]]
    # Distinguish the coaxial pin from the vertical link and the collar.
    at_pin = (np.linalg.norm(q[:, :, 1:], axis=2).max(1) < 3.) & (q[:, :, 0].max(1) < 16.)
    check(at_pin.any(), "missing swivel pin")
    pin = q[at_pin].reshape(-1, 3)
    radius = np.linalg.norm(pin[:, 1:], axis=1).max()
    check(2.22 < radius < 2.26 and 7.15 < pin[:, 0].min() < 7.25, "pin seating")
    # Clip 0.12 mm behind its end so this also covers a displaced end cap.
    limits = [(pin[:, 0].min()-.12, pin[:, 0].max()+.12)]
    bearing = (flex-ELBOW)[:, :, [1, 0, 2]]
    clearance = minimum_radius(clipped(bearing, limits))-radius
    check(.14 < clearance < .25, "blind bore engagement")
    return clearance


def fairlead(meshes, parts, x):
    """Expand each fixed opening axially by the full stroke in both directions."""
    axis = [x, 0., 15.]

    def along(triangles):
        return (triangles-axis)[:, :, [1, 0, 2]]

    lead = along(np.vstack([meshes[n][1] for n in parts]))
    clearance = np.inf
    for name in SUPPORTS:
        base = along(meshes[name][1])
        # Include all triangles whose bounding boxes could encroach on
        # this bore, even when all three vertices are beyond the rim.
        use = (base[:, :, 1:].min(1) < 10.).all(1) & (base[:, :, 1:].max(1) > -10.).all(1)
        rim = base[use]
        check(len(rim), "lost "+name)
        inside = minimum_radius(rim)
        lo, hi = rim[:, :, 0].min(), rim[:, :, 0].max()
        slab = np.vstack(list(clipped(lead, [(lo-69., hi+69.)])))
        outside = np.linalg.norm(slab[:, 1:], axis=1).max()
        check(inside < 8. and outside > 5., "check opening "+name)
        clearance = min(clearance, inside-outside)
    check(clearance > .14, f"{x} mm fairlead only {clearance:.3f} mm clear")
    return clearance


def pad(meshes, first_surface):
    """Check the sign and depth of the four pressings and the disconnect seating."""
    skin = meshes["HubLeather"][1]
    face = COLUMN + [1.7, -70.181, -13.6]
    out = np.array([0., -1., .17875])
    out /= np.linalg.norm(out)
    right = np.array([1., 0., 0.])
    up = np.cross(out, right)
    for u, v, depth in ((-4., 7., 1.17), (-6.5, -1., 1.17), (-1., -7., 1.17),
                        (7., -3., 1.17), (0., 2.7, 0.), (11., 1., 0.), (-11., 5., 0.)):
        origin = face + u*right + v*up + 5.*out
        _, distance = first_surface(skin, -out, origin)
        check(abs(distance-5.-depth) < .03, f"pad at {u} {v}")

    def gap(a, b):
        return nearest(meshes[a][1], meshes[b][1])

    check(gap("ControlWheel", "HubLeather") < .01, "unseated pad")
    check(gap("ControlWheel", "Bracket") < .01, "floating disconnect")
    check(gap("Bracket", "DisconnectCollar") < .01, "unseated collar")
    check(.14 < gap("DisconnectCollar", "Red") < .25, "button clearance")
    check(.18 < gap("Bracket", "DisconnectLabel") < .26, "label height")
    check(gap("ControlWheel", "DisconnectLabel") > 1., "buried label")


def verify(stage, meshes, first_surface):
    """Use exported vertices for the coil, liner, pin, strain relief and wheel."""
    for name in (*FLEX, *PAD, "ColumnLoom", "ControlWheel", "Chrome"):
        check(name in meshes, "missing "+name)
        joints(stage, name)
    pad(meshes, first_surface)
    wire, sleeve = meshes["PilotSpiral"]
    gap, length = turns(wire, 2.23, "pilot")
    check(1820. < length < 1890. and gap > .34, "jacket length or pitch")
    core = meshes["PilotLeads"][1]
    check(.15 < nearest(sleeve, core, 1.5) < 1.35, "pinched or missing internal bundle")
    band = meshes["LoomClamp"][1]
    check(.06 < nearest(band, sleeve) < .38, "unseated or pinched strain relief")
    moving = np.vstack([meshes[key][1] for key in FLEX])
    left = fairlead(meshes, (*FLEX, "ColumnLoom"), GLAND[0])
    right = fairlead(meshes, (PASSENGER,), 238.7)
    pin = pivot(meshes["ColumnLoom"][1], moving)
    bound = wheel_sweep(meshes["ControlWheel"][1], moving)
    check(bound > .55, f"heel clearance {bound:.3f} mm")
    print(f"pilot lead {length:.1f} mm, turns ≥ {gap:.3f}, pin radial {pin:.3f}, "
          f"wheel sweep ≥ {bound:.3f}, glands ≥ {left:.3f}/{right:.3f} mm")
