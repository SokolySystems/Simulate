"""Fastener runs and overlapping skins, registered in the local frame of each host."""

import numpy as np
from skin_mesh import Cast, Fasteners, grid, pierce, joint, stud
from skin_foils import BREAK, OUTER, wing_edges, fin_aft
from surfaces import X, circle


def run(heads, host, side, start, end, pitch=0.043):
    for uv in np.linspace(start, end, round(np.linalg.norm(np.subtract(end, start)) / pitch) + 1):
        p, n = host.seat(uv, side)
        if n[host.axis] * side <= 0:
            raise ValueError(f"fastener on far face at {uv}")
        heads.head(p, n)


def lap(mesh, host, side, start, end):
    """The lifted edge of a sheet. Stay just above the paint across a splice."""
    delta = np.subtract(end, start)
    length = np.linalg.norm(delta)
    across = delta[::-1] * [-1, 1] / length
    offsets = np.linspace(start, end, round(length / 0.048) + 1)
    rows = [
        [host.point(uv + d * across, side, h) for uv in offsets]
        for d, h in ((0, 0.00086), (0.002, 0.00014))
    ]
    grid(mesh, rows, side < 0)


def tail_ports(assembly):
    base = assembly.meshes["Airframe/TailCone"]
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    skin = Cast(base)
    center = [-4.174, -0.133]
    radial = np.stack(circle(24), 1)
    for side in (-1, 1):
        outer, inner = [
            np.array([skin.point(center + r * q, side) for q in radial]) for r in (0.079, 0.077)
        ]
        pierce(base, center, 0.085, 0, side, outer, window=lambda q: q[:, :, 0].mean(1) * side > 0)
        joint(hw("Seam"), outer, inner, side * X)
        hw("Enamel").cap(inner[::side])
        for q in radial[2::8]:
            p, n = skin.seat(center + 0.067 * q, side)
            stud(hw("Fasteners"), p, n, 0.005)


def fuselage(assembly):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "cabin_exterior")
    tail = Cast(meshes["Airframe/TailCone"])
    wall = Cast(meshes["Airframe/CabinWhite"])
    doors = Cast(meshes["Airframe/CabinStripe"])
    belly = Cast(meshes["Airframe/GearStruts"], 2)
    aft = Fasteners(part("Rivet", "Cone"))
    frames = Fasteners(part("Rivet", "Frames"))
    panels = Fasteners(part("Rivet", "Doors"))
    keel = Fasteners(part("Rivet", "Belly"))
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    for side in (-1, 1):
        for a, b in [((-1.883, 0.071), (-4.36, -0.021)), ((-1.883, -0.348), (-4.368, -0.303))]:
            run(aft, tail, side, a, b)
            lap(seams, tail, side, np.subtract(a, [0, 0.009]), np.subtract(b, [0, 0.009]))
        for y in (-1.89, -2.54, -3.26, -3.95, -4.35):
            run(aft, tail, side, (y, -0.406), (y, -0.032), 0.047)
        for y in (0.418, 0.714, 1.087, -0.641, -1.846):
            run(frames, wall, side, (y, -0.493), (y, 0.029), 0.037)
        for z in (-0.143, 0.009, 0.08):
            run(frames, wall, side, (0.439, z), (0.88 if z > 0.05 else 1.061, z), 0.036)
        lap(seams, wall, side, (0.428, 0.018), (1.082, 0.018))
        run(frames, wall, side, (-1.78, 0.009), (-0.68, 0.009))
        run(panels, doors, side, (-0.558, 0.012), (0.336, 0.012), 0.037)
        run(panels, doors, side, (0.37, -0.447), (0.349, 0.032), 0.036)
        run(keel, belly, -1, (0.29 * side, -1.79), (0.29 * side, 1.044), 0.048)
        for y in (-1.27, -0.69, 0.304, 0.954):
            run(keel, belly, -1, (0.02 * side, y), (0.45 * side, y), 0.043)
    for z in (-0.478, -0.054):
        run(panels, doors, -1, (-1.66, z), (-1.35, z))


def flight(assembly, base):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "wing_hardware")
    wing = Cast(meshes["Airframe/HighWingTrim"], 2)
    fin = Cast(meshes["Airframe/Fin"])
    stab = Cast(meshes["Airframe/Stabilizer"], 2)
    for s, hand in ((-1, "Left"), (1, "Right")):
        heads = Fasteners(part("Rivet", "Wing" + hand))
        for sign, y in ((-1, 0.078), (-1, -0.56), (1, -0.523)):
            run(heads, wing, sign, (0.594 * s, y), (5.22 * s, y), 0.061)
        for x in (1.215, 2.356, 3.32, 4.156, 5.19):
            run(heads, wing, -1, (s * x, 0.274), (s * x, -0.51), 0.061)
        tail = Fasteners(part("Rivet", "Tail"))
        for z in np.linspace(0.111, 1.296, 26):
            tail.head(*fin.seat((fin_aft(z) + 0.036, z), s))
        run(tail, stab, -1, (0.226 * s, -4.741), (1.467 * s, -4.741), 0.052)
        # The long pressings are integral with Surface. The end buttons remain under
        # the original Pressings path and follow that mesh through the whole throw.
        for name, a, b, count in (
            ("Flap", 0.564, BREAK - 0.004, 19),
            ("Aileron", BREAK + 0.005, OUTER - 0.004, 32),
        ):
            path = "ControlSurfaces/" + name + hand
            origin = np.asarray(
                base.GetPrimAtPath("/C172/" + path).GetAttribute("xformOp:translate").Get()
            )
            part_role = assembly.metadata[path + "/Surface"][1]
            buttons = Fasteners(assembly.group(path, part_role)("Rivet", "Pressings"))
            host = Cast(meshes[path + "/Surface"], 2)
            for x in np.linspace(a, b, count + 2)[1:-1]:
                uv = [x * s, wing_edges(x)[1] + 0.03] - origin[:2]
                for sign in (-1, 1):
                    buttons.head(*host.seat(uv, sign))


def build(assembly, base):
    tail_ports(assembly)
    fuselage(assembly)
    flight(assembly, base)
