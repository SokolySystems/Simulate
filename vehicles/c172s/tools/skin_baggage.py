"""Port luggage hatch, measured against the fixed post and quarter light.

Stations are millimetres aft of the aircraft origin. The outer cut, the
movable pressing and the clear throat are three separate nested curves.
"""

import json
from pathlib import Path

import numpy as np

from skin_mesh import grid, patch, stud
from surfaces import X, Y, Z, unit

# Top forward, top aft, bottom aft, bottom forward. The forward reveal is 2.2 mm.
SHUT = np.array([[1188,278],[1611,268],[1601,-289],[1193,-318]],float)
# 15.25 inches wide, 22 inches forward and 21 inches aft, at the web.
CLEAR = np.array([[1204,253],[1591.35,253],[1591.35,-280.4],[1204,-305.8]])
# The two cranked straps of IPC 52-30-00 Fig 1B swing on a concealed
# axis. At the 36 mm waterline it sits 20 mm inboard and 35 mm forward
# of the reveal. Both margins and both facing ribs constrain the rake.
PIN_AXIS = unit(np.array([-.1175,-.0997,1.]))
PIN = np.array([-.48559,-1.15465,.036]) - .0765*PIN_AXIS


def fillet(q, before, after, radius):
    """Sample an arc tangent to the two adjoining lines of a tapered jamb."""
    u, v = unit(before-q), unit(after-q)
    h = (u+v)*radius/(1+u@v)
    angle = np.arccos(-u@v)
    t = np.linspace(0,angle,11)[:,None]
    return (q+h + (np.sin(angle-t)*(u*(u@h)-h) + np.sin(t)*(v*(v@h)-h))/np.sin(angle))


def perimeter(corners, radii):
    """Pair the radii and the straight runs for every section of the reveal."""
    arcs = [fillet(q,corners[i-1],corners[(i+1)%4],radii[i]) for i,q in enumerate(corners)]
    runs = zip(arcs,arcs[1:]+arcs[:1],(6,15,8,15))
    return np.vstack([np.vstack((a,np.linspace(a[-1],b[0],n+1)[1:-1])) for a,b,n in runs])


# Normalized depth from the keel to the deck, surveyed half-breadths in mm.
STATIONS = np.array([600, 700, 800, 960, 1160, 1370, 1600, 1780, 1884, 1975])
HEIGHTS = np.array([0.04, 0.065, 0.1, 0.15, 0.22, 0.29, 0.36, 0.43, 0.5, 0.6, 0.72, 0.83, 0.94, 1.08, 1.2])
BREADTH = np.array([
    [547.94, 549.96, 551.01, 551.87, 552.03, 552.06, 552.08, 552.19, 552.11, 551.17, 551.20, 555.06, 555.02, 551.00, 544.01],
    [469.70, 498.69, 520.44, 535.16, 543.34, 546.86, 550.74, 555.04, 558.79, 556.79, 557.37, 560.59, 558.98, 551.35, 541.98],
    [446.74, 481.63, 507.00, 523.71, 533.68, 538.51, 543.24, 548.10, 552.06, 553.22, 553.42, 553.88, 549.81, 542.88, 533.21],
    [435.95, 469.43, 492.01, 506.74, 516.73, 522.15, 527.62, 531.61, 534.64, 538.85, 540.85, 538.50, 532.26, 523.55, 514.23],
    [414.11, 447.29, 470.04, 484.97, 494.82, 500.20, 505.15, 508.01, 509.83, 514.34, 517.07, 513.16, 505.85, 495.81, 487.18],
    [388.92, 419.09, 444.85, 463.45, 471.59, 475.02, 478.64, 480.25, 480.95, 482.65, 482.73, 480.87, 476.31, 467.33, 458.99],
    [365.97, 401.25, 426.84, 441.40, 444.37, 445.46, 447.14, 447.80, 448.15, 451.12, 451.31, 448.70, 445.17, 439.84, 434.58],
    [375.20, 403.20, 419.30, 423.03, 423.46, 423.67, 424.12, 424.28, 424.45, 426.04, 428.80, 425.95, 423.49, 422.28, 421.05],
    [398.80, 408.34, 411.26, 411.79, 411.84, 411.84, 411.84, 411.85, 411.91, 411.84, 411.84, 411.84, 411.84, 411.84, 411.84],
    [401.51, 401.51, 401.51, 401.55, 401.51, 401.51, 401.51, 401.51, 401.46, 401.51, 401.51, 401.51, 401.51, 401.51, 401.51],
])


def basis(knots):
    """Natural cubic cardinal functions on the station or section axis."""
    h = np.diff(knots)
    system = np.eye(len(knots))
    i = np.arange(1,len(h))
    system[i,i-1],system[i,i],system[i,i+1] = h[:-1],2*(h[:-1]+h[1:]),h[1:]
    d = np.diff(np.eye(len(knots)),axis=0)/h[:,None]
    rhs = np.zeros_like(system)
    rhs[1:-1] = 6*np.diff(d,axis=0)
    second = np.linalg.solve(system,rhs)
    def value(q):
        j = np.searchsorted(knots,q).clip(1,len(h))-1
        v = ((q-knots[j])/h[j])[...,None]
        u = 1-v
        return (np.eye(len(knots))[j]*u + np.eye(len(knots))[j+1]*v
                + h[j,None]**2/6*((u**3-u)*second[j]+(v**3-v)*second[j+1]))
    return value


longitudinal = basis(STATIONS)
transverse = basis(HEIGHTS)


def keel(s):
    """Keep the main gear carry-through, floor and cone datum."""
    return np.interp(s, [554,624,693,762,831,899,966,1027,1080,1144,1220,1600,1781,1884,1975,2500],
                     [-499,-486,-474,-461,-449,-437,-425,-415,-406,-395,-384,-326,-301,-286,-273,-200])


def _wall(s,z):
    """Evaluate the same doubly curved former on the hatch and opposite skin."""
    s,z = np.broadcast_arrays(s,z)
    s = np.maximum(s,600.)
    low = keel(s)
    h = (z-low)/(504.-low)
    return ((longitudinal(s)@BREADTH)*transverse(h)).sum(-1)


# FS, bottom run from the extended tangent (mm), rise (mm), Lamé power.
# Lower tangencies measured together in 0446, 0453, 0449, 0451, 0469 and 0473.
ROLL = np.array([
    [65.33, 95.5, 55.6, 2.032],
    [68, 157.1, 88.7, 2.223],
    [74, 206.9, 115.4, 2.394],
    [86, 216.2, 113.3, 2.443],
    [97, 200.0, 125.2, 2.382],
    [106, 192.5, 133.6, 2.019],
    [115, 168.7, 137.1, 1.659],
    [126, 136.1, 134.6, 1.491],
    [142, 104.3, 143.4, 1.405],
    [160, 90.9, 144.5, 1.447],
    [178, 87.3, 140.0, 1.468],
    [190, 87.4, 133.2, 1.437],
    [205.812, 89.5, 124.9, 1.417],
    [228.69, 82.0, 115.3, 1.474],
])
roll_basis = basis(ROLL[:,0])


def roll(fs):
    """Interpolate the three section parameters through the full set of frames."""
    return np.moveaxis(roll_basis(np.clip(fs, ROLL[0,0], ROLL[-1,0])) @ ROLL[:,1:], -1, 0)


def inset(level, run, power):
    """Horizontal distance from the tangent, level zero at keel and one at web."""
    return run*(1-(1-np.clip(1-level,0.,1.)**power)**(1/power))


def flank(s,z):
    """Carry the side tangent through the lower hatch corners into the belly."""
    s,z = np.broadcast_arrays(s,z)
    run,rise,power = roll((s+1107.28)/25.4)
    tangent = keel(s)+rise
    width = _wall(s,z)
    if np.all(z>=tangent):
        return width
    slope = _wall(s,tangent+.5)-_wall(s,tangent-.5)
    d = tangent-z
    return np.where(d<=0, width, _wall(s,tangent)-slope*d-inset(1-d/rise,run,power))


def pan(row, hand):
    """Sample the common section up to the material join below the hatch."""
    s = -row[0,1]*1000
    low = row[0,2]*1000
    rise = .04*(504-keel(s)) + 23*np.clip((825-s)/225,0,1)**2
    t = np.linspace(0,1,7)**2
    row[5:,0] = hand*.001*flank(s,keel(s)+t*rise)
    row[5:,2] = .001*(low+t*(keel(s)+rise-low))
    row[:5,0] = row[5,0]*np.arange(5)/5
    row[:5,2] = low*.001


def form_pan(mesh, cone, floor, j, hand):
    """Join the pan to the cone and share the first two rings."""
    rows = mesh.points[j].reshape(-1,12,3)
    for row in rows[:len(floor)-1]:
        pan(row,hand)
    floor[:] = rows[:len(floor),-1]
    normals = mesh.normals[j].reshape(rows.shape)
    n = unit(np.cross(*np.gradient(rows,axis=(0,1))))
    normals[:len(floor)] = n[:len(floor)]*np.sign(np.sum(normals*n))
    rings = cone.points[0].reshape(-1,64,3)
    ids = (hand*np.arange(24))%64
    rings[0,ids[:12]] = rows[0]
    for ring in rings:
        s = -ring[0,1]*1000
        if s >= 1940:
            break
        if s > 1800:
            half = ring[ids[:12]]
            pan(half,hand)
            ring[ids[:12]] = half
        indices = ids[12:]
        _,y,z = ring[indices].T
        ring[indices,0] = hand*.001*flank(-1000*y,1000*z)
    n = unit(np.cross(np.gradient(rings,axis=0),np.roll(rings,-1,1)-np.roll(rings,1,1)))
    normals = cone.normals[0].reshape(rings.shape)
    outward = np.sign(np.sum(normals*n))
    normals[:2,ids] = n[:2,ids]*outward
    # The forming jig has very different pitches along the arc. Recompute
    # the normal on each finished generator, including the shared pan seam.
    valid = rings[:,0,1] > -4.14
    i = np.flatnonzero(valid)
    normals[i[:,None],ids[:16]] = n[i[:,None],ids[:16]]*outward
    mesh.normals[j].reshape(rows.shape)[0] = normals[0,ids[:12]]



def jambs(flank):
    """Seat both sides of the reveal on the same formed skin."""
    p = perimeter(SHUT,(48,50,62,68))
    # The aft jamb bows back slightly between the two frame corners.
    aft = np.clip((p[:,0]-1490)/80,0,1)
    p[:,0] += aft*(2.7*(1-(p[:,1]/270)**2)-.70)
    # Both leaves retain the measured running clearance. The bright
    # turned edge below takes up part of the visible shadow in 0466.
    half = 1.1
    t = unit(p-np.roll(p,1,axis=0))
    normal = unit(t+np.roll(t,-1,axis=0))[:,::-1]*[1,-1]
    def sheet(path):
        s,z = path.T
        return .001*np.column_stack((-flank(s,z),-s,z))
    cut = sheet(p-half*normal)
    edge = sheet(p+half*normal)
    throat = sheet(perimeter(CLEAR,(44,47,49,47)))+.021*X
    return cut,edge,throat


def hinges(leaf, fixed):
    """Return the two moving straps around the inboard flange of the jamb."""
    inward = unit(np.cross(Y, PIN_AXIS))
    forward = np.cross(PIN_AXIS, inward)
    # Millimetres in the plane of the swing. The curved strap goes
    # around the seal even at full travel and seats on the facing.
    path = np.array([(2,4), (12,19), (23,32), (35,39), (48,40), (60,36),
                     (68,28), (72,15), (72,1), (71,-18), (65,-36), (53,-51),
                     (39,-63), (23,-71), (13,-74), (8,-75)])
    for z in (.1295, -.1295):
        # The two inboard sweeps are concentric but the lower pin
        # stands further from the skin and needs a longer foot.
        shift = [-10,-10] if z < 0 else [8,15]
        reach = np.linspace(0.,1.,len(path))
        blend = np.clip((reach-.52)/.48, 0., 1.)
        strap = path + np.outer(blend*blend*(3.-2.*blend),shift)
        if z < 0:
            strap[:,0] += 12*np.sin(np.pi*reach)**2
        tangent = unit(np.gradient(strap,axis=0))
        p = PIN + z*PIN_AXIS
        fixed("Brushed", "HingePins").bar(p-.026*PIN_AXIS, p+.026*PIN_AXIS, .0019, 10)
        for i in (-1, 0, 1):
            host = leaf if i == 0 else fixed
            q = p + i*.017*PIN_AXIS
            length = .0107 if i == 0 else .0056
            host("DoorSeal", "Knuckles").bar(q-length*PIN_AXIS, q+length*PIN_AXIS, .0041, 12)
            web = host("Enamel", "HingeWeb")
            if i:
                # The skin tapers along the raked axis. Leave each foot
                # inside the outer paint while clearing the strap at 105 degrees.
                run = .03555 - .00075*i if z < 0 else .01618 - .00138*i
                web.box(q-(.0025+run/2)*inward, (run,.0024,.010), axes=(inward,forward,PIN_AXIS))
            else:
                sections = []
                for (x,y), (u,v) in zip(strap, tangent, strict=True):
                    mid = q + .001*(x*inward + y*forward)
                    side = u*forward - v*inward
                    sections.append([mid + .001*(d*side + h*PIN_AXIS)
                                     for d,h in ((-1,-10), (1,-10), (1,10), (-1,10))])
                web.loft(sections)


def install(assembly,flank,section):
    """Make the stationary surround, open well, moving skin and backed lock."""
    fixed = assembly.group("Airframe/Jambs","cabin_exterior")
    leaf = assembly.group("Airframe/Doors/Baggage","cabin_exterior")
    cut,edge,throat = jambs(flank)
    rebate = assembly.meshes["Airframe/DoorRebates"]
    grid(rebate,[cut,cut+.003*X],True,True)
    # Turn the front edge back under the reveal. The skin remains
    # flush at the outer cut and the return clears the post at 4°.
    run = np.clip((edge[:,1]+1.270)/.065, 0, 1)
    turned = edge+.003*X - np.outer(.0021*run*run*(3-2*run), Y)
    grid(rebate,[cut+.003*X,turned],True,True)
    grid(leaf("DoorSeal","DoorRebates"),[turned,edge],True,True)
    # Aft side only. Return the enamel into the opening short of the
    # moving skin. Keep the hinge side and the rubber seat unobstructed.
    aft = cut[:,1] < -1.595
    lip = cut[aft]
    roll = .39*lip+.61*edge[aft]
    grid(fixed("Enamel","JambLip"),
         [lip, .74*lip+.26*roll-.00009*X,
          roll+.00029*X, roll+.00108*X], True)
    bed = cut+.021*X
    grid(fixed("Enamel","LuggageReturn"),[cut+.003*X,bed,throat],True,True)
    # The export reads the throat at the far side of this rubber strip.
    lip = .46*bed+.54*throat
    # Relieve the bulb below the latch so the bolt can slide into its keeper.
    rise = np.where((lip[:,1]<-1.58)&(abs(lip[:,2]+.086)<.038),.0004,.0025)
    grid(fixed("DoorSeal"),[lip-rise[:,None]*X,throat],True,True)
    grid(fixed("BayPaint","BaggageBay"),[throat,throat+.019*X],True,True)
    panel = leaf("WhitePaint","CabinStripe")
    patch(panel,edge,(),(1,2),True,section,.026)
    s,z = -panel.points[-1][:,1]*1000,panel.points[-1][:,2]*1000
    panel.normals[-1] = unit(np.column_stack((-np.ones_like(s),
                                             flank(s+.5,z)-flank(s-.5,z),
                                             flank(s,z-.5)-flank(s,z+.5))))
    tangent = unit(np.roll(edge,-1,axis=0)[:,1:]-np.roll(edge,1,axis=0)[:,1:])
    # Relieve only the turned inner lip as it passes the forward
    # jamb. Keep the outer reveal, lock end and clear throat fixed.
    inset = .004 + .007*run*run*(3-2*run)
    yz = edge[:,1:]+inset[:,None]*tangent[:,::-1]*[-1,1]
    back = np.array([section(y,z)+.010*X for y,z in yz])
    liner = leaf("Enamel","InnerPanel")
    patch(liner,back,(),(1,2),False,lambda y,z:section(y,z)+.010*X,.042)
    grid(liner,[back,turned],True,True)
    hinges(leaf,fixed)
    return cut


def pull_detents(stage, hw, seat, normal):
    """Store the two observed release states without changing the door or bolt channels.

    In 0446 the cap is flush and the fork is tucked between the panels.
    In 0466 and 0467 it faces aft. The photographs constrain the endpoints
    only. The matrices are alternative poses, not an interpolation law.
    """
    from pxr import Gf, UsdGeom

    rear = unit(np.cross(Z, normal))
    up = np.cross(normal, rear)
    def at(depth, run, height=0.):
        return seat+.001*(depth*normal+run*rear+height*up)

    def pose(name, origin, target, degrees):
        mesh = UsdGeom.Mesh.Define(stage, "/C172/Airframe/Doors/Baggage/"+name)
        op = UsdGeom.Xformable(mesh).AddTransformOp(opSuffix="release")
        op.Set(Gf.Matrix4d(1.))
        rotation = Gf.Rotation(Gf.Vec3d(*up), degrees)
        matrix = Gf.Matrix4d(1.).SetRotate(rotation)
        matrix.SetTranslateOnly(Gf.Vec3d(*target)-rotation.TransformDir(Gf.Vec3d(*origin)))
        op.GetAttr().SetCustomDataByKey("pulled", matrix)

    grip = at(15.2,20.1,-1.8)
    pose("ThumbRest", at(1.30,0), grip, 78.)
    # Form both cheeks on the same curved centre line. Fold the channel
    # through 41.5 degrees to park it behind the small aft socket.
    root = at(-5.98,0)
    yoke = hw("Brushed","ReleaseFork")
    turn = np.deg2rad(41.5)
    arm = np.cos(turn)*normal+np.sin(turn)*rear
    leg = np.cos(turn)*rear-np.sin(turn)*normal
    def folded(d, r, h):
        return root+.001*(d*arm+r*leg+h*up)
    path = [(1.86,.08,0.), (3.1,.95,-.23), (6.1,3.4,-.68),
            (8.8,6.3,-1.1), (11.75,9.9,-1.52), (14.,14.5,-1.8)]
    for side in (-1,1):
        cheek = [folded(d,r,h+side*3.35) for d,r,h in path]
        yoke.sweep(cheek, .001, up, section=[[-.63,-1.85],[.63,-1.85],
                                           [.63,1.85],[-.63,1.85]])
    for d,r,h in (path[0],path[-1]):
        p = folded(d,r,h)
        yoke.bar(p-.00425*up,p+.00425*up,.00145,12)
    axis = np.deg2rad(78.)
    pull = np.cos(axis)*arm+np.sin(axis)*leg
    cap = folded(15.2,20.1,-1.8)
    yoke.bar(cap-.00565*pull, cap-.00093*pull, .00212, 16)
    pose("ReleaseFork",root,seat,-41.5)


def luggage_latch(hw, fixed, door, marks, stage):
    """0446 closed. In 0466 the aft release has been pulled out of its seat."""
    cylinder, n = door.seat(marks["bagLock"], -1)
    hw("Chrome").revolve(cylinder, n, [
        (-0.002, 0.0103), (0.001, 0.0103), (0.0015, 0.0097), (.005, .0093), (.006, .008),
        (.006, .0075), (.004, .0071), (.002, .0071)
    ], 32, True)
    hw("Oxide").bar(cylinder + 0.002 * n, cylinder + 0.0041 * n, 0.0072, 24)
    tangent = unit(np.cross(n, Z))
    hw("Chrome").box(cylinder + 0.0042 * n, (0.0006, 0.008, 0.0012),
                     axes=(n, tangent, np.cross(n, tangent)))
    # The large disc remains in the same place when the pull is out
    # in 0466. In 0446 the pull sits flush in the smaller aft socket.
    seat, n = door.seat(marks["bagCoin"], -1)
    hw("Oxide").bar(seat-.002*n, seat+.0011*n, .016, 32)
    hw("Brushed").revolve(seat, n, [
        (.0008,.0155), (.0016,.0155), (.002,.0148)
    ], 32)
    a, n = door.seat(marks["bagKey"], -1)
    hw("Oxide","BaggageRelease").revolve(a, n, [
        (-.0012,.0105), (.0012,.0105), (.0015,.0101),
        (.0015,.0094), (.0008,.0093), (.0008,.008)
    ], 32, True)
    hw("Brushed", "ThumbRest").revolve(a, n, [
        (.0004,.0091), (.0015,.0091), (.0018,.0086), (.0019,.008)
    ], 32)
    # Dark seat visible between the cheeks when the cap is withdrawn.
    hw("Oxide","BaggageRelease").bar(a+.00008*n, a+.00034*n, .0093, 32)
    pull_detents(stage, hw, a, n)
    a,b,c = [marks[f"bagPin{i}"] for i in range(1,4)]
    for uv in (a,b,c,b+c-a):
        stud(hw("Brass"),*door.seat(uv,-1),.0026)
    # The catch and its pocket lie on opposite sides of the closed reveal.
    p,_ = door.seat(marks["bagKey"],-1)
    slide = unit(.113*X-Y)
    axes = (unit(np.cross(Z,slide)),slide,-Z)
    tip = p+.0173*X+.055*slide
    hw("Brushed","LatchTongue").box(tip-.0275*slide,(.002,.055,.012),.0006,2,axes)
    # Keeper cheeks at the aft edge of the throat. The bolt withdraws
    # 12 mm along the slide before the leaf turns.
    keeper = fixed("Brushed","StrikePlate")
    for side in (-1,1):
        keeper.box(tip-.002*slide+.008*side*Z+.001*X,(.004,.008,.002),.0004,2,axes)
    keeper.box(tip-.002*slide+.0025*X,(.0015,.008,.016),.0004,2,axes)


def details(wall,edge,heads,lap):
    """Lap the moving frame into the shelf below the quarter light."""
    path = Path(__file__).resolve().parents[1] / "design/fixture_features.json"
    shoulder = json.loads(path.read_text())["quarter_lap"]["aft_z_mm"]
    # The line under the last heads before the baggage opening in
    # 0446 separates from their bases by another five millimetres.
    shoulder = [(y, z - np.interp(y, [837, 1012, 1185], [0, 3.8, 5.7]))
                for y, z in shoulder]
    for run in (
        shoulder,
        [(1518,338),(1571,375),(1624,402),(1664,424),(1694,449),(1718,460),(1728,463)],
        [(1694,449),(1680,411),(1669,375),(1651,307),(1640,271),(1633,265)],
        # The pressing itself outlines the top edge of the hatch.
        # Only the short return extends aft beyond its aft corner.
        [(1594,268),(1611,267),(1621,268),(1626,273),(1627,281),(1625,292)],
        [(1612.7,166),(1622,166),(1627,166.4),(1631,167.6),(1636,170),(1650,179),
         (1698,215),(1740,255),(1768,275),(1777,280),(1779,289),(1777,298),
         (1772,304),(1752,318),(1733,345),(1725,380),(1727,416),(1736,440),(1728,463)],
        [(1777,280),(1851,282),(1866,283)],
        [(1608,-97),(1696,-89),(1780,-81),(1859.416,-72)],
        # The edge of the doubler in 0446 turns down behind the
        # spring. Do not continue the line across the whole bay.
        [(611,-198),(632,-226),(652,-263),(685,-292),(728,-305),
         (788,-311),(806,-314),(815,-319),(817,-326)],
    ):
        lap(edge,heads,wall,-1,run,[-7.2] if run[0][0]==611 else [])


    # The first row follows the hatch. Two short drill lines climb
    # toward the pane in 0446 and turn around the flashing in 0467.
    for y,z in ((1223,289),(1269,287),(1307,286),(1350,285),(1393,285),
                (1436,284),(1475,282),(1519,282),(1558,281),(1595,281),
                (1621,294),(1256,310),(1289,319),(1316,334),(1341,349),
                (1477,346),(1511,323),(1542,300),(1726,463),(1728,436),
                (1716,404),(1715,373),(1725,341),(1753,293),(1773,288)):
        heads.head(*wall.seat(np.array([-.001*y,.001*z]),-1),.00245)


# The starboard skin carries no hatch. On the uninterrupted panel in
# 0453 the reflected band runs directly into the straight cone. Remove
# the port pressing's local crown at h=.72 and reverse curvature at .43.
# Fit a shallow quadratic vertically, with natural cubic waterlines.
_FAIR = basis(STATIONS[4:])
# Half breadth at h=.5, slope and curvature coefficient in mm.
_FORMERS = np.array([[510, 22, -76], [481, 12, -49], [448.6, 6, -31],
                     [424.25, 2, -10], [411.84, 0, 0], [401.51, 0, 0]])


def fairing_offset(s, z):
    """Starboard correction in mm. Fade into the rolled belly and window land."""
    def ease(t):
        u = np.clip(t, 0., 1.)
        return u*u*(3-2*u)

    low = keel(s)
    t = (z-low)/(504.-low) - .5
    a, b, c = (_FAIR(s) @ _FORMERS).T
    blend = ease((s-1210)/315) * ease((1940-s)/80)
    blend *= ease((t+.33)/.19) * ease((.48-t)/.19)
    # Keep the quarter light and rear glazing on the surveyed cutouts.
    # Use a broad fade under the sill, following its rising lower edge.
    blend *= ease((301+.30*(s-1200)-z)/135)
    return blend * (a + b*t + c*t*t - _wall(s, z))


def fair_starboard(assembly):
    """Carry the joined skin, lap strips and heads together before projecting paint."""
    for path, mesh in assembly.meshes.items():
        if not path.startswith("Airframe/"):
            continue
        for points, normals in zip(mesh.points, mesh.normals):
            x, y, h = points.T
            active = ((x > .37) & (x < .54) & (y < -1.21) & (y > -1.94)
                      & (h > -.24) & (h < .50))
            if not np.any(active):
                continue
            s, z = -1000*y[active], 1000*h[active]
            offset = fairing_offset(s, z)
            ds = fairing_offset(s+.5,z) - fairing_offset(s-.5,z)
            dz = fairing_offset(s,z+.5) - fairing_offset(s,z-.5)
            # Inverse transpose of the shear X' = X + f(-Y, Z).
            n = normals[active]
            n[:, 1] += ds*n[:, 0]
            n[:, 2] -= dz*n[:, 0]
            normals[active] = unit(n)
            x[active] += .001*offset


def fair_lower_corner(assembly):
    """Roll the lower port tangent up and in under the aft jamb in 0466."""
    def shift(y, z):
        def ease(u):
            t = np.clip(u, 0, 1)
            return t*t*(3-2*t)
        aft = .006*ease((-y-1.62)/.20)*ease((y+2.135)/.28)*ease((-z-.110)/.09)*ease((z+.340)/.10)
        forward = .004*ease((-y-1.25)/.119)*ease((y+1.55)/.091)*ease((-z-.16)/.078)*ease((z+.282+.065*(y+1.55))/.026)
        return aft + forward

    for path, mesh in assembly.meshes.items():
        if not path.startswith("Airframe/"):
            continue
        for points, normals in zip(mesh.points, mesh.normals):
            x, y, z = points.T
            idx = (x < -.29) & (x > -.54) & (shift(y, z) > 0)
            if not np.any(idx):
                continue
            a, b = y[idx], z[idx]
            dy = (shift(a+.0005, b)-shift(a-.0005, b))*1000
            dz = (shift(a, b+.0005)-shift(a, b-.0005))*1000
            n = normals[idx]
            k = (n[:, 0]+.52*n[:, 2]) / (1+.52*dz)
            n[:, 1] -= dy*k
            n[:, 2] -= dz*k
            normals[idx] = unit(n)
            x[idx] += shift(a, b)
            z[idx] += .52*shift(a, b)
