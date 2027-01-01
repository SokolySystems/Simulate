"""Clear the installed cowl through a full revolution, from composed USD triangles."""
import numpy as np
from pxr import UsdGeom
from check_detail import check

HUB = "Powerplant/PropellerHub/"
BOX = "NoseBowl/"


def cross(u,v):
    """Signed area of the projected parallelogram."""
    return u[...,0]*v[...,1]-u[...,1]*v[...,0]


def distance(a,b):
    """Distance to projected edges, including axial edges of zero projected length."""
    v = b-a
    t = -(a*v).sum(-1)/np.maximum(1.e-20,(v*v).sum(-1))
    return np.linalg.norm(a+np.clip(t,0.,1.)[...,None]*v,axis=-1)


def closest(tri,lo,hi):
    """Minimum radius in an axial slab, checking interiors and both plane cuts."""
    y = tri[:,:,1]
    tri = tri[(y.max(1)>=lo)&(y.min(1)<=hi)]
    if not len(tri):
        return np.inf
    a,b,c = tri[:,0],tri[:,1],tri[:,2]
    u,v = b-a,c-a
    det = cross(u[:,::2],v[:,::2])
    den = np.where(abs(det)>1.e-14,det,1.)
    i = cross(v[:,::2],a[:,::2])/den
    j = cross(a[:,::2],u[:,::2])/den
    depth = a[:,1]+i*u[:,1]+j*v[:,1]
    if ((abs(det)>1.e-14)&(i>=0)&(j>=0)&(i+j<=1)&(depth>=lo)&(depth<=hi)).any():
        return 0.
    x = np.stack((tri,np.roll(tri,-1,axis=1)),axis=2)
    a,b = x.min(2)[:,:,1],x.max(2)[:,:,1]
    edges = x[(a<=hi)&(b>=lo)]
    a,b = edges[:,0],edges[:,1]
    delta = b-a
    extent = np.clip(edges[:,:,1],lo,hi)
    dy = delta[:,1,None]
    t = np.where(abs(dy)>1.e-12,(extent-a[:,1,None])/np.where(abs(dy)>1.e-12,dy,1.),[0.,1.])
    p = a[:,None,::2]+t[:,:,None]*delta[:,None,::2]
    radius = distance(p[:,0],p[:,1]).min()
    # An edge of the clipped polygon can lie inside the original triangle.
    for y in (lo,hi):
        selected = x[(x.min(2)[:,:,1]<y)&(x.max(2)[:,:,1]>=y)]
        if len(selected):
            u,v = selected[:,0],selected[:,1]
            q = u+(v-u)*((y-u[:,1])/(v[:,1]-u[:,1]))[:,None]
            pairs = q[:,::2].reshape(-1,2,2)
            radius = min(radius,distance(pairs[:,0],pairs[:,1]).min())
    return radius


def local(stage,meshes):
    """Transform the finished triangle soup to mm relative to the front support land."""
    prim = stage.GetPrimAtPath("/C172/"+HUB.rstrip("/"))
    frame = np.array(UsdGeom.Xformable(prim).ComputeLocalToWorldTransform(0))
    # Livery clocking turns the blades around Y. It must not clock
    # the installed generator, starter or engine baffles.
    axis = frame[1,:3]
    up = np.cross([1.,0.,0.],axis)
    up /= np.linalg.norm(up)
    fixed = np.column_stack((np.cross(axis,up),axis,up))
    return {k:(v-frame[3,:3])@(1000*fixed)+[0.,81.2,0.]
            for k,v in meshes.items() if k.startswith((HUB,BOX,"NoseCowling","CowlHardware"))}


def radial(p):
    return np.linalg.norm(p[...,::2],axis=-1)


def sweep(parts,keys,left,right,r,origin=(0.,0.,0.)):
    """Conservative full disc using the outer swept radius and exact axial endpoints."""
    return min((closest(parts[k]-origin,left,right)-r,k) for k in keys)


def check_stack(parts):
    """The drive seats against the ring carrier and lies inside a genuine shaft aperture."""
    drive = parts[HUB+"DriveFlange"].reshape(-1,3)
    seat = parts[HUB+"StarterRingSeat"].reshape(-1,3)
    gear = parts[HUB+"StarterRing"].reshape(-1,3)
    mid = (gear[:,1].min()+gear[:,1].max())*.5
    check(abs(mid+41.35)<.005 and abs(np.ptp(gear[:,1])-.44*25.4)<.005,
          "72566 ring width or position")
    check(abs(radial(gear).max()-159.512)<.005,"starter tooth crest")
    check(abs(radial(gear).min()-radial(seat).max())<.005,"carrier land")
    check(abs(seat[:,1].max())<.005 and abs(drive[:,1].min())<.005,
          "drive off front support")
    overlap = radial(drive[drive[:,1]<.01]).max()-radial(seat[seat[:,1]>-.01]).min()
    check(overlap>.85,"missing radial drive seat")
    rim = parts[BOX+"Baffle"]
    inside = rim[(radial(rim)<120).all(1)]
    check(len(inside)>=96 and np.max(abs(radial(inside)-103.))<1.5,
          "missing drive passage or collar through the cowling")


def report(parts):
    fixed = {k for k in parts if not k.startswith(HUB)}
    for tag,lo,hi,r in [('ring',-46.938,-35.762,159.512),('carrier',-35.762,-33.4,150.85),
                      ('cone',-33.4,0.,107.3),('flange',0.,97.2,76.)]:
        yield tag,sweep(parts,fixed,lo,hi,r)
    rear = min(parts[HUB+k][:,:,1].min() for k in ("Backplate","Spinner","PropellerBlades"))
    point = max(parts[k][:,:,1].max() for k in fixed)
    check(rear-point>5.,"spinner or blade sweep touches the cowl")
    print(f"spinner and blade axial margin {rear-point:.3f} mm")
    center = [133.02268,0.,-176.2]
    for tag,lo,hi,r in [('fan',-87.4,-74.9,67.),('sheave',-73.4,-57.4,37.)]:
        keep = {k for k in fixed if not k.startswith((BOX+"InletPulley",BOX+"InletFan",
               BOX+"InletCasting",BOX+"InletFlange",BOX+"InletDriveNut"))}
        yield tag,sweep(parts,keep,lo,hi,r,center)


def verify(stage,meshes):
    """Check both tails after livery installation, without a model generator import."""
    parts = local(stage,meshes)
    check_stack(parts)
    for name,(gap,other) in report(parts):
        check(np.isfinite(gap) and gap>.04,f"rotating {name} in {other}: {gap:.4f} mm")
        print(f"{name} swept radial margin {gap:.3f} mm to {other}")
