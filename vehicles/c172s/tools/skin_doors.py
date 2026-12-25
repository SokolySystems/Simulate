"""Separate the removable leaves from the fixed body without editing the interior layer."""

import numpy as np
from pxr import Sdf, UsdGeom, UsdShade, Vt
from skin_mesh import grid, patch
from skin_windows import components
from surfaces import X, Y, Z, Mesh


ROOT = "/C172/Airframe/Doors/"


def returns(assembly, kind, rim, side):
    """Recess the fixed sill, scuff strip and the lip behind the closed panel."""
    trim = assembly.group("Airframe/Jambs", "cabin_exterior")
    n = side * X
    edge = rim - 0.006 * n
    inside = rim - (0.021 if kind == "baggage" else 0.027) * n
    flange = inside.copy()
    flange[:, 1:] += (rim[:, 1:].mean(0) - rim[:, 1:]) * (0.05 if kind == "baggage" else 0.021)
    grid(trim("Enamel"), [edge, inside], side < 0, True)
    grid(trim("DoorSeal"), [inside, flange], side < 0, True)
    if kind == "baggage":
        leaf = assembly.group("Airframe/Doors/Baggage", "cabin_exterior")
        lining = leaf("Enamel", "InnerPanel")
        back = rim - .013 * n
        back[:, 1:] += .046 * (rim[:, 1:].mean(0) - rim[:, 1:])
        lining.cap(back)
        grid(lining, [back, back + .010 * n], False, True)
        for z in (-0.103, -0.368):
            p = rim[np.argmin(np.linalg.norm(rim[:, 1:] - [-1.30, z], axis=1))].copy()
            p[2] = z
            p -= 0.002 * X
            leaf("Brushed", "HingePins").bar(p - .039 * Z, p + .039 * Z, .0029, 12)
            for i in (-1, 0, 1):
                q = p + .025 * i * Z
                leaf("Enamel", "Knuckles").bar(q - .012 * Z, q + .012 * Z, .0042, 16)


def oil_flange(assembly, rim, host):
    """Fixed countersunk flange and rolled hinge barrel visible in 0460."""
    part = assembly.group("Airframe/CowlHardware", "nose_cowling")
    foot = rim - .004 * Z
    aperture = foot.copy()
    aperture[:, :2] += (rim[:, :2].mean(0) - rim[:, :2]) * .079
    grid(part("Shield", "OilFlange"), [foot, aperture, aperture - .003 * Z], True, True)
    # The hinge pin stays in the fixed flange when the cover opens.
    # The straight hinge edge is the last segment of the oil-door outline.
    p = (rim[0] + rim[-11]) * .5 - .007 * Z
    axis = rim[-11] - rim[0]
    axis /= np.linalg.norm(axis)
    # Offset toward the aft corner. The turned leaf lies under the deck.
    p -= .0045 * axis
    normal = np.cross(axis, Z)
    q = p - .0085 * normal - .004 * Z
    part("Shield", "HingePlate").box(
        q, (.020, .103, .002), .00065, 3, (normal, axis, Z), bevel=.00055
    )
    part("Brushed", "OilPin").bar(p - .053 * axis, p + .053 * axis, .003, 12)
    for i in (-2, 0, 2):
        q = p + i * .020 * axis
        part("Shield", "OilHinge").bar(q - .0095 * axis, q + .0095 * axis, .004, 12)
    lid = assembly.group("Airframe/Doors/Oil", "nose_cowling")
    # A fan from the mean rim height pierces the dished cover near the latch.
    # Re-sample the deck after shrinking the footprint of the backing sheet.
    def underside(x, y):
        return host.point((x, y), 1) - .0032 * Z

    xy = rim[:, :2]
    back = np.array([underside(*q) for q in xy + .067 * (xy.mean(0) - xy)])
    liner = lid("Shield", "InnerPanel")
    patch(liner, back, flip=True, fill=underside, pitch=.018)
    grid(liner, [back, back + .0018 * Z], False, True)
    for i in (-1, 1):
        q = p + i * .020 * axis
        lid("Shield", "Knuckles").bar(q - .0095 * axis, q + .0095 * axis, .004, 12)


def classify(name, points, faces):
    """Keep the screen, rear windows, pillars and forward kick trim on the body."""
    centers = points[faces].mean(axis=1)
    x, y, z = centers.T
    if name == "CabinStripe":
        return np.where(y < -1, 2, np.sign(x))
    if name == "DoorCards":
        # The upholstery runs on past the front of the door under the dashboard.
        return np.where(y < .35, np.sign(x), 0)
    if name in ("Armrest", "Latch", "DoorButtons"):
        return np.sign(x)
    raise ValueError(name)


def moving_island(name, center):
    """Classify whole connected sweeps so the rounded ends do not straddle groups."""
    x, y, z = center
    if abs(x) < .40 or not -.59 < y < .355:
        return False
    if name.startswith(("Window", "CabinGlass")):
        return True
    return z < .17 or name == "Lining/DoorTrim"


def subset(mesh, points, normals, faces, cap=0):
    """Re-index only referenced vertices. Keep the source hard edges and vertex normals."""
    ids, f = np.unique(faces.reshape(-1), return_inverse=True)
    v, n = points[ids], normals[ids]
    if cap:
        # Re-close the vinyl shell at the .350 m section on both sides of the cut.
        if cap > 0:
            v[abs(v[:, 1] - .35) < 1e-6, 1] -= .0004
        for hand in (-1, 1):
            section = v[(v[:, 0] * hand > 0) & (abs(v[:, 1] - .35) < .0005)]
            if not len(section):
                continue
            section = np.unique(section, axis=0)
            inner, outer = [p[p[:, 2].argsort()] for p in np.split(section, 2)]
            if hand < 0:
                inner, outer = outer, inner
            if len(inner) != len(outer) or not np.allclose(inner[:, 2], outer[:, 2]):
                raise ValueError("unpaired latch return")
            edge = Mesh()
            grid(edge, [inner, outer], reverse=(cap < 0) != (hand < 0))
            f = np.r_[f, edge.faces[0].ravel() + len(v)]
            v = np.vstack((v, edge.points[0]))
            n = np.vstack((n, edge.normals[0]))
    mesh.CreatePointsAttr(Vt.Vec3fArray.FromNumpy(v.astype(np.float32)))
    mesh.CreateNormalsAttr(Vt.Vec3fArray.FromNumpy(n.astype(np.float32)))
    mesh.SetNormalsInterpolation("vertex")
    mesh.CreateFaceVertexCountsAttr(Vt.IntArray.FromNumpy(np.full(len(f)//3, 3, np.int32)))
    mesh.CreateFaceVertexIndicesAttr(Vt.IntArray.FromNumpy(f.astype(np.int32)))
    mesh.CreateExtentAttr(Vt.Vec3fArray.FromNumpy(np.array([v.min(0), v.max(0)], np.float32)))


def partition(stage, detail, path):
    """Write stronger topology opinions where a detail batch crosses the door perimeter."""
    src = "/C172/" + path
    local = path in ("Airframe/CabinStripe", "Airframe/Rivets/Doors")
    source = UsdGeom.Mesh.Get(stage if local else detail, src)
    prim = source.GetPrim()
    original = UsdGeom.Mesh(stage.OverridePrim(src))
    points = np.array(original.GetPointsAttr().Get() or source.GetPointsAttr().Get())
    normals = np.array(original.GetNormalsAttr().Get() or source.GetNormalsAttr().Get())
    faces = np.array(source.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
    name = path.split("/", 1)[1]
    alias = "DoorButtons" if name == "Rivets/Doors" else name.rsplit("/", 1)[-1]
    if alias in ("CabinStripe", "DoorCards", "Armrest", "Latch", "DoorButtons"):
        which = classify(alias, points, faces)
    else:
        owner = np.zeros(len(points), int)
        for ids in components(source):
            center = points[ids].mean(0)
            if name.startswith("Window") and len(ids) < 48:
                continue
            if moving_island(name, center):
                owner[ids] = np.sign(center[0])
        which = owner[faces[:, 0]]
    for i, label in ((-1, "Left"), (1, "Right"), (2, "Baggage")):
        if not np.any(which == i):
            continue
        dest = UsdGeom.Mesh.Define(stage, ROOT + label + "/" + name)
        target = dest.GetPrim()
        UsdShade.MaterialBindingAPI.Apply(target)
        target.CreateRelationship("material:binding").SetTargets(
            prim.GetRelationship("material:binding").GetTargets()
        )
        if name == "CabinGlass":
            # These two properties are inherited from c172.usdc at the original path.
            target.GetRelationship("material:binding").SetTargets(["/C172/Materials/MatCabinGlass"])
            target.CreateAttribute("sim:partRole", Sdf.ValueTypeNames.Token).Set("cabin_glass")
        for attr in prim.GetAttributes():
            if attr.GetName().startswith("sim:"):
                target.CreateAttribute(attr.GetName(), attr.GetTypeName()).Set(attr.Get())
        dest.CreateSubdivisionSchemeAttr("none")
        dest.CreateDoubleSidedAttr(True)
        subset(dest, points, normals, faces[which == i], int(alias == "DoorCards"))
    if not np.any(which):
        return
    if np.any(which == 0):
        subset(original, points, normals, faces[which == 0], -int(alias == "DoorCards"))
    elif local:
        stage.RemovePrim(src)
        stage.OverridePrim(src).SetActive(False)
    else:
        original.GetPrim().SetActive(False)


def split(stage, detail):
    for path in ("Airframe/CabinStripe", "Airframe/Rivets/Doors", "Airframe/CabinGlass",
                 "Airframe/WindowSurrounds/WhitePaint", "Airframe/WindowSurrounds/DoorSeal",
                 "Cabin/WindowReveals/DoorSeal", "Cabin/WindowReveals/WindowRubber",
                 "Cabin/WindowReveals/WindowTaupe"):
        partition(stage, detail, path)
    for name in ("DoorCards", "Armrest", "Latch", "WindowTaupe", "BluedSteel", "Yoke",
                 "DoorTrim", "Chrome", "HardRubber", "AnodizedBlack", "Fasteners"):
        partition(stage, detail, "Cabin/Lining/" + name)

