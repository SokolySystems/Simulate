"""Station-frame windscreen mouldings and movable visors, measured in IMG_0399–0405."""

import numpy as np

from canopy import section
from cabin_stations import HEADER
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
        part("HardRubber", "DriverSlots/Fasteners").bar(c - .6*radius*d, c + .6*radius*d, .105*radius, 5)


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
    front = bezier([(534.5, 408.7, 308.1), (494.9, 356.3, 457.1), (485.2, 322.7, 583.3),
                    (482.5, 308.9, 653.1)], 21)
    cheek = bezier([front[-1], (453, 292.6, 718.1), (403.7, 329.2, 805.8),
                    (410, 294, 814.1)], 15)
    nose = bezier([cheek[-1], (412, 275, 817), (414, 249, 817),
                   (428, 241, 817)], 9)
    rear = bezier([(505, 302, 294), (487, 260, 453), (481, 236, 578),
                   (470, 226, 616)], 21)
    elbow = bezier([rear[-1], (465, 217, 654), (464, 177, 657),
                    (472, 158, 665)], 15)
    top = bezier([elbow[-1], (466, 161, 694), (464, 209, 786),
                  (411, 225, 804)], 9)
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
    glass = rims["post"+hand] - .0065*side*X
    # Overlap the short straight flange at the start of the notch.
    glass = np.vstack((glass, glass[-1] + .004*Z))
    # Each flange follows the glass height, even where the last
    # return changes direction at the wing nose.
    z = glass[:,2]
    land = np.column_stack((np.interp(z,rear[:,2],rear[:,0])+.006*side,
                            np.interp(z,rear[:,2],rear[:,1])+.012,z))
    seam = glass - .005*side*X - .002*Y
    section(part("PostVinyl", "PostFlange"),
            np.stack((land, seam, seam-.018*Y, land-.018*Y), axis=1))
    section(part("GlazingRubber", "PostSeal"), np.stack(
        (glass, glass-.0038*side*X+.0025*Y, seam-.002*side*X, seam-.006*Y, glass-.004*Y), axis=1))
    screw(part, np.array([side*.42656, .22078, .77343]), -side*.91*X-.4*Y-.08*Z, .0031)
    # Fold the short tongue down over the end of the rail. Its aft
    # arris is the diagonal joint visible just behind the lower screw.
    tongue = bezier([(.157,.662),(.162,.667),(.169,.674),(.173,.683)],7)
    sections = []
    for y,z in tongue:
        u,v = rounded(.012,.026,.002,2).T
        sections.append(np.column_stack((side*(.471+u), y+.013+v, z-.23*v)))
    section(part("PostVinyl", "PostTongue"), sections)
    part("FrameGrey","PostJoint").sweep(np.column_stack((
        np.full(len(tongue),side*.465),tongue[:,0],tongue[:,1]+.003)),.00045,X,6)
    if side < 0:
        screw(part, np.array([-.4606, .17245, .6615]), .83*X-.29*Y-.47*Z, .00265)
    else:
        screw(part, np.array([.4569,.1694,.67675]), -X-.29*Y-.26*Z, .00265)
    root(part, rims, side, hand)


def root(part, rims, side, hand):
    """Close the wing notch into the underside of the head trim above the air pod."""
    bead = rims["notchInside"+hand]
    # Fold a web round the curve. The return is inboard of the bead,
    # never across the lower transparent bend of the windscreen.
    inward = unit(bead - rims["notchOutside"+hand])
    # Allow for the radius of the compressed cord, including the rolled
    # top where the contact normal changes from lateral to vertical.
    edge = bead + .0076*inward - .001*side*X
    # Two independent folded cheeks. Both edges of the curved return
    # use the same subdivision as the outer bead, including the bend.
    bend = np.array([side*.443, HEADER[1]-.029, HEADER[2]-.005])
    base = np.array([side*.466, .198, .681])
    contour = np.vstack((edge, bend, base))
    draw = contour.copy()
    draw[:-2,0] = side*(.465 + .070*np.tanh((edge[:,1]-.212)/.103))
    draw[-2:,0] = side*np.array([.420,.459])
    section(part("PostVinyl", "PostCrown"), (draw,contour))
    part("GlazingRubber", "RootSeal").sweep(edge, .0038, X, 8)
    pod(part, side, edge)


def pod(part, side, edge):
    """Turn the nozzle and its stepped seat on an oblique, flanged oval plinth."""
    end = np.array((.4338,.34185,.7412) if side > 0 else (-.4406,.3387,.7425))
    # The upper rim must pass beneath the return at the wing nose.
    roof = np.interp(end[1]+.035,edge[14:,1][::-1],edge[14:,2][::-1])
    drop = min(0.,roof - (.816 if side > 0 else .809))
    end += drop*Z
    n = unit(-.47*side*X - Y - .56*Z)
    u = unit(np.cross(n, Z))
    v = np.cross(n, u)
    t = np.linspace(0., 2*np.pi, 40, endpoint=False)
    centre = end - .037*n
    flange = centre + (.020 if side > 0 else -.021)*side*u - .005*v
    # The cup is eccentric to its flange. The starboard plinth
    # extends well below the swivel in both front-seat photographs.
    if side > 0:
        flange += .015*X - .011*Y - .023*Z
    else:
        flange += .006*X - .003*Y + .008*Z
    width = .077 if side > 0 else .041
    # The upper fixing on the starboard mounting flange stands back
    # from the socket face. Its depth uses both 0399 and 0403.
    ellipse = np.outer(np.cos(t), width*u) + np.outer(np.sin(t), (.067 if side > 0 else .045)*v)
    if side > 0:
        fixing = np.array([.5094,.3752,.8168])+drop*Z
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
    """Straight channel with a matte folded return ending at the live top of the pane."""
    edge = rims["headerInside"]
    lip = HEADER + np.outer(edge[:,0], X)
    # Bridge the full gap to the inboard face of the glass. A short
    # felt land terminates the trim at the windscreen retainer.
    land = edge - .010*Y - .006*Z
    section(part("PaintedIvory", "HeaderReturn"), np.stack(
        (lip, land, edge-.0005*Z, lip+.003*Z), axis=1))
    section(part("GlazingRubber", "HeaderFelt"), np.stack(
        (land-.001*Y, edge-.006*Z, edge-.0001*Z, land+.002*Z), axis=1))
    profile = HEADER[1:] + np.array([(-35,8), (-35,2), (-34,.5), (-25,-1),
                                    (-2,-1), (0,0), (0,7), (-4,10), (-32,10)])*.001
    for a,b in ((-.432,-.2673), (-.2669,.2669), (.2673,.432)):
        section(part("PaintedIvory", "HeaderStrip"),
                [np.column_stack((np.full(len(profile), x), profile)) for x in (a,b)])
    for side in (-1,1):
        part("WindowTaupe", "StripJoint").box((side*.2671,HEADER[1]-.020,HEADER[2]+.003),(.0005,.027,.007))
        screw(part, np.array([side*.415, HEADER[1]-.020, HEADER[2]-.001]), -Z, .0023)


def bracket(part, side):
    """A slotted tongue with a real circular through opening under the folded channel."""
    m = part("AnodizedBlack", "VisorTrack")
    u,v = rounded(.017, .012, .0017, 3).T
    # The root of the black track sits lower on the folded strip than
    # its free tip. Both straight edges share one pitch.
    section(m, [side*x*X + (HEADER+.0078*Y-.0057*Z) + np.outer(u,Y)+np.outer(v,Z)
                - .007*(x-.153)*(Y+1.45*Z) for x in (.153,.161,.4035)])
    c = side*.375*X+HEADER+.022*Y-.0057*Z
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
    # Survey settings of the ball joints. Origins in station millimetres,
    # followed by the two rod angles and the rotation of the acrylic.
    if side < 0:
        spec = (368.2,313.5,782.65,-98.55,-1.3,106.75) if deployed is True else (
            367.9,339.0,788.8,-2.52,.73,17.37)
    elif deployed == "folded":
        spec = (351.51,323.82,782.89,-.15,-4.99,138.56)
    elif deployed == "door":
        spec = (367.27,333.04,787.64,1.44,-3.63,33.97)
    elif deployed:
        spec = (366.44,327.42,788.35,-1.67,-2.95,35.26)
    else:
        spec = (367.27,333.04,787.64,1.44,-3.63,18.)
    x,y,z = spec[:3]
    yaw,dip,tilt = np.radians(spec[3:])
    p = heel + .001*np.array([side*(x-375),y-318,z-802.3])
    u = np.cos(dip)*(-side*np.cos(yaw)*X+np.sin(yaw)*Y)+np.sin(dip)*Z
    v = np.sin(yaw)*side*X+np.cos(yaw)*Y
    w = np.cross(u,v)
    down = np.cos(tilt)*v + side*np.sin(tilt)*w
    hinge = part("BlackGloss", "VisorHinges")
    hinge.bar(heel, p, .007, 16)
    hinge.bar(heel+.002*Z,heel-.006*Z,.010,20)
    hinge.box(p,(.032,.023,.024),.004,3,(u,v,w),.002)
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
    part("Ivory", "VisorPad").box(p+.27569*u, (.024,.019,.011),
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
