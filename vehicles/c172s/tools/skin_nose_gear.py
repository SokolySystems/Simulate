"""Bare 172S nose unit. IPC 32-20-01, 32-30-02, 32-50-00 and MM 32-20-00 Fig 202.

Drawing dimensions in mm, relative to the loaded axle. The unspun carriage
shares the wheel's mount. Only the cast wheel halves and tyre spin.
"""

import numpy as np
from pxr import Gf
from stations import NOSE_AXLE
from surfaces import X, Y, Z, rounded, unit

WHEEL = "LandingGear/NoseWheel"
CARRIER = WHEEL + "/Carrier"
PARK = 53.
RAKE = 15 / 65.4
CROWN = np.array([0, -48.7, 248.9])
TOP = CROWN + np.array([0, -15, 65.4])
HEEL = np.array([0, -105.2, 218.3])
ELBOW = np.array([0, -224., 248.])
CAP = np.array([0, -134.3, 332.4])
AXLE = np.array(NOSE_AXLE)


def lathe(mesh, origin, axis, profile, segments=16, bore=False):
    """Turn a dimensioned section about a pin or shaft."""
    mesh.revolve(.001 * origin, axis, .001 * np.array(profile), segments, bore)


def rod(mesh, a, b, radius, n=12):
    mesh.bar(.001 * a, .001 * b, .001 * radius, n)


def beam(mesh, a, b, width, depth, guide=X):
    mesh.sweep(.001 * np.array([a, b]), 1, guide,
               section=.001 * rounded(width, depth, min(width, depth)*.24, 2))


def wheel(group):
    """Cleveland split wheel. The 5-inch seat is behind the rolled flange."""
    from skin_wear import casing, tread
    shoulder = [(-x,r) for x,r in casing(True)]
    centre = np.zeros(3)
    profile = shoulder + [(-x, r) for x, r in reversed(shoulder)]
    tread(group("Tread", "Tire"), .001 * np.array(profile), True)
    for s in (-1, 1):
        ax = s * X
        skin = [(x+.35,r) for x,r in casing(True)[1:5]]
        lathe(group("Sidewall", "TireSidewall"), centre, ax,
              [(48,81), (52,115), (skin[-1][0]-1,skin[-1][1]), *skin[::-1]], 92, True)
        # The return of the rim and the inner axle bore disappear
        # inside the casing and bearing. Share the turned lip profile.
        lathe(group("Forging", "Hubcap"), centre, ax,
              [(.1,14), (46,63.5), (49,81.5), (52,81.5),
               (47,65), (33,47), (39,41), (55,27), (55,15)], 56, True)
        lathe(group("Brushed"), centre, ax, [(54,14), (54,26), (57,25), (57,14)], 32, True)
        lathe(group("Oxide"), centre, ax, [(56,14), (56,21), (63,19), (63,14)], 28, True)
        lathe(group("Chrome"), centre, ax, [(49,80), (52,81.5), (52.4,79.4)], 56, True)
        for angle in np.deg2rad([9, 129, 249]):
            q = 51 * (Y*np.cos(angle) + Z*np.sin(angle))
            rod(group("Oxide"), q + ax*33, q + ax*40, 8.6)
            rod(group("Fasteners"), q + ax*40, q + ax*47, 6.5, 6)
        # Small rim marks in 0442 are well outside the tie bolt circle.
        for angle in np.deg2rad([52, 172, 292]):
            q = 69.9 * (Y*np.cos(angle) + Z*np.sin(angle))
            rod(group("Oxide"), q + ax*48, q + ax*50.5, 1.8, 8)
    q = -47*Z + 17*Y + 38*X
    rod(group("Brass"), q-4*X, q+8*X, 3)
    rod(group("HardRubber"), q+7*X, q+11*X, 3.6)


def arch(fork):
    """Crown flowing into the tapered fork blades. Widths exclude pin bosses."""
    rings = []
    for x, y, z, tilt, thick, chord in [
        (77, 0, -7, 0, 20, 38), (77, 1, 11, 0, 19.5, 35),
        (78.5, -9, 61, 0, 15.3, 38.5), (80.5, -19.8, 109, 1, 14.7, 49.7),
        (76.5, -28.6, 148, 9, 14.3, 59), (73.4, -30.5, 160, 18, 13.2, 61.4),
        (68.6, -32.1, 170, 27, 12.5, 63.3), (62.8, -33.5, 180, 36, 12.8, 65.4),
        (55.7, -34.6, 189, 45, 13.1, 67.3), (46, -35.8, 196, 56, 13, 67.8),
        (35, -37, 201, 67, 13, 69), (16, -39, 206, 80, 13, 74),
        (0, -40, 207.5, 90, 13, 76)
    ]:
        t = np.deg2rad(tilt)
        normal = X*np.cos(t) + Z*np.sin(t)
        u, v = rounded(thick, chord, 4, 3).T
        rings.append(.001 * ([x, y, z] + np.outer(u, normal) + np.outer(v, Y)))
    white = fork("WhitePaint")
    white.loft(rings + [p*[-1, 1, 1] for p in reversed(rings[:-1])])
    axis = unit(Z - RAKE*Y)
    lathe(white, CROWN, axis, [(-47, 37), (-35, 36), (-12, 32), (-4, 33),
                               (-2, 36), (0, 35)], 28)
    lathe(fork("Chrome"), CROWN, axis, [(-1, 23.6), (136, 23.6)], 32)
    rod(fork("Brushed"), -97*X, 97*X, 13.8, 24)
    for s in (-1, 1):
        ax = X*s
        lathe(white, np.zeros(3), ax, [(63, 15), (63, 22), (66, 24),
                                      (86, 24), (88, 21), (88, 15)], 28, True)
        lathe(fork("Brushed"), np.zeros(3), ax,
              [(86, 13), (86, 20), (91, 20), (93, 18), (93, 13)], 24, True)
        rod(fork("Oxide"), ax*93, ax*99.2, 10.8, 6)
        rod(fork("Brushed"), ax*99, ax*100, 6.7, 14)
        tow = -45*Y + 224*Z
        beam(white, tow + 29*ax - 16*Z, tow + 29*ax + 19*Z, 12, 28)
        lathe(fork("Forging"), tow, ax, [(29, 13), (36, 12), (39, 9), (58, 8.5)], 16)
        rod(fork("Brushed"), tow+57*ax, tow+62*ax, 7, 6)
        beam(white, HEEL + 15*ax, HEEL + 40*Y + 15*ax + 6*Z, 9, 24)
    # Oil line at the lip, cast tow bosses and grease-darkened nuts.
    lathe(fork("BrakeSteel"), CROWN, axis, [(-2, 35.7), (0, 35.5), (0, 24)], 20)
    for s in (-1, 1):
        ax = X*s
        lathe(white, tow, ax, [(25, 19), (32, 18), (37, 13)], 12)
        lathe(fork("Oxide"), tow, ax, [(36, 11), (39, 10)], 10)
    pivot(fork, HEEL, 23.5)
    from skin_wear import fork_finish
    fork_finish(fork, white, HEEL)


def pivot(part, q, width):
    """Cast pin boss, bevelled washer, nut and split retainer in the link frame."""
    wide = width-5
    rod(part("Forging"), q-wide*X, q+wide*X, 9, 16)
    rod(part("Brushed"), q-width*X, q+width*X, 4.5)
    for s in (-1, 1):
        ax = s*X
        lathe(part("BrakeSteel"), q, ax, [(wide,8.8),(wide+1,8.4)],12)
        lathe(part("Oxide"), q, ax, [(width-4,7),(width-.6,7),(width,6)],6)
    t = q+(width+1.15)*X
    rod(part("Brushed"), q+(width-.2)*X, t+X, 3.75, 10)
    split_pin(part("BrakeSteel"), t, X, Z)


def split_pin(mesh, p, axis, up):
    """Loop head and splayed legs in the end of the bolt."""
    mesh.sweep(.001*np.array([p-5*up-axis,p-3*up,p+4*up,p+5*up+axis,
                              p+4*up+1.7*axis,p-3*up+.8*axis,p-5*up+2*axis]),
               .00043, np.cross(axis,up), 5)


def lug(mesh, a, b, r1, r2, thickness, guide):
    """Filleted tapered arm, with full depth at the bush and a narrow web."""
    v = unit(b-a)
    u = unit(np.cross(guide, v))
    w = np.cross(v, u)
    loops = []
    for f, scale in ((0,1.),(.10,.95),(.68,.88),(.91,.97),(1.,1.)):
        half = ((1-f)*r1+f*r2)*scale
        x, y = rounded(2*half, thickness, min(3.,thickness*.32), 2).T
        loops.append(.001*(a+f*(b-a)+np.outer(x,u)+np.outer(y,w)))
    mesh.loft(loops)


def knee(stroke):
    """Aft solution of two pin circles in the fork frame (YZ)."""
    a = CAP + (stroke-PARK)*(RAKE*Y-Z)
    d = a-HEEL
    h = np.linalg.norm(d)
    along = (np.dot(ELBOW-HEEL, ELBOW-HEEL) - np.dot(ELBOW-CAP, ELBOW-CAP) + h*h)/(2*h)
    back = np.sqrt(np.dot(ELBOW-HEEL, ELBOW-HEEL) - along**2)
    return HEEL + (along*d + back*np.cross(X, d))/h, a


def scissors(lower, upper):
    """MM Fig 202B. The lower channel straddles the single upper tongue."""
    k, a = knee(0)
    for part, start, width in ((lower, HEEL, 22), (upper, a, 15)):
        v = unit(k - start)
        w = np.cross(v, X)
        # Tapered channel with deeper shoulders around the two pins.
        lug(part("WhitePaint"), start, k, width*.5, width*.47, 5, w)
        for s in (-1, 1):
            offset = (width/2-1.7)*s*X
            section = np.array([start+t*(k-start)+offset for t in (.0, .18, .68, .94, 1.)])
            loops = [p+np.outer(u, X)+np.outer(h, w)
                     for p, depth in zip(section, [19, 15, 12, 16, 17])
                     for u, h in [rounded(3.4, depth, 1, 1).T]]
            part("WhitePaint").loft([p*.001 for p in loops])
            rib = [p+d*w for p,d in zip(section,(9,7,5.5,7,8))]
            part("BrakeSteel").sweep(.001*np.array(rib), .00065, X, 5)
        lathe(part("WhitePaint"), start, X, [(-11,9),(-10,11),(10,11),(11,9)],16)
    pivot(lower, k, 16)
    pivot(upper, a, 23.5)
    rod(upper("WhitePaint"), k-7*X, k+7*X, 9, 14)


def steering_rod(assembly, ball, side):
    """IPC 32-20. Shafts pivot on the casting, sleeves swivel at the rubber guides."""
    path = CARRIER + "/Slider/Pushrod" + ("Right" if side > 0 else "Left")
    shaft = assembly.group(path, "nose_fork")
    sleeve = assembly.group(path + "/Sleeve", "nose_fork")
    # The 73 mm station is at the cowl opening under static load.
    # See joints/nose_links.rs for the two local frames.
    v = unit(11*side*X - 122*Y + 58*Z)
    lathe(shaft("Brushed"), ball, v, [(5, 7), (31, 7), (32, 5), (174, 5)], 10)
    lathe(shaft("BrakeSteel"), ball, v, [(6, 8), (31, 9)], 6)
    lathe(shaft("Oxide"), ball, v, [(31, 8), (35, 8)], 6)
    lathe(sleeve("HardRubber", "Bellows"), ball, v,
          [(89, 6), (99, 7)] + [(108+3*i, 9+3*(i%2)) for i in range(10)], 8)
    lathe(sleeve("WhitePaint"), ball, v, [(132, 10), (139, 12), (219, 12)], 10)
    a = unit(np.cross(v, Z))
    b = np.cross(v, a)
    # The five turns behind the firewall sleeve are fully enclosed.
    phase = np.arange(31)*np.pi/3
    helix = ball + np.outer(145+2*phase, v) + 13.5*(np.outer(np.cos(phase), a)+np.outer(np.sin(phase), b))
    sleeve("BrakeSteel").sweep(helix*.001, .0016, v, 4)


def steering(assembly, part):
    """Steering arms, spring tubes and shimmy unit surveyed in 0442 and 0457."""
    slide = PARK*(Z-RAKE*Y)
    white = part("WhitePaint")
    t = TOP + slide
    axis = unit(Z - RAKE*Y)
    # At the 53 mm parked stroke the two rim centres are 67.1 mm
    # apart. Expose another 2.2 mm of barrel at the wiper, matching
    # the 0442 tangents without changing either pin or static height.
    lathe(white, t, axis, [(2.2, 24.2), (2.2, 37), (3.1, 39), (5, 40), (21, 40),
                            (23, 39.4), (24, 38), (25, 34), (29, 34), (30, 36.5),
                            (32, 38), (47, 38), (49, 37), (51, 32), (205, 32),
                            (205, 24.2)], 28, True)
    lathe(part("Oxide"), t, axis, [(2.2, 24), (2.2, 32), (5, 32), (5, 24)], 20, True)
    for s in (-1, 1):
        ax = s*X
        beam(white, CAP+slide+15*ax, t+14*Z+15*ax-18*Y, 10, 23)
        ball = 87*ax - 74*Y + 344.8*Z + slide
        lug(white, t+17*Z+28*ax, ball, 16, 10, 19, Z)
        lathe(white, ball, Z, [(-9,9),(-7,11),(7,11),(9,9)],14)
        lathe(part("BrakeSteel"), ball, Z, [(8,9),(10,9),(11,8)],12)
        lathe(part("Brushed"), ball, Z, [(11,7),(15,7),(16,5.8)],6)
        steering_rod(assembly, ball, s)
    pin = 63*X - 37*Y + 331*Z + slide
    direction = unit(195*Y + 47*Z)
    lug(white, t+24*X+11*Z, pin+7*Z, 18, 11, 13, Z)
    lathe(white, pin, direction, [(-201, 14), (-199, 15.5), (-90, 15.5),
                                  (-89, 18), (-62, 18), (-60, 16)], 24)
    lathe(part("Oxide"), pin, direction, [(-61, 15), (-59, 15), (-58, 9), (-55, 8)])
    # 0442. A faded transfer, represented only by interrupted strokes.
    # Attach to the sleeve so it follows both the fork and the slider.
    from skin_mesh import grid
    radial = unit(X+.59*np.cross(X,direction))
    for i, h in enumerate((5,3,5,4,3,5,4,3,5)):
        a = pin + (5*i-161)*direction
        row = [a+15.73*(radial*np.cos(v)+np.cross(direction,radial)*np.sin(v))
               for v in np.linspace(-h/16,h/16,5)]
        grid(part("ChippedRed","SleevePrint"),
             .001*np.array([row,row+2.2*direction]))
    lathe(part("Brushed"), t, axis, [(24,36),(25,38),(27,38),(28,36)], 24)
    # Split ears of the clamp straddle the fore-and-aft pinch bolt.
    bolt = t + 36*X + 62*axis - 5*Y
    along = unit(Y+RAKE*Z)
    for sense in (-1,1):
        lug(white, bolt-18*X+4.8*sense*along, bolt+4.8*sense*along, 16, 12, 8, along)
        lathe(white, bolt, sense*along,
              [(.6,10),(.6,13),(7,13),(9,12),(9,5)], 16)
        lathe(part("BrakeSteel"), bolt, sense*along, [(9,8),(10,8)],12)
    rod(part("BrakeSteel"), bolt-12*along, bolt+10*along, 4.4)
    lathe(part("Oxide"), bolt, along, [(10,6.9),(14,6.9),(15,6)], 6)
    rod(part("Brushed"), bolt+14*along, bolt+18*along, 3.6, 10)
    split_pin(part("BrakeSteel"), bolt+16*along, along, axis)
    rod(part("Chrome"), pin-57*direction, pin-12*direction, 5, 16)
    for s in (-1, 1):
        arm = pin+s*5*Z
        lug(part("Brushed"), arm-20*direction, arm, 5, 6.5, 3, Z)
        rod(part("Brushed"), arm-1.5*Z, arm+1.5*Z, 6.5, 12)
    rod(part("Oxide"), pin-11*Z, pin+10*Z, 4.6, 6)
    rod(part("Brushed"), pin-14*Z, pin-10*Z, 3, 9)
    split_pin(part("BrakeSteel"), pin-12*Z, -Z, X)
    bracket = pin-78*direction
    beam(white, bracket, CAP + slide + 16*X, 14, 17, Y)
    lathe(part("Brushed"), bracket, X, [(-21, 8), (0, 8)], 12)


def install(assembly):
    """Install in final sheet coordinates after the cabin station map."""
    from undercarriage import unload_springs
    unload_springs(assembly)
    mount = assembly.stage.GetPrimAtPath("/C172/" + WHEEL)
    mount.GetAttribute("xformOp:translate").Set(Gf.Vec3d(*AXLE))
    from skin_wear import sidewall
    wheel(assembly.group(WHEEL, "nose_wheel"))
    sidewall(assembly.group(WHEEL, "nose_wheel"), True)
    arch(assembly.group(CARRIER, "nose_fork"))
    moving = [assembly.group(CARRIER + "/" + leaf, "nose_fork")
              for leaf in ("LowerLink", "UpperLink", "Slider")]
    scissors(*moving[:2])
    steering(assembly, moving[2])
    # Sidewall film, channel paint and shoulder deposits lie on the same
    # rotating rubber facets. Probe the tread and the actual grooves once,
    # retaining the thin surface treatments as shadow casters.
    from pxr import Sdf
    for path in assembly.meshes:
        if path.startswith("LandingGear/") and path.endswith("/TireSidewall"):
            prim = assembly.stage.OverridePrim("/C172/" + path)
            prim.CreateAttribute("sim:omitOcclusion", Sdf.ValueTypeNames.Bool).Set(True)
