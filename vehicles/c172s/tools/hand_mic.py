"""Hand microphone and spring clip. Coordinates in the switch tooling frame.

The front, two back studs and grille are visible separately in 0069–71.
The installed lip, ribs and foil use 0393, 0395, 0407, 0412 and 1828.
The two axes on the empty clip come from 0068 and 1830.
"""

import numpy as np

from surfaces import X, Y, Z, resample_polyline, retaining_screw, rounded, smooth_curve, unit

# Millimetres from the middle of the straight grille lip. The front of
# the heel falls slightly aft of the face at the switch.
LIP = np.array([33.36, 548.65, -161.45])
UP = unit(np.array([-.0278, .0345, 1.]))
ACROSS = unit(np.cross(Y - .025 * X, UP))
IN = np.cross(UP, ACROSS)
AXES = ACROSS, IN, UP


def case(x, depth, down):
    """Metres in panel space, with positive down towards the cord."""
    q = np.broadcast_arrays(x, depth, -np.asarray(down))
    return .001 * (LIP + np.stack(q, axis=-1) @ AXES)


def d_shape(half, depth, corner):
    """Planar D section with rolled shoulders at the straight front edge."""
    a = np.linspace(0, np.pi, 21)
    rear = np.column_stack([half*np.cos(a), .22*depth + .78*depth*np.sin(a)])
    b = np.linspace(np.pi, 1.5*np.pi, 4)
    left = np.column_stack([corner*(1+np.cos(b))-half, corner*(1+np.sin(b))])
    return np.vstack([rear, left, left[::-1]*[-1., 1.]]).T


def shell(part):
    """Continuous curved case with a flat step for the bezel and talk key."""
    # Depth eases into the spring clip. Preserve the jump in highlight
    # at the edge of the brushed inlay visible in the handheld view.
    rings = []
    for down, half, depth, inset in (
        (120.5, 5.3, 8.7, 1.0), (119.8, 6.1, 10.1, .4), (118.4, 6.55, 11.25, 0.),
        (111., 7.3, 12., 0.), (91., 9.1, 15.8, 0.), (78., 10.28, 18.5, 0.),
        (52., 12.95, 21.8, 0.), (26., 15.0, 24.1, 0.), (7., 17.1, 26.1, 0.),
        (2., 17.58, 26.4, 0.), (1., 17.44, 26.2, .12), (.32, 17., 25.6, .45),
    ):
        x, y = d_shape(half, depth, min(2.3, .29*half))
        rings.append(case(x, y + inset, down - .183*y*np.clip(1.-down/26., 0., 1.)))
    part("BlackGloss", "Microphone").loft(rings)
    # The bright side seam terminates in the two rounded corners
    # of the grille. It converges gradually towards the strain relief.
    for sign in (-1, 1):
        bead = [case(sign*x, .16, d) for d, x in (
            (1.5, 15.86), (7., 15.45), (26., 13.23), (52., 11.22),
            (78., 8.56), (91., 7.41), (111., 5.84), (118., 5.46))]
        part("BlackGloss", "MicSeam").sweep(bead, .00072, IN, 7)
    # The rear tab has a warm rim and a pale face. Its identity is unresolved.
    tab = case(0., 25.65, 11.5)
    part("Ferrule", "MicTab").box(tab, (.009, .00132, .00365), .00062, 2, AXES, .00035)
    part("Sleeve", "MicIndex").box(tab+.0007*IN, (.0078, .00027, .00258), .00044, 2, AXES)
    for d, y in ((21., 24.73), (109., 12.42)):
        part("SatinNickel", "MicStuds/Fasteners").revolve(
            case(0., y, d), IN, [(-.0014, .00234), (.0002, .00234),
                                (.00043, .00195), (.00045, .00143)], 14, seated=True)


def grille(part):
    """Sloping grille, recessed grooves and the rounded dark lip around it."""
    def at(x, y, h):
        return case(x, y, -h - .183*y)

    x, y = d_shape(14.6, 22.3, 1.28)
    part("MicMesh", "MicCap").loft([at(x, y+1.3, h) for h in (-1.4, .18)])
    # Open U at the front. The longitudinal highlights terminate at
    # the ends of the two side beads rather than across the straight edge.
    x, y = d_shape(15.93, 24.92, 1.68)
    arc = np.r_[25:29, 0:25]
    lip = at(x[arc], y[arc]+1.34, 0.)
    part("BlackGloss", "MicRim").sweep(lip, .00172, UP, 9)
    # 0071 resolves the dark air gaps and bright radiused lands. The outer
    # ones shorten towards the nose of the D. Dust remains in the corners.
    for depth in np.linspace(1.72, 22.8, 14):
        reach = 14.45*np.sqrt(1.-max(0., (depth-6.21)/17.32)**2)
        for step, h, radius, mat, tag in (
            (0., .19, .34, "BrowFelt", "MicSlots"),
            (-.65, .22, .47, "MicRib", "MicFlutes"),
        ):
            a, b = at(np.array([-reach, reach]), depth+step, h)
            part(mat, tag).bar(a, b, radius*.001, 6)
    for down in (1.1, 2.38, 3.65):
        a, b = case(np.array([-14., 14.]), 0., down)
        part("MicRib", "MicFlutes").bar(a, b, .00052, 7)


def talk_key(assembly, part, fascia):
    """Recessed lettering and a rocking key with its own projecting shoulder."""
    def mark(name, down, depth, w, h, words):
        path = fascia + "/Placards/" + name
        assembly.display(path, np.zeros(3), w*.001, h*.001, words)
        surface = assembly.meshes[path]
        surface.points[0][:] = case(0., depth, down) + surface.points[0] @ AXES
        surface.normals[0][:] = -IN

    part("MicRib", "MicBadgeRim").box(case(0., -.12, 9.45), (.0186,.00068,.0069),
                                      .00095, 2, AXES, .0002, seated=True)
    mark("MicMake", 9.45, -.53, 17.6, 6.05, "Cessna")
    mark("MicModel", 15.04, -.13, 13.7, 2.95, "62800-007")
    part("BrowFelt", "KeyPocket").box(case(0., .14, 32.), (.016, .001, .03), .001, 3, AXES)
    # The high switch end is a smooth thumb rest. The lower eight
    # ribs in 0069 run up to the step below it.
    loops = []
    for d, half, proud in ((46.35, 5.65, 1.7), (45.5, 6.03, 2.08),
                           (26., 6.68, 4.33), (24., 6.83, 4.58),
                           (23.1, 6.98, 5.48), (22., 7.03, 5.58),
                           (19., 7.08, 4.1), (17.54, 7.03, 1.54)):
        x, y = rounded(2*half, proud+1.2, 1.12, 3).T
        loops.append(case(x, y+.6-.5*proud, d))
    part("BlackGloss", "TalkSwitch").loft(loops)
    for d in np.linspace(26.8, 43., 8):
        reach = 5.9-.031*(d-26.8)
        a, b = case(np.array([-reach, reach]), -4.45+.116*(d-26.8), d)
        part("MicRib", "MicFlutes").bar(a, b, .00062, 7)


def lower_insert(part):
    """Flush metal wedge in the grip, with separate rubs in the grain direction."""
    outline = [(2.49, 109.5), (7.02, 51.6), (-7.29, 51.6), (-2.54, 109.5)]
    front = np.array([case(x, -.45, d) for x, d in outline])
    part("MicSteel", "MicInlay").loft([front+.00084*IN, front])
    for x, d, length in ((-6.07, 53., 9.), (-5.47, 54., 4.), (-4.8, 53., 23.4),
                          (-2.4, 55., 16.8), (-1.62, 84., 21.), (1.8, 94., 13.),
                          (4.46, 58., 20.7), (.79, 69., 6.5)):
        part("Brushed", "MicScuffs").bar(case(x, -.455, d), case(x+.06, -.455, d+length),
                                         .000049, 4, tip=.000024)
    for x, d in ((-.65, 55.), (3.2, 73.1), (1.1, 99.4), (1.5, 99.6)):
        part("Alloy", "MicFlecks").bar(case(x, -.426, d), case(x, -.511, d), .000295, 6)
    for d, length in ((113.1, 3.03), (115.2, 2.71), (117.1, 2.22)):
        part("MicRib", "MicFlutes").bar(case(-length, -.02, d), case(length, -.02, d), .00018, 5)


def spring_clip(part):
    """Stamped mount, felt strip and two bent spring fingers in the empty 1830 view."""
    up = unit(Z+.092*Y)
    into = np.cross(up, X)
    axes = X, into, up

    def clip(x, y, z):
        return .001*(np.array([36.02, 565.15, -259.08])+x*X+y*into+z*up)

    part("Thread", "ClipFelt").box(clip(-.64, 5.89, 2.36), (.0189, .0034, .0398),
                                    .00135, 2, axes, .00047)
    back = part("BlackGloss", "Cradle")
    back.box(clip(0., 3.33, .08), (.021, .0025, .0372), .008, 5, axes, .00039)
    for sign in (-1, 1):
        # Recessed cross drives, at a measured spacing of 25.3 mm.
        retaining_screw(part, clip(-.19*sign, 2.07, 12.66*sign), -into,
                        .00382, seated=True, head="ClipScrews")
        # Cross section of the spring. Follow the rolled corner in plan
        # without bridging the hollow between the two arms.
        path = np.array([clip(sign*x, y, 10.1) for x, y in (
            (6.6, 3.), (10.8, 2.4), (13.35, .53), (14.35, -2.3), (14.55, -5.6),
            (13.75, -10.4), (12.7, -14.7), (12.1, -18.85), (12.52, -21.4),
            (12.12, -22.7), (11.22, -23.3), (7.22, -23.37))])
        back.sweep(path, 1., up, section=rounded(.0186, .00114, .00053, 2))
        # The spring bears on the raised beads on either side of
        # the canted grip. Maintain a small clearance to avoid clipping.
        back.box(clip(sign*9.99, -22.706+.211*sign, 10.1), (.0058, .00236, .01848),
                 .001, 2, axes, .00038)
        # Short rub tracks on the inner lip and under the stud, 1829.
        a, b = (clip(sign*7.21, -24.11, z) for z in (3., 7.4))
        part("Brushed", "ClipWear").bar(a, b, .00019, 5, tip=.00006)
        part("Brushed", "ClipWear").bar(clip(sign*11.55, 1.8, 3.7), clip(sign*10.4, 1.83, 3.2),
                                        .00053, 6, tip=.00023)


def microphone(assembly, part, fascia, view=None):
    """A removable handpiece, a separate spring mount and a plugged lead."""
    spring_clip(part)
    if view in ('0068', '1829', '1830'):
        # The handpiece has been lifted entirely out of frame. Only
        # the short vertical end of the cord is visible in 0068.
        bend = jack(part)
        curve = [bend-.006*Z, (.0985,.584,-.173), (.101,.575,-.188)]
        if view == "0068":
            curve.extend([(.102,.571,-.221),(.099,.563,-.243),(.084,.549,-.281),
                          (.11,.53,-.318),(.196,.501,-.351)])
        else:
            curve.extend([(.140,.546,-.191), (.216,.504,-.178)])
        strand(part, smooth_curve(curve, 448), 28 if view == '0068' else 15, .052, .025)
        return
    shell(part)
    grille(part)
    talk_key(assembly, part, fascia)
    lower_insert(part)
    microphone_lead(part, case(0., 4.9, 119.), view == "1828")


def jack(part):
    """Jack and angled strain relief on the right return."""
    seat = np.array([.08142, .5959, -.16197])
    part("Brass", "MicJack").revolve(seat, X, [
        (-.002, .0064), (.0008, .0064), (.001, .0057), (.001, .0047)], 18)
    part("SatinNickel", "JackNut").revolve(seat, X, [
        (.0009, .0059), (.0027, .0059), (.0031, .0056)], 6)
    bend = seat+.0161*X
    plug = part("BlackGloss", "MicPlug")
    plug.revolve(seat, X, [(.0028, .0044), (.004, .0048), (.015, .0047),
                           (.018, .0044), (.019, .0032)], 16)
    plug.revolve(bend, -Z, [(-.003, .0037), (.0018, .00436), (.0042, .0048),
                             (.0062, .0048), (.008, .0032)], 16)
    return bend


def microphone_lead(part, heel, loose):
    """Wind a continuous, untwisted tube from the heel through the jack boot."""
    bend = jack(part)
    part("CoilVinyl", "MicSleeve").bar(heel+.001*UP, heel-.0055*UP, .0037, 12, tip=.00285)
    # 0393/95 show the cord draped over the shutoff. In 1828 the
    # lower coil has been swung aft of the plunger and hangs to port.
    if loose:
        anchors = [(36,544,-317), (26,544,-351), (9,545,-375), (15,531,-384),
                   (49,527,-394), (86,532,-407), (110,538,-386), (115,542,-326),
                   (110,543,-251), (104,564,-212), (102.8,585,-176)]
    else:
        anchors = [(35,537,-322), (35,541,-347), (37,553,-372), (55,555,-388),
                   (83,550,-410), (109,544,-424), (126,537,-392), (124.8,543,-335),
                   (117.1,547,-246), (108.4,563,-211), (99,588,-177)]
    knots = [heel, (.0368,.548,-.299), *.001*np.array(anchors), bend-.006*Z]
    # A sharp reversal at a measuring station kinks the innermost turn.
    # Round the centre of the loop over ~9 mm; extrapolate through the
    # endpoints to keep both boots seated.
    curve = smooth_curve(knots, 844, samples_per_seg=96)
    weights = np.exp(-.5*(np.arange(-48,49)/16.)**2)
    extended = np.pad(curve, ((48,48),(0,0)), mode="reflect", reflect_type="odd")
    arc = [np.convolve(x, weights/weights.sum(), mode="valid") for x in extended.T]
    strand(part, resample_polyline(np.array(arc).T, len(curve)), 53, .093, .080)


def lead_in(points, run):
    """Leave the cord at the tangent of the first loop with a generous bend radius."""
    lo = np.searchsorted(run[:len(run)//3], -.024)
    hi = np.searchsorted(run[:len(run)//3], .0033)
    p, q = points[lo], points[hi]
    a = p + .011*unit(points[lo+1] - points[lo-1])
    b = q - .008*unit(points[hi+1] - points[hi-1])
    u = np.linspace(0., 1., hi-lo+1)[:,None]
    v = 1. - u
    points[lo:hi+1] = v**3*p + 3*v*v*u*a + 3*v*u*u*b + u**3*q


def strand(part, curve, count, start, stop):
    """Reserve straight ends around a helix following the curved centreline."""
    u = np.r_[0., np.cumsum(np.linalg.norm(np.diff(curve, axis=0), axis=1))]
    end = np.minimum(u - start, u[-1] - u - stop)
    # A uniform pitch makes the inner turns intersect at each bend.
    # Accumulate phase along the short edge of the bent coil.
    tangent = unit(np.gradient(curve, axis=0))
    bending = np.linalg.norm(np.gradient(tangent, axis=0), axis=1)
    short = np.maximum(np.gradient(u)*.32, np.gradient(u)-.00746*bending)
    turns = np.cumsum(short * np.clip(end / .009, 0., 1.))
    theta = 1. + turns * ((2 * np.pi * count - 2.26) / turns[-1])
    side = unit(np.cross(tangent, Y))
    front = np.cross(side, tangent)
    cable = curve + .00746*(np.sin(theta)[:, None]*front + np.cos(theta)[:, None]*side)
    cable[end <= -.023] = curve[end <= -.023]
    lead_in(cable, end)
    lead_in(cable[::-1], end[::-1])
    keep = (end > -.004) | (np.arange(len(u)) % 3 == 0)
    keep[-1] = True
    cable = cable[keep]
    guide = X
    guides = []
    for axis in unit(np.gradient(cable, axis=0)):
        guide = unit(guide - (guide @ axis) * axis)
        guides.append(guide)
    wire = part("CoilVinyl", "MicCable")
    wire.sweep(cable, .00223, guides, 8)
    wire.normals[0] = unit(wire.points[0].reshape(-1, 8, 3) - cable[:, None]).reshape(-1, 3)
