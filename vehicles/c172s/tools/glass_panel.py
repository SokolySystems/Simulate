"""N642SP panel. Unit coordinates are metres from the mounting plane, -Y toward the pilot."""

import numpy as np
import panel
from pxr import Gf, Sdf, UsdGeom, UsdShade
from surfaces import X, Y, Z, finish, knurl_grip, retaining_screw, rounded

MM = 0.001
FRONT = 0.6064
# Assumed projection of bezel and then the two grip stages, including their collars.
BEZEL = 0.010
KNOB = 0.020
AVIONICS = panel.FASCIA + "/Avionics/"


def openings(units):
    """Rectangular bores normal to the panel. The cases have a small fitting clearance."""
    holes = []
    for unit in units.values():
        x, _, z = unit["centre_m"]
        w, h = np.array(unit["cutout_mm"]) * MM
        holes.append((x - w / 2, x + w / 2, z - h / 2, z + h / 2))
    return holes


def pierced(mesh, top, bottom, front, back, holes):
    """Extrude a perforated sheet. Split both sides of every strip at the same heights."""
    bottom = [top[0], *bottom, top[-1]]
    xs = sorted({x for x, _ in top + bottom} | {x for hole in holes for x in hole[:2]})
    ceiling = np.interp(xs, *np.transpose(top))
    floor = np.interp(xs, *np.transpose(bottom))
    edges = {}

    def cell(loop):
        # Each cell is convex. Pair internal edges before closing the exposed walls.
        for a, b in zip(loop, loop[1:] + loop[:1]):
            if (b, a) in edges:
                del edges[b, a]
            else:
                edges[a, b] = None
        ring = np.array([(x, front, z) for x, z in loop])
        mesh.cap(ring)
        mesh.cap(ring[::-1] + (back - front) * Y)

    def side(i, low, high):
        x = xs[i]
        if low == high:
            return [(x, low)]
        between = {
            z for left, right, b, t in holes if left <= x <= right for z in (b, t) if low < z < high
        }
        return [(x, z) for z in [low, *sorted(between), high]]

    for i, (x0, x1) in enumerate(zip(xs, xs[1:])):
        low = floor[i : i + 2]
        for b, t in sorted((b, t) for left, right, b, t in holes if left <= x0 and x1 <= right):
            if max(low) >= b or t >= min(ceiling[i : i + 2]):
                raise ValueError(f"cutout overlap or outside panel at {x0}")
            cell(side(i + 1, low[1], b) + side(i, low[0], b)[::-1])
            low = (t, t)
        cell(side(i + 1, low[1], ceiling[i + 1]) + side(i, low[0], ceiling[i])[::-1])
    for a, b in edges:
        wall = ((b, front), (a, front), (a, back), (b, back))
        mesh.cap(np.array([(x, y, z) for (x, z), y in wall]))


def fascia(assembly, units):
    """Retain the trainer's outline, brow, glove box and registration strip."""
    holes = openings(units)
    fixed = assembly.group(panel.FASCIA + "/Fascia")
    top = panel.PANEL_TOP.tolist()
    bottom = panel.body_outline()[len(top) :][::-1]
    pierced(fixed("Shroud"), top, bottom, 0.614, 0.703, holes)
    face = [(x * 0.985, z - 0.0085) for x, z in top]
    base = [(-0.473, 0.080), (-0.463, 0.0205), (0.463, 0.0205), (0.473, 0.080)]
    pierced(fixed("Panel"), face, base, FRONT, 0.614, holes)
    panel.glare_shield(assembly.group(panel.FASCIA + "/GlareShield"), hard_sides=True)
    panel.copilot(assembly, fixed)
    panel.registration(assembly, fixed)


def frame(mesh, centre, width, height, radius, window, offset, depth, bevel):
    """Rolled outside edge and splayed inner lip, with flat front and rear lands."""
    def ring(w, h, r, projection, shift=0):
        u, v = rounded(w, h, r, 6).T
        return centre - projection * Y + np.outer(u, X) + np.outer(v + shift, Z)

    outer = [ring(width, height, radius, 0)]
    for angle in np.linspace(0, np.pi / 2, 6):
        s = bevel * (1 - np.cos(angle))
        p = depth - bevel * (1 - np.sin(angle))
        outer.append(ring(width - 2 * s, height - 2 * s, radius - s, p))
    w, h = window
    r = min(0.003, h * 0.3)
    lip = ((bevel, depth), (0.25 * bevel, depth - 0.5 * bevel), (0, depth - bevel), (0, 0))
    inner = [ring(w + 2 * d, h + 2 * d, r + d, y, offset) for d, y in lip]
    mesh.loft(outer, caps=False)
    mesh.loft([outer[-1], inner[0]], caps=False)
    mesh.loft(inner, caps=False)
    mesh.loft([inner[-1], outer[0]], caps=False)


def display(assembly, path, unit, width, height):
    """The four lit corners carry just the plate UVs. Glass and border are separate parts."""
    w, h = np.array(unit["lit_mm"]) * MM
    z = height / 2 - unit["lit_top_mm"] * MM - h / 2
    part = assembly.group(path)
    window = (w + 0.006, h + 0.006)
    frame(
        part("AnodizedBlack", "Bezel"), np.zeros(3), width, height, 0.006, window, z, BEZEL, 0.0018
    )
    part("DisplayOff", "Mask").box(z * Z - 0.0034 * Y, (w + 0.007, 0.0068, h + 0.007), 0.003, 6)
    assembly.group(path, "display_surface")("DisplayLit", "Screen").plate(
        z * Z - 0.007 * Y, w, h
    )
    assembly.group(path, "cabin_glass")("CoverGlass", "CoverGlass").plate(
        z * Z - 0.008 * Y, *window
    )


def control(assembly, path, origin, material="Yoke"):
    """A translating key or rotating grip owns its geometry in its own local frame."""
    assembly.origins[path] = origin
    parent, name = path.rsplit("/", 1)
    return assembly.group(parent)(material, name)


def key(assembly, path, name, centre, width=0.016, height=0.010):
    assembly.group(path)("HardRubber", "KeySurrounds").box(
        centre, (width + 0.002, 0.0016, height + 0.002), 0.0024, 4, bevel=0.0006
    )
    button = control(assembly, path + "/Keys/" + name, centre)
    button.box(-0.0018 * Y, (width, 0.0036, height), 0.0019, 4, bevel=0.0009)


def encoder(assembly, path, name, centre, double=False):
    """Concentric, independently rotatable grips. Axis is local Y."""
    base = path + "/" + name
    collar = assembly.group(path)("Retainer", "KnobSeats")
    collar.bar(centre, centre - 0.001 * Y, 0.010 if double else 0.008, 32)
    if double:
        outer = control(assembly, base + "/Outer", centre, "HardRubber")
        knurl_grip(outer, -0.001 * Y, -Y, 0.009, 0.009, rows=3)
        outer.bar(-0.010 * Y, -0.011 * Y, 0.007, 32)
        inner = control(assembly, base + "/Inner", centre - 0.011 * Y)
        knurl_grip(inner, np.zeros(3), -Y, 0.006, KNOB - 0.011, teeth=18, rows=3)
    else:
        grip = control(assembly, base, centre, "HardRubber")
        knurl_grip(grip, -0.001 * Y, -Y, 0.007, 0.012, teeth=18, rows=3)


def main_controls(assembly, path, unit, width, height):
    row = unit["lower_edge"]
    origin = (row["up_mm"] * MM - height / 2) * Z - BEZEL * Y
    part = assembly.group(path)
    pairs = ((-1, "Left", ("Nearest", "DirectTo")), (1, "Right", ("Back", "Menu")))
    for sign, side, names in pairs:
        def at(inset):
            return origin + sign * (width / 2 - inset * MM) * X

        encoder(assembly, path, "Knob" + side, at(row["knob_inset_mm"]), double=True)
        for name, inset in zip(names, row["key_insets_mm"], strict=True):
            key(assembly, path, name, at(inset), 0.017, 0.011)
        p = at(np.mean(row["key_insets_mm"]))
        part("Retainer", "SensorRims").bar(p, p - 0.0007 * Y, 0.0026, 24)
        part("DisplayOff", "LightSensor" + side).revolve(
            p, -Y, [(0.0006, 0.0021), (0.0010, 0.0019), (0.0012, 0.0013)]
        )
    frame(
        part("Charcoal", "CardSlot"), origin, 0.034, 0.008, 0.002, (0.028, 0.003), 0, 0.0018, 0.0006
    )
    part("HardRubber", "CardSlotFloor").plate(origin - 0.0001 * Y, 0.028, 0.003)


def auxiliary_controls(assembly, path, name, width, height):
    """Assumed layouts pending the installation photographs."""
    row = (0.013 - height / 2) * Z - BEZEL * Y
    if name == "StandbyDisplay":
        encoder(assembly, path, "SettingKnob", row + (width / 2 - 0.016) * X)
        key(assembly, path, "Power", row - (width / 2 - 0.016) * X, 0.010)
    elif name == "Navigator":
        encoder(assembly, path, "TuningKnob", row + (width / 2 - 0.021) * X, double=True)
        encoder(assembly, path, "VolumeKnob", row - (width / 2 - 0.021) * X)
        for x, label in ((-0.013, "Home"), (0.013, "DirectTo")):
            key(assembly, path, label, row + x * X)
    else:
        for side, knob in ((-1, "HeadingKnob"), (1, "AltitudeKnob")):
            encoder(assembly, path, knob, side * (width / 2 - 0.017) * X - BEZEL * Y)
        for sign, labels in (
            (1, ("Autopilot", "FlightDirector", "Heading", "Navigation")),
            (-1, ("Approach", "Altitude", "VerticalSpeed", "Level")),
        ):
            for x, label in zip((-0.040, -0.021, 0.021, 0.040), labels, strict=True):
                key(assembly, path, label, x * X + sign * 0.010 * Z - BEZEL * Y)
        # The roller's spindle runs left to right, unlike the panel-normal encoders.
        wheel = control(assembly, path + "/PitchWheel", -BEZEL * Y, "HardRubber")
        knurl_grip(wheel, -0.006 * X, X, 0.0093, 0.012, teeth=28, rows=3)
        part = assembly.group(path)
        part("Retainer", "Spindle").bar(-BEZEL * Y - 0.009 * X, -BEZEL * Y + 0.009 * X, 0.002)


def build(assembly, layout):
    units = layout["units"]
    fascia(assembly, units)
    material = finish(assembly.stage, "DisplayLit")
    shader = UsdShade.Shader.Get(assembly.stage, material.AppendChild("PreviewSurface"))
    shader.CreateInput("emissiveColor", Sdf.ValueTypeNames.Color3f).Set(Gf.Vec3f(0.025, 0.046, 0.064))
    for name, unit in units.items():
        path = AVIONICS + name
        mount = UsdGeom.Xform.Define(assembly.stage, "/C172/" + path)
        mount.AddTranslateOp().Set(Gf.Vec3d(*unit["centre_m"]))
        mount.AddRotateXOp().Set(unit["tilt_deg"])
        part = assembly.group(path)
        width, height = np.array(unit["size_mm"]) * MM
        w, h = np.array(unit["cutout_mm"]) * MM
        if name == "MainDisplay":
            depth = unit["overall_depth_mm"] * MM - BEZEL - KNOB
        else:
            depth = unit["behind_panel_mm"] * MM
        part("Charcoal", "Chassis").box(
            depth / 2 * Y, (w - 0.001, depth, h - 0.001), 0.003, 5, bevel=0.001
        )
        if name == "ModeController":
            frame(
                part("AnodizedBlack", "Bezel"), np.zeros(3), width, height, 0.005,
                (0.015, 0.023), 0, BEZEL, 0.0014,
            )
        else:
            display(assembly, path, unit, width, height)
        for i in (-1, 1):
            for j in (-1, 1):
                p = i * (width / 2 - 0.006) * X + j * (height / 2 - 0.006) * Z
                retaining_screw(part, p - BEZEL * Y, -Y, 0.0024)
        if name == "MainDisplay":
            main_controls(assembly, path, unit, width, height)
        else:
            auxiliary_controls(assembly, path, name, width, height)
