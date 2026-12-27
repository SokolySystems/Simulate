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


@lru_cache(maxsize=1)
def cap_formers():
    """Quintic spanwise loft. Match the value, slope and curvature at WS 208."""
    from airframe_map import map_point
    def section(x):
        return 1000*map_point("wing",fixed(x,"Tip"))

    x = wd.TIP_STATION
    end = section(x)
    inner = section(x-.010)
    bend = (end-2*inner+section(x-.020)) / 100
    slope = (end-inner)/10 + 5*bend

    # Work with corresponding points on the two skins. Taper the depth
    # of the final return at the thin trailing corner. Only the aft
    # third reaches full span. The lamp stays at its own surveyed seat.
    seat = end.copy()
    rise = outer_crown(x,seat*.001)*1000
    seat[:,2] -= rise
    _,y,z = (.5*(seat+seat[::-1])).T
    half = seat[:,2]-z
    chord = np.clip((y+800)/1160,0,1)
    nose = np.clip((y-70)/290,0,1)
    aft = np.clip((50-y)/630,0,1)
    aft = aft*aft*(3-2*aft)
    tail = np.clip((200-y)/700,0,1)
    span = 5470+(wd.SPAN*500-5470)*aft-30.73*nose**2
    rim = np.column_stack((
        span, y+54.76*(1-chord)-83.21*chord**5,
        z-13.88+38.98*nose**2+tail*(953.88-z)+.075*half,
    ))
    # Leave 0.68 mm of metal at the trailing hem. A thinner closure
    # creates a sliver over the last 110 mm of chord, so triangulation
    # can collapse opposite corners on the port and starboard sides.
    rim[[0,-1],2] = rim[[0,-1],2].mean() + np.array([-.34,.34])
    # Nose rise and tuck constrained by rays tangent to the moulding in
    # 0456. The small vertical return is tangent to the rolled faces.
    run = (span[:,None]-end[:,0:1])
    step = .235*run
    shoulder = end+.70*run*slope
    shoulder[:,0] = end[:,0]+.87*run[:,0]
    shoulder[:,1] += nose**2*(-28.50+12.50*nose**2+17.24*half/66)
    shoulder[:,2] += (27.94+13.62*half/65+2.19*aft
                      +nose**2*(13.42+49.67*nose**2-8.91*half/65))
    # Preserve the crown seen looking along the trailing quarter
    # (0443/44, N574ND, N864AU), tapering away ahead of the spar.
    back = np.clip((-y-45)/380,0,1)
    back *= back*(3-2*back)
    shoulder[:,2] += 42*back*np.clip(half/36,0,1)
    # Decay the panel rise to zero on the outboard roll. Preserve
    # the tangent envelope in 0456 and the physical lamp datum.
    recovery = np.interp(np.arange(len(end)),[0,14,16,19,32],[.25,.25,.95,1.8,1.8])
    shoulder[:,2] -= recovery*rise
    # Lower return from the WS 208 nose to the outboard lamp pad.
    # Offsets of the fourth former in mm, at matching chord samples.
    stations = [4,8,10,12,14,15,16,17,18,19,21,23,25]
    q = np.arange(len(end))
    shoulder[:,1] += np.interp(q,stations,
        [0,15.1,15,14.4,12.3,6.6,3.4,1.8,1.8,4,5.5,5.1,0])
    shoulder[:,2] += np.interp(q,stations,
        [0,-30.4,-31.7,-32.5,-31.3,-24.6,-17.6,-11.2,-5.6,-1,.1,-2.2,0])
    roll = rim.copy()
    roll[:,2] += half*(np.where(half>0,.4984,.6602)+.153*nose**3)
    return np.array([end,end+step*slope,end+2*step*slope+1.25*step**2*bend,
                     shoulder,roll,rim])*.001


def tip_row(t):
    """One ring of the removable tip in registered metres."""
    from math import comb
    return sum(comb(5,i)*t**i*(1-t)**(5-i)*row
               for i,row in enumerate(cap_formers()))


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
        row[0,1] = y+.014*np.clip(dx,-.16,.16)
        row[0,2] = z+spec.inboard_rise_per_m*dx+.004*np.clip(dx,-.16,.16)
    # The 0431/0478 spar ties and the four screw seats in 0432–34
    # resolve the skin, independently of projecting hardware heights.
    # Ease back to the centre section and the landing-light rib.
    k = np.clip(min((x-.58)/.165,(2.51-x)/.60),0,1)
    if k>0:
        lower = np.interp(row[:22,1],[-.65,-.55,-.1,.18,.30,.345,.39,.44],
                          [12.75,10,12,10.3,10.5,15,16,13])
        # The root air duct remains on its own measured section.
        f = np.clip((x-.775)/.48,0,1)
        lower[4:] *= f*f*(3-2*f)
        lower += 2.4*np.exp(-((row[:22,1]-.06)/.052)**2)*f
        lower[16:] *= [1,.96,.78,.47,.16,0]
        if flap and x >= wd.plan.panel_start+.002:
            lower[0] = 0
            # Spar A and B ties constrain the slight inboard taper.
            lower[1] += np.clip((.940-x)*6.,-.95,.85)
            lower[2] -= 1.55*np.clip((x-.86)/.115,0,1)
        row[:22,2] += .001*k*k*(3-2*k)*lower
    # The 0434 ray grazes the first interval above the nose. The
    # 0432/33 rays see the next three. Keep the screw seats and the
    # extreme leading point. Blend out before the light opening.
    centre = 0.
    if k > 0:
        centre = np.clip(min((x-.79)/.365,(2.49-x)/.45),0.,1.)
        root = np.clip((1.84-x)/.62,0.,1.)
        dz = np.array([2.6,6.3,8.7,6.6,3.,.9])
        dz += root*root*(3-2*root)*np.array([1.4,5.3,6.6,5.,2.5,.6])
        # The two sky traces share a residual at the inboard end of
        # the probe bay. Taper this correction before the 0434 tangent.
        bay = np.clip(min((x-.86)/.36,(2.085-x)/.56),0.,1.)
        dz[:4] += bay*bay*(3-2*bay)*np.array([.8,2.25,2.65,1.45])
        row[18:24,2] += .001*centre**2*(3-2*centre)*dz
    row[:,2] += outer_crown(x,row)
    # The 0443-45 and 0454-55 shoulders share a high tangent near
    # the strut. Fade the correction into the carry-through and tip.
    # Preserve the light perimeter, front radius, and aft spar.
    span = np.clip(min((x-.80)/1.02,(4.95-x)/2.32),0.,1.)
    drop = .0153*span**2*(3-2*span)
    row[21:31,2] -= drop*np.array([0,.40,.76,1,.88,.76,.59,.37,.18,.045])
    # The 0455 tangent is farther forward. Ease across the shoulder,
    # finishing before the aperture and the instrumented nose radius.
    t = np.clip(min((x-1.18)/.61,(2.57-x)/.42),0.,1.)
    row[19:25,2] -= .001*t*t*(3-2*t)*np.array([.44,2.7,6.55,7.64,5.4,1.25])
    # Roll the first nose interval more tightly towards the probe
    # (0434), keeping the forward extremum and the lens rail fixed.
    turn = np.clip((x-1.63)/.17,-1.,1.)
    row[17,1] -= .00088*turn*centre
    row[19,2] += .00033*centre
    if flap:
        # Return the upper sheet gently to the doubled, turned edge.
        f = np.clip(min((x-.665)/.38,(2.33-x)/.32),0.,1.)
        lift = .0024+.00048*np.cos((x-1.05)*np.pi/.46)
        row[-3:,2] += lift*f*f*(3-2*f)*np.array([.13,.6,1])
    return jig(row)


def outer_crown(x,row):
    """Upper skin correction across the tapered panel, zero at both folds."""
    t = np.clip((x-3.05)/1.18,0.,1.)
    out = np.zeros(len(row))
    if t:
        q = (row[16,1]-row[16:,1])/station(x)[1]
        u = np.clip(q/.105,0.,1.)
        v = np.clip((.63-q)/.36,0.,1.)
        out[16:] = .0082*t*t*(3-2*t)*u*(2-u)*v*v*(3-2*v)
        # The bottom quarter of the 0456 tangent passes over the lap
        # and back onto the last straight ribs. Lift the complete nose
        # there, retaining the registered chord and tapering to zero
        # before the aileron or the lamp pad.
        u = np.clip((x-4.51)/(wd.TIP_STATION-4.51),0.,1.)
        out[9:24] += .001*u*u*(3-2*u)*np.array(
            [1,4,8,11,13,13,12,12,11,9,7,5,3,1.5,.5])
        # 0456 rays from the drip line to the lower silhouette run
        # inboard to WS 188. Shape the last ribs with a long blend.
        v = np.clip((x-4.12)/(wd.TIP_STATION-4.12),0.,1.)
        out[6:26] += .001*v*v*(3-2*v)*np.array([
            .4,1.5,4,8,12.6,16.2,17.8,16.3,14.3,13.7,
            12.6,11.1,9.4,7.5,5.6,4.1,2.6,1.6,.7,.35,
        ])
    return out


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
        lo[2:4,2] += [.001,.004]
        # Smooth underside up to the nose. Three points on the 3.2 mm
        # die radius at the aft end of the track mouth, then the nose bend.
        offsets = np.array([0,.00095,.0032,.012,.025,.032,.036,.039,d-g.slot_stop])
        nose = bank(x,offsets+g.slot_stop,-1)
        nose[-1,1] -= .001
        nose[:,2] = base[2]+.001*np.array(
            [-2.95,-2.92,-2.81,-2.45,-1.91,-.7,.45,2.45,8.45])
        lo[4:8,2] = base[2]+.001*np.array([-7.1,-6.15,-5.0,-3.85])
        lo = np.vstack((lo[:8],nose, [x,base[1]+d,base[2]+.039]))
    else:
        lo[-1,2] = (lo[-1,2]+hi[-1,2])/2
    if flap:
        # Follow the WS39 lower edge with a constant clearance on the
        # turned nose. Keep the roller path and the projected area fixed.
        taper = np.clip(abs(x)-.9906,-.16,.16)
        lo[8:16,2] -= .001*np.array([.35,.37,.40,.55,.85,1.32,2.15,4.65])
        lo[15,1] += .0013+.014*taper
        lo[15,2] += .004*taper
        # The broad aft pressing is shallowly cambered. Ease the
        # correction to zero ahead of the first complete exposed bead.
        drop = .0039+.0032*np.clip((abs(x)-1.06)/1.31,0.,1.)
        roll = np.clip((abs(x)-2.01)/.42,0.,1.)
        drop += .0046*roll**2*(3-2*roll)
        for face in (lo,hi):
            face[:5,2] -= drop*np.array([1,.91,.47,.065,0])
    # 0454 and 0455. The fold projects aft as well as down.
    # Run the camber out before the spar and keep the track relief fixed.
    if flap:
        # Lift the skins together. The separate turned return supplies the aft reach.
        for face in (lo,hi):
            face[:4,2] += .0027*np.array([1,.98,.63,.14])
    droop = .0072 if flap else .0044
    for face, sign in ((hi, 1), (lo, -1)):
        face[:4,2] -= droop * np.array([1., .948, .55, .10])
        face[0,2] -= sign * (gap[0] - .00245) / 2
        # Die closes abruptly on the flat land ahead of the fastener row.
        face[1,1] = face[0,1] + .011
        face[1,2] = face[0,2] + sign * (.001 + bead)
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


def cove(mesh, rows, flap, reverse, lining):
    """Return both skins onto the rear web and close the end ribs of the recess."""
    from skin_mesh import grid
    ribs = []
    for row in rows:
        x = row[0,0]
        d = gear(flap).web_depth
        u = np.array([.5*(d+depth(x,flap)),d])
        top = jig(bank(x,u,1))
        bottom = jig(bank(x,d,-1))
        if flap:
            # Keep the inner return inside the new spar. Otherwise the
            # doubler breaks through at WS 39 and buries the fasteners.
            relief = np.clip(1-abs(abs(x)-wd.flap.push_ws*wd.INCH)/.10,0,1)
            bottom[2] = row[1,2]-.001-.0032*relief

        hem = [row[0]+[0,0,.003]]
        if flap:
            hem = [row[0]+v for v in ([0,.00565,.023-.011*relief],[0,.00192,.0056],
                                       [0,.00025,.001])]
        fold = row[-1]+[0,.007 if flap else 0.,-.0024]
        ribs.append([row[-1],fold,top[0]-[0,0,.004],
                     top[1]-[0,0,.005],bottom+[0,0,.005],*hem,row[0]])
    ribs = np.array(ribs)
    for j in range(ribs.shape[1]-1):
        # 0478 shows a continuous recess through the depth of the fold.
        target = lining if (4 <= j <= 6 if flap else 1 <= j <= 4) else mesh
        grid(target,ribs[:,j:j+2],reverse)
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
