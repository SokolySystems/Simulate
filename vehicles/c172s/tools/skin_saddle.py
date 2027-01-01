"""Upper stabilizer root fairings fitted in installed coordinates, MM 55-10-00.

The observation stations are installation estimates. Both upper skins join
the cone on the same punched edge. Form that edge before dressing the lap,
so the finished rivet seats follow their own sheet only once.
"""
import csv
from pathlib import Path

import numpy as np
from skin_mesh import Cast, Fasteners, grid, stud
from skin_shoulder import ease
from surfaces import X, Y, Z, unit


def correction(p):
    """Port 0448/49/50/73 and starboard 0451/53, inboard chord only.

    The leading rubber in 0469 constrains the upper tangent. Hold the
    spar stations, span, aft hinge, lower contour and reference rib.
    Both parts of a welded rim must receive the same displacement.
    """
    x, y, z = p.T
    aft = -y
    span = ease((.574-abs(x))/.403)
    span *= 1-ease((aft-4.56)/.12)*ease((.077-abs(x))/.029)
    span *= ease((4.755-aft)/.026)
    levels = ease((z-.281)/.071)*ease((.470-z)/.064)
    front = ease((aft-4.019)/.100)
    roll = .0184 + .0018*np.exp(-((aft-4.280)/.137)**2)
    return span*levels*front*(-roll+.0298*ease((aft-4.410)/.298))


def form(meshes):
    for path, mesh in meshes.items():
        if not path.startswith(("Airframe/TailCone","Airframe/Fin","Airframe/Stabilizer",
                                "Airframe/Rivets/Tail","Airframe/TailServices/")) or not mesh.points:
            continue
        if path.endswith(("BearingEar", "SaddleScrewsDark")):
            continue
        p = np.vstack(mesh.points)
        if p[:,1].min() > -4.019 or p[:,1].max() < -4.755:
            continue
        # The stabilizer lip ends immediately forward of the pivot.
        mask = (p[:,1] >= -4.755) & (abs(p[:,0]) < .574) & (p[:,2] < .47) & (p[:,2] > .281)
        if not mask.any():
            continue
        q = p[mask]
        step = correction(q)
        delta = np.column_stack([(correction(q+d)-step)*1e6 for d in np.eye(3)*1e-6])
        n = np.vstack(mesh.normals)
        n[mask] = unit(n[mask]-delta*(n[mask,2:3]/(1+delta[:,2:3])))
        p[mask,2] += step
        cuts = np.cumsum([len(row) for row in mesh.points])[:-1]
        mesh.points = np.split(p, cuts)
        mesh.normals = np.split(n, cuts)


def shoulder(skins, side, y, z):
    """Point and normal on the outside of the tailcone or the fin."""
    candidates = []
    for chart in skins:
        try:
            candidates.append(chart.seat((y,z),side))
        except ValueError:
            continue
    if not candidates:
        raise ValueError(f"Open shoulder at {y}, {z}")
    return max(candidates, key=lambda q:side*q[0][0])


def gasket(hw, rim, side):
    """The weathered bedding in 0469 ends in a thin, turned white edge."""
    nose = rim[(side*rim[:,0]>0) & (rim[:,1]>-4.18)]
    angle = np.arctan2(nose[:,2]-.308,nose[:,1]+4.22)
    nose = nose[np.argsort(angle)]
    d = np.r_[0.,np.cumsum(np.linalg.norm(np.diff(nose,axis=0),axis=1))]
    tip = d[nose[:,1].argmax()]
    t = np.linspace(0,1,31)
    t *= .36+.64*t
    samples = tip+np.r_[-tip*t[:0:-1],(d[-1]-tip)*t]
    path = np.stack([np.interp(samples,d,q) for q in nose.T],1)
    width = ease((path[:,1]+4.18)/.105)[:,None]
    radial = side*X
    up = unit(np.cross(np.gradient(path,axis=0),radial))
    p = path+(.0012+.0011*width)*radial
    wear = .00018*np.sin(samples*188)+.00011*np.sin(samples*117)
    thickness = .0038+(.0078+wear[:,None])*width
    lip = p+1.05*thickness*radial
    # In profile the bedding has a wider land on the cone than
    # the thin return crossing the leading radius.
    stand = ease((path[:,2:3]-.279)/.060)*ease((4.17+path[:,1:2])/.052)
    p += .0053*stand*Z
    t = np.linspace(0.,2*np.pi,10,endpoint=False)
    loop = p[:,None,:]+thickness[:,None,:]*(
        np.cos(t)[:,None]*radial+np.sin(t)[:,None]*(1+.44*stand)[:,None,:]*up[:,None,:])
    hw("DoorSeal","RootGasket").loft(loop, caps=True)
    hw("WhitePaint","RootFlange").sweep(lip,.00069,X,7)


def edge(skins, fixed, side, r):
    """Single rolled section from the fin to the fixed upper face."""
    y = -r
    t = (r-4.14)/.612
    top = .4925-.0525*t+.0082*t**4+.009*ease((r-4.714)/.044)
    if side>0:
        top += .0024*ease((4.26-r)/.11)
    root = shoulder(skins,side,y,top)[0]
    toe = np.interp(r,[4.125,4.220,4.370,4.500,4.589,4.669,4.720,4.76],
                    [.188,.179,.164,.145,.126,.110,.094,.081])
    if side>0:
        toe += .010*ease((4.35-r)/.2)
    cut = min(r,4.714)
    height = fixed.point((side*toe,-cut),1)[2]+.00115
    height += .004*ease((r-4.718)/.04)
    u = np.linspace(0,1,24)
    z = top+(height-top)*(1-np.cos(u*np.pi*.5))
    x0 = side*root[0]
    width = x0+(toe-.006-x0)*np.sin(u*np.pi*.5)**1.46
    # The fairing bridges the opening aft of the last upright and
    # clears the cone through the tight forward bend.
    for j,h in enumerate(z[:-1]):
        try:
            w = side*shoulder(skins,side,y,h)[0][0]
        except ValueError:
            w = 0.
        width[j] = max(width[j],w+.00145,.0612+.008*ease((r-4.66)/.095))
    width[-3:] = np.maximum(width[-3:],toe-np.array([.009,.007,.005]))
    for _ in range(12):
        width[1:-1] = np.maximum(width[1:-1],.5*(width[2:]+width[:-2]))
    q = np.column_stack([side*width,np.full_like(z,y),z])
    q = np.vstack((q,[side*toe,y,height-.00042]))
    # Set back the forward corner over the rolled lip. Round the
    # aft edge clear of the elevator cuff at full travel.
    q[:,1] += .014 * ease((r-4.724)/.034) * ease((.418-q[:,2])/.024)
    return q


def cover(hw, side, skins, fixed):
    offset = .006 if side>0 else 0.
    stations = np.r_[4.131+offset,4.134+offset,4.142+offset, np.linspace(4.157,4.708,42),
                     4.716,4.723,4.741,4.752,4.758]
    shell = np.stack([edge(skins,fixed,side,r) for r in stations])
    # Round the sheet over the compound corner, never cutting inward
    # through the station envelope. Keep the two edges on their seats.
    for _ in range(4):
        x = side*shell[:,:,0]
        shell[1:-1,1:-2,0] = side*np.maximum(x[1:-1,1:-2],
            .5*x[1:-1,1:-2]+.25*(x[:-2,1:-2]+x[2:,1:-2]))
    for j,d in [(0,4.1),(1,1.2)]:
        shell[j,:,1] -= d*.001*ease((.374-shell[j,:,2])/.011)
    grid(hw("Enamel","FinShoe"),shell[:27],side>0)
    grid(hw("Enamel","Saddle"),shell[26:],side>0)
    hw("Seam","ShoeSeam").sweep(shell[:,0],.00078,X,7)
    hw("LapEdge","ShoeSeamEdge").sweep(shell[0],.00082,Y,7)
    hw("Enamel","ShoeFold").sweep(shell[0]-.0014*Y,.00117,Y,7)
    # 0448–51, 0469 and 0473. A continuous cream strip, ending short
    # of both corners, between the folded edge and stabilizer.
    border = shell[6:45,-1]
    n = side*X
    lip = [border-.0006*Z-.0048*n,border+.00016*Z,
           border+.0003*Z+.0033*n,border-.00053*Z+.00355*n]
    grid(hw("RootBedding","RootTape"),np.stack(lip,axis=1),side<0)
    hw("DoorSeal","SaddleSeat").sweep(border-.0006*Z+.00316*n,.00049,Z,6)


def hardware(assembly,hw,skins):
    table = Path(__file__).resolve().parents[1]/"design/saddle_seats.csv"
    rivets = Fasteners(assembly.group("Airframe/Rivets","cabin_exterior")("Rivet","FinBase"))
    shoe = Cast(assembly.meshes["Airframe/TailServices/FinShoe"])
    with table.open() as stream:
        rows = list(csv.DictReader(stream))
    for side in (-1,1):
        for row in rows:
            key = row["pick"]
            y,z = .001*np.array([float(row["y_mm"]),float(row["z_mm"])])
            if key.startswith("foot."):
                rivets.head(*shoulder(skins,side,y,z))
            elif key.startswith("P." if side<0 else "S."):
                if row["host"] == "FinShoe":
                    p,n = shoe.seat((y,z),side)
                    stud(hw("Fasteners","ShoeBolts"),p,n,.005)
                else:
                    p,n = shoulder(skins,side,y,z)
                    stud(hw("Fasteners","SaddleScrews"),p,n,.00475)


def install(assembly):
    meshes = assembly.meshes
    plane = meshes["Airframe/Stabilizer"]
    cone = meshes["Airframe/TailCone"]
    skins = Cast(meshes["Airframe/Fin"]),Cast(cone)
    fixed = Cast(plane,2)
    hw = assembly.group("Airframe/TailServices","cabin_exterior")
    def vertices(mesh):
        return set(map(tuple,np.vstack(mesh.points).round(6)))
    rim = np.asarray(sorted(vertices(plane) & vertices(cone)))
    for side in (-1,1):
        gasket(hw,rim,side)
        cover(hw,side,skins,fixed)
    hardware(assembly,hw,skins)
