"""172S8050 port leading edge, IPC 33-40-00 fig 01 and 57-40-00 fig 02."""

import numpy as np
import wing_data as wd
from wing_survey import surface
from skin_mesh import grid, stud
from surfaces import X, Y, unit


def _window(assembly):
    """Cut on existing ring edges and re-form the shared metal and lens knots."""
    wing = assembly.meshes["Airframe/HighWingTrim"]
    p = np.vstack(wing.points)
    f = np.vstack(wing.faces)
    n = np.vstack(wing.normals)
    xs = dict(wd.panels())["Aileron"]
    start = np.searchsorted(xs, wd.lights.landing_x[0])
    xs = xs[start:start+9]
    q = np.sqrt([.0012,.005,.013,.026,.047])
    q = np.r_[-q[::-1],0.,q]
    ids = []
    for x in xs:
        at = np.flatnonzero(abs(p[:,0]+x)<1e-7)
        d = np.linalg.norm(surface(-x,q)[:,None]-p[at],axis=2)
        if d.min(1).max() > .00001:
            raise ValueError("Light surround off wing profile")
        ids.append(at[d.argmin(1)])
    ids = np.array(ids)
    # Leave the perimeter and the crown of the nose on the original sheet.
    # The inboard corners turn onto the edges of the lens. The outer ends
    # are square to the retaining strap. The opposite wing has no cut.
    inner,outer = wd.lights.aperture_x
    for j,k in enumerate(q[1:-1],1):
        inset = [0.,.0006,.0027,.0088,.026][abs(j-5)]
        stations = np.r_[2.645,inner+inset,np.linspace(inner,outer,6)[1:]]
        for i,x in enumerate(stations,1):
            p[ids[i,j]] = surface(-x,k)
    normal = unit(np.cross(np.gradient(p[ids],axis=0),np.gradient(p[ids],axis=1)))
    n[ids[1:-1,1:-1]] = normal[1:-1,1:-1]
    # Change ownership of whole triangles, including their shading normals.
    window = ids[2:8,1:-1]
    take = np.isin(f,window).all(axis=1)
    if take.sum()!=2*(window.shape[0]-1)*(window.shape[1]-1):
        raise ValueError("Incomplete landing light aperture")
    p,n,f,take = rolled_corner(p,n,f,take,window[0])
    used,remap = np.unique(f[take],return_inverse=True)
    lens = assembly.group("Airframe/WingLights","cabin_glass")("CoverGlass","LandingLightCover")
    lens.add(p[used],remap,n[used])
    wing.points,wing.normals,wing.faces = [p],[n],[f[~take]]
    return p[ids], n[ids]


def rolled_corner(p,n,f,take,edge):
    """Subdivide both triangles sharing each arc so the aperture stays welded."""
    line = p[edge]
    tangent = np.gradient(line,axis=0)
    tangent[0], tangent[-1] = .026*X, -.026*X
    for j,(a,b) in enumerate(zip(edge,edge[1:])):
        faces = np.flatnonzero(np.any(f==a,axis=1) & np.any(f==b,axis=1))
        if len(faces)!=2 or take[faces].sum()!=1:
            raise ValueError("Unpaired frame and lens")
        indices = [a,len(p),len(p)+1,b]
        for u in (1/3,2/3):
            v = 1-u
            pt = (v*v*(1+2*u)*p[a] + u*u*(1+2*v)*p[b] +
                  u*v*(v*tangent[j]-u*tangent[j+1]))
            p = np.vstack((p,pt))
            n = np.vstack((n,unit(v*n[a]+u*n[b])))
        for face in faces:
            k = list(f[face]).index(a)
            order = indices if f[face,(k+1)%3]==b else indices[::-1]
            opposite = next(i for i in f[face] if i not in (a,b))
            triangles = [[u,v,opposite] for u,v in zip(order,order[1:])]
            f[face] = triangles[0]
            f = np.vstack((f,triangles[1:]))
            take = np.r_[take,take[face],take[face]]
    return p,n,f,take


def _straps(part,p,n):
    """Lap, retaining band and sixteen MS24693-S48 heads on the two rails."""
    lap = part("LapEdge","BayLaps")
    for i,t in [(0,.575),(1,.46),(7,.54)]:
        line = (1-t)*p[i]+t*p[i+1]
        v = unit((1-t)*n[i]+t*n[i+1])
        grid(lap,[line-.0009*X+.00055*v,line+.0009*X+.00055*v])
    inner,outer = wd.lights.aperture_x
    for j,k in [(0,1),(-1,-2)]:
        line = .6*p[:,j]+.4*p[:,k]
        v = unit(.6*n[:,j]+.4*n[:,k])
        grid(lap,[line[1:]+.00055*v[1:],line[1:]+.00055*v[1:]+.0014*unit(p[1:,j]-p[1:,k])])
        for x in np.linspace(inner-.026,outer+.004,8):
            i = np.searchsorted(-line[:,0],x)
            t = (x+line[i-1,0])/(line[i-1,0]-line[i,0])
            a = (1-t)*line[i-1]+t*line[i]
            b = unit((1-t)*v[i-1]+t*v[i])
            stud(part("Fasteners","BayScrews"),a,b,.0031)


def install(assembly):
    """Fit the plate, divider and both reflectors in final aircraft coordinates."""
    part = assembly.group("Airframe/WingLights","wing_hardware")
    p,n = _window(assembly)
    _straps(part,p,n)
    dark = part("AnodizedBlack","LampBay")
    # Skin thickness under the rolled margin, then four dark returns to
    # a backing plate. Keep the divider behind the apex of the cover.
    window = (p-.0018*n)[2:8,1:-1]
    plate = np.empty_like(window)
    inner,outer = wd.lights.aperture_x
    # The upper return falls toward the lip. Leave room above the rolled reflector rims.
    for i,x in enumerate(np.linspace(inner-.004,outer+.004,len(window))):
        base = surface(-x,0)[2]+.013
        plate[i] = np.column_stack((np.full(9,-x),np.full(9,wd.lights.plate_y),
                                    base+np.linspace(-.057,.062,9)))
    grid(dark,plate)
    for a,b in [(window,plate),(window.transpose(1,0,2),plate.transpose(1,0,2))]:
        for i in [0,-1]:
            grid(dark,[a[i],b[i]])
    rib = plate.mean(axis=0)
    edge = .5*(window[2]+window[3])
    grid(dark,[rib,edge-.005*Y])
    grid(dark,[edge-.005*Y-.002*X,edge-.005*Y+.002*X])
    for x,name in zip(wd.lights.centres_x,("LandingLight","TaxiLight"),strict=True):
        p0 = np.array([-x,wd.lights.plate_y,surface(-x,0)[2]+.013])
        # Dish and concentric retaining ring visible through the fairing.
        part("Chrome").revolve(p0,Y,[(0,.026),(.035,.050),(.041,.050),(.043,.048),
                                   (.043,.045),(.023,.039),(.012,.027),(.007,.009)],48,closed=True)
        part("Brushed","LampSocket").bar(p0+.004*Y,p0+.024*Y,.010,12)
        glass = assembly.group("Airframe/WingLights","cabin_glass")
        glass("CoverGlass","BeamGlass").revolve(
            p0,Y,[(.042,.046),(.046,.045),(.052,.031),(.055,.004)],48)
        assembly.group("Airframe","landing_light")("LandingLens",name).revolve(
            p0,Y,[(.023,.006),(.029,.009),(.035,.007),(.037,.004)],28)
