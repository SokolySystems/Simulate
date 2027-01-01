"""Installed engine bowl. Millimetre former shared by both cheek panels and nose."""

import json
from pathlib import Path

import numpy as np
from skin_shoulder import ease
from skin_roll import COURSES
from surfaces import unit


def basis(t, size):
    """Cardinal cubic, with its first derivative in knot units."""
    t = np.clip(t, 1., size - 2.000001)
    j = t.astype(int)
    f = t - j
    g = 1. - f
    b = np.column_stack((g**3, 4-6*f*f+3*f**3, 4-6*g*g+3*g**3, f**3))/6
    d = np.column_stack((-g*g, 3*f*f-4*f, 4*g-3*g*g, f*f))/2
    return j[:, None]+np.arange(-1, 3), b, d


def former(net, u, z):
    """Return Y+|X| and partials in the nonsingular chart (Y−|X|, Z)."""
    knots = np.asarray(net["sum_mm"])
    u0, z0 = net["origin_mm"]
    du, dz = net["spacing_mm"]
    i, a, da = basis((u-u0)/du, knots.shape[1])
    j, b, db = basis((z-z0)/dz, knots.shape[0])
    c = knots[j[:, :, None], i[:, None, :]]
    v = np.einsum('ijk,ik->ij', c, a)
    return ((v*b).sum(1), np.einsum('ijk,ij,ik->i', c, b, da)/du,
            (v*db).sum(1)/dz)


def form(net, p):
    """Fair the return into the side at FS −20. Keep the rolled inlet edges fixed."""
    x, y, z = (1000*p).T
    u = y-abs(x)
    # The upper detachable joint passes forward of the starboard screw
    # in 0457. Slide the panel cut in the chart, keeping the side lap level.
    slide = ease((x-140)/130)*ease((z+70)/95)*(6+31*ease((z-14)/160))
    slide *= ease((y-1780)/100)*ease((1955-y)/56)
    u = u + slide
    v, du, dz = former(net, u, z)
    q = .001*np.column_stack((np.sign(x)*(v-u)/2, (v+u)/2, z))
    n = unit(np.column_stack((np.sign(x)*(1+du), 1-du, -dz)))
    w = ease((y-1510)/155)*ease((abs(x)-133)/42)
    w *= ease((z+413)/53)*ease((231-z)/35)
    return (q-p)*w[:, None], n, w


def level_chin(rows):
    """Align the lower roll knots with the side cut before filling the face.

    At the chin, the old radial grid staggered neighbouring samples by
    up to 24 mm in height, enough to put a kink between two formers.
    Re-sample along the original rings, including the front boundary.
    """
    start = rows[0]
    for side in (-1, 1):
        ids = np.flatnonzero(side*start[:, 0] > .145)[::side]
        ids = ids[:np.argmin(abs(start[ids, 2]))]
        z = start[ids, 2]
        blend = ease((z+.397)/.036)*ease((-.064-z)/.054)
        for ring in rows[1:]:
            p = ring[ids]
            target = p[:, 2] + blend*(z-p[:, 2])
            ring[ids] = np.column_stack([np.interp(target, p[:, 2], col) for col in p.T])


def regularize(rings, net):
    """Distribute chord error across the roll.

    Short, oblique quads at the chin sample successive ordinates at
    different heights. Adjust knots along (±1,1,0) so the
    horizontal section has the same turn on either side of each rib.
    """
    for sign in (-1, 1):
        ids = np.flatnonzero(sign*rings[0, :, 0] > .145)
        if sign < 0:
            ids = ids[::-1]
        p = rings[:, ids]*1000
        x, y, z = p.transpose(2, 0, 1)
        # Use the monotone interval before the deck turns over.
        last = min(np.argmax(h) for h in z) + 1
        z = z[:, :last]
        u, v = (y-sign*x)[:, :last], (y+sign*x)[:, :last]
        levels = np.arange(-350., min(205., z[:, -1].min()), 1.)
        j = (z[:, None, :] <= levels[None, :, None]).sum(2).clip(1,last-1)
        i = np.arange(7)[:, None]
        t = (levels-z[i,j-1])/(z[i,j]-z[i,j-1])
        basis = np.eye(z.size).reshape(7,last,-1)
        b = (1-t[..., None])*basis[i,j-1]+t[..., None]*basis[i,j]
        q = b@u.ravel()
        h = np.diff(q,axis=0)
        slopes = np.diff(b,axis=0)/h[..., None]
        curve = np.diff(slopes,axis=0)*2/(h[1:]+h[:-1])[..., None]
        # Approximate the chart's second derivative along each
        # horizontal cut, with a small penalty on knot displacement.
        mid = q[1:-1].ravel()
        zz = np.tile(levels, 5)
        target = .90*(former(net,mid+.5,zz)[1]-former(net,mid-.5,zz)[1])
        operator = curve.reshape(-1,z.size)
        d = np.linalg.solve(operator.T@operator + 1.4e-7*np.eye(z.size),
                            operator.T@(target-operator@v.ravel()))
        rings[:, ids[:last]] += d.reshape(7,last,1)*np.array([sign,1,0])*.0005


def install(assembly):
    """Use identical derivatives at lap, side and face, retaining the recessed joint."""
    net = json.loads((Path(__file__).parents[1]/"design/bowl.json").read_text())
    meshes = assembly.meshes
    samples = []
    for name in ("NoseCowlingWhite", "NoseCowlingStripe", "NoseBowl/WhitePaint"):
        mesh = meshes["Airframe/"+name]
        for i, (p, n) in enumerate(zip(mesh.points, mesh.normals)):
            bowl = name.startswith("NoseBowl")
            if bowl and i not in (0, len(mesh.points)-1):
                continue
            delta, outward, weight = form(net, p)
            if bowl and not i:
                formed = p + delta
                regularize(formed.reshape(7,-1,3), net)
                delta = formed-p
                common = delta.reshape(7,-1,3)[-1]
            if bowl and i:
                # The first loop is shared with the roll. The other loops
                # are the two induction apertures and the filter.
                rim = len(mesh.points[0])//7
                lips = p[rim:rim+sum(len(r)//COURSES for r in mesh.points[1:3])]
                dist = np.linalg.norm(p[:, None]-lips, axis=2).min(1)
                blend = ease(dist/.028)
                blend[:rim] = 1.
                delta *= blend[:, None]
                delta[:rim] = common
                weight *= blend
            take = weight > 0
            near = (p[:, 1] > 1.45) & (abs(p[:, 0]) > .1)
            samples.append(np.column_stack((p[near], delta[near])))
            p += delta
            n[take] = unit(n[take]+weight[take, None]*(outward[take]-n[take]))
    follow(meshes, np.vstack(samples))
    chin(meshes)
    keel(meshes)
    fair_filter(meshes["Airframe/NoseBowl/WhitePaint"], meshes["Airframe/NoseBowl/FilterReturn"])


def keel(meshes):
    """Loft the lower apron across the centre, carrying both sets of cut edges.

    Uniform cubic rails at 90 mm spacing, frames every 100 mm from
    Y 1100. The first rail is reflected to keep zero slope at X 0.
    The two underside views constrain the same longitudinal roll.
    """
    net = np.array(json.loads((Path(__file__).parents[1]/"design/keel.json").read_text()))
    net = np.vstack((net[:0:-1], net))
    mesh = meshes["Airframe/NoseCowlingStripe"]
    shift = []
    for p, n in zip(mesh.points, mesh.normals):
        x, y, z = p.T
        w = (ease((.334-abs(x))/.131)*ease((y-1.11)/.115)
             * ease((1.650-y)/.113)*ease((-.360-z)/.082))
        i, a, da = basis(5+x/.09, len(net))
        j, b, db = basis(1+(y-1.1)/.1, net.shape[1])
        cells = net[i[:,:,None],j[:,None,:]]
        def blend(u, v):
            return np.einsum("ij,ijk,ik->i",u,cells,v)
        h = .001*blend(a,b)
        outward = unit(np.column_stack((blend(da,b)/90,blend(a,db)/100,-np.ones(len(x)))))
        dz = w*(h-z)
        shift.append(np.column_stack((p,dz))[w>0])
        z += dz
        n[:] = unit(n+w[:,None]*(outward-n))
    # Rim and boot have paired vertices. Transfer their displacements
    # to the short returns, leaving the pipe free behind the aperture.
    samples = np.vstack(shift)
    for key, mesh in meshes.items():
        if not key.startswith(("Airframe/CowlHardware/", "Airframe/Rivets/Cheek")):
            continue
        for p in mesh.points:
            near = (p[:,2]<-.36)&(abs(p[:,0])<.34)&(p[:,1]>1.11)&(p[:,1]<1.650)
            for q in np.flatnonzero(near):
                dist = np.linalg.norm(samples[:,:3]-p[q],axis=1)
                j = dist.argmin()
                p[q,2] += samples[j,3]*ease((.042-dist[j])/.024)


def fair_filter(outer, frame):
    """Bend the cheek up to the filter on a continuous tangent field."""
    p,n = outer.points[-1],outer.normals[-1]
    rim = len(outer.points[0])//7
    first = rim + sum(len(row)//COURSES for row in outer.points[1:3])
    last = first + len(frame.points[0])//2
    # Use the actual cut and boundary to carry the broad lower roll.
    x,_,z = p.T
    weight = ease((-.246-z)/.08)*ease((.238-abs(x))/.071)
    weight[:last] = 0
    region = np.flatnonzero(weight>0)
    anchors = p[np.r_[0:rim,first:last]]
    keep = (anchors[:,2]<-.15)&(abs(anchors[:,0])<.34)
    anchors = anchors[keep]
    def basis(a):
        chart = a[:,::2]
        d = ((chart[:,None]-anchors[None,:,::2])**2).sum(2)
        return np.c_[d*np.log(d+1e-15),chart,np.ones(len(a))]
    lhs = basis(anchors)
    lhs[:,:len(anchors)] += .00006*np.eye(len(anchors))
    coef = np.linalg.solve(np.vstack((lhs,np.c_[lhs[:,-3:].T,np.zeros((3,3))])),
                           np.r_[anchors[:,1],0,0,0])
    patch = p[region]
    height = basis(patch)@coef
    delta = np.clip(height-patch[:,1],-.012,.012)
    p[region,1] += .87*weight[region]*delta
    dx,dz = [(basis(patch+axis*.0001)@coef-height)*1e4 for axis in np.eye(3)[::2]]
    normal = unit(np.c_[-dx,np.ones(len(dx)),-dz])
    n[region] = unit(n[region]+weight[region,None]*(normal-n[region]))

    # The roll and the front patch share positions but have independent
    # parameterizations. Blend a common tangent over both sides of that
    # edge, stopping clear of the split and the turned frame.
    points = np.vstack((outer.points[0],p))
    normals = np.vstack((outer.normals[0],n))
    region = (points[:,2]<-.175)&(abs(points[:,0])<.32)
    xyz = points[region]
    x,y,z = xyz.T
    blend = ease((-.237-z)/.075)*ease((.276-abs(x))/.09)
    # Downweight the tightly packed vertices of the return and the
    # rounded frame corners so neither dominates the free sheet.
    gap = ((xyz[:,None]-xyz)**2).sum(2)
    density = np.exp(-gap/.00045).sum(1)
    shade = normals[region]
    kernels = np.exp(-gap/.0025)/density
    field = unit(kernels@shade)
    normals[region] = unit(shade+.96*blend[:,None]*(field-shade))
    outer.normals[0][:] = normals[:len(outer.points[0])]
    n[:] = normals[len(outer.points[0]):]


def chin(meshes):
    """Continuous displacement and inverse-transpose normals on the lower return.

    The first three formers are aft of the shoulder in 0441. Port and
    starboard have independent returns forward of the pipe (0436/0457).
    The compact blend holds the port outlet and induction rim fixed.
    Each row in mm gives centre, falloff lengths and three offsets.
    """
    table = .001*np.array([
        (496,1120,-410,140,190,140, -16,-1,6),
        (400,1140,-516,125,170,109, 3,-2,15),
        (-96,1508,-580,102,132,100, 7,-7,14),
        (-284,1802,-331,134,120,115, -5,5,-6),
        (214,1853,-317,95,102,115, -4,-11,14),
        (247,1938,-216,115,97,128, -1,-4,2)])
    for key, mesh in meshes.items():
        if not key.startswith(("Airframe/NoseCowling", "Airframe/NoseBowl/",
                               "Airframe/GearStruts", "Airframe/CabinWhite",
                               "Airframe/CowlHardware/", "Airframe/Rivets/Cheek")):
            continue
        for p,n in zip(mesh.points,mesh.normals):
            if p[:,2].min() > 0 or p[:,1].max() < .80:
                continue
            a = (p[:,None]-table[:,:3])/table[:,3:6]
            r = np.sum(a*a,axis=2)
            u = np.maximum(0., 1-r/9.)
            g = np.exp(-r)*u**2
            dg = -2*np.exp(-r)*(u*u+2*u/9)
            j = np.eye(3)+(dg[:,:,None]*a/table[:,3:6]).transpose(0,2,1)@table[:,6:]
            n[:] = unit(np.linalg.solve(j,n[...,None])[...,0])
            weight = ease((-p[:,2:3]-.055)/.078)*ease((p[:,1:2]-.955)/.154)
            p += weight*(g@table[:,6:])


def follow(meshes, samples):
    """Transport the lap returns and stud clusters by the local skin displacement."""
    from skin_mesh import Cast
    # Hardware stations stay independent of the sliding cut. Re-seat
    # each stud along the local normal of the finished sheet.
    hosts = [meshes["Airframe/"+k] for k in
             ("NoseBowl/WhitePaint", "NoseCowlingWhite")]
    charts = [Cast(host, 2) for host in hosts]
    front = Cast(hosts[0], 1)
    for path in ("CowlHardware/DoorSeal", "NoseBowl/Seam", "CowlHardware/Fasteners",
                 "NoseBowl/Fasteners", "ExteriorHardware/BowlWashers",
                 "ExteriorHardware/BowlDrives", "Rivets/CheekAndQuarter"):
        mesh = meshes["Airframe/"+path]
        if path.endswith(("Drives", "BowlWashers", "NoseBowl/Fasteners")):
            # One translation per drive, including the countersink.
            parts = np.vstack(mesh.points)
            count = 4 if "ExteriorHardware" in path else 12
            for stud in parts.reshape(count, -1, 3):
                pos = stud.mean(0)
                if count == 4 and abs(pos[0]) > .3:
                    # The upper fastener passes through the crown.
                    chart = charts[int(pos[0] > 0)]
                    skin = chart.point(pos[:2], 1)
                    stud[:, 2] += skin[2] - pos[2] + (.0014 if "Drives" in path else .0002)
                elif count == 12 and abs(pos[0]) > .4:
                    # Preserve the front elevation of the outer stud on
                    # the sloping cheek. Allow the head to stand .7 mm proud.
                    for _ in range(4):
                        point = stud.mean(0)
                        skin = front.point(point[[2, 0]], 1)
                        dy = skin[1] - point[1] + .0007
                        stud += dy*np.array([0., 1., .49 if point[0] < 0 else .2])
            mesh.points = list(np.split(parts, np.cumsum(list(map(len, mesh.points)))[:-1]))
            continue
        for p in mesh.points:
            idx = np.flatnonzero((p[:, 1]>1.51) & (abs(p[:, 0])>.130) & (p[:, 2]>-.417))
            for group in np.array_split(idx, 1+len(idx)//100):
                if not len(group):
                    continue
                d = p[group, None]-samples[:, :3]
                d2 = np.einsum('ijk,ijk->ij', d, d)
                weights = 1./(d2+1e-13)**2
                weights *= np.exp(-d2/.00085)
                p[group] += (weights@samples[:, 3:])/np.maximum(weights.sum(1, keepdims=True), 1.)
