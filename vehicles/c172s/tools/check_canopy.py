# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Independent contact, projection and visibility checks for the composed 172S canopy."""

import argparse
import csv
import json
from pathlib import Path

import numpy as np
from cabin_stations import to_survey
from check_detail import AVIONICS, EYE, PANEL, TAILS, check, verify_mesh
from pxr import Usd, UsdGeom
from stations import DISC_Y, FIREWALL_Y as FIREWALL

# Independent of the generator. See design/canopy.md for the datum, measured
# points, original image size and the uncertainty of the estimated camera.
AIRFRAME = "/C172/Airframe/"
CABIN = "/C172/Cabin/"
FDK_EYE = np.array([7.43345335, 8.15965904, -0.46166093])


def geometry(stage, path):
    prim = stage.GetPrimAtPath(path)
    check(prim and prim.IsA(UsdGeom.Mesh), f"missing {path} mesh")
    return verify_mesh(prim, fabrication=False)


def combine(stage, *paths):
    triangles = []
    for path in paths:
        points, faces = geometry(stage, path)
        triangles.append(points[faces])
    return np.vstack(triangles)


def intersections(origin, ray, triangles):
    """Two-sided ray/triangle tests. The end of the requested segment is at t=1."""
    a, b, c = triangles.transpose(1, 0, 2)
    e, f = b - a, c - a
    p = np.cross(ray, f)
    q = np.cross(origin - a, e)
    det = (e * p).sum(axis=1)
    valid = np.abs(det) > 1e-12
    inv = 1 / np.where(valid, det, 1.0)
    u = ((origin - a) * p).sum(axis=1) * inv
    v = (q @ ray) * inv
    inside = valid & (u >= -1e-7) & (v >= -1e-7) & (u + v <= 1.0000001)
    return ((q * f).sum(axis=1) * inv)[inside]


def check_sill(stage, border):
    """Look just below the windshield edge from both seats along its entire curve."""
    if stage.GetPrimAtPath(AIRFRAME + "Rivets/Bulkheads"):
        # In the WL frame the centre of the apron rises to 403 mm,
        # both posts start at Y 408 mm and run aft from there.
        rim = border[(border[:, 1] > 0.400) & (border[:, 2] < 0.415)]
    else:
        rim = border[(border[:, 1] > 0.493) & (border[:, 2] < 0.36)]
    check(len(rim) >= 3, "missing windscreen base")
    rim = rim[np.argsort(rim[:, 0])]
    check(rim[0, 0] < -0.53 and rim[-1, 0] > 0.53, "screen stops short of a door post")
    chord = np.diff(rim, axis=0)
    lengths = np.linalg.norm(chord, axis=1)
    check(lengths.min() > 0.001 and lengths.max() < 0.08, "discontinuous sill")
    direction = chord / lengths[:, None]
    angle = np.rad2deg(np.arccos(np.clip((direction[:-1] * direction[1:]).sum(1), -1, 1)))
    check(angle.max() < 16, f"faceted windscreen base, maximum bend {angle.max():.2f} deg")
    seals = combine(
        stage,
        AIRFRAME + "NoseCowlingWhite",
        AIRFRAME + "CabinWhite",
        AIRFRAME + "WindowSurrounds/SillBond",
        AIRFRAME + "WindowSurrounds/ApronStrip",
        AIRFRAME + "WindowSurrounds/Enamel",
        AIRFRAME + "WindowSurrounds/WhitePaint",
        AIRFRAME + "WindowSurrounds/DoorSeal",
        CABIN + "WindowReveals/Windscreen/HardRubber",
        CABIN + "WindowReveals/Windscreen/Shroud",
        CABIN + "WindowReveals/Windscreen/DoorTrim",
    )
    seals = seals[(seals[:, :, 1].max(1) > 0.36) & (seals[:, :, 2].min(1) < 0.43)]
    samples = np.vstack((rim, (rim[:-1] + rim[1:]) * 0.5))
    # Check local sheet contact along the sloping apron. A point dropped
    # vertically below this edge is already inside the cowl.
    for distance in (0.004, 0.022):
        for point in samples:
            x = point[0] / 0.55
            direction = np.array([x, 0.0, max(0.0, 1 - x*x)])
            direction /= np.linalg.norm(direction)
            hits = intersections(point + [0, distance, 0], direction, seals)
            check((abs(hits) < distance + 0.003).any(), f"missing apron at {point}")

    # Independently shoot the original sight lines just below the sill.
    # They must hit an opaque surface before reaching the propeller plane.
    # On the left, several cross the cutout closed by the service door.
    cowling = combine(stage, AIRFRAME + "CowlHardware/ServiceDoor",
                      AIRFRAME + "NoseCowlingStripe", AIRFRAME + "CabinStripe",
                      AIRFRAME + "Doors/Oil/OilDoor", AIRFRAME + "CowlHardware/DoorSeal",
                      AIRFRAME + "NoseBowl/WhitePaint")
    opaque = np.vstack((seals, cowling))
    for eye in (EYE, EYE * [-1, 1, 1]):
        for below in (0.004, 0.022):
            for target in samples - [0, 0, below]:
                ray = target - eye
                hits = intersections(eye, ray, opaque)
                before_disc = (DISC_Y - eye[1]) / ray[1]
                check(((hits > 0) & (hits < before_disc)).any(),
                      f"visible gap from {eye} toward {target}")
    return f"{4 * len(samples)} blocked sill rays, {angle.max():.2f} deg max bend"


def pane_boundaries(points, faces, pairs, counts):
    """Return the simple rims of the six independently connected sheets."""
    # A single screen and backlight span the centreline. Check each
    # connected pane independently so a split cannot cancel a hole.
    neighbours = [set() for _ in points]
    for i, j in pairs:
        neighbours[i].add(j)
        neighbours[j].add(i)
    label = np.full(len(points), -1)
    panes = []
    for seed in range(len(points)):
        if label[seed] != -1:
            continue
        stack = [seed]
        while stack:
            i = stack.pop()
            if label[i] == -1:
                label[i] = len(panes)
                stack.extend(neighbours[i])
        keep = label == len(panes)
        check(keep.sum() - keep[pairs[:, 0]].sum() + keep[faces[:, 0]].sum() == 1, "pane is not a disk")
        panes.append(points[keep])
    spans = [p[:, 1].mean() for p in panes if p[:, 0].min() < 0 < p[:, 0].max()]
    check(len(panes) == 6 and len(spans) == 2 and min(spans) < -1 and max(spans) > 0,
          "expected one windscreen, one backlight, two quarter and two door panes")
    rim = pairs[counts == 1]
    nodes, degree = np.unique(rim, return_counts=True)
    check((degree == 2).all(), "branched pane boundary")
    return rim, nodes


def check_glazing(stage):
    """Require a continuous aperture seat and outward lip or bedding on each glass edge."""
    hosts = [AIRFRAME + name for name in ("", "Doors/Left/", "Doors/Right/")]
    vertices, indices = [], []
    offset = 0
    for host in hosts:
        path = host + "CabinGlass"
        v, f = geometry(stage, path)
        check(UsdGeom.Mesh.Get(stage, path).GetDoubleSidedAttr().Get(), f"one-sided {path}")
        vertices.append(v)
        indices.append(f + offset)
        offset += len(v)
    points, faces = np.vstack(vertices), np.vstack(indices)
    # A split shading normal may reference two indices at exactly the same
    # world point. Weld exact positions for topology, with no spatial tolerance.
    points, inverse = np.unique(points, axis=0, return_inverse=True)
    faces = inverse[faces]
    edges = np.stack((faces, np.roll(faces, 1, axis=1)), axis=-1).reshape(-1, 2)
    pairs, counts = np.unique(np.sort(edges, axis=1), return_counts=True, axis=0)
    check(counts.max() <= 2, "overlapping glazing")
    rim, nodes = pane_boundaries(points, faces, pairs, counts)
    sill = check_sill(stage, points[nodes])
    a, b, c = points[faces].transpose(1, 0, 2)
    normals = np.zeros_like(points)
    np.add.at(normals, faces, np.cross(b - a, c - a)[:, None])
    locations = np.vstack((points[nodes], points[rim].mean(axis=1)))
    normals /= np.linalg.norm(normals, axis=1, keepdims=True)
    rays = np.vstack((normals[nodes], normals[rim].mean(axis=1)))
    retainers = [host + "WindowSurrounds/" + name for host in hosts
                 for name in ("WhitePaint", "DoorSeal")]
    retainers.extend(AIRFRAME + "WindowSurrounds/" + name for name in
                     ("QuarterSeal", "RootSeal", "Enamel", "SillBond", "ApronStrip"))
    metal = combine(stage, *retainers, AIRFRAME + "HeaderBond")
    # The door rubber is a three-sided extrusion over the opening. Its
    # inner face terminates on the door skin at the glass cut line.
    skin = combine(stage, *(host + "CabinStripe" for host in hosts[1:]),
                   AIRFRAME + "NoseCowlingWhite", AIRFRAME + "CabinTrim", AIRFRAME + "CabinWhite")
    metal = np.vstack((metal, skin))
    low, high = metal.min(axis=1), metal.max(axis=1)
    for origin, ray in zip(locations, rays):
        local = ((high > origin - 0.013) & (low < origin + 0.013)).all(axis=1)
        hits = intersections(origin, ray / np.linalg.norm(ray), metal[local])
        near = hits[np.abs(hits) < 0.013]
        # The two ends of a root bead bear on perpendicular returns.
        # Test across the fold as well as normal to the pane at that vertex.
        if abs(abs(origin[0]) - 0.543) < 1e-6 and origin[2] > 0.66:
            axis = [np.sign(origin[0]), 0, 0] if origin[2] > 0.8 else [0, 1, 0]
            across = intersections(origin, np.array(axis), metal[local])
            near = np.r_[near, across[abs(across) < 0.004]]
        check(near.size and near.min() <= 1e-6 and near.max() > 0.0005,
              f"unseated glass rim at {origin}")
    return f"{sill}, {len(locations)} captured edge samples"


def clip_projection(vertices, axis, limit, side):
    """Clip a convex polygon at one side of the projection frustum."""
    clipped = []
    for a, b in zip(vertices, vertices[1:] + vertices[:1]):
        da, db = side * (a[axis] - limit), side * (b[axis] - limit)
        if da >= 0:
            clipped.append(a)
        if (da < 0) != (db < 0):
            clipped.append(a + (b - a) * (da / (da - db)))
    return clipped


def check_display_clearance(stage):
    """Bound each neutral silhouette on the lit plane, across its full width."""
    screen, _ = geometry(stage, AVIONICS + "MainDisplay/Screen")
    # Measure the cutout through both layers of the dashboard, not the case.
    mount = stage.GetPrimAtPath(AVIONICS + "MainDisplay")
    x, _, z = to_survey(mount.GetAttribute("xformOp:translate").Get())
    for material in ("Panel", "Shroud"):
        board = to_survey(combine(stage, PANEL + "Fascia/" + material))
        # Sample the flat flange next to the cut, before the curved shoulders.
        y = board[:, :, 1][abs(board[:, :, 0] - x) < .135].min() + .002
        for ray, size in (([1, 0, 0], 0.262), ([0, 0, 1], 0.1851)):
            hits = intersections(np.array([x, y, z]), np.array(ray), board)
            walls = [hits[hits < 0].max(), hits[hits > 0].min()]
            check(np.allclose(walls, [-size / 2, size / 2], atol=1e-7), f"{material} cutout")
    right, up = screen[1] - screen[0], screen[3] - screen[0]
    width, height = np.linalg.norm(right), np.linalg.norm(up)
    right, up = right / width, up / height
    normal = np.cross(up, right)
    distance = (screen[0] - EYE) @ normal

    def projected(root):
        group = stage.GetPrimAtPath(root)
        check(group, f"missing {root}")
        paths = [p.GetPath() for p in Usd.PrimRange(group) if p.IsA(UsdGeom.Mesh)]
        triangles = combine(stage, *paths)
        delta = triangles - EYE
        fraction = (delta @ normal) / distance
        check(fraction.min() > 0, f"{root} crosses eye plane")
        on_screen = EYE + delta / fraction[:, :, None] - screen[0]
        x = on_screen @ right
        # Perspective preserves straight edges. Inverse depth is affine
        # in this plane, so clip at the glass as well as at both sides.
        z = on_screen @ up
        inside = (fraction <= 1) & (x >= 0) & (x <= width)
        heights = z[inside].tolist()
        bounds = (fraction.min(1) <= 1) & (x.max(1) >= 0) & (x.min(1) <= width)
        boundary = bounds & ~inside.all(1)
        for triangle in np.stack((x[boundary], z[boundary], 1 / fraction[boundary]), axis=2):
            poly = clip_projection(list(triangle), 2, 1, 1)
            poly = clip_projection(poly, 0, 0, 1)
            poly = clip_projection(poly, 0, width, -1)
            heights.extend(point[1] for point in poly)
        check(heights, f"{root} does not span the display")
        return np.asarray(heights)

    below = -projected(CABIN + "Controls/Pilot").max()
    above = projected(PANEL + "GlareShield").min() - height
    check(below > 0, f"yoke may cover the bottom {-below * 1000:.2f} mm")
    check(above > 0, f"glare shield may cover the top {-above * 1000:.2f} mm")
    return (
        f"neutral main screen hidden area 0% from pilot eye "
        f"(projected clearance {below * 1000:.2f} mm below, {above * 1000:.2f} mm above)"
    )


def check_visors(stage):
    """One thin pane per arm. Leave a clear forward view from either seat."""
    prim = stage.GetPrimAtPath(CABIN + "Lining/SunVisors")
    check(prim and prim.GetAttribute("sim:partRole").Get() == "cabin_glass", "visor role")
    material = prim.GetRelationship("material:binding").GetTargets()[0]
    shader = stage.GetPrimAtPath(material.AppendChild("PreviewSurface"))
    check(0 < shader.GetAttribute("inputs:opacity").Get() < 1, "visor transmission")
    points, faces = verify_mesh(prim)
    for eye in (EYE, EYE * [-1, 1, 1]):
        pane = points[np.sign(eye[0]) * points[:, 0] > 0]
        check(len(pane) and pane[:, 2].min() > eye[2], "visor below the horizon")
        ray = pane.mean(axis=0) - eye
        hits = intersections(eye, ray, points[faces])
        check(len(hits) and np.allclose(hits, 1), "visor folded or doubled")
    return f"visors clear level sight by {(points[:, 2].min() - EYE[2]) * 1000:.1f} mm"


def check_apron(stage):
    """Check the exterior shoulder where the panel could poke through the cowl."""
    skin = combine(stage, AIRFRAME + "WindowSurrounds/WhitePaint", AIRFRAME + "NoseCowlingWhite",
                   AIRFRAME + "WindowSurrounds/Enamel", AIRFRAME + "CabinGlass",
                   AIRFRAME + "WindowSurrounds/SillBond")
    brow = combine(stage, PANEL + "GlareShield/Shroud", PANEL + "Fascia/Shroud")
    skin = skin[(skin[:, :, 1].min(1) < 0.97) & (skin[:, :, 1].max(1) > 0.90)]
    vertical = np.array([0, 0, 1])
    count = 0
    for x in np.linspace(-0.36, 0.36, 37):
        for y in np.linspace(0.918, 0.94, 9):
            origin = np.array([x, y, 0.0])
            outside = intersections(origin, vertical, skin)
            inside = intersections(origin, vertical, brow)
            check(outside.size and outside.max() > 0.26, f"open apron at {origin}")
            check(not inside.size or inside.max() < outside.max(), f"exposed panel at {origin}")
            count += 1
    return f"{count} exterior apron rays"


def front_survey(stage):
    """Read the nominal seats independently of the fabrication code."""
    frames = stage.GetPrimAtPath(AIRFRAME + "Rivets/Frames")
    if not frames or not frames.GetAttribute("sim:frontSurvey"):
        return {}
    with (Path(__file__).resolve().parents[1] / "design/front_features.csv").open() as stream:
        return {
            row["id"]: np.array([float(row["a_mm"]), float(row["b_mm"])]) * .001
            for row in csv.DictReader(stream)
        }


def check_handles(stage):
    shell = combine(stage, AIRFRAME + "NoseCowlingWhite")
    handles = combine(stage, AIRFRAME + "CowlHardware/WhitePaint")
    marks = front_survey(stage)
    if marks:
        cheek = np.vstack((shell, combine(stage, AIRFRAME + "CabinWhite")))
        for prefix, side in (("P", -1), ("S", 1)):
            for i in (0, 1):
                origin = np.r_[0., marks[f"{prefix}.grip.{i}"]]
                direction = np.array([side, 0, 0])
                skin = intersections(origin, direction, cheek)
                grip = intersections(origin, direction, handles)
                check(skin.size and grip.size and grip.min() < skin.max() < grip.max(),
                      f"grab handle detached at {origin}")
        return
    up = np.array([0, 0, 1])
    feet = ((0.4677, 0.94265), (0.4535, 1.049))
    if stage.GetPrimAtPath(AIRFRAME + "Rivets/Bulkheads"):
        # Survey coordinates on the stepped upper cowl, in the WL frame.
        feet = ((0.47505, 0.88949), (0.45834, 0.96782))
    for side in (-1, 1):
        for x, y in feet:
            foot = np.array([side * x, y, 0])
            skin = intersections(foot, up, shell)
            grip = intersections(foot, up, handles)
            check(
                skin.size and grip.size and grip.min() < skin.max() < grip.max(),
                f"grab handle detached at {foot}",
            )


def under_foot(surface, gasket, fairing, foot, normal, mount):
    """The substrate, gasket and molded foot must overlap on the nominal station."""
    substrate = intersections(foot, normal, surface)
    check(substrate.size, f"{mount} misses the supporting skin")
    skin = substrate.max()
    pad = intersections(foot, normal, gasket)
    pad = pad[np.abs(pad - skin) < 0.008]
    body = intersections(foot, normal, fairing)
    check(len(pad) >= 2 and pad.min() < skin < pad.max(), f"floating gasket on {mount}")
    check(
        len(body) >= 2 and body.min() <= pad.max() and body.max() > pad.max(),
        f"{mount} misses gasket",
    )
    return foot + normal * skin


def check_mount(stage, surface, foot, normal, mount, dx, dy):
    """Check the centre and four quadrants on the curved supporting skin."""
    gasket = combine(stage, AIRFRAME + "AntennaHardware/DoorSeal")
    fairing = combine(stage, AIRFRAME + mount)
    for u in (-1, 1):
        for v in (-1, 1):
            offset = np.multiply(dx, u) + np.multiply(dy, v)
            under_foot(surface, gasket, fairing, foot + offset, normal, mount)
    return under_foot(surface, gasket, fairing, foot, normal, mount)


def reference_pixel(tip):
    """FDK 2006. A fitted check on rake and spread, not an independent survey."""
    axes = np.array(
        [
            [-0.83095551, 0.54869521, -0.09190493],
            [0.06412269, -0.06963633, -0.99550945],
            [-0.55263118, -0.83311725, 0.02268088],
        ]
    )
    x, y, z = axes @ (tip - FDK_EYE)
    return np.array([960, 720]) + 1813.03605 * np.array([x, y]) / z


def exposure(wing, start, tip):
    """Find the leading edge which hides the lower section of each COMM whip."""

    def hidden(t):
        ray = start + t * (tip - start) - FDK_EYE
        hits = intersections(FDK_EYE, ray, wing)
        return ((hits > 0) & (hits < 1)).any()

    check(hidden(0) and not hidden(1), "COMM tip should be visible and base hidden")
    low, high = 0.0, 1.0
    for _ in range(14):
        mid = (low + high) * 0.5
        if hidden(mid):
            low = mid
        else:
            high = mid
    return reference_pixel(start + high * (tip - start)) - reference_pixel(tip)


def check_joint(stage, rod, path):
    """Test the mating end along the shaft's own axis, independent of vertex order."""
    centre = rod.mean(axis=0)
    _, _, axes = np.linalg.svd(rod - centre, full_matrices=False)
    axis = axes[0]
    distance = (rod - centre) @ axis
    stops = intersections(centre, axis, combine(stage, AIRFRAME + path))
    # The rubber boot or ferrule must cover at least 1 mm of the rod.
    check(len(stops) >= 2, f"rod misses {path}")
    overlap = min(stops.max(), distance.max()) - max(stops.min(), distance.min())
    check(overlap > 0.001, f"rod detached from {path}")
    ends = centre + np.outer([distance.min(), distance.max()], axis)
    return ends[np.argsort(ends[:, 2])]


def check_parked_rod(rod, side, exterior):
    """Use the installed survey for the two different whips on the parked aircraft."""
    # IMG_0445 and IMG_0454, native pixel coordinates. Each mark after the
    # tip measures the shaft centre at a fixed image row. Foreshortening
    # makes the apparent angle vary between the two sides.
    if side < 0:
        view, mark = "0445", [2337, 659]
        centres = [(2143, 996), (2162.5, 963), (2182, 929), (2201.5, 894), (2223.5, 857),
                   (2244, 820), (2266, 781), (2289, 741), (2312.5, 700)]
    else:
        view, mark = "0454", [755, 110]
        centres = [(572, 703), (584.5, 658), (598, 610), (612.5, 557), (632.5, 499),
                   (652.5, 436), (674, 367), (698.5, 290), (725, 206)]

    def project(name, points):
        camera = exterior[name]
        q = (points-camera["eye"]) @ np.asarray(camera["axes"]).T
        check(np.all(q[..., 2] > 0), f"{name} rod behind eye")
        uv = q[..., :2]/q[..., 2:]
        return (uv*camera["f"]*(1+camera["k1"]*(uv*uv).sum(-1, keepdims=True))
                + [camera["cx"], camera["cy"]])

    # Eight circular sections precede the two caps. The single straight
    # least-squares axis used for socket contact cannot measure a bow.
    check(len(rod) == 162, "unexpected COMM sections")
    path = rod[:128].reshape(8, 16, 3).mean(axis=1)
    image = project(view, path)
    error = np.linalg.norm(image[-1]-mark)
    check(error < 15, f"{view} COMM tip offset {error:.2f} px")
    u, v = np.asarray(centres).T
    check(image[0, 1] > v.max() and image[-1, 1] < v.min(), f"{view} incomplete shaft")
    drift = np.abs(u-np.interp(v, image[::-1, 1], image[::-1, 0])).max()
    check(drift < 5, f"{view} COMM shaft offset {drift:.2f} px")
    report = f"{view} COMM tip {error:.2f} px, maximum shaft offset {drift:.2f} px"
    if side < 0:
        far = np.linalg.norm(project("0452", path[-1])-[2300, 1162])
        check(far < 15, f"0452 COMM tip offset {far:.2f} px")
        report += f", 0452 tip {far:.2f} px"
    return report


def check_antennas(stage, exterior=None):
    roof = combine(stage, AIRFRAME + "CabinTrim", AIRFRAME + "HighWingTrim",
                   AIRFRAME + "WingServices/RootNose")
    fin = combine(stage, AIRFRAME + "CabinWhite", AIRFRAME + "Fin")
    metrics = []
    for side, comm, label, mark, length in (
        (1, "Com1Whip", "Right", [1066, 517], [15, 11]),
        (-1, "Com2Whip", "Left", [1191, 519], [18, 12]),
    ):
        base = np.array([0.543 * side, FIREWALL - 61.2 * 0.0254, 0])
        root = check_mount(
            stage, roof, base, np.array([0, 0, 1]), comm + "Base", [0.015, 0, 0], [0, 0.027, 0]
        )
        rod, _ = geometry(stage, AIRFRAME + comm)
        start, tip = check_joint(stage, rod, comm + "Base")
        check(tip[1] < root[1] - 0.39 and tip[2] > root[2] + 0.25, f"bad rake on {comm}")
        if exterior is not None:
            metrics.append(check_parked_rod(rod, side, exterior))
        else:
            error = np.linalg.norm(reference_pixel(tip) - mark)
            visible = exposure(roof, start, tip)
            check(error < 15, f"{comm} tip offset {error:.1f} px")
            check(np.abs(visible - length).max() < 5, f"{comm} exposed segment {visible} px")
            metrics.append(
                f"{comm} offset {error:.1f} px, visible {visible[0]:.1f} × {visible[1]:.1f} px"
            )
        foot = np.array([0, -5.140, 1.783])
        anchor = check_mount(
            stage,
            fin,
            foot,
            np.array([side, 0, 0]),
            "VorMount" + label,
            [0, 0.018, 0],
            [0, 0, 0.006],
        )
        whisker, _ = geometry(stage, AIRFRAME + "VorElement" + label)
        check_joint(stage, whisker, "AntennaHardware/Fasteners")
        spread = (whisker - anchor) * np.array([side, -1, 1])
        check(
            spread[:, 0].max() > 0.40 and spread[:, 1].max() > 0.42, f"reversed NAV element {label}"
        )
        # IMG_0448 and IMG_0452 place each tip below its side boot.
        tip = np.array([side*.444, -5.589 if side < 0 else -5.569,
                        1.767 if side < 0 else 1.766])
        check(np.linalg.norm(whisker - tip, axis=1).min() < 0.004, f"NAV tip {label}")
        base = np.array([side*.066, -5.184, 1.782])
        direction = (tip - base) / np.linalg.norm(tip - base)
        off_axis = np.linalg.norm(np.cross(whisker - base, direction), axis=1)
        check(off_axis.max() < 0.009, f"bent NAV element {label}")
    return "4 seated mounts, " + ", ".join(metrics)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("--outside", type=Path, help="Parked COMM survey JSON. Default uses FDK 2006.")
    args = parser.parse_args()
    exterior = json.loads(args.outside.read_text()) if args.outside else None
    for tail in TAILS:
        stage = Usd.Stage.Open(str(args.package.resolve() / f"usd/{tail}.usda"))
        check_handles(stage)
        metrics = [check_glazing(stage), check_apron(stage), check_antennas(stage, exterior), check_visors(stage)]
        if tail == "n642sp":
            metrics.append(check_display_clearance(stage))
        else:
            geometry(stage, PANEL + "Instruments/glareshield/compass")
        print(f"{tail}: {', '.join(metrics)}")


if __name__ == "__main__":
    main()
