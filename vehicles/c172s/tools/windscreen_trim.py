"""Station-frame windscreen mouldings and movable visors, measured in IMG_0399–0405."""

import numpy as np

from canopy import section
from cabin_stations import HEADER, to_model, to_survey
from surfaces import X, Y, Z, rounded, unit


def screw(part, point, normal, radius=.0036):
    """Pale countersunk ferrule, turned head and two crossed driver recesses."""
    p = np.asarray(point)
    n = unit(normal)
    part("Ivory", "Washer").revolve(p, n, [
        (-.002, 1.48*radius), (.0004, 1.47*radius), (.001, 1.25*radius),
        (.0008, radius), (-.002, .9*radius)], 12, True)
    part("Fasteners").revolve(p, n, [
        (-.001, radius), (.00055, radius), (.001, .82*radius), (.0013, .42*radius)], 12)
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
    # The port cheek is fuller on the cabin side at the height of the
    # lowered visor. The right-hand cover is narrower against the hinge
    # stile. Use independent tangents but a common land at the header.
    if side < 0:
        front = bezier([(511,404,299), (482,385,457), (485,322,583), (483,306,653)],21)
        rear = bezier([(505,302,294), (488,249,453), (473,250,578), (468,229,616)],21)
        # Taper the two cheeks onto the revised glazing rake. Leave the
        # screw land, door hinge foot and the top elbow at their datums.
        front[:,0] += 3.7*np.sin(np.linspace(0,np.pi,len(front)))**.8
        rear[:,0] -= 3.1*np.sin(np.linspace(0,np.pi,len(rear)))**.8
        # The port screw sits directly on the moulded return. Carry
        # the elbow through its foot, then turn up onto the rail.
        heel = bezier([rear[-1], (465,216,643), (466,184,648), (469,166,653)],12)
        bend = bezier([heel[-1], (470,162,654), (467,168,659), (467,170,667)],4)
        elbow = np.vstack((heel,bend[1:]))
        top = bezier([elbow[-1], (465,172,678), (457,207,782), (422,235,805)],9)
    else:
        front = bezier([(534.5,409,308), (496,352,457), (486,322,583), (482,311,653)],21)
        rear = bezier([(505,302,294), (485,297,453), (478,260,578), (468,248,616)],21)
        elbow = bezier([rear[-1], (464,233,651), (463,201,658), (469,174,667)],15)
        top = bezier([elbow[-1], (465,176,698), (457,213,779), (411,225,804)],9)
    cheek = bezier([front[-1], (453,292.6,718.1), (403.7,329.2,805.8),
                    (410,294,814.1)],15)
    nose = bezier([cheek[-1], (412,275,817), (414,249,817),
                   (428,241,817) if side > 0 else (426,243,811)],9)
    scale = .001*np.array([side, 1, 1])
    return (np.vstack((front, cheek[1:], nose[1:]))*scale,
            np.vstack((rear, elbow[1:], top[1:]))*scale)


def post(part, rims, side, hand):
    """Crowned vinyl face with a rolled perimeter and a separate glass return."""
    front, rear = cover_edges(side)
    if side > 0:
        # The lower end of the starboard moulding turns inboard
        # over the ledge. At its toe the visible face must be inside
        # the kick panel, which lies at x = 502 to 504 mm in 0403.
        front = np.vstack((bezier([(.508,.398,.300), (.506,.410,.330),
                                    (.541,.385,.342), front[4]], 9)[:-1], front[4:]))
        rear = np.vstack((bezier([(.486,.290,.285), (.487,.290,.306),
                                   (.502,.304,.330), rear[4]], 9)[:-1], rear[4:]))
    if side < 0:
        # Overlap the straight inboard welt. The lower end lands on
        # the shoulder of the kick return at the fixed sill joint.
        z = rear[:, 2]
        hem = np.clip((.606-z)/.076,0.,1.)
        rear[:, 1] += hem*(.310-.232*(z-.294)-rear[:, 1])
        rear[:, 0] += hem*(-.487-rear[:, 0])
    chord = front - rear
    along = unit(np.gradient((front + rear)*.5, axis=0))
    normal = side*unit(np.cross(along, chord))
    radius = np.minimum(.008, np.linalg.norm(chord, axis=1)*.22)[:, None]
    width = unit(chord)
    a = rear + radius*width
    b = front - radius*width
    mid = [a*(1-t) + b*t + radius*(1 + 1.7*t*(1-t))*normal
           for t in np.linspace(0, 1, 4)]
    def roll(c, sign):
        return [c + radius*(sign*np.cos(t)*width + np.sin(t)*normal)
                for t in np.linspace(-np.pi/2, np.pi/2, 7)[:-1]]
    section(part("PostVinyl", "PostCover"), np.stack(
        roll(a, -1) + mid + roll(b, 1)[::-1], axis=1))
    # Terminate the return on the live post, including the two notch
    # points above the crown. Project on the forming curve by height.
    glass = rims["post"+hand] - .008*side*X
    # Overlap the short straight flange at the start of the notch.
    glass = np.vstack((glass, glass[-1] + .004*Z))
    # Each flange follows the glass height, even where the last
    # return changes direction at the wing nose.
    rear = to_model(rear)
    z = glass[:,2]
    land = np.column_stack((np.interp(z,rear[:,2],rear[:,0])+.006*side,
                            np.interp(z,rear[:,2],rear[:,1])+.012,z))
    seam = glass - .005*side*X - .002*Y
    # Fade the back of the flange into the pressed heel. If the
    # return is left full depth it crosses the welt on the bend.
    lap = (.018-.012*np.exp(-((z-.631)/.049)**2))[:,None]*Y
    if side < 0:
        land += np.outer(np.exp(-((z-.607)/.052)**2), -.004*X+.020*Y)
    section(part("PostVinyl", "PostFlange"),
            np.stack((land, seam, seam-lap, land-lap), axis=1))
    section(part("GlazingRubber", "PostSeal"), np.stack(
        (glass, glass-.0038*side*X+.0025*Y, seam-.002*side*X, seam-.006*Y, glass-.004*Y), axis=1))
    fixing = np.array([side*.42656, .22078, .77343])
    axis = unit(-side*.91*X-.4*Y-.08*Z)
    screw(part, fixing + (.0015 if side < 0 else 0.)*axis, axis, .0031)
    # Fold the short tongue down over the end of the rail. Its aft
    # arris is the diagonal joint visible just behind the lower screw.
    if side < 0:
        axis = unit(.936*X-.11*Y-.332*Z)
        contact = np.array([-.4588,.17076,.66047]) + .00049*axis
    else:
        contact = np.array([.4569,.1694,.67675])
        axis = unit(-X-.29*Y-.26*Z)
        joint = []
        sections = []
        for rise, width in [(-.010,.006),(-.001,.008),(.007,.006)]:
            origin = contact + rise*(Z+.64*Y) + .004*Y - .002*axis
            u,v = rounded(.011,2*width,.003,3).T
            sections.append(origin + np.outer(u+.005,-axis) + np.outer(v,Y-.16*Z))
            joint.append(origin-width*(Y-.16*Z)+.003*axis)
        part("FrameGrey","PostJoint").sweep(joint,.00029,X,6)
        section(part("PostVinyl", "PostTongue"), sections)
        contact -= .0015*axis
    screw(part, contact+.0002*axis, axis, .00235)
    root(part, rims, side, hand)


def root_edge(rims, side, hand):
    """Land the cord inside both the metal cap and the rolled transparent bend."""
    bead = rims["notchInside"+hand]
    inward = unit(bead - rims["notchOutside"+hand])
    # The cap is nearly vertical even where the glass turns horizontal.
    # Draw the crown inboard independently of the glass face normal.
    # The undercut at the lower lip hides the root bedding at grazing
    # angles from the front seats. Stop the undercut before the nose.
    lower = np.clip((.714-bead[:,2])/.047,0.,1.)
    return bead + .009*inward - .014*side*X + np.outer(lower, .014*side*X - .002*Z)


def root(part, rims, side, hand):
    """Close the notch with a thin rolled web over the outboard side of the pod."""
    edge = root_edge(rims, side, hand)
    # The narrow side return is behind the A cover from either pilot.
    # Fair the inboard edge into the shoulder, clear of the vent flange.
    bend = np.array([side*.425, HEADER[1]-.023, HEADER[2]-.004])
    base = np.array([side*.470, .205, .677])
    contour = np.vstack((edge, to_model([bend, base])))
    draw = contour.copy()
    draw[:-2,0] = side*(.481 + .038*np.tanh((edge[:,1]-.228)/.090))
    draw[-2:,0] = side*np.array([.419,.463])
    # Roll the underside up into the notch without losing contact
    # along the outside of the glazing return.
    draw[:-2,2] += .0036*np.clip((edge[:,1]-.349)/.075, 0., 1.)
    section(part("PostVinyl", "PostCrown"), (draw,contour))
    # The backing cord fills the tight bend under the crown.
    part("GlazingRubber", "RootSeal").sweep(edge, .0034 + .0022*np.clip((edge[:,2]-.720)/.04, 0., 1.), X, 10)
    pod(part, side, edge)


def pod(part, side, edge):
    """Turn the nozzle and its stepped seat on an oblique, flanged oval plinth."""
    end = np.array((.4359,.344,.7435) if side > 0 else (-.4411,.3382,.7428))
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
        flange += .015*X - .005*Y - .023*Z
    else:
        flange += .006*X - .003*Y + .008*Z
    width = .073 if side > 0 else .037
    # The upper fixing on the starboard mounting flange stands back
    # from the socket face. Its depth uses both 0399 and 0403.
    ellipse = np.outer(np.cos(t), width*u) + np.outer(np.sin(t), (.067 if side > 0 else .045)*v)
    if side > 0:
        # Draw in the inside cheek where the parked visor passes the
        # plinth. Preserve the tangent at the screw and the socket rim.
        cheek = np.maximum(np.cos(t), 0.)**2
        ellipse += np.outer(cheek, .027*X + .008*Y + .003*Z)
        # The lower return meets the wing cap along its underside.
        # Haul in the apron under the outlet without raising the screw.
        under = np.maximum(np.sin(t), 0.)**2
        ellipse += np.outer(under, .006*X - .011*Y + .019*Z)
        ellipse += np.outer(.016*under*cheek, Z)
        fixing = np.array([.5094,.3752,.8168])+drop*Z
        tangent = unit(fixing-flange-n*((fixing-flange)@n))
        radius = (fixing-flange)@tangent
        depth = (fixing-flange)@n
        ellipse += np.outer(depth*np.maximum(0.,ellipse@tangent/radius)**2,n)
    else:
        fixing = centre+.006*u-.044*v+.001*n
    circle = np.outer(np.cos(t), u) + np.outer(np.sin(t), v)
    section(part("PostVinyl", "VentFlanges"), [
        # Rolled outer lip and a recessed inner face (0399 and 0405).
        flange - .019*n + .94*ellipse, flange - .003*n + ellipse,
        flange + .001*n + .983*ellipse, flange - .0008*n + .930*ellipse,
        centre+.032*circle+.010*n, centre+.031*circle+.012*n])
    screw(part, fixing, n, .0026)
    part("VentCollar", "PodRing").revolve(centre+.011*n, n, [
        (0., .030), (.007, .030), (.010, .027), (.010, .024), (0., .022)], 32, True)
    part("VentBakelite", "PodKnob").revolve(centre, n, [
        (.002, .022), (.016, .024), (.023, .023), (.026, .020), (.026, .017),
        (.033, .017), (.037, .014), (.037, .011), (.016, .010)], 32, True)
    # Dished valve behind the opening and the central button visible
    # looking straight into the port outlet in 0404.
    part("VentCentre", "PodBore").bar(centre+.010*n, end-.011*n, .012, 18)
    part("VentBakelite", "VentButton").revolve(end-.0115*n, n, [
        (0., .0035), (.0022, .0035), (.003, .0026)], 10, seated=True)


def header_land(rims):
    """Keep the upstand between the two caps, below the top glazing bead."""
    edge = rims["headerInside"].copy()
    edge[:,0] *= 1 - .018/np.max(abs(edge[:,0]))
    return edge - .008*Y - .0055*Z


def header(part, rims):
    """Straight channel with a matte folded return ending at the live top of the pane."""
    edge = header_land(rims)
    lip = to_model(HEADER + np.outer(edge[:,0], X))
    # Stand up behind the measured arris. Keep the dark lining and
    # felt under the retainer even when the crown is revised.
    section(part("GlazingRubber", "HeaderReturn"), np.stack(
        (lip-.001*Y+.001*Z, edge, edge-.003*Y, lip-.004*Y+.001*Z), axis=1))
    section(part("GlazingRubber", "HeaderFelt"), np.stack(
        (edge-.004*Z, edge+.002*Y-.003*Z, edge+.002*Y, edge-.003*Y), axis=1))
    profile = HEADER[1:] + np.array([(-35.5,9), (-30.6,3), (-29.1,.8), (-22,-1),
                                    (10,-1.8), (14,-.8), (14,7), (-4,10), (-28,10)])*.001
    for a,b in ((-.432,-.2673), (-.2669,.2669), (.2673,.432)):
        # Turn the ends down into the post instead of leaving a
        # square shoulder behind the dark track.
        end = .0035
        run = []
        for x in (a, a+end, b-end, b):
            tuck = .0024 if abs(x) > .431 else 0.
            # The flange widens into the screw lands at the ends.
            flange = profile.copy()
            if x < -.4:
                flange[:4,0] -= .0035
            if abs(x) > .4:
                flange[[0,1,2,3,8],0] -= [.006,.004,.004,.003,.005]
            run.append(np.column_stack((np.full(len(profile), x), flange+[tuck,tuck])))
        section(part("PaintedIvory", "HeaderStrip"), run)
    for side in (-1,1):
        part("WindowTaupe", "StripJoint").box((side*.2671,HEADER[1]-.014,HEADER[2]+.003),(.0005,.018,.007))
        screw(part, np.array([side*.424, HEADER[1]-.020, HEADER[2]-.001]), -Z, .0023)


def bracket(part, side):
    """A slotted tongue with a real circular through opening under the folded channel."""
    m = part("TrackSatin", "VisorTrack")
    u,v = rounded(.017, .012, .0017, 3).T
    # The root of the black track sits lower on the folded strip than
    # its free tip. Both straight edges share one pitch.
    tip = .167 if side > 0 else .156
    # The end nearest the observer in 0405 is pitched down relative
    # to the heel. Keep the working pivot in its measured socket.
    free = .011*Y-.0074*Z if side > 0 else .008*Y-.0053*Z
    fixed = .007*Y-.0062*Z
    def centre(x):
        return HEADER+side*x*X+fixed+(free-fixed)*((.402-x)/(.402-tip))
    section(m, [centre(x)+np.outer(u,Y)+np.outer(v,Z) for x in (tip,tip+.008,.402)])
    # Fold back against the painted channel. The horizontal lip
    # tapers into the pierced bracket at the outboard end.
    lip = np.array([[-.002,-.0006],[.006,-.0006],[.006,-.005],[-.002,-.004]])
    section(m, [side*x*X+HEADER+np.column_stack((np.zeros(4),lip))
                for x in (tip+.004,.396)])
    c = side*.375*X+HEADER+.022*Y-.0057*Z
    theta = np.arange(24)*np.pi/12
    d = np.column_stack((np.cos(theta), np.sin(theta)))
    r = np.minimum(np.where(d[:,1]>0, .037, .024)/np.maximum(abs(d[:,1]),1e-8),
                   .022/np.maximum(abs(d[:,0])+.36*d[:,1], .01))
    xy = np.column_stack((d,np.zeros(len(d))))
    rim = xy*r[:,None]
    bore = xy*.0106-.0013*Y
    # The heel wraps underneath the channel, with the bore
    # clear of the front wall at the shallow angle seen in 0404.
    deck = c-.002*Z
    m.loft([deck+rim-.004*Z,deck+rim,deck+bore,deck+bore-.004*Z],closed=True)
    # The bright folded edge stiffens the slot (0404). Turn its
    # lower flange back under the running face.
    edge = part("TrackEdge", "VisorHem")
    edge.bar(centre(tip)-.00835*Y, centre(.397)-.00835*Y, .00068, 6)
    return c+.031*Y-.004*Z


def blade(part, acrylic, side, deployed):
    """Separate knuckle, grooved slider and clipped acrylic sheet about the same two axes."""
    heel = bracket(part, side)
    # Carriage travel inboard from the bracket datum (mm), arm azimuth
    # and depression, then extrusion yaw, dip and pane tilt (degrees).
    # 0403, 0405 and 0399 are survey poses only. The sockets and the
    # 23.5 mm link between their centres are common to every setting.
    if side < 0:
        spec = (-6.14, -91.89, 54.03, -99.51, -2.34, 108.09) if deployed is True else (
            7.06, -0.99, 25.20, -2.97, 0.03, 16.92)
    elif deployed == "lowered":
        spec = (1.10, -21.49, 41.56, 2.29, -4.22, 34.66)
    elif deployed == "folded":
        spec = (20.00, -26.58, 51.72, -1.61, -5.78, 139.44)
    elif deployed == "door":
        spec = (8.84, -31.24, 39.42, -.39, -2.56, 36.02)
    elif deployed:
        spec = (-2.65, -69.81, 38.50, -1.80, -3.39, 35.29)
    else:
        spec = (3.30,-22.,41.,1.44,-3.63,18.)
    azimuth, drop, yaw, dip, tilt = np.radians(spec[1:])
    pivot = heel - side * .001 * spec[0] * X
    radial = side*np.sin(azimuth)*X + np.cos(azimuth)*Y
    p = pivot + .0235*(np.cos(drop)*radial - np.sin(drop)*Z)
    u = np.cos(dip)*(-side*np.cos(yaw)*X+np.sin(yaw)*Y)+np.sin(dip)*Z
    v = np.sin(yaw)*side*X+np.cos(yaw)*Y
    w = np.cross(u,v)
    down = np.cos(tilt)*v + side*np.sin(tilt)*w
    hinge = part("HingeResin", "VisorHinges")
    hinge.box(heel, (.020,.010,.004),.001,2)
    hinge.bar(pivot, p, .006, 14)
    hinge.bar(pivot+.002*Z,pivot-.006*Z,.0068,16)
    # The port knuckle overhangs the swivel towards the post (0404).
    # Keep the pin in its socket and the rail on the same axis.
    boss = p+.0005*u-.002*w if side < 0 else p
    hinge.box(boss,(.036 if side < 0 else .032,.023,.024),.007,3,(u,v,w),.0035)
    if side < 0:
        # One plate sits above the locking screw. Its lower edge
        # clears the head instead of passing through the pin.
        # Both screws sit in the rounded block, clear of the badge.
        cap = boss+.009*u+.007*w
        part("Chrome", "PivotPin").revolve(cap,-v,[
            (.009,.0026),(.012,.0026),(.0124,.0021)], 8, seated=True)
        pin = boss-.009*u-.007*w
        part("Chrome", "PivotPin").revolve(pin, -v, [
            (.009,.0029),(.0123,.0029),(.0129,.0022)], 10, seated=True)
        part("HardRubber", "DriverSlots/Fasteners").bar(
            pin-.01295*v-.0018*u,pin-.01295*v+.0018*u,.00034,5)
    else:
        part("Chrome", "PivotPin").bar(p-.011*v,p-.013*v,.0026,12)
    rail = part("SatinRail","VisorRail")
    # The locking stud sits on a thicker upper flange on the right.
    flange = .0014 if side > 0 else 0.
    rail.box(p+.141*u-flange*w, (.254,.014,.015+2*flange),.003,3,(u,v,w),.0015)
    rail.box(p+.143*u+.006*v, (.236,.008,.018),.003,2,(u,v,w),.001)
    groove = p+.142*u-.00755*v+.002*w
    hinge.box(groove,(.197,.001,.0038),.0018,3,(u,v,w))
    for j in (-1,1):
        rail.bar(groove-.097*u+j*.002*w,groove+.097*u+j*.002*w,.00065,6)
    if side > 0:
        # The short locking stud rises from the rear corner of the rail.
        angle = np.radians(64.9)
        axis = -np.cos(angle)*v - np.sin(angle)*w
        b = p+.0587*u
        part("Chrome", "Stud").bar(b,b+.014*axis,.0015,10)
        part("Red", "VisorKnob").bar(b+.0116*axis,b+.0196*axis,.005,16)
    # The white felt folds over the tip of the extrusion. Its inner
    # edge runs on the bias across the groove in 0403 and 0404.
    felt = []
    if side < 0:
        start, tip, breadth, thickness = .2515, .288, .0145, .0165
        wrap, lift = -.007 - .004*np.sin(.5*tilt)**2, .008 - .0003*np.sin(.5*tilt)**2
    else:
        start, tip, breadth, thickness = .252, .287, .020, .011
        wrap, lift = .001 + .010*np.sin(.5*tilt)**2, .0095
    # The pile folds with the leaf on the left. Its free edge turns
    # partway round the slider while the base is caught under the screw.
    turn = .70 * (tilt - np.radians(17)) if side < 0 else 0.
    lateral = v*np.cos(turn) + side*w*np.sin(turn)
    crown = v*np.sin(turn) - side*w*np.cos(turn)
    fold = np.sin(turn)
    if side < 0:
        start += .001 * fold
        tip -= .0005 * fold
        wrap += .00695 * fold
        lift -= .0016 * fold
    for distance, inset in ((start,.001),(start+.003,0.),(tip-.010,0.),(tip-.003,.001),(tip,.002)):
        across, depth = rounded(breadth-2*inset,thickness-2*inset,.002,3).T
        height = lift - side*depth
        # A flap rolls over the end of the bar. Limit the bias to
        # keep the cut underneath the first straight section.
        turn_in = np.clip(.5 - across / breadth, 0., 1.)
        height -= (.005 if side < 0 else .008)*max(0.,(.277-distance)/.03)*turn_in
        height -= .0025*max(0.,(distance-tip+.010)/.010)**2
        bias = 1.12 if side < 0 else 1.25
        cutback = bias*side*depth if distance <= start+.003 else .12*across
        felt.append(p + np.outer(distance+cutback,u) + np.outer(across+wrap,lateral)
                    + np.outer(height,crown))
    section(part("VisorFelt","VisorPad"),felt)
    if side < 0:
        # Small identification plate on the cabin side of the block.
        hinge_face = boss-.001*u-.0125*v-.0027*w
        part("Ivory","PivotBadge").box(hinge_face,(.012,.0022,.0075),.00025,2,(u,v,w))
    # One shape in the parked, door and side-window poses.
    # The measured outline includes the bevel. Its sweep follows this inset cut.
    # Deeper round below the two screws on the pilot side. Only
    # the relieved heel changes, not the arm or the swivel station.
    relief = 21.4 if side < 0 else 19.01
    heel_cut = -23.55 if side < 0 else -12.1
    cut = np.array([[heel_cut,relief],[39,relief],[39,3],[277.13,3],[278.3,222.5],
                    [70.1,222.10],[heel_cut,153.60]],float)
    arc = []
    for j,pt in enumerate(cut):
        r = (16 if side < 0 else 11,2,2,8,13,6,8)[j]
        arc.extend(bezier([pt+r*unit(cut[j-1]-pt),pt,
                           pt+r*unit(cut[(j+1)%len(cut)]-pt)],5))
    a,b = .001*np.asarray(arc).T
    contour = p+np.outer(a,u)+np.outer(b,down)
    # The face which can mirror the sky is the upper face when stowed.
    # The crew sees the cabin side through the folded copilot pane (0405).
    acrylic.cap(contour[::-side])
    # A polished bevel, not a second absorbing pane. The clips bridge
    # the clear step from the groove to the shoulder of the acrylic.
    face = unit(np.cross(u, down))
    edge = part("CutAcrylic","VisorBevel")
    edge.sweep(contour, 1., face, section=rounded(.0021, .0011, 0., 0), closed=True)
    if side < 0:
        # Small dull rectangular tab on the acrylic below the felt end.
        tab = p + .249*u + .160*down + .0003*face
        tag_axis = unit(u + .78*down)
        part("VisorTab").box(tab, (.010,.0045,.00025), axes=(tag_axis, np.cross(face,tag_axis), face))
    for a in (.042, .248):
        clip = p + a*u + .008*down
        hinge.box(clip, (.018,.011,.006), .001, 2, (u,down,face))
    if side < 0:
        return [hinge_face-.00118*v+dx*u+dz*w
                for dx,dz in ((-.0056,-.0034),(.0056,-.0034),(.0056,.0034),(-.0056,.0034))]


def build(assembly, rims, deployed):
    """Install after the floor, side walls and lower nozzles are in station space."""
    part = assembly.group("Cabin/WindowReveals/Windscreen")
    header(part, rims)
    visor = assembly.group("Cabin/Lining")
    panes = assembly.group("Cabin/Lining", "cabin_glass")("CabinSmoke", "SunVisors")
    for side, hand in ((-1,"Left"),(1,"Right")):
        post(part, rims, side, hand)
        badge = blade(visor, panes, side, deployed)
        if side < 0:
            name = "Cabin/Lining/PlateMarks/Visor"
            assembly.metadata[name] = "Ivory", "display_surface", (), "VISOR\nPIVOT\nLOCK"
            assembly.meshes[name].add(badge, [(0,1,2),(0,2,3)])


from surfaces import FINISHES

FINISHES.update({
    # One neutral smoke filter. The opacity feeds the renderer's pane
    # absorption curve, not a second filter at the exit face.
    "CabinSmoke": ((.050,.045,.043), 0., .55, .824),
    "HingeResin": ((.076,.072,.071),.15,.31),
    "SatinRail": ((.163,.105,.123),.33,.30),
    "CutAcrylic": ((.037,.043,.044),.05,.20),
    "VisorTab": ((.042,.039,.037),0.,.61),
    "VisorFelt": ((.84,.827,.796),0.,.92),
    "VentCentre": ((.087,.065,.059), .09, .61),
    "VentBakelite": ((.130,.102,.091),.14,.34),
    "VentCollar": ((.068,.052,.051),.31,.43),
    "TrackEdge": ((.193,.173,.166),.47,.34),
    "TrackSatin": ((.080,.075,.074),.16,.44),
})


def ledge(part, side, edge):
    """Form the vinyl return between the kick panel and the live glazing land."""
    rail = edge[-16:][::-1] if side > 0 else edge[:16]
    # The binding is located on the inner panel. Keep its rolled edge
    # independent of the fall of the outer surface into the glass rebate.
    path = [(296, 502, 301, 529, 300), (320, 501, 306, 532, 304),
            (360, 502, 315, 536, 307)]
    for x, y, z in 1000*to_survey(rail):
        inner = np.interp(y, [394, 460, 525, 605, 641, 665, 708],
                          [503, 503, 504, 505, 503, 498, 482])
        height = np.interp(y, [394, 411, 426, 460, 525, 605, 641, 665, 708],
                           [329, 319, 316, 316, 321, 335, 340, 326, 318])
        path.append((y, inner, height, abs(x)-5, z-1.8))
    rings, edging, gasket, bead = [], [], [], []
    for y, x, z, out, high in path:
        roll = np.clip((y-424)/102, 0., 1.)
        a, b = x + 2 - 4*roll, z - 2 - 7*roll
        if 390 < y < 650:
            edging.append([(side*(a+u), y, b+v) for u,v in
                           ((1,-1), (-1,.5), (1.4,2))])
        bottom = min(z-35, high-15)
        # A broad white roll lies between the binding and the seal
        # under the right end of the instrument brow (0416).
        width = 8 + (3.6*np.exp(-((y-617)/72)**2) if side > 0 else 0.)
        if y < 660:
            bead.append((side*(x+width+1), y, z+.5))
        lip = [(x+7, bottom), (a, b), (a+2, (b+z)*.5), (x+5, z-.6), (x+width, z),
               (out-6, high+2), (out, high), (out, bottom)]
        rings.append([(side*u, y, h) for u,h in lip][::side])
        if y > 390:
            gasket.append([(side*(out+u), y, high+v) for u,v in
                           ((-8,-3),(-7,2.6),(-2,2.8),(2,1.3),(2,-4))][::side])
    section(part("DoorTrim", "ForwardLedge"), .001*np.array(rings))
    part("GlazingRubber", "SillBead").sweep(.001*np.array(bead), .0017, Z, 8)
    section(part("GlazingRubber", "SillGasket"), .001*np.array(gasket))
    section(part("RailPaint", "SillBinding"), .001*np.array(edging))
