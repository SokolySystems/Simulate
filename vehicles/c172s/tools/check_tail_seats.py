"""Gauge the closed aircraft's painted seats directly on the delivered layer."""

import numpy as np
from pxr import UsdGeom
from check_canopy import intersections
from check_detail import check


def read(stage, name):
    """These seats and their hosts share the rigid airframe transform."""
    root = "/C172/Airframe/"
    mesh = UsdGeom.Mesh(stage.GetPrimAtPath(root+name))
    check(mesh and not mesh.GetOrderedXformOps(), f"unexpected moving land {name}")
    p = np.asarray(mesh.GetPointsAttr().Get(),float)
    f = np.asarray(mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1,3)
    return p, p[f]


def fasteners(stage):
    """Measure the axis from the turned rings, independent of the shading normals."""
    for name, count in [("Rivets/Tail",560), ("Rivets/FinBase",28)]:
        heads = read(stage,name)[0].reshape(count,25,3)
        for i, head in enumerate(heads):
            base = head[:8].mean(0)
            stem = head[8:24].mean(0)-base
            error = abs(np.linalg.norm(stem)-.00079)
            check(error<.000001, f"deformed dome on {name} {i}")
            seat = base+stem*(.16/.79)
            host = "stabilizer" if seat[2]<.42 else "fin"
            axis = 2 if host=="stabilizer" else 0
            yield f"{name} {i}", host, seat, axis, np.sign(stem[axis]), .00232*1.04
    for name, count, host in [
        ("FinBolts",12,"fin"), ("FilletBolts",8,"fin"), ("SaddleScrews",2,"fin"),
        ("ShoeBolts",4,"shoe"), ("SaddleScrewsDark",2,"ear"),
    ]:
        heads = read(stage,"TailServices/"+name)[0].reshape(count,146,3)
        for i, head in enumerate(heads):
            base = head[:16].mean(0)
            cap = head[16:32].mean(0)
            radius = np.linalg.norm(head[16:32]-cap,axis=1)
            check(abs(np.linalg.norm(cap-base)-.00255)<.000001 and np.ptp(radius)<.000001,
                  f"turned head distorted on {name} {i}")
            seat = base+(cap-base)*(1.9/2.55)
            yield f"{name} {i}", host, seat, 0, np.sign(seat[0]), radius.mean()


def verify(stage):
    """Check the outer intersection, including the overlapping stabilizer return."""
    sheets = {}
    for key, names in [
        ("stabilizer",["Stabilizer","TailServices/StabilizerLip"]),
        ("fin",["Fin"]), ("shoe",["TailServices/FinShoe"]), ("ear",["TailServices/BearingEar"]),
    ]:
        faces = np.vstack([read(stage,k)[1] for k in names])
        sheets[key] = faces,faces.min(1)-1e-6,faces.max(1)+1e-6
    # An inlet head sits forward of the rolled bowl, on each side
    # of the spinner. Only the four upper screws use this frontal chart.
    bowl = read(stage,"NoseBowl/WhitePaint")[1]
    heads = read(stage,"NoseBowl/Fasteners")[0].reshape(-1,146,3)
    upper = heads[heads.mean(1)[:,2]>.135]
    check(len(upper)==4,"inlet head count")
    for head in upper:
        base,cap = head[:16].mean(0),head[16:32].mean(0)
        p = base+(cap-base)*(1.9/2.55)
        hits = intersections(p,np.array([0,1.,0]),bowl)
        check(len(hits)>0 and abs(hits.max())<.000005,"upper cowl screw off seat")
    parts = list(fasteners(stage))
    errors = []
    for label, host, p, axis, sign, _ in parts:
        faces,low,high = sheets[host]
        ray = np.eye(3)[axis]*sign
        mask = ((low<=p+abs(ray)) & (high>=p-abs(ray))).all(1)
        gap = intersections(p,ray,faces[mask])
        check(len(gap)>0, f"no sheet under {label}")
        check(abs(gap.max())<.000005, f"{label} outside seat by {1000*gap.max():.5f} mm")
        errors.append(abs(gap.max()))
    centres = np.array([p for _,_,p,*_ in parts])
    radii = np.array([r for *_,r in parts])
    for i,(_,_,p,_,_,r) in enumerate(parts[:-1]):
        gap = np.linalg.norm(centres[i+1:]-p,axis=1)-r-radii[i+1:]
        j = i+1+gap.argmin()
        check(gap.min()>0, f"overlapping seats {parts[i][0]} and {parts[j][0]}")
    print(f"{len(parts)} tail seats, maximum axial error {1000*max(errors):.5f} mm")
