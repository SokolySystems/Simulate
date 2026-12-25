"""Apply the cabin-station map once, before surface compaction and USD authoring."""

import numpy as np
from pxr import Gf, Sdf, UsdGeom
from airframe_map import jacobian, map_point
from stations import DISC_Y, THRUST_Z, NOSE_AXLE, main_axle
from surfaces import unit
from wing_survey import mount as hinge


def _mounts(assembly, base):
    """Recover and move inherited joint origins without baking control motion."""
    origins = {
        "Powerplant/PropellerHub": (0., DISC_Y-.050, THRUST_Z),
        "LandingGear/NoseWheel": NOSE_AXLE,
        "LandingGear/WheelLeft": main_axle(-1),
        "LandingGear/WheelRight": main_axle(1),
    }
    for path in assembly.meshes:
        if path.startswith("ControlSurfaces/"):
            path = "/".join(path.split("/")[:2])
            if path not in origins:
                prim = base.GetPrimAtPath("/C172/"+path)
                origins[path] = prim.GetAttribute("xformOp:translate").Get()
    rotations = {}
    for name, origin in origins.items():
        point = np.array(origin)
        mount = assembly.stage.OverridePrim("/C172/"+name)
        moved = map_point(name, point)
        mount.CreateAttribute("xformOp:translate", Sdf.ValueTypeNames.Double3).Set(Gf.Vec3d(*moved))
        if name.startswith(("ControlSurfaces/Aileron","ControlSurfaces/Flap")):
            # Simulator rotation is about local X. Orient the mount then
            # express all its children in that frame, also at zero command.
            moved,direction = hinge(name)
            mount.GetAttribute("xformOp:translate").Set(Gf.Vec3d(*moved))
            rotation = Gf.Rotation(Gf.Vec3d.XAxis(),Gf.Vec3d(*direction))
            rotations[name] = np.array(Gf.Matrix3d(rotation))
            xf = UsdGeom.Xformable(mount)
            xf.AddOrientOp(UsdGeom.XformOp.PrecisionDouble).Set(rotation.GetQuat())
            xf.GetXformOpOrderAttr().Set(["xformOp:translate","xformOp:orient","xformOp:rotateX"])
        if name == "ControlSurfaces/Rudder":
            axis = unit(jacobian(name, point) @ [0., -.261309, .965255])
            mount.CreateAttribute("sim:hingeAxis", Sdf.ValueTypeNames.Double3).Set(Gf.Vec3d(*axis))
    return origins, rotations


def _rigid(name, p, q, n, normal, lengths):
    """Rotate small fasteners and lights at their attachment, retaining diameter."""
    ends = np.cumsum(lengths)
    starts = ends-lengths
    size = np.max(np.maximum.reduceat(p,starts)-np.minimum.reduceat(p,starts),axis=1)
    lamp = name.endswith(("Light", "StrobeLeft", "StrobeRight", "NavLightLeft", "NavLightRight"))
    small = size < (.12 if lamp else .026)
    if not small.any():
        return
    centers = np.add.reduceat(p,starts,axis=0)[small]/lengths[small,None]
    u,_,v = np.linalg.svd(jacobian(name,centers))
    r = np.repeat(u@v,lengths[small],axis=0)
    ids = np.repeat(small,lengths)
    offset = p[ids]-np.repeat(centers,lengths[small],axis=0)
    q[ids] = (r @ offset[...,None])[...,0]+np.repeat(map_point(name,centers),lengths[small],axis=0)
    normal[ids] = (r @ n[ids,...,None])[...,0]


def transport(assembly, glass, base):
    """Carry meshes, normals, attached controls, leg pivots and survey loops together."""
    mounts, rotations = _mounts(assembly, base)
    for name, mesh in assembly.meshes.items():
        if not mesh.points or name.startswith("LandingGear/"):
            continue
        if name.startswith("Powerplant/") and not name.endswith("/Spinner"):
            continue
        parent = "/".join(name.split("/")[:2])
        origin = np.asarray(assembly.origins.get(name, mounts.get(parent, np.zeros(3))))
        moved = origin
        if parent in mounts or name in assembly.origins:
            moved = map_point(parent if parent in mounts else name, origin)
        if name in assembly.origins:
            assembly.origins[name] = moved
        p = np.vstack(mesh.points)+origin
        n = np.vstack(mesh.normals)
        q = map_point(name,p)
        J = jacobian(name,p)
        normal = unit(np.linalg.solve(J.transpose(0,2,1),n[...,None])[...,0])
        lengths = np.array(list(map(len,mesh.points)))
        if any(tag in name for tag in ("Screw","Rivet","Fastener","Bolt","Light","Stud","Strobe")):
            _rigid(name,p,q,n,normal,lengths)
        cuts = np.cumsum(lengths)[:-1]
        if parent in rotations:
            moved = hinge(parent)[0]
        q -= moved
        if parent in rotations:
            q = q @ rotations[parent].T
            normal = normal @ rotations[parent].T
        mesh.points = np.split(q,cuts)
        mesh.normals = np.split(normal,cuts)
        mat,role,joints,label = assembly.metadata[name]
        if joints:
            new = []
            for channel,pivot,axis,gain,slide in joints:
                center = origin+pivot
                new.append((channel,map_point(name,center)-moved,
                            unit(jacobian(name,center)@axis),gain,slide))
            assembly.metadata[name] = mat,role,tuple(new),label
    for key,loop in glass.items():
        glass[key] = map_point("body",loop)

def crease_normals(mesh):
    """Break shading across rolled returns when a face crosses the smooth tangent."""
    p, n, f = mesh.points[0], mesh.normals[0], mesh.faces[0]
    tri = p[f]
    cross = np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0])
    face, corner = np.where(np.einsum('ij,ikj->ik',cross,n[f]) <= 0)
    if len(face):
        ids = f[face,corner]
        mesh.points[0] = np.vstack((p,p[ids]))
        mesh.normals[0] = np.vstack((n,unit(cross[face])))
        f[face,corner] = np.arange(len(p),len(p)+len(ids))
        mesh.count = len(mesh.points[0])
