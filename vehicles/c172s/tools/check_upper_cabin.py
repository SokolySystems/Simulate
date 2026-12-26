"""Inspect the two composed 172S cabins, including exterior geometry and closed doors."""

import json
from pathlib import Path

import numpy as np
from pxr import Usd, UsdGeom

from cabin_stations import station, to_survey, to_model
from windscreen_trim import root_edge, header_land
from check_canopy import intersections
from check_detail import check, verify_mesh, verify_solid
from headliner import fascia, rail, TAIL, NOSE

ROOT = Path(__file__).resolve().parents[1]
# Composed tails differ in their instrument and control layers.
LIMITS = {"n642sp": 284_000, "n172sp": 281_000}


def turns(points, faces):
    """Walk the pressed face boundary, breaking only at the four draw corners."""
    edges = np.stack((faces, np.roll(faces, -1, axis=1)), axis=-1).reshape(-1, 2)
    outer, count = np.unique(np.sort(edges, axis=1), axis=0, return_counts=True)
    index = {}
    for a, b in outer[count == 1]:
        index.setdefault(a, []).append(b)
        index.setdefault(b, []).append(a)
    check(all(len(neighbours) == 2 for neighbours in index.values()), "split liner perimeter")
    angles, corners = [], []
    for i, (a, b) in index.items():
        prev, curr, nxt = points[[a, i, b]]
        if curr[1] in (points[:, 1].min(), points[:, 1].max()) and prev[1] != nxt[1]:
            corners.append(curr)
            continue
        u, v = curr - prev, nxt - curr
        angles.append(np.degrees(np.arctan2(np.linalg.norm(np.cross(u, v)), u @ v)))
    print(f"liner perimeter {len(index)}, {len(corners)} corners, max turn {max(angles):.3f} deg")
    check(len(corners) == 4 and max(angles) <= 3, "liner corner count or turn limit")


def crossing(tri, axis, value):
    """All triangle edges at the cutting plane, including its vertex intersections."""
    a, b = tri.reshape(-1, 3), np.roll(tri, 1, axis=1).reshape(-1, 3)
    valid = (a[:, axis] != b[:, axis]) & ((a[:, axis]-value)*(b[:, axis]-value) <= 0)
    a, b = a[valid], b[valid]
    return a + (b-a)*((value-a[:, axis])/(b-a)[:, axis])[:, None]


def check_glass_contacts(stage):
    """Reject stale returns after a new station export, even where the gap is hidden."""
    rims = json.loads((ROOT/"design/station_openings.json").read_text())
    def contact(name, target):
        mesh = UsdGeom.Mesh.Get(stage, "/C172/Cabin/WindowReveals/Windscreen/"+name)
        points = np.asarray(mesh.GetPointsAttr().Get(), dtype=float)
        error = np.linalg.norm(points[None, :, :]-target[:, None, :], axis=2).min(1)
        check(error.max() < 1.e-6, f"{name} misses station curve by {error.max()*1000:g} mm")
    # Fixed trim must follow the contours after every station revision.
    data = {k: np.asarray(v) for k,v in rims.items() if isinstance(v,list)}
    for side, hand in ((-1, "Left"), (1, "Right")):
        post = data["post"+hand] - [.008*side, 0, 0]
        contact("PostSeal", post)
        contact("PostFlange", post-[.005*side, .002, 0])
        contact("PostCrown", root_edge(data, side, hand))
    land = header_land(data)
    contact("HeaderReturn", land)
    contact("HeaderFelt", land+[0,.002,0])


def check_sheet(stage):
    """Check headroom and plate continuity. Structure must clear the die by 5 mm."""
    check_glass_contacts(stage)
    for group in ("Dome", "FloodLeft", "FloodRight"):
        for name in ("Lens", "Reflector", "Ring", "Switch"):
            path = "/C172/Cabin/Lining/"+group+"/"+name
            check(bool(UsdGeom.Mesh.Get(stage,path)), "missing lamp fitting "+path)
    for name in ("SunVisors", "VisorHinges", "VisorRail"):
        check(bool(UsdGeom.Mesh.Get(stage,"/C172/Cabin/Lining/"+name)), "missing "+name)
    liner = stage.GetPrimAtPath("/C172/Cabin/Lining/Headliner")
    p, f = verify_mesh(liner)
    normals = np.asarray(UsdGeom.Mesh(liner).GetNormalsAttr().Get())
    lower = f[(normals[f, 2] < 0).all(axis=1)]
    upper = f[(normals[f, 2] > 0).all(axis=1)]
    p = to_survey(p).round(9)
    turns(p,lower)
    # Coarsening must not invert a triangle or change the sheet gauge.
    a,b,c = p[lower].transpose(1,0,2)
    check((np.cross(b-a,c-a)[:,2]<0).all(), "folded headliner")
    check(upper.shape==lower.shape and
          np.allclose(p[upper[:,::-1]]-p[lower],[0,0,.002],atol=1e-6),
          "uneven headliner thickness")
    check_harness(stage)
    floor, tiles = verify_mesh(stage.GetPrimAtPath("/C172/Cabin/Lining/Carpet"))
    floor = to_survey(floor)
    for fs, inches in ((42, 48), (76, 43)):
        y = station(fs)
        # On-centre vertical intersection by barycentric coordinates.
        spans = []
        for tri in (p[f], floor[tiles]):
            a, b, c = tri.transpose(1, 0, 2)
            det = np.cross(b-a, c-a)[:, 2]
            q = np.array([0, y, 0])
            with np.errstate(invalid="ignore", divide="ignore"):
                u = np.cross(q-a, c-a)[:, 2]/det
                v = np.cross(b-a, q-a)[:, 2]/det
                z = (a + u[:, None]*(b-a) + v[:, None]*(c-a))[:, 2]
                spans.append(z[(u >= -1e-8) & (v >= -1e-8) & (u+v <= 1.00000001)])
        height = (min(spans[0])-max(spans[1]))/.0254
        roof_z = intersections(q, np.array([0., 0., 1.]), to_model(p[f])).min()
        mat_z = intersections(q, np.array([0., 0., 1.]), to_model(floor[tiles])).max()
        vertical = (roof_z - mat_z) / .0254
        print(f"FS {fs} headroom {height:.3f} in along cabin normal, {vertical:.3f} in vertical")
        check(abs(vertical-inches) < .25, f"FS {fs} installed section height")
        check(abs(height-inches) < .03, f"FS {fs} carpet-to-liner height")
    console, faces = verify_mesh(stage.GetPrimAtPath("/C172/Cabin/Lining/Console"))
    console = to_survey(console)
    for y in np.linspace(-.25,.14,79):
        low = crossing(console[faces], 1, y)[:,2].min()
        check(abs(low - fascia(y)) < .0015, f"console draw interrupted at {y}")
    for y in (-.0214, -.5094):
        surface = crossing(to_model(p[f]), 1, y)
        print(f"minimum spar underside at y {y}: {1000*surface[:,2].max()+5:.2f} mm")


def dot(a,b):
    """Dot products on corresponding rows."""
    return np.einsum('ij,ij->i',a,b)


def gap(a,b):
    """Shortest distance between triangle pairs, including edge crossings and parallel faces."""
    best = np.full(len(a), np.inf)
    for p,q in ((a,b),(b,a)):
        u = q[:,1]-q[:,0]
        v = q[:,2]-q[:,0]
        n = np.cross(u,v)
        area = np.maximum(dot(n,n),1e-30)
        for j in range(3):
            r = p[:,j]-q[:,0]
            d = p[:,(j+1)%3]-p[:,j]
            num = dot(r,n)
            den = dot(d,n)
            x = dot(np.cross(r,v),n)
            y = dot(np.cross(u,r),n)
            face = (x>=0)&(y>=0)&(x+y<=area)
            best = np.minimum(best,np.where(face,num*num/area,np.inf))
            t = np.divide(-num,den,out=np.full_like(num,-1.),where=den!=0.)
            h = r+d*t[:,None]
            x = dot(np.cross(h,v),n)
            y = dot(np.cross(u,h),n)
            best[(t>=0)&(t<=1)&(x>=0)&(y>=0)&(x+y<=area)] = 0
    for j in range(3):
        u = a[:,(j+1)%3]-a[:,j]
        uu = np.maximum(dot(u,u),1e-30)
        for k in range(3):
            v = b[:,(k+1)%3]-b[:,k]
            r = a[:,j]-b[:,k]
            vv = np.maximum(dot(v,v),1e-30)
            uv,ur,vr = dot(u,v),dot(u,r),dot(v,r)
            s = np.clip((uv*vr-vv*ur)/np.maximum(uu*vv-uv*uv,1e-30),0.,1.)
            t = np.clip((vr+uv*s)/vv,0.,1.)
            s = np.clip((uv*t-ur)/uu,0.,1.)
            w = r+u*s[:,None]-v*t[:,None]
            best = np.minimum(best,dot(w,w))
    return np.sqrt(best)


def closest(a,b,limit):
    """Prune by triangle bounds before measuring the metal and glazing clearances."""
    lo,hi = b.min(1)-limit,b.max(1)+limit
    left,right = a.min(1),a.max(1)
    cut = ((hi>=left.min(0))&(lo<=right.max(0))).all(1)
    if not cut.any():
        return limit
    ids = np.where(cut)[0]
    lo,hi = lo[ids],hi[ids]
    best = limit
    for j in range(0,len(a),128):
        i,k = np.where(((hi>=left[j:j+128,None])&(lo<=right[j:j+128,None])).all(2))
        if len(i):
            x,y = a[j+i],b[ids[k]]
            dist = gap(x,y)
            m = dist.argmin()
            best = min(best,dist[m])
    return best


def front_clearance(parts):
    """Require 3 mm between front trim and the glazing, root metal and air intake."""
    skin = {k:a for k,a in parts.items() if k.startswith('Airframe/')}
    liner = parts['Cabin/Lining/Headliner']
    pairs = []
    check("Airframe/CabinGlass" in skin, "missing front glazing")
    for name, a in parts.items():
        visor = 'Visor' in name or 'PivotPin' in name
        if not visor and '/Windscreen/' not in name:
            continue
        targets = skin.copy()
        if visor:
            targets['Headliner'] = liner
            for k, b in parts.items():
                if k.startswith("Cabin/Frame/") or ("/Windscreen/" in k and
                        k.rsplit("/",1)[1].startswith(("Pod", "Vent", "Post", "Root"))):
                    targets[k] = b
        for k, b in targets.items():
            if ((a.min((0,1)) > b.max((0,1))+.005) | (a.max((0,1)) < b.min((0,1))-.005)).any():
                continue
            pairs.append((closest(a,b,.005),name,k))
    gap_m,first,second = min(pairs)
    print(f"front trim clearance {gap_m*1000:.3f} mm, {first} to {second}")
    check(gap_m >= .003, "less than 3 mm at front trim or visor")


def check_harness(stage):
    """Inspect installed shoulder webbing at the two apertures and through the crossing."""
    def triangles_for(path):
        p,f = verify_mesh(stage.GetPrimAtPath("/C172/Cabin/"+path))
        return to_survey(p[f])
    # Separate the shoulder runs by mesh connectivity, including their
    # end faces. Ignore the lap straps below the shoulder guides.
    web = triangles_for("FrontSeats/Strap")
    web = web[web[:,:,2].max(1)>.32]
    _,faces = np.unique(np.round(web,6).reshape(-1,3),axis=0,return_inverse=True)
    faces = faces.reshape(-1,3)
    labels = np.arange(faces.max()+1)
    while True:
        prev = labels.copy()
        np.minimum.at(labels,faces,labels[faces].min(1)[:,None])
        if np.array_equal(labels,prev):
            break
    groups = labels[faces[:,0]]
    check(len(np.unique(groups)) == 2,"shoulder runs are disconnected or fused")
    left,right = [web[groups==k] for k in np.unique(groups)]
    check(min(t[:,:,2].max() for t in (left,right)) > .735,"short shoulder web")
    gap = closest(left,right,.030)
    plate = triangles_for("Lining/BeltAnchor")
    rim = triangles_for("Lining/WebSlot")
    throat = min(closest(web,plate,.010),closest(web,rim,.010))
    print(f"shoulder web spacing {gap*1000:.3f} mm, slot clearance {throat*1000:.3f} mm")
    check(gap>0 and throat>0, "web contact at crossing or guide plate")


def scene(stage, tail):
    """Keep the surrounding shell and glazing. Seats and visors must not conceal gaps."""
    names, blocks, labels = [], [], []
    nose = {}
    count = 0
    for prim in Usd.PrimRange(stage.GetPseudoRoot(), Usd.TraverseInstanceProxies()):
        if not prim.IsA(UsdGeom.Mesh):
            continue
        m = UsdGeom.Mesh(prim)
        name = str(prim.GetPath())
        role = prim.GetAttribute("sim:partRole").Get()
        if (role in ("cabin_interior", "cockpit_control", "display_surface")
                and not prim.GetAttribute("sim:omitCabinLight").Get() and prim.GetName() != "Screen"):
            count += len(m.GetPointsAttr().Get())
        if not name.startswith(("/C172/Airframe/", "/C172/Cabin/Lining/",
                                "/C172/Cabin/WindowReveals/", "/C172/Cabin/Frame/")):
            continue
        points = np.asarray(m.GetPointsAttr().Get(), dtype=float)
        if points.size == 0:
            continue
        transform = np.asarray(m.ComputeLocalToWorldTransform(0))
        v = points @ transform[:3, :3] + transform[3, :3]
        lo, hi = [-.58, -1.8, .26], [.58, .95, .86]
        if (v.min(0) > hi).any() or (v.max(0) < lo).any():
            continue
        sizes = np.asarray(m.GetFaceVertexCountsAttr().Get())
        ids = np.asarray(m.GetFaceVertexIndicesAttr().Get())
        start = np.cumsum(sizes)-sizes
        tri = np.vstack([v[ids[start[sizes > j, None]+[0,j-1,j]]] for j in range(2, max(sizes))])
        tri = tri[((tri.min(1) <= hi) & (tri.max(1) >= lo)).all(1)]
        if not len(tri):
            continue
        if tail == "n642sp":
            # Include the whole acrylic in the side-window pose.
            floor = .50 if ("Visor" in name or "/Frame/" in name) else .63
            crop = tri[((tri.max(1) > [-.575,-.080,floor]) & (tri.min(1) < [.575,.60,.870])).all(1)]
            if len(crop):
                nose[name.removeprefix("/C172/")] = crop
        if "/Visor" in name or "SunVisors" in name:
            verify_mesh(prim)
            continue
        if "/Cabin/" in name and v[:,2].max() > .31 and prim.GetName() not in ("FirewallTop","Shroud"):
            points, faces = verify_mesh(prim)
            if "/WindowReveals/" in name or "/Doors/" in name:
                verify_solid(points, faces, name)
                # The general cabin check does not include glazing returns.
                a,b,c = points[faces].transpose(1,0,2)
                normals = np.asarray(m.GetNormalsAttr().Get()) @ transform[:3,:3]
                facing = np.einsum("ik,ijk->ij", np.cross(b-a,c-a), normals[faces])
                check((facing > 0).all(), name+" folded return")
        labels.append(np.full(len(tri), len(names)))
        blocks.append(tri)
        names.append(name.removeprefix("/C172/"))
    if nose:
        front_clearance(nose)
    print(tail, count, "baked positions")
    check(count <= LIMITS[tail], f"{tail} exceeds lighting budget")
    return np.vstack(blocks), np.concatenate(labels), names


def trace(tri, eye, rays):
    """First positive intersection. Cull groups of rays in each cube-face projection."""
    a, b, c = (tri-eye).transpose(1, 0, 2)
    u, v, w = np.cross(b, c), np.cross(c, a), np.cross(a, b)
    area = (u*a).sum(1)
    lengths = np.full(len(rays), np.inf)
    face = np.full(len(rays), -1)
    major = np.argmax(abs(rays), axis=1)
    for axis in range(3):
        for sign in (-1, 1):
            ids = np.where((major == axis) & (sign*rays[:, axis] > 0))[0]
            plane = [i for i in range(3) if i != axis]
            depth = sign*(tri[:, :, axis]-eye[axis])
            proj = (tri[:, :, plane]-eye[plane])/np.maximum(depth[:, :, None], 1e-10)
            low, high = proj.min(1)-1e-9, proj.max(1)+1e-9
            uv = rays[:, plane]/np.maximum(sign*rays[:, axis:axis+1], 1e-10)
            stack = [(ids, np.flatnonzero(depth.max(1) > 0))]
            while stack:
                group, cand = stack.pop()
                if not len(group) or not len(cand):
                    continue
                q = uv[group]
                cand = cand[((low[cand] <= q.max(0)) & (high[cand] >= q.min(0))).all(1)]
                if not len(cand):
                    continue
                if len(group) > 24:
                    order = group[q[:, np.ptp(q, axis=0).argmax()].argsort()]
                    mid = len(order)//2
                    stack.extend(((order[:mid], cand), (order[mid:], cand)))
                    continue
                d = rays[group].T
                s, t, r = u[cand] @ d, v[cand] @ d, w[cand] @ d
                with np.errstate(invalid="ignore", divide="ignore"):
                    dist = area[cand, None]/(s+t+r)
                inside = ((s >= -1e-14) & (t >= -1e-14) & (r >= -1e-14)) | (
                    (s <= 1e-14) & (t <= 1e-14) & (r <= 1e-14))
                best = np.where(inside & (dist > 1e-6), dist, np.inf)
                lengths[group] = best.min(0)
                face[group] = cand[best.argmin(0)]
    face[~np.isfinite(lengths)] = -1
    return face, lengths


def targets():
    """Sample glazing contacts, stationary rails, front fold, and a wider cabin envelope."""
    rims = json.loads((ROOT/"design/station_openings.json").read_text())
    joins = []
    for key in ("header", "postLeft", "postRight", "beadLeft", "beadRight"):
        path = np.asarray(rims[key])
        for a,b in zip(path[:-1], path[1:], strict=True):
            joins.extend(np.linspace(a,b,1+int(np.linalg.norm(b-a)/.003)))
    x = np.linspace(-.46,.46,361)
    joins.extend(np.column_stack((x,np.full_like(x,NOSE),np.full_like(x,.76))))
    roof = [[x,y,.84] for y in np.linspace(TAIL,.32,68) for x in np.linspace(-.485,.485,49)]
    for side in (-1,1):
        y = np.linspace(TAIL,.22,530)
        x,z = rail(y)
        joins.extend(to_model(np.column_stack((side*x,y,z))))
        roof.extend([[side*.56,j,k] for j in np.linspace(TAIL,.35,80) for k in np.linspace(.31,.8,27)])
    roof.extend([[x,-1.52,z] for x in np.linspace(-.39,.39,41) for z in np.linspace(.40,.70,19)])
    return np.vstack((joins,roof)), len(joins)


def visibility(tri, labels, names):
    """Report every visible exterior part separately from completely unsealed rays."""
    targets_xyz, seams = targets()
    opaque = np.array([n.startswith("Airframe/") and "/Cabin/" not in n
                       and not n.endswith("/CabinGlass") for n in names])
    bad = 0
    for x,y,z in ((.26,.10,.53),(.25,-.25,.54),(.22,-.87,.47)):
        for side in (-1,1):
            eye = to_model([side*x,y,z])
            rays = targets_xyz-eye
            hit, t = trace(tri, eye, rays)
            open_ray = hit < 0
            skin = opaque[labels[hit]] & ~open_ray
            print("eye", eye, len(hit), "rays, open", open_ray.sum(), "skin", skin.sum(),
                  "seams open/skin", open_ray[:seams].sum(), skin[:seams].sum())
            if open_ray.any():
                print("  open towards", targets_xyz[open_ray][:3].round(4))
            for j in np.unique(labels[hit[skin]]):
                q = skin & (labels[hit] == j)
                p = eye + t[q, None]*rays[q]
                print(" ", names[j], len(p), p.min(0).round(4), p.max(0).round(4))
            bad += (skin | open_ray).sum()
    check(not bad, f"{bad} exposed exterior or open sightlines")


def door_travel(stage):
    """Sample the moving reveal against fixed trim about the actual door pin axes."""
    def points(path):
        mesh = UsdGeom.Mesh.Get(stage, "/C172/"+path)
        m = np.asarray(mesh.ComputeLocalToWorldTransform(0))
        xyz = np.asarray(mesh.GetPointsAttr().Get()) @ m[:3,:3] + m[3,:3]
        return xyz, np.asarray(mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1,3)

    def clear(moving, name, tri, side):
        lo, hi = tri.min(1), tri.max(1)
        possible = ((moving >= lo.min(0)) & (moving <= hi.max(0))).all(1)
        for q in moving[possible]:
            subset = ((lo[:,1:] <= q[1:]) & (hi[:,1:] >= q[1:])).all(1)
            if subset.any():
                hits = intersections(q, np.array([side,0.,0.]),tri[subset])
                check((hits > 0).sum()%2 == 0, f"{name} intersects moving reveal at {q}")

    fixed = {}
    for k in ("JambFacing","JambSeal","StrikePlate","HingeReturn","CentrePillar","DoorFrame",
              "Rail","DoorFrame/HingeFacing","JambWelt","JambRoll","BeltBezel","BeltPassage"):
        vertices, faces = points("Cabin/Frame/"+k)
        fixed[k] = vertices[faces]
    base, triangles = points("Cabin/Lining/DoorTrim")
    pins = points("Airframe/ExteriorHardware/HingePins")[0]
    for side, hand in ((-1,"Left"),(1,"Right")):
        pair = pins[pins[:,0]*side > 0]
        origin = pair[pair[:,2]>0].mean(0)
        axis = origin - pair[pair[:,2]<0].mean(0)
        axis /= np.linalg.norm(axis)
        path = "Airframe/Doors/"+hand+"/Cabin/"
        leaf = np.vstack([points(path+k)[0] for k in
                          ("WindowRubber","DoorSeal","RearStile","WindowLedge")]) - origin
        card = points(path+"DoorCards")[0] - origin
        for degrees in (0,2,5,10,20,35,55,75):
            t = np.deg2rad(side*degrees)
            rotated = leaf*np.cos(t) + np.cross(axis,leaf)*np.sin(t)
            rotated += np.outer(leaf@axis,axis)*(1-np.cos(t))
            lower = card*np.cos(t) + np.cross(axis,card)*np.sin(t)
            lower += np.outer(card@axis,axis)*(1-np.cos(t))
            clear(origin+lower, f"{hand} {degrees}° lower post", base[triangles], side)
            for name, tri in fixed.items():
                clear(origin+rotated, f"{hand} {degrees}° {name}",tri,side)
        print(hand,"reveal clear at eight sampled angles")


if __name__ == "__main__":
    scenes = []
    for tail in LIMITS:
        stage = Usd.Stage.Open(str(ROOT/"usd"/(tail+".usda")))
        check_sheet(stage)
        scenes.append(scene(stage,tail))
    # These meshes are shared. Require exact identity before reusing the ray result.
    for a,b in zip(*scenes, strict=True):
        check(np.array_equal(a,b), "upper cabin differs between aircraft")
    visibility(*scenes[0])
    door_travel(stage)
