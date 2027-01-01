"""Transport the survey mesh to cabin stations. Coordinates are metres, +Y forward.

Input is a neutral, world-space point before the station change. Seats, instruments
and other rigid objects use one rigid_matrix at their mounting point. Never chain
these transforms or apply them to coordinates already read from the new openings.
"""

import numpy as np
import wing_data as wing
from wing_data import RIBS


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


def _wing(x, y, z):
    """Set the neutral chord from the rolled nose to the control hem."""
    p, r, f, a = wing.plan, wing.rig, wing.flap, wing.aileron
    span = np.maximum(abs(x), p.panel_start)
    out = np.maximum(span-wing.BREAK, 0)
    taper = np.minimum(1, out/(wing.TIP_STATION-wing.BREAK))
    twist = np.minimum(1, out/(ws(r.twist_end_ws)-wing.BREAK))
    nose = p.leading_y - p.sweep*taper
    chord = wing.ROOT - (wing.ROOT-wing.TIP)*taper
    raw = wing.raw_height(span)
    flap = f.trailing_z + f.trailing_rise*(span-f.datum_x)/f.run
    ail = a.trailing_z + a.trailing_rise*out/(wing.OUTER-wing.BREAK)
    end = _mix(flap, ail, _blend(span,ws(f.end_ws),wing.BREAK+a.start_gap))
    end = _mix(end,wing.tip.trailing_z,
               _blend(span,wing.OUTER-a.end_gap,wing.OUTER+wing.tip.panel_gap))
    incidence = np.tan(np.deg2rad(r.incidence_deg - (r.washout_arcmin/60)*twist))
    lead = r.height + np.tan(np.deg2rad(r.dihedral_deg))*(span-ws(r.height_ws))
    pitch = incidence - (raw-end)/chord
    return y+r.forward_shift+r.outer_shift_slope*out, z+lead-raw+pitch*(y-nose)


def _cabin_roof(x, y, z):
    """Keep the existing door and cant rail reference below the wing root."""
    return y+.014, z+.050 - .000017*(y-.44942)


def tail_station(a):
    """Distance from centreline through each bearing web, in metres."""
    return a + np.interp(a, [.20,.476,.556,.78,.87,1.45,1.54,1.727],
                         [0,.038,.038,.019,.019,.017,.017,0])


def _tailplane(x, y, z, part="tail"):
    """Transfer fixed sheet, elevator and hinge hardware from their common jig."""
    a = abs(x)
    run = y+4.85
    fixed = part in ("Airframe/Stabilizer", "Airframe/TailServices/StabilizerLap", "Airframe/TailServices/TipSocket",
                     "Airframe/TailServices/BalanceReturn")
    if fixed:
        return run-4.762, z+.586
    bearing = part.rsplit("/", 1)[-1] in (
        "Elevator", "Bushing", "Clevis", "TorqueTube", "RootRing", "RootSeat",
        "RootBush", "RootSleeve", "BearingShield", "RootLink", "RootPivot",
        "RootBolts", "RootLug", "RootCollar", "PocketHanger", "Bond",
        # Finish changes at the centre and RH outboard knuckles only.
        # Both colours of the fixed support share one bearing datum.
        "WebReturn", "InnerWebReturn", "InnerHeel", "BracketRivets", "SparWell", "PaintedSpar",
        "MiddleDoubler", "WellLiner", "SparBolts", "HangerBolts", "HingeNut", "HingeRace", "BronzeRace", "KnuckleStain",
        "SocketHeel", "HeelBolts", "PinEnd", "BrakeSteel", "Brushed", "Fasteners")
    horn = .024*_blend(a,1.32,1.54)*_blend(run,.035,.14)
    aft = _blend(run,-.06,-.235)
    chord = run + horn + (.008+.018*a)*aft
    drop = 0.
    if not bearing:
        if "Elevator" in part:
            # Keep the circular roll 17 mm below the pin. The neutral
            # hem is 12.5 mm above the jig, on the -3.5 degree chord.
            chord += (-.015+.016*a)*aft
            # The outboard hem in the two aft views continues 5 mm
            # behind the old tapered cut. Keep the hinge recess fixed.
            chord -= .005 * _blend(a, 1.22, 1.60) * _blend(run, -.27, -.34)
            # The untrimmed port fold in 0449 ends earlier than the
            # tabbed side. Keep the spar, pressing axes and hinge line.
            if np.any(x < 0):
                cut = np.interp(a, [.25, .65, 1., 1.4, 1.73], [.026, .025, .014, .009, .008])
                chord += (x < 0)*cut*_blend(run, -.20, -.34)
            drop = .017 + .0073*np.clip(-run / (.545-.123*(a-.211)), 0., 1.)
            # Straighten the common trim fold in the installed plane.
            # The jig stations change pitch across the middle bearing.
            # Carry the adjacent sheet with the pin so that the control
            # axis from the local Jacobian agrees with every knuckle.
            distance = run - (-.364 + .068*(x-.377))
            near = _blend(x, .32, .37) * _blend(x, 1.28, 1.23)
            near *= _blend(abs(distance), .085, .018)
            line = -.3582 + .103*(tail_station(a)-.4014)
            chord = _mix(chord, line + distance, near)
            drop = _mix(drop, .022, near)
        else:
            chord += .007*_blend(run,.008,.035)
            drop = .017
    height = z+.586-drop-np.tan(np.deg2rad(3.5))*chord
    if part == "Airframe/Rivets/Tail":
        # Web rivets land on the return. The remaining heads were cast
        # directly against the new section before placement.
        chord = np.where(run>.05, run, chord)
        height = np.where(run>.05, z+.586, height)
    return chord-4.762, height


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
    # The rolled S below the upper split turns onto the longeron
    # over ~145 mm in 0436/0457. Limit the change to the firewall.
    jog = _mix(_blend(z,-.135,-.008), _blend(z,-.180,-.035),
               _blend(y,.995,1.095)*_blend(y,1.28,1.12))
    dy = _mix(dy,-ws(3.375)*jog,face)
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
    wy,wz = _cabin_roof(x,y,z)
    by,bz = _body(y,z)
    # The header and wing-root fairing share the full root section.
    w = _blend(y,-1.43,-1.08)*_blend(y,.85,.47)*_mix(_blend(z,.468,.625),_blend(z,.415,.695),_blend(-y,.27,.77))
    by,bz = _mix(by,wy,w),_mix(bz,wz,w)
    # Keep the upper jamb raked as it disappears under the root cap.
    jamb = np.clip((y - .230 + .33*(z - .520))/.109, 0., 1.)
    by -= .081*w*jamb*_blend(a,.47,.53)*_blend(y,.43,.34)
    # The centre of the apron bows forward. Keep both posts and the
    # upper firewall ledge fixed while setting the screen foot.
    by += .096*_blend(a,.50,.02)*_blend(by,.53,.84)*_blend(by,fs(3.375),.84)*_blend(z,.10,.265)
    if part in ("Airframe/TailCone", "cone", "Airframe/Rivets/Cone"):
        # Close the rolled end just behind the rudder post, FS 230.18.
        by += .0352*_blend(-by,-fs(228.687),4.779)
        # Roll the lower end forward under the saddle to clear the rudder tube.
        by += .116*_blend(-by,4.36,4.739)*_blend(bz,.49,.25)
    if part == "registration":
        # Lay out the lettering on a developed strip above the longeron.
        # A constant gradient avoids changing the height from digit to digit.
        # The two broadside runs (0449 and 0453) and the oblique
        # elevator views place the stencil ahead of the original survey.
        by, bz = y+.105, z + .357 - .105*(y+3.05)
    elif part == "floor":
        # Datum for the next cabin generation, including seat tracks.
        bz = z + .022
    elif part == "firewall":
        by = np.full_like(y, fs(0)) - ws(3.375)*_blend(z,-.135,-.008)
    elif part == "panel":
        by = y + (fs(16.66)-.60668)
    elif part == "rearWall":
        by = y + (fs(108)+1.76922)
    if part not in ("floor","rearWall","firewall","panel","registration"):
        # Move the lights and the deck together above the baggage header.
        dy = .086*_blend(-by,.72,1.36)*_blend(by,-2.74,-1.88)
        by += dy*_blend(bz,.225,.326)
        # Leave the cone end at its bulkhead. Move the fin and its fittings.
        shift = (.145 - .011*_blend(bz,.56,.15))*_blend(-y,2.35,3.97)
        cone = part in ("cone", "Airframe/TailCone", "Airframe/Rivets/Cone")
        if not cone:
            # Inspection cover, its fasteners and the data plate stay on the cone.
            cover = (part.startswith("Airframe/TailServices/") and
                     part.rsplit("/",1)[1] in ("Enamel", "Seam", "Fasteners", "Brushed", "IdentificationPlate"))
            by += np.where((y > -4.22) & (z < 0), 0., shift) if cover else shift
        if part == "tail" or "Elevator" in part or "Stabilizer" in part:
            by, bz = _tailplane(x,y,z,part)
        elif part == "Airframe/Rivets/Tail" or "TailServices" in part:
            # The same batches include both fin and stabilizer fittings.
            ty, tz = _tailplane(x,y,z,part)
            mask = (z < -.025) & ((a > .08) | (y < -4.72)) & (y < -4.05)
            if cover:
                mask &= y < -4.22
            if "Fin" not in part and "Dorsal" not in part and "Shoe" not in part:
                by, bz = np.where(mask,ty,by), np.where(mask,tz,bz)
    if part.startswith("ControlSurfaces/Rudder/") or part == "fin":
        # Lower shoe rises aft from the post. Preserve the upper hinge and
        # the short vertical trailing return below the ground trim tab.
        rise = np.interp((1.10728-by)/.0254, [227,231,250,253.5],
                         [.102,.129,.257,.304])
        limit = .254 + .307*_blend(-by,4.805,5.210)
        bz += rise * np.clip((limit-bz)/(limit-.039), 0., 1.)
    if part == "Airframe/Fin":
        bz += .104*np.clip((.27-bz)/.234, 0., 1.)
    breadth = _curve(y,[-4.2,-2.2,-1.86,-1.32,-.6,.25,.85,1.4,1.88],
                     [0,14,32,36,26,27,14,10,0])
    bx = x*(1+breadth*(1-w))
    # Transfer hinge bays with the webs, pins, sockets and moving skins.
    # Leave the inboard cutout and both tip ribs at their design span.
    if part == "tail" or "Elevator" in part or "Stabilizer" in part:
        tail = True
    elif part == "Airframe/Rivets/Tail" or "TailServices" in part:
        tail = mask
    else:
        tail = False
    dx = tail_station(a)-a
    # Elevator stamping dies and tab slits keep the spar station right
    # through to the hem. A second, chordwise warp kinks each crown.
    if "Elevator" not in part:
        dx = _mix(dx, .017*_blend(a,.2,.33)*_blend(a,1.727,1.54),
                  _blend(y+4.85,-.10,-.23))
    # 0474. Bring both banks of the L-shaped balance slot inboard,
    # behind the rivet row. Keep the pin and the pressed tip at station.
    # Use the same span correction on the fixed and rotating parts.
    if "HornButtons" not in part:
        corner = _blend(a,1.514,1.538)*_blend(a,1.565,1.545)
        dx -= .0068*corner*_blend(y+4.85,-.152,-.015)*_blend(y+4.85,.365,.225)
    bx += np.where(tail,np.sign(x)*dx,0.)
    if part in ("Airframe/TailCone", "cone", "Airframe/Rivets/Cone"):
        bx *= 1 - .15*_blend(-by,4.41,4.65)
    if 'LiftStrut' in part or part=='strut' or 'ExteriorHardware' in part:
        t = np.clip((a-.522)/(wing.BREAK-.522),0,1)
        sel = (a>.61)&(y>0)&(z>-.58) if 'ExteriorHardware' in part else np.ones(len(x),bool)
        bx = np.where(sel,x+np.sign(x)*.014*(1-t),bx)
        forward = .078 if part == 'strut' else .014
        by = np.where(sel,y+_mix(-.122,forward,t),by)
        bz = np.where(sel,z+_mix(.022,.083,t),bz)
    if 'InflationLeft' in part or 'BoardingTread' in part or 'MainGearLeg' in part or 'Cuff' in part or part=='leg':
        t = np.clip((a-.46)/.594,0,1)
        bx,by,bz = x+.012*np.sign(x)*(1-t),y-.023*(1-t),z+_mix(.022,.170,t)
    if 'NoseStrut' in part:
        bx,by,bz = x,y,z+.040
    if part == "registration":
        # The chart's lateral coordinate is the new ruled wall. The
        # livery caster clips the actual outline against each skin face.
        bx = np.sign(x)*(.440 - .282*((1.10728-by)/.0254-108)/97.812)
    elif part == "paint":
        # Measured ribbon shifts in the station chart. A YZ template has
        # no X ordinate, so never unwrap it against the centre of the pan.
        at = [-2.35,-1.81,-1.55,-1.24,-.77,-.4,-.1,.25,.5,.76,1.,1.35,1.7]
        scale = _blend(by,-2.85,-2.34)*_blend(bz,.50,.26)
        dz = _curve(by,at,[26,-12,0,13,-9,-3,-11,0,-10,-28,-6,-4,-4])
        dy = _curve(by,at,[103,22,14,24,-15,-20,-17,20,14,-36,-56,-57,-44])
        by, bz = by + scale*dy, bz + scale*dz
    from skin_loft import develop
    mapped = develop(part, p.reshape(-1,3), np.stack((bx,by,bz),1))
    if part in ("Airframe/TailCone", "cone", "Airframe/Rivets/Cone"):
        # The rolled crown under the saddle is low at FS 218. Reconcile
        # the 0448/0449/0450/0473 common screw seat, leaving the keel,
        # side lettering, inspection lids and aft post undisturbed.
        _, station, top = mapped.T
        saddle = _blend(-station,3.78,4.52)*_blend(-station,4.73,4.50)
        top -= .008 * saddle * _blend(top,.360,.475) * _blend(abs(mapped[:,0]),.01,.082)
    return mapped.reshape(p.shape)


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
