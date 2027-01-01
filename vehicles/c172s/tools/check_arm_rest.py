"""Audit the seat, bores, pedal and document sleeves in the reopened 172S."""

import numpy as np
from pxr import UsdGeom

from cabin_stations import to_survey
from check_mic import nearest


LINING = "/C172/Cabin/Lining/"
PEDALS = "/C172/Cabin/Controls/LeftPedals/"
OUTLET = "/C172/Cabin/WindowReveals/Windscreen/PortVent"
WEAR = {"WornEdges", "Pads", "Charcoal", "Heel", "HeelRibs"}
FIXED = {"SlipPockets", "SlipSeams", "KickPlate", "KickWall", "PocketWelts",
         "PouchFilm", "Patina", "Certificates", "UnderLeaf", "PocketRoll",
         "Stitching", "WeltSeam", "Binding", "PocketPiping", "Fray",
         "CarpetReturn", "CarpetBend", "CarpetWelt", "HemCups", "Grommets/Washer",
         "Documents/Airworthiness", "Documents/Registration"}
SOCKETS = {"AudioPlate", "JackWashers", "MicrophoneBores", "HeadsetBores",
           "JackInsulators", "JackNuts"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def collect(data, prim, points, faces):
    """Collect only the plate and potential pedal neighbours. Work in installed mm."""
    path = str(prim.GetPath())
    if path.startswith(OUTLET):
        data[path[len(OUTLET):]] = 1000*points[faces]
    elif path.startswith(PEDALS):
        if prim.GetName() in WEAR:
            st = np.asarray(UsdGeom.PrimvarsAPI(prim).GetPrimvar("st").Get(),float)
            require(st.shape == (len(points),2) and np.isfinite(st).all() and
                    st.min() >= 0 and st.max() <= 1 and np.ptp(st[:,0])>.12 and np.ptp(st[:,1])>.2,
                    f"{path}: missing paint contact or seat-specific wear")
        data[path] = 1000*points[faces]
    elif path.startswith(LINING) and path[len(LINING):] in FIXED | SOCKETS:
        data[path[len(LINING):]] = 1000*points[faces]


def intersections(surface, origins, axis):
    """Last crossing of the host along the face normal at each test vertex."""
    a, b, c = surface.transpose(1,0,2)
    first, second = b-a, c-a
    cross = np.cross(axis,second)
    determinant = np.sum(first*cross,axis=1)
    use = np.abs(determinant)>1.e-10
    a = a[use]
    first,second = first[use],second[use]
    inv = 1./determinant[use,None]
    h = cross[use]*inv
    n = np.cross(first,second)*inv
    k = np.cross(first,axis)*inv
    for origin in origins:
        delta = origin-a
        u = (delta*h).sum(axis=1)
        v = (delta*k).sum(axis=1)
        d = (delta*n).sum(axis=1)
        ok = (u>=-1.e-5) & (v>=-1.e-5) & (u+v<=1.00001) & (np.abs(d)<10.)
        yield d[ok].max(initial=-np.inf)


def sockets(data):
    """Check axial seats against the moulded ledges and the pass through the plate."""
    faces = {key: 1000*to_survey(data[key]*.001) for key in SOCKETS | {"KickWall"}}
    worst = 0.
    for side, centre, slope in ((-1, [-464.35,384.8,157.6], .133),
                                (1, [478.,402.,154.6], .212)):
        up = np.array([0.,-slope,1.])/np.hypot(1.,slope)
        along = np.array([0.,1.,slope])/np.hypot(1.,slope)
        offset = .79 if side<0 else 0.
        for name in ("AudioPlate","JackWashers","JackNuts"):
            if name=="AudioPlate" and side>0:
                continue
            p = np.unique(faces[name].reshape(-1,3),axis=0)
            p = p[side*p[:,0]>0]
            depth = {"AudioPlate": 0., "JackWashers": offset, "JackNuts": offset+.79}[name]
            bottom = (p-centre)@up-depth
            require(len(p) and abs(min(bottom))<.001, f"{side} {name}: foot datum")
            host = "JackWashers" if name=="JackNuts" else "AudioPlate" if depth else "KickWall"
            seat = p[abs(bottom)<.001]
            gaps = list(intersections(faces[host], seat, up))
            worst = max(worst, np.max(np.abs(gaps)))
            require(worst<.001, f"{side} {name}: seat gap {worst} mm")
        reach = 15.14 if side<0 else 14.*np.hypot(1.,slope)
        for sign, bore, radius in ((-1,"HeadsetBores",3.19),(1,"MicrophoneBores",2.64)):
            axis = centre+sign*reach*along
            q = faces[bore].reshape(-1,3)
            q = q[side*q[:,0]>0] - axis
            r = np.hypot(q[:,0],q@along)
            require(abs(r.min()-radius)<.001, f"{bore} plug size or sense")
            require(abs((q@up).min()+11.90)<.001, f"{bore} short ferrule")
            # The ferrule goes through the holder. Unlike the washer it
            # has radial clearance, not an axial seat on the ledge.
            land = faces["KickWall"].reshape(-1,3)-axis
            rim = land[(abs(land@up)<.001) & (np.linalg.norm(land,axis=1)<6.)]
            require(len(rim) and np.linalg.norm(rim,axis=1).min()*np.cos(np.pi/20)-r.max()>.05,
                    f"{bore} hits the inside of the land")
            angles = np.linspace(0.,2*np.pi,20,endpoint=False)
            p = axis + np.vstack((np.zeros(3), (radius-.23)*(
                np.outer(np.cos(angles),[1.,0.,0.])+np.outer(np.sin(angles),along))))
            holes = np.vstack([faces[k] for k in SOCKETS | {"KickWall"}])
            require(np.all(np.isneginf(list(intersections(holes,p,up)))),
                    f"{side} {bore}: blocked aperture")
    return worst


def clearance(data, stage):
    """Lower bound over continuous yaw for the pilot tread against the new returns."""
    base = stage.GetPrimAtPath(PEDALS+"Charcoal")

    def joint(prim, key):
        return prim.GetAttribute("sim:control0:"+key).Get()

    axis = np.array(joint(base,"origin"))*1000
    angle = joint(base,"perUnit")
    require(abs(angle-np.arcsin(48/194))<1.e-7, "pedal sweep")
    for name in WEAR | {"HeelCheeks"}:
        prim = stage.GetPrimAtPath(PEDALS+name)
        require(all(joint(prim,n)==joint(base,n)
                    for n in ("axis","origin","channel","perUnit","rest","slides")),
                f"{name}: separate steering")
    moving = np.vstack([data[PEDALS+n] for n in WEAR | {"HeelCheeks"}])
    moving = moving[moving[:,:,0].min(axis=1)<0]-axis
    fixed = np.vstack([data[name] for name in FIXED])-axis
    # X is invariant to the measured yaw linkage (rotation about X).
    reach = 8.
    fixed = fixed[(fixed[:,:,0].max(axis=1)>=moving[:,:,0].min()-reach) &
                  (fixed[:,:,0].min(axis=1)<=moving[:,:,0].max()+reach)]
    moving = moving[moving[:,:,0].min(axis=1)<=fixed[:,:,0].max()+reach]
    radius = np.linalg.norm(moving[:,:,1:],axis=2).max()
    count = 64
    # A rigid triangle moves no farther than its most distant corner.
    # At the midpoint between samples this is the half-step chord.
    chord = 2*radius*np.sin(abs(angle)/(2*count))
    gap = reach
    for t in np.linspace(-angle,angle,count+1):
        c,s = np.cos(t),np.sin(t)
        test = moving @ np.array([[1.,0.,0.],[0.,c,s],[0.,-s,c]])
        lo,hi = test.min(axis=(0,1))-reach, test.max(axis=(0,1))+reach
        within = (fixed.min(axis=1)<=hi) & (fixed.max(axis=1)>=lo)
        gap = min(gap,nearest(test, fixed[within.all(axis=1)],reach))
    require(gap-chord>2., f"tread at sleeve or carpet edge: {gap-chord:.3f} mm")
    return gap,chord


def radius_to_skin(triangles):
    """Closest feature of any triangle to the translated centre of rotation."""
    a,b,c = triangles.transpose(1,0,2)
    n = np.cross(b-a,c-a)
    n /= np.linalg.norm(n,axis=1)[:,None]
    inside = np.ones(len(a),bool)
    closest = np.full(len(a),np.inf)
    for v,w in ((a,b),(b,c),(c,a)):
        edge = w-v
        t = np.clip(-(edge*v).sum(1)/(edge*edge).sum(1),0.,1.)
        inside &= (np.cross(edge,-v)*n).sum(1)>=0.
        closest = np.minimum(closest,np.linalg.norm(v+t[:,None]*edge,axis=1))
    closest[inside] = np.abs((a[inside]*n[inside]).sum(1))
    return closest.min()


def outlet(data):
    """Use an enclosing sphere for the swivel and triangle distances for the socket."""
    faces = {name: 1000*to_survey(data[name]*.001) for name in
             ("Ball","Plate","Button","Ring","Seat","KickWall")}
    # Independent installed fiducial in the cabin survey, not the
    # coordinates of the loose parts on the outlet tool.
    centre = np.array([-485.7,587.516,258.69])
    axis = np.array([1.,-.24,.078])
    axis /= np.linalg.norm(axis)
    pivot = centre-4.*axis
    moving = np.vstack([faces[k] for k in ("Ball","Plate","Button")])-pivot
    radius = np.linalg.norm(moving,axis=2).max()
    socket = min(radius_to_skin(faces[k]-pivot) for k in ("KickWall","Ring","Seat"))
    require(abs(radius-19.65)<.001 and socket-radius>.35,
            f"port ball centre, radius or cup: {radius} vs {socket}")
    # The axial seat is inboard of the trim. The static retaining
    # ring bears on the pressed flat at the outer 29.2 mm rim.
    p = np.unique(faces["Ring"].reshape(-1,3),axis=0)
    rim = p[(abs((p-centre)@axis+1.6)<.001)&(np.linalg.norm(p-centre,axis=1)>27.)]
    wall = faces["KickWall"]
    box = (abs(wall-pivot)<42.).all(axis=2).any(axis=1)
    pad = wall[box]
    gaps = list(intersections(pad,rim,axis))
    require(len(rim)==64 and np.max(np.abs(gaps))<.001,"port bezel off its land")
    # Broad phase includes any triangle crossing the bearing's box.
    box = (wall.min(axis=1)<pivot+25.) & (wall.max(axis=1)>pivot-25.)
    gap = min(nearest(faces["Seat"],wall[box.all(axis=1)],1.),1.)
    require(gap>.1,"fixed valve cup pinched by the moulding")
    require(nearest(faces["Seat"],faces["Ring"],.001)<.001,
            "fixed valve cup separated from its retainer")
    print(f"valve ball clearance ≥ {socket-radius-.001:.3f} mm, cup ≥ {gap-.001:.3f} mm")


def verify(data,stage):
    """Use the installed meshes, including both aft and forward sleeves."""
    seat = sockets(data)
    outlet(data)
    gap,chord = clearance(data,stage)
    print(f"jack seat error ≤ {seat+.00001:.5f} mm, tread to pocket/turn-up ≥ "
          f"{gap-chord-.001:.3f} mm (sample {gap:.3f}, half-step chord {chord:.3f})")
