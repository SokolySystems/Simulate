"""Station-frame windscreen mouldings and movable visors, measured in IMG_0399–0405."""

import numpy as np

from canopy import section
from skin_screen import profile as screen_height
from surfaces import X, Y, Z, rounded, unit


def screw(part, point, normal, radius=.0036):
    """Pale countersunk ferrule, turned head and two crossed driver recesses."""
    p = np.asarray(point)
    n = unit(normal)
    part("Ivory", "Washer").revolve(p, n, [
        (-.002, 1.48*radius), (.0004, 1.47*radius), (.001, 1.25*radius),
        (.0008, radius), (-.002, .9*radius)], 16, True)
    part("Fasteners").revolve(p, n, [
        (-.001, radius), (.00055, radius), (.001, .82*radius), (.0013, .42*radius)], 16)
    u = unit(np.cross(n, Z if abs(n[2]) < .85 else X))
    v = np.cross(n, u)
    for d in (u + .35*v, v - .35*u):
        c = p + .00132*n
        part("HardRubber", "DriverSlots").bar(c - .6*radius*d, c + .6*radius*d, .105*radius, 5)


def bezier(controls, count):
    """Sample a spatial Bezier boundary including both tangent ends."""
    t = np.linspace(0, 1, count)[:, None, None]
    q = np.asarray(controls)[None, :, :]
    while q.shape[1] > 1:
        q = (1-t)*q[:, :-1] + t*q[:, 1:]
    return q[:, 0]


def cover_edges(side):
    """Two circularly rolled edges of the A trim. Coordinates in mm on the forming tool."""
    # Glass-side silhouette and the door-side tangent. Independent curves
    # let the cover widen towards the apex while the jamb rolls underneath.
    front = bezier([(496.1, 385.2, 250.6), (450.5, 309.9, 470.3), (512.6, 328.9, 561),
                    (475.3, 307.4, 620.3)], 21)
    cheek = bezier([front[-1], (434.4, 289, 678.1), (404.5, 327.6, 751.8),
                    (403.9, 285.6, 754.8)], 15)
    nose = bezier([cheek[-1], (403.7, 268.2, 757.3), (414.9, 245, 760.1),
                   (429.8, 237.9, 763)], 9)
    rear = bezier([(496, 307, 251), (483, 265, 397), (474, 211, 528),
                   (469, 209, 566)], 21)
    elbow = bezier([rear[-1], (464, 207, 604), (464, 186, 612),
                    (462, 169, 621)], 15)
    top = bezier([elbow[-1], (459, 173, 645), (448, 213, 728),
                  (437.3, 238.7, 761.8)], 9)
    scale = .001*np.array([side, 1, 1])
    return (np.vstack((front, cheek[1:], nose[1:]))*scale,
            np.vstack((rear, elbow[1:], top[1:]))*scale)


def post(part, rims, side, hand):
    """Crowned vinyl face with a rolled perimeter and a separate glass return."""
    front, rear = cover_edges(side)
    chord = front - rear
    along = unit(np.gradient((front + rear)*.5, axis=0))
    normal = side*unit(np.cross(along, chord))
    radius = np.minimum(.008, np.linalg.norm(chord, axis=1)*.22)[:, None]
    width = unit(chord)
    a = rear + radius*width
    b = front - radius*width
    mid = [a*(1-t) + b*t + radius*(1 + 1.7*t*(1-t))*normal
           for t in np.linspace(0, 1, 7)]
    def roll(c, sign):
        return [c + radius*(sign*np.cos(t)*width + np.sin(t)*normal)
                for t in np.linspace(-np.pi/2, np.pi/2, 7)[:-1]]
    section(part("PostVinyl", "PostCover"), np.stack(
        roll(a, -1) + mid + roll(b, 1)[::-1], axis=1))
    # Terminate the return on the live post, including the two notch
    # points above the crown. Project on the forming curve by height.
    glass = rims["post"+hand]
    heel = rear - radius*normal
    land = np.column_stack([np.interp(glass[:, 2], rear[:, 2], q) for q in heel.T])
    seam = glass - .005*side*X - .002*Y
    bridge = front - radius*normal
    ledge = np.column_stack([np.interp(glass[:, 2], front[:, 2], q) for q in bridge.T])
    section(part("PostVinyl", "PostFlange"),
            np.stack((land, ledge, seam, seam-.018*Y, land+.018*side*X), axis=1))
    section(part("GlazingRubber", "PostSeal"), np.stack(
        (glass, glass-.003*side*X+.001*Y, seam-.002*side*X, seam-.006*Y, glass-.004*Y), axis=1))
    screw(part, np.array([side*.42325, .2202, .72445]), -side*.79*X-.6*Y+.12*Z, .0031)
    screw(part, np.array([side*.4657, .1735, .61985]), -side*X-.3*Y, .0034)
    root(part, rims, side, hand)


def root(part, rims, side, hand):
    """Close the wing notch into the underside of the head trim above the air pod."""
    bead = rims["bead"+hand]
    # Fold a web round the curve. The return is inboard of the bead,
    # never across the lower transparent bend of the windscreen.
    edge = bead - side*.005*X
    # Two independent folded cheeks. Both edges of the curved return
    # use the same subdivision as the outer bead, including the bend.
    bend = np.array([side*.443, .236, .758])
    base = np.array([side*.466, .198, .631])
    contour = np.vstack((edge, bend, base))
    draw = contour.copy()
    draw[:-2,0] = side*(.465 + .070*np.tanh((edge[:,1]-.212)/.103))
    draw[-2:,0] = side*np.array([.420,.459])
    section(part("PostVinyl", "PostCrown"), (draw,contour))
    part("GlazingRubber", "RootSeal").sweep(edge, .0038, X, 8)
    pod(part, side)


def pod(part, side):
    """Turn the nozzle and its stepped seat on an oblique, flanged oval plinth."""
    end = np.array([side*.4395, .3438, .6879])
    n = unit(-.47*side*X - Y - .56*Z)
    u = unit(np.cross(n, Z))
    v = np.cross(n, u)
    t = np.linspace(0., 2*np.pi, 40, endpoint=False)
    centre = end - .037*n
    flange = centre + (.020 if side > 0 else -.021)*side*u - .005*v
    width = .074 if side > 0 else .045
    # The upper fixing on the starboard mounting flange stands back
    # from the socket face. Its depth uses both 0399 and 0403.
    ellipse = np.outer(np.cos(t), width*u) + np.outer(np.sin(t), .057*v)
    if side > 0:
        fixing = np.array([.4955,.3726,.7576])
        tangent = unit(fixing-flange-n*((fixing-flange)@n))
        radius = (fixing-flange)@tangent
        depth = (fixing-flange)@n
        ellipse += np.outer(depth*np.maximum(0.,ellipse@tangent/radius)**2,n)
    else:
        fixing = centre+.006*u-.044*v+.001*n
    circle = np.outer(np.cos(t), u) + np.outer(np.sin(t), v)
    section(part("PostVinyl", "VentFlanges"), [
        flange - .019*n + .94*ellipse, flange - .006*n + ellipse,
        flange - .003*n + ellipse, flange + .963*ellipse,
        centre+.036*circle+.010*n, centre+.035*circle+.013*n])
    screw(part, fixing, n, .0026)
    part("AnodizedBlack", "PodRing").revolve(centre+.011*n, n, [
        (0., .030), (.007, .030), (.010, .027), (.010, .024), (0., .022)], 32, True)
    part("BlackGloss", "PodKnob").revolve(centre, n, [
        (.002, .022), (.016, .024), (.023, .023), (.026, .020), (.026, .017),
        (.033, .017), (.037, .014), (.037, .011), (.016, .010)], 32, True)
    part("HardRubber", "PodBore").bar(centre, end-.009*n, .014, 24)


def header(part, rims):
    """Fold the visible straight visor strip onto the glass and over its printed bond."""
    edge = rims["header"]
    adj = rims["headerTangent"]
    # The third glass course terminates the black frit. Its lateral
    # station is the third vertex from the end of each root bead.
    # The two published proportions between successive upper courses
    # are .22 and .24 in skin_screen.wrap. Fit the shoulder camber of
    # the deeper course to the two bead ends and the tangent crown.
    port, starboard = (rims["bead"+hand][-3] for hand in ("Left","Right"))
    centre = len(edge)//2
    mid = adj[centre] + (adj[centre]-edge[centre])*(.22/.24)
    mid[2] = screen_height(mid[1]) + .54*(edge[centre,2]-screen_height(edge[centre,1]))
    side = np.where((edge[:,0]<0)[:,None],port,starboard)
    end = np.where((edge[:,0]<0)[:,None],adj[0],adj[-1])
    # Recover the transverse forming parameter from the live tangent.
    span = end[:,1]-adj[centre,1]
    weight = np.divide(adj[:,1]-adj[centre,1],span,
                       out=np.abs(edge[:,0]/end[:,0]),where=np.abs(span)>1e-7)
    tip = mid + weight[:,None]*(side-mid)
    tip[:,0] = edge[:,0]
    tip[:,2] += .070*.46*weight*(1-weight)
    # The opaque print occupies 1.65 mm on the cabin side. Turn a
    # thin hem at the glass instead of extending past the bond.
    lip = tip - .0021*Z
    part("DoorTrim", "BondLining").brow(np.stack(
        (edge-.005*Z, adj-.005*Z, lip-.0008*Z, lip, adj-.0022*Z, edge-.0022*Z), axis=1))
    def line(y, z):
        return np.column_stack((edge[:, 0], np.full(len(edge), y), np.full(len(edge), z)))
    section(part("DoorTrim", "HeaderReturn"), np.stack((
        line(.253, .758), line(.265, .757), edge-.006*Z, edge-.002*Z,
        line(.248, .771)), axis=1))
    profile = np.array([(227, 764), (227, 758), (228, 756.5), (237, 755),
                        (260, 755), (262, 756), (262, 763), (258, 766), (230, 766)])*.001
    for a,b in ((-.432,-.2666), (-.2662,.2662), (.2666,.432)):
        section(part("DoorTrim", "HeaderStrip"),
                [np.column_stack((np.full(len(profile), x), profile)) for x in (a,b)])
    for side in (-1,1):
        part("WindowTaupe", "StripJoint").box((side*.2664,.241,.759),(.0005,.027,.007))
        screw(part, np.array([side*.415, .241, .755]), -Z, .0023)


def bracket(part, side):
    """A slotted tongue with a real circular through opening under the folded channel."""
    m = part("AnodizedBlack", "VisorTrack")
    u,v = rounded(.017, .012, .0017, 3).T
    # The root of the black track sits lower on the folded strip than
    # its free tip. Both straight edges share one pitch.
    section(m, [side*x*X + (.2688*Y+.7503*Z) + np.outer(u,Y)+np.outer(v,Z)
                - .007*(x-.1554)*(Y+1.45*Z) for x in (.1554,.1622,.3985)])
    c = side*.371*X+.2857*Y+.7498*Z
    theta = np.arange(32)*np.pi/16
    d = np.column_stack((np.cos(theta), np.sin(theta)))
    r = np.minimum(np.where(d[:,1]>0, .037, .022)/np.maximum(abs(d[:,1]),1e-8),
                   .027/np.maximum(abs(d[:,0])+.36*d[:,1], .01))
    xy = np.column_stack((d,np.zeros(len(d))))
    rim = xy*r[:,None]
    bore = xy*.010
    m.loft([c+rim-.004*Z,c+rim,c+bore,c+bore-.004*Z],closed=True)
    return c+.031*Y-.004*Z


def blade(part, acrylic, side, deployed):
    """Separate knuckle, grooved slider and clipped acrylic sheet about the same two axes."""
    heel = bracket(part, side)
    if side < 0:
        spec = (372.03,306,722.71,-97.08,-.66,106.91) if deployed is True else (
            364.79,336.78,731.93,-1.53,1.95,20.82)
    elif deployed == 'folded':
        spec = (357.35,325.38,730.57,-1.31,-4.96,140.33)
    elif deployed:
        spec = (364.65,329.25,732.62,-2.42,-3.31,36.69)
    else:
        spec = (366.47,332.14,733.08,.55,-3.67,18.)
    x,y,z = spec[:3]
    yaw,dip,tilt = np.radians(spec[3:])
    p = .001*np.array([side*x,y,z])
    u = np.cos(dip)*(-side*np.cos(yaw)*X+np.sin(yaw)*Y)+np.sin(dip)*Z
    v = np.sin(yaw)*side*X+np.cos(yaw)*Y
    w = np.cross(u,v)
    down = np.cos(tilt)*v + side*np.sin(tilt)*w
    hinge = part("BlackGloss", "VisorHinges")
    hinge.bar(heel, p, .007, 16)
    hinge.bar(heel+.002*Z,heel-.006*Z,.010,20)
    hinge.box(p,(.032,.022,.021),.004,3,(u,v,w),.002)
    part("Chrome", "PivotPin").bar(p-.011*v,p-.012*v,.0026,16)
    rail = part("VisorRail")
    rail.box(p+.141*u, (.254,.015,.016),.003,3,(u,v,w),.0015)
    rail.box(p+.143*u+.006*v, (.236,.009,.020),.003,2,(u,v,w),.001)
    groove = p+.137*u-.00755*v
    hinge.box(groove,(.165,.0008,.0038),.0018,3,(u,v,w))
    for j in (-1,1):
        rail.bar(groove-.082*u+j*.002*w,groove+.082*u+j*.002*w,.00065,6)
    if side > 0:
        b = p+.060*u
        part("Chrome", "Stud").bar(b,b-.018*v,.0015,10)
        part("Red", "VisorKnob").bar(b-.014*v,b-.021*v,.005,16)
    # Felt pad wraps the free end. It stands clear of the acrylic notch.
    part("Pile", "VisorPad").box(p+.27569*u, (.021,.019,.008),
                                   .003, 2, (u,v,w), .001)
    # Roll each corner of the mitred sheet with a quadratic fillet.
    cut = np.array([[-22.76,15],[39,15],[39,3],[280.66,3],[280.66,223.22],
                    [67.99,223.22],[-22.76,154.81]],float)
    arc = []
    for j,pt in enumerate(cut):
        r = (11,2,2,8,9,6,8)[j]
        arc.extend(bezier([pt+r*unit(cut[j-1]-pt),pt,
                           pt+r*unit(cut[(j+1)%len(cut)]-pt)],5))
    a,b = .001*np.asarray(arc).T
    contour = p+np.outer(a,u)+np.outer(b,down)
    acrylic.cap(contour[::side])


def build(assembly, rims, deployed):
    """Install after the floor, side walls and lower nozzles are in station space."""
    part = assembly.group("Cabin/WindowReveals/Windscreen")
    header(part, rims)
    visor = assembly.group("Cabin/Lining")
    panes = assembly.group("Cabin/Lining", "cabin_glass")("VisorTint", "SunVisors")
    for side, hand in ((-1,"Left"),(1,"Right")):
        post(part, rims, side, hand)
        blade(visor, panes, side, deployed)
