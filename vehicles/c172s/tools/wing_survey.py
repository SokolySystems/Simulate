"""Survey 2. Evaluate the neutral sheet in aircraft coordinates, with one shared nose."""
from functools import lru_cache

import numpy as np
import wing_data as wd

spec = wd.survey


def _spline(samples):
    """Not-a-knot cubic. The two end intervals share their third derivative."""
    x, y = np.array(samples).T
    step = np.diff(x)
    system = np.zeros((len(x), len(x)))
    i = np.arange(1, len(x)-1)
    system[i,i-1] = step[:-1]
    system[i,i] = 2*(step[:-1]+step[1:])
    system[i,i+1] = step[1:]
    for j in (0, len(x)-3):
        a,b = step[j:j+2]
        system[j if j==0 else -1,j:j+3] = [b,-a-b,a]
    m = np.linalg.solve(system, np.r_[0,6*np.diff(np.diff(y)/step),0])
    def height(q):
        i = np.clip(np.searchsorted(x,q)-1,0,len(x)-2)
        t = (q-x[i])/step[i]
        s = 1-t
        return s*y[i]+t*y[i+1]+((s**3-s)*m[i]+(t**3-t)*m[i+1])*step[i]**2/6
    return height


_root, _tip = map(_spline, (spec.root, spec.tip_208))


@lru_cache(maxsize=2048)
def station(x):
    """Blend both faces at matching signed sqrt(chord fraction), independent of twist."""
    out = max(0.,abs(x)-wd.BREAK)
    f = min(1.,out/(wd.TIP_STATION-wd.BREAK))
    c = wd.ROOT + f*(spec.tip_chord-wd.ROOT)
    angle = np.deg2rad(spec.root_incidence_datum_deg - wd.rig.washout_arcmin/60*
                       min(1.,out/(wd.rig.twist_end_ws*wd.INCH-wd.BREAK)))
    y = spec.root_Y - spec.LE_retreat*f
    z = spec.root_Z + spec.inboard_rise_per_m*(min(abs(x),wd.BREAK)-.0254*23.625)
    z += spec.outboard_rise_per_m*f*(wd.TIP_STATION-wd.BREAK)
    return f,c,y,z,np.sin(angle),np.cos(angle)


def surface(x,q):
    """XYZ at a scalar or vector of signed square roots. Positive q is upper."""
    f,c,y,z,s,k = station(x)
    q = np.asarray(q)
    h = _root(q)*(1-f)+_tip(q)*f
    u = q*q
    return np.stack((x+0*q, y-c*(u*k+h*s), z+c*(h*k-u*s)), -1)


def jig(points):
    """Invert the legacy fitting jig exactly. Transport then applies it once."""
    from airframe_map import _wing
    p = np.array(points).reshape(-1,3)
    x,y,z = p.T
    y -= _wing(x,y,z)[0]-y
    z -= _wing(x,y,z)[1]-z
    return p.reshape(np.shape(points))


def mount(name):
    """Barrel centre and positive local X direction in aircraft coordinates."""
    return np.array(getattr(spec.axes,name.split('/')[-1]))


def pin(x, flap):
    """Straight common axis through all hinge barrels, even on the twisted panel."""
    p,a = mount(('Flap' if flap else 'Aileron')+('Right' if x>0 else 'Left'))
    return p+(x-p[0])*a/a[0]


def depth(x,flap):
    """Fold to neutral trailing edge in chord metres."""
    f = station(x)[0]
    return spec.flap_d if flap else spec.aileron_d_start+f*(spec.aileron_d_tip-spec.aileron_d_start)


@lru_cache(maxsize=2048)
def flap_return(x):
    """Tangent to the 32 mm nose plus 11 mm running clearance.

    The hinge and the surveyed fold are slightly skew. Only the
    lower return can move. Solve the tangent from the top fold down.
    """
    center = pin(x, True)-[0,0,.0078]
    q = np.sqrt(1-depth(x,True)/station(x)[1])
    low,high = surface(x,[-q,q])
    dy,dz = (high-center)[1:]
    slope = (dy-.043)/dz
    for _ in range(6):
        slope = (dy-.043*np.hypot(1.,slope))/dz
    return high[1]+slope*(low[2]-high[2])


def fixed(x,name):
    """Recess the flap spar slightly along the span for uniform roller clearance."""
    c = station(x)[1]
    flap = name=='Flap'
    d = 0. if name=='Tip' else depth(x,flap)
    # Concentrate vertices on the rounded cuff and keep matching notch stations.
    u = np.array([0,.0012,.005,.013,.026,.047,.080845,.121,.181,.245,.298,.375,.452,.53,.605,.677])
    hi = 1-d/c
    lo = hi-(.036/c if name=='Aileron' else 0.)
    if name=='Tip':
        u[7:] = [.122,.19,.265,.35,.45,.56,.67,.79,.90]
    row = surface(x,np.r_[-np.sqrt(np.r_[u[1:],lo][::-1]),np.sqrt(np.r_[u,hi])])
    if flap:
        row[0,1] = flap_return(x)
    if x < wd.plan.panel_start:
        row[:,0] -= (wd.plan.panel_start-x)*np.clip((wd.root.inset_y-row[:,1])/wd.root.inset_length,0,1)
    return jig(row)


def control(x,flap):
    """Moving nose centre, radius, hem and fixed lower edge in the fitting jig."""
    p = pin(x,flap)
    if flap:
        center = p-[0,0,.0078]
        r = .032
        edge = flap_return(x)
    else:
        c = station(x)[1]
        u = 1-depth(x,False)/c
        hi,lo = surface(x,np.sqrt(u)),surface(x,-np.sqrt(u-.036/c))
        r = min(.022,(hi[2]-lo[2])*.38)
        center = np.array([x,hi[1]-.014-r,(hi[2]+lo[2])/2])
        edge = lo[1]
    hem = surface(x,[-1,1]).mean(0)
    a,b,e = jig([center,hem,[x,edge,0.]])
    return a[1],a[2],r,b[2],e[1]


def moving(x,flap,bead):
    """Pressed skins from a round bullnose to the measured finite trailing hem."""
    y,z,r,_,_ = control(abs(x),flap)
    center = np.array([x,y,z])
    t = np.array(wd.loft.moving_fractions)
    # Follow both surveyed faces. Ease out of the hinge pocket before the first bead.
    c = station(x)[1]
    d = depth(x,flap)
    u = 1-(d-(.040 if flap else .036))*(1-t)/c
    runs = []
    for side in (-1,1):
        a = jig(surface(x,side*np.sqrt(u)))
        a[0] = center+[0,0,side*r]
        a[1] = .58*a[0]+.42*a[1]
        a[1:-1,2] += side*bead
        runs.append(a)
    angle = np.arange(-3,4)*np.pi/8
    arc = center+r*np.stack((angle*0,np.cos(angle),np.sin(angle)),1)
    return np.vstack((runs[0][::-1],arc,runs[1]))


def lip(assembly,side,rows):
    """Turn the fixed edge down 1.4 mm at the fold. Keep the spar face clear."""
    from skin_mesh import grid
    strip = assembly.group('Airframe/WingServices','wing_structure')('Enamel','FlapLip')
    sections = []
    for row in rows:
        start = row[-1]+.27*(row[-2]-row[-1])
        top = np.array([start,row[-1],row[-1]-[0,.003,.0008]])
        top[:,2] += .0011
        sections.append(np.vstack((top-[0,0,.0014],top[::-1])))
    a = np.array(sections)[::-side]
    for i in range(6):
        grid(strip,a[:,[i,(i+1)%6]])
    faces = np.array([[0,1,4],[0,4,5],[1,2,3],[1,3,4]])
    strip.add(a[0],faces)
    strip.add(a[-1],faces[:,::-1])
