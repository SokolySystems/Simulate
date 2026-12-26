"""Evaluate the neutral sheet in aircraft coordinates, with one shared nose."""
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
    c = spec.root_chord + f*(spec.tip_chord-spec.root_chord)
    angle = np.deg2rad(spec.root_incidence_datum_deg - wd.rig.washout_arcmin/60*
                       min(1.,out/(wd.rig.twist_end_ws*wd.INCH-wd.BREAK)))
    y = spec.root_Y - spec.LE_retreat*f
    z = spec.root_Z + spec.inboard_rise_per_m*(abs(x)-wd.INCH*23.625)
    # Hold the quarter chord straight while the chord and incidence change.
    z += .25*(c*np.sin(angle)-spec.root_chord*np.sin(np.deg2rad(spec.root_incidence_datum_deg)))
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


def depth(x, flap):
    """Visible distance from the upper fold to the trailing hem."""
    return _edges(abs(x),flap)[0]


@lru_cache(maxsize=2048)
def _edges(x,flap):
    """Projected fold and flange coordinates from the independent survey traces."""
    xs,upper,lower = np.asarray(spec.flap_edge if flap else spec.aileron_edge).T
    return np.interp(x,xs,upper),np.interp(x,xs,lower)


def bank(x, d, face):
    """Section at a projected distance forward of the neutral hem."""
    c = station(x)[1]
    d = np.asarray(d)
    q = face*np.sqrt(1-d/c)
    y = surface(x, [-1,1])[:,1].min()+d
    # The survey uses chord coordinates. Remove incidence from the depth measurement.
    for _ in range(2):
        p = surface(x,q)
        q += (p[...,1]-y)/(2*q*c)
    p = surface(x,q)
    p[...,1] = y
    return p


def tip_row(t):
    """Loft from the end rib to the surveyed rim and formed lamp seat."""
    from airframe_map import map_point
    seat = map_point("wing",fixed(wd.TIP_STATION,"Tip"))
    rim = np.array(spec.rim)
    # Control points on the lamp describe the lens rather than the shoe.
    # Place a flat land under it. Ease the aft extension onto the POH span.
    x,y,z = rim.T
    outer = wd.SPAN*.5
    shoe = outer-wd.tip.forward_inset
    aft = np.clip((.170-y)/.60,0,1)
    x[:] = np.minimum(x,shoe+(outer-shoe)*aft*aft*(3-2*aft))
    return seat+t*(rim-seat)


def lower_depth(x,flap):
    """Flap well and aileron underlap are independent of the upper fold."""
    return _edges(abs(x),flap)[1]


def gear(flap):
    return wd.flap if flap else wd.aileron


def slots(flap):
    """Two carriages and the drive, or the three hinge cutouts and the rod."""
    if flap:
        return (*wd.HINGES["Flap"], wd.flap.push_ws*wd.INCH)
    return (*wd.HINGES["Aileron"], wd.sockets.rod_mm[0][0]*.001)


def reach(flap,x=None):
    """Projected area counts the hidden nose once and excludes each open slot."""
    a,b,_ = wd.CONTROLS['Flap' if flap else 'Aileron']
    g = gear(flap)
    cut = len(slots(flap))*(2*g.slot_half_width)
    if flap:
        # Net projected area of the two exterior pressings, averaged over
        # upper and lower cuts. The drive enters through the upright nose.
        lost = (cut+4*wd.fixtures['flap_track']['rim_half_mm']*.001)/2
        return (g.pair_area_m2/2-lost*g.slot_stop)/(b-a-lost)
    # The lower return now runs to 32 mm behind the leading edge. The
    # turned-in face makes up the difference to the upper relief in plan.
    average = (g.pair_area_m2/2+cut*.032)/(b-a)
    if x is None:
        return average
    center = (a+b)/2
    slope = (depth(b,flap)-depth(a,flap))/(b-a)
    return average + slope*(abs(x)-center)


@lru_cache(maxsize=8)
def mount(name):
    """Straight pivot through two carriage datums or the outer hinge barrels."""
    name = name.split('/')[-1]
    flap = name.startswith('Flap')
    side = 1 if name.endswith('Right') else -1
    def end(x):
        d = wd.flap.pivot_depth if flap else depth(x,False)-.009
        p = bank(side*x, d, 1)
        p[2] -= .056 if flap else .009
        return p
    xs = wd.HINGES['Flap' if flap else 'Aileron']
    lo,hi = end(xs[0]),end(xs[-1])
    return np.array([.5*(lo+hi),side*(hi-lo)/np.linalg.norm(hi-lo)])


def pin(x, flap):
    """Point on the shared local X axis at station x."""
    p,a = mount(('Flap' if flap else 'Aileron')+('Right' if x>0 else 'Left'))
    return p+(x-p[0])*a/a[0]


_fairing = _spline(spec.fairing.knots_q_z_mm)


def _fair_root(row,x):
    """Blend the independently measured end face into WS 23.625.

    The forward six segments on either face also define the glass notch.
    Keep the last upper point at the retainer and the lower at the post.
    """
    f = spec.fairing
    y = f.nose_m[1]
    q0,q1 = np.sqrt((y-np.array([f.lower_post_m[1],f.upper_bond_m[1]]))/.220)
    q = np.array([-q0,-.68,-.50,-.35,-.21,-.095,0,.105,.24,.40,.58,.78,q1])
    cap = row.copy()
    cap[8:10,2] = [.662,.6628]
    cap[10:23,1] = y-.220*q*q
    cap[10:23,2] = _fairing(q)/1000
    # Space the next two samples along the skin. Hold the aft cabin stations.
    cap[23:25,1:] = bank(x,np.array([.203,.140])-surface(x,[-1,1])[:,1].min(),1)[:,1:]
    root = wd.INCH*23.625
    t = np.clip((root-x)/(root-wd.CAP_EDGE),0,1)
    row += (cap-row)*(t*t*(3-2*t))
    # The upper bond and the production rib have unequal arc stations.
    # Fair the two intermediate generators at constant y so the blend
    # does not hollow the crown between mismatched chord fractions.
    # Forming allowances (mm), at the upper bond and the next two
    # chord stations. Check both the header edge and its aft neighbour.
    span = [.544,.550,.558,.564,.575,.578,root]
    for i, height in enumerate(([0,-.08,1.02,1.98,3.65,3.20,0],
                                [0,.47,1.15,1.78,2.90,2.49,0],
                                [0,0,.12,.18,.35,.22,0]),22):
        row[i,2] += .001*np.interp(x,span,height)


def fixed(x,name):
    """Outer skin from the short lower return around the nose to the long top lip."""
    c = station(x)[1]
    flap = name=='Flap'
    u = np.array([0,.0012,.005,.013,.026,.047,.080845,.121,.181,.245,.298,.375,.452,.53,.605,.677])
    if name=='Tip':
        u[7:] = [.122,.19,.265,.35,.45,.56,.67,.79,.90]
        ends = surface(x,[-1,1])
    else:
        ends = surface(x,[-np.sqrt(1-lower_depth(x,flap)/c),np.sqrt(1-depth(x,flap)/c)])
        u[-1] = min(.677,1-(lower_depth(x,flap)+.026)/c)
        u[-2] = min(u[-2],.5*(u[-1]+u[-3]))
    row = np.vstack([ends[0],surface(x,np.r_[-np.sqrt(u[1:][::-1]),np.sqrt(u)]),ends[1]])
    if x < wd.INCH*23.625:
        _fair_root(row,x)
    # Ease the change of slope at the crown of the formed cap.
    if x < wd.plan.panel_start+.06:
        row[25,2] -= .00074 * min(1.,(wd.plan.panel_start+.06-x)/.06)
    elif x < .86:
        # Resolve the shoulder with a shorter forward interval on the
        # first three production ribs.
        row[24] = surface(x,[np.sqrt(.178)])[0]
        # Round the short shoulder out to the first unfaired rib.
        row[23,2] += .00054
        row[24,2] -= .00025
    if x < wd.plan.panel_start:
        row[:,0] -= (wd.plan.panel_start-x)*np.clip((wd.root.inset_y-row[:,1])/wd.root.inset_length,0,1)
    if flap and x >= wd.plan.panel_start+.002:
        ref,y,z = np.array(wd.flap.lower_lip_mm)*.001
        dx = x-ref
        row[0,1] = y-.007*np.clip(dx,-.16,.16)
        row[0,2] = z+spec.inboard_rise_per_m*dx+.0015*np.clip(dx,-.16,.16)
    return jig(row)


@lru_cache(maxsize=32)
def web(y_mm):
    """Lower edge of the root web at the cable or spar station, in millimetres."""
    from airframe_map import map_point
    lower = map_point("wing",fixed(wd.CAP_EDGE,"Flap")[:17])
    return 1000*np.interp(y_mm/1000,lower[:,1],lower[:,2])


def fittings(group):
    """Both sides of a through fitting share one height above the lower flange."""
    for (x,y,h), size in getattr(wd.sockets,group+"_mm"):
        if x>600:
            station_y = surface(x*.001,[1,-1])[:,1].min()
            z = bank(x*.001,y*.001-station_y,-1)[2]*1000
        else:
            z = web(y)+h
        yield (x,y,z),size


def control(x,flap):
    """End of the pressing, hem height and lower return for legacy jigs."""
    front,hem,edge = jig([bank(x,depth(x,flap)-.018,1),surface(x,[-1,1]).mean(0),
                          bank(x,lower_depth(x,flap),-1)])
    return front[1],front[2],0.,hem[2],edge[1]


def moving(x,flap,bead):
    """Cambered wrap ahead of the pressed panel. Keep the back of a cutout closed."""
    g = gear(flap)
    fold = depth(x,flap)
    d = reach(flap,x)
    if flap:
        # The lower pressing rolls up behind the fixed lip. The short return
        # and the two head rows are measurable from both ends of the wing.
        line = [0,.018,.115,.226,fold-.035,fold,.5*(fold+g.pivot_depth),
                g.pivot_depth,g.slot_stop,d-.017,d-.004,d]
        low = np.zeros(12)
        high = [0,0,0,0,.001,.005,.007,.010,.014,.021,.030,.045]
    else:
        line = [0,.016,.083,g.slot_stop,fold-.045,fold-.019,fold-.006,fold+.010,d-.032,d-.015,d-.004,d]
        low = [0,0,0,0,0,0,0,.0008,.006,.018,.029,.035]
        high = [0,0,0,0,0,.0008,.003,.010,.022,.029,.037,.046]
    q = np.asarray(line)
    lo,hi = bank(x,q,-1),bank(x,q,1)
    gap = hi[:,2]-lo[:,2]
    w = np.array(high)+low
    k = np.minimum(1.,gap*.88/np.maximum(.001,w))
    lo[:,2] += k*low
    hi[:,2] -= k*high
    lo[1:5,2] -= bead
    hi[1:5,2] += bead
    if flap:
        base = lo[0]
        # Smooth underside up to the nose. Three points on the 3.2 mm
        # die radius at the aft end of the track mouth, then the nose bend.
        offsets = np.array([0,.00095,.0032,.012,.025,.032,.036,.039,d-g.slot_stop])
        nose = bank(x,offsets+g.slot_stop,-1)
        nose[-1,1] -= .001
        nose[:,2] = base[2]+.001*np.array(
            [-22.25,-22.24,-22.15,-21.65,-20.07,-18.22,-16.6,-13.46,-5.5])
        lo[4:8,2] = base[2]+.001*np.array([-13.9,-15.8,-18.1,-20.4])
        lo = np.vstack((lo[:8],nose, [x,base[1]+d,base[2]+.039]))
    else:
        lo[-1,2] = (lo[-1,2]+hi[-1,2])/2
    return jig(np.vstack([lo,hi[-2::-1]]))


def lower_band(mesh, rows, reverse):
    """Slightly hollow run from the spar seam to the rolled lower edge."""
    from skin_mesh import grid
    # Keep the end-rib diagonals unsplit at both junctions.
    mid = .46*rows[:,0]+.54*rows[:,1]+[0,0,.00085]
    shoulder = .92*rows[:,0]+.08*rows[:,1]-[0,0,.00035]
    panel = np.stack([rows[:,0],shoulder,mid,rows[:,1]],axis=1)
    grid(mesh,panel[1:-1],reverse)
    for j,k,flip in ((0,1,reverse),(-1,-2,not reverse)):
        p = np.vstack([panel[j,[0,3]],panel[k]])
        faces = np.array([[0,1,4],[0,4,3],[0,3,2],[1,5,4]])
        mesh.add(p,faces[:,::-1] if flip else faces)


def cove(mesh, rows, flap, reverse):
    """Return both skins onto the rear web and close the end ribs of the recess."""
    from skin_mesh import grid
    ribs = []
    for row in rows:
        x = row[0,0]
        d = gear(flap).web_depth
        u = np.array([.5*(d+depth(x,flap)),d])
        top = jig(bank(x,u,1))
        bottom = jig(bank(x,d,-1))
        hem = [row[0]+[0,0,.003]]
        if flap:
            hem = [row[0]+v for v in ([0,.007,.002],[0,.0014,.00145],
                                       [0,.00032,.00087])]
        fold = row[-1]+[0,.007 if flap else 0.,-.0024]
        ribs.append([row[-1],fold,top[0]-[0,0,.004],
                     top[1]-[0,0,.005],bottom+[0,0,.005],*hem,row[0]])
    ribs = np.array(ribs)
    for j in range(ribs.shape[1]-1):
        grid(mesh,ribs[:,j:j+2],reverse)
    # The end rib shares the diagonal from the upper fold to the lower cut.
    for rib,flip in ((ribs[0],reverse),(ribs[-1],not reverse)):
        from skin_mesh import patch
        if flap:
            patch(mesh,rib,axes=(1,2),flip=flip)
        else:
            center = (rib[2]+rib[4]+rib[5])/3
            ring = rib if flip else rib[::-1]
            mesh.add(np.vstack((ring,center)),[(i,(i+1)%7,7) for i in range(7)])


def lip(assembly,side,rows):
    """Form the local doubled fold over the last 25 mm of the upper skin."""
    from skin_mesh import grid
    strip = assembly.group('Airframe/WingServices','wing_structure')('Enamel','FlapLip')
    sections = []
    for row in rows:
        start = row[-1]+.025*(row[-2]-row[-1])/(row[-2,1]-row[-1,1])
        top = np.array([start,row[-1],row[-1]-[0,.003,.0008]])
        top[:,2] += .0011
        sections.append(np.vstack((top-[0,0,.0014],top[::-1])))
    a = np.array(sections)[::-side]
    for i in range(6):
        grid(strip,a[:,[i,(i+1)%6]])
    faces = np.array([[0,1,4],[0,4,5],[1,2,3],[1,3,4]])
    strip.add(a[0],faces)
    strip.add(a[-1],faces[:,::-1])
