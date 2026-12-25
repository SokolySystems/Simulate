"""Transport the survey mesh to cabin stations. Coordinates are metres, +Y forward.

Input is a neutral, world-space point before the station change. Seats, instruments
and other rigid objects use one rigid_matrix at their mounting point. Never chain
these transforms or apply them to coordinates already read from the new openings.
"""

import numpy as np


def _blend(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t*t*(3-2*t)


def _mix(a, b, t):
    return a + t*(b-a)


def _curve(x, stations, offsets):
    """Cubic Hermite displacement in mm with constant extensions at both ends."""
    k = np.array(stations)
    d = np.array(offsets, float) / 1000
    slopes = np.r_[0, (d[2:]-d[:-2])/(k[2:]-k[:-2]), 0]
    i = np.clip(k.searchsorted(x)-1, 0, len(k)-2)
    h = k[i+1]-k[i]
    f = np.clip((x-k[i])/h, 0, 1)
    return _mix(d[i], d[i+1], f*f*(3-2*f)) + h*f*(1-f)*(
        (1-f)*slopes[i] - f*slopes[i+1])


def fs(inches):
    """Forward coordinate in metres of a fuselage station, measured on WL zero."""
    return 1.10728 - .0254 * inches


def ws(inches):
    """Absolute spanwise distance from the centre plane in metres."""
    return .0254 * inches


RIBS = (23.625, 31.38, 39, 57.04, 65.125, 71.19, 85.875, 100., 100.5,
        118, 136, 154, 172, 190, 208)


def _wing(x, y, z):
    # Set the chord angles at WS39 and WS207, allowing for the camber and
    # rounded ends of the measured profiles. Blend about the rolled nose.
    a = np.maximum(abs(x)-.575, 0)
    outer = ws(100.5)
    t = np.maximum(abs(x)-outer, 0)
    u = np.clip(t/(ws(207)-outer), 0, 1)
    tip_chord = 1.1176 + .508/(208-100.5)
    slope_in = np.tan(np.deg2rad(1.80)) - (.69508181-.64396722)/1.6256
    slope_out = np.tan(np.deg2rad(1.80-3-37/60)) - (.7867404-.753)/tip_chord
    leading = .44942-.105*np.minimum(1,t/(ws(208)-outer))
    return (y + .014 + .006*t,
            z + .050 + .015*a + .008*t + _mix(slope_in,slope_out,u)*(y-leading))


def _body(y, z):
    # FS 65.3 bulkhead, door taper, and the independent front and rear
    # baggage jambs. Interpolate the longitudinal displacement by waterline.
    k = [-4.85,-4.14,-3,-2.12,-1.86,-1.74,-1.30,-.98,-.548,-.16,.31,.495,.78,1.10728,1.51,1.88,2.02]
    lower = _curve(y,k,[10,0,-10,0,65,102,87,32,-20,-62,-101,-118,-69,0,22,10,0])
    upper = _curve(y,k,[10,0,-10,-20,-44,-46,-43,-66,-20,-51,-72,-77,76,0,22,10,0])
    dy = _mix(lower,upper,_blend(z,-.06,.455))
    # Firewall jog. Keep both seating faces straight, then fade through
    # the cheeks and bonnet. This also moves the screw rows on the lap.
    face = _blend(y,.62,1.085)*_blend(y,1.71,1.13)
    dy = _mix(dy,-ws(3.375)*_blend(z,-.135,-.008),face)
    # Narrow the high part of the hatch and true the rear face.
    hatch = _blend(-y,1.04,1.29)*_blend(y,-1.94,-1.74)*_blend(z,.146,.018)
    aft = np.clip((-y-1.30)/.43,0,1)
    at_top = _blend(z,-.39,-.08)
    dy = _mix(dy,.093+.011*aft+at_top*(.038*aft-.012),hatch)
    # Sill Z = .279 on the straight portion. Do not rotate the cabin floor.
    mid = _curve(y,[-2.22,-1.86,-1.55,-1.30,-1.05,-.68,-.458,.286,.51,.85,1.10728,1.88,2.02],
                 [276,272,249,196,165,149,116,80,66,98,40,4,0])
    mid = _mix(mid,.279-.163-(y+.389)*(.036/.675),
               _blend(y,-.64,-.46)*_blend(y,.53,.31))
    rail = _curve(y,[-2.22,-1.86,-1.38,-1.1,-.64,-.385,.16,.41,.86,1.10728,1.88,2.02],
                  [276,267,215,171,132,98,124,96,132,73,3,0])
    floor = _curve(y,[-2.22,-1.86,-1.65,-1.36,-1.1,-.65,-.385,.16,.51,.86,1.10728,1.88,2.02],
                   [181,149,126,98,91,67,29,17,22,16,10,2,0])
    dz = _mix(floor,mid,_blend(z,-.407,.105))
    dz = _mix(dz,rail,_blend(z,.255,.52))
    # The aft access door and its bay use the same floor/roof separation.
    w = _blend(-y,1.08,1.30)*_blend(y,-1.91,-1.74)*_blend(z,.172,.018)
    dz = _mix(dz, floor + .124*(z+.48),w)
    # Rear floor turns up at the luggage bay only.
    dz -= .031*w
    # Deck into dorsal, then a single affine field over the fin, rudder
    # and horizontal tail. This keeps both axes and the horn gap straight.
    rise = _curve(-y,[1.86,2.218,3.2,3.8,4.27,4.85],[272,276,373,433,477,515])
    keel = _curve(-y,[1.86,2.22,3.2,3.8,4.27,4.85],[148,183,280,346,401,467])
    dz = _mix(dz,_mix(keel,rise,_blend(z,-.43,.23)),_blend(-y,1.86,2.22))
    w = _blend(-y,3.74,4.81)
    dy = _mix(dy,.040+.033*z,w)
    dz = _mix(dz,.514-.038*z,w)
    # The lower rudder cap and towing eye sit below the hinge barrel.
    dz -= .045*_blend(-y,4.0,4.7)*_blend(-z,.245,.425)
    # Carry the quarter-light, rebate and seat rail together. The outer
    # corner recedes behind the doorpost, clear of the baggage flange.
    upper_side = _blend(z,.03,.145)*_blend(z,.61,.41)
    dy -= .084*_blend(-y,1.04,1.36)*_blend(y,-1.91,-1.65)*upper_side
    dz += .023*_blend(-y,.49,.615)*_blend(y,-1.58,-1.22)*_blend(z,.15,.40)*_blend(z,.702,.44)
    dz += .007*_blend(-y,.2,.42)*_blend(y,-.65,-.52)*_blend(z,.25,.45)*_blend(z,.59,.52)
    # Keep the complete baggage jamb on a common ledge. The belly rises
    # progressively between the gear bulkhead and the aft cabin frame.
    dz += .069*_blend(-y,.53,1.27)*_blend(y,-2.23,-1.75)*_blend(z,.162,.018)
    dz += .020*_blend(-y,.33,.84)*_blend(y,-1.36,-.88)*_blend(z,-.37,-.565)
    # Preserve the firewall steps while raising the screen foot to the
    # coaming height measured from the independent views.
    dz += .026*_blend(y,.53,.83)*_blend(y,1.46,1.12)*_blend(z,.06,.30)*_blend(z,.68,.38)
    dy += .022*_blend(y,.49,.72)*_blend(y,1.085,.69)*_blend(z,.126,.28)*_blend(z,.68,.38)
    # Preserve the quarter-light doubler as it crosses the short upper
    # return of the baggage opening (0467). Ease aft onto the deck.
    ledge = _blend(-y,1.32,1.65)*_blend(y,-2.12,-1.80)*_blend(z,-.055,.04)*_blend(z,.223,.127)
    dy = _mix(dy,.12,ledge)
    # The split follows WL zero all the way to the nose bowl.
    seam = .002 + .024*np.clip((y-1.10728)/.77772,0,1)
    dz = _mix(dz,.032-seam,_blend(y,.88,1.1)*_blend(y,2.015,1.89)
              *_blend(abs(z-seam),.166,.015))
    return y+dy,z+dz


def map_point(part, point):
    """Map one XYZ or an array of XYZs. Use USD path or body, wing, strut, main, nose, prop."""
    part = str(part).removeprefix("/C172/")
    p = np.asarray(point, float)
    x,y,z = p.reshape(-1,3).T
    a = abs(x)
    if part.startswith(('LandingGear/', 'Powerplant/')) or part in ('prop','main','nose'):
        q = p.copy().reshape(-1,3)
        if 'Propeller' in part or part == 'prop':
            # Spinner nose length only. The hub, blade roots and disc stay on the shaft.
            q[:,1] += .084929*_blend(y,2.141,2.34364)
        else:
            q[:,2] += .040 if 'Nose' in part or part == 'nose' else .170
        return q.reshape(p.shape)
    wy,wz = _wing(x,y,z)
    if part=='wing' or any(s in part for s in ('Wing','Flap','Aileron','LandingLight','NavLight','Strobe','Rivets/Spar')):
        return np.stack((x,wy,wz),1).reshape(p.shape)
    by,bz = _body(y,z)
    # Turn up the trailing shoe behind the elevator cutout.
    if "Rudder" in part or part == "fin":
        bz += .115*_blend(-y,5.13,5.36)*_blend(z,.02,-.35)
    # The header and wing-root fairing share the full root section.
    w = _blend(y,-1.43,-1.08)*_blend(y,.85,.47)*_mix(_blend(z,.468,.625),_blend(z,.415,.695),_blend(-y,.27,.77))
    by,bz = _mix(by,wy,w),_mix(bz,wz,w)
    # The centre of the apron bows forward. Keep both posts and the
    # upper firewall ledge fixed while setting the screen foot.
    by += .096*_blend(a,.50,.02)*_blend(by,.53,.84)*_blend(by,fs(3.375),.84)*_blend(z,.10,.265)
    if part in ("Airframe/TailCone", "cone"):
        # Close the rolled end just behind the rudder post, FS 230.18.
        by += .0397*_blend(-by,-fs(228.687),4.779)
    if part == "registration":
        # Lay out the lettering on a developed strip above the longeron.
        # A constant gradient avoids changing the height from digit to digit.
        by, bz = y, z + .349 - .105*(y+3.05)
    elif part == "floor":
        # Datum for the next cabin generation, including seat tracks.
        bz = z + .022
    elif part == "firewall":
        by = np.full_like(y, fs(0)) - ws(3.375)*_blend(z,-.135,-.008)
    elif part == "panel":
        by = y + (fs(16.66)-.60668)
    elif part == "rearWall":
        by = y + (fs(108)+1.76922)
    breadth = _curve(y,[-4.2,-2.2,-1.86,-1.32,-.6,.25,.85,1.4,1.88],
                     [0,14,32,36,26,27,14,10,0])
    bx = x*(1+breadth*(1-w))
    if 'LiftStrut' in part or part=='strut' or 'ExteriorHardware' in part:
        t = np.clip((a-.522)/1.972,0,1)
        sel = (a>.61)&(y>0)&(z>-.58) if 'ExteriorHardware' in part else np.ones(len(x),bool)
        bx = np.where(sel,x+np.sign(x)*.014*(1-t),bx)
        forward = .069 if part == 'strut' else .014
        by = np.where(sel,y+_mix(-.122,forward,t),by)
        bz = np.where(sel,z+_mix(.022,.079,t),bz)
    if 'BoardingTread' in part or 'MainGearLeg' in part or 'Cuff' in part or part=='leg':
        t = np.clip((a-.46)/.594,0,1)
        bx,by,bz = x+.012*np.sign(x)*(1-t),y-.023*(1-t),z+_mix(.022,.170,t)
    if 'NoseStrut' in part:
        bx,by,bz = x,y,z+.040
    return np.stack((bx,by,bz),1).reshape(p.shape)


def jacobian(part, points):
    """World-space derivative for surface normals and transported directions."""
    points = np.asarray(points, float)
    return np.stack([(map_point(part,points+h)-map_point(part,points-h))/.0001
                     for h in .00005*np.eye(3)],-1)


def rigid_matrix(part, point):
    """Proper homogeneous transform for column vectors about one mounting point."""
    c = np.asarray(point,float)
    u,_,vt = np.linalg.svd(jacobian(part,c))
    # Projected firewall points have a rank-two tangent. Choose the
    # proper rotation even when the third singular value is zero.
    if np.linalg.det(u @ vt) < 0:
        u[:, -1] *= -1
    m = np.eye(4)
    m[:3,:3] = u@vt
    m[:3,3] = map_point(part,c)-m[:3,:3]@c
    return m
