"""Door card hardware, in aircraft axes. All parts inherit the leaf hinge."""

import numpy as np
from surfaces import FINISHES, RELIEF, X, Y, Z
from trim_section import section

AXES = (Y, -X, Z)


def armrest(leaf, side, door):
    """Sweep a cupped latch escutcheon into the reveal of the moulded pull."""
    # Station, inboard face, top, lower tangent and latch hollow in mm.
    # The finger recess drops through the forward roll. The long crease
    # behind the hand well rises again at the aft end of the pull.
    rings = []
    for y, x, top, bottom, hollow in (
            (-514, 488, 93, 63, 0), (-487, 480, 94, 61, 0),
            (-360, 470, 99, 54, 0), (-165, 458, 108, 42, 0),
            (-22, 451, 111, 38, 0), (-9, 448, 110, 37, 0),
            (-4, 446, 104, 36, 0), (12, 444, 103, 35, 10),
            (84, 441, 103, 33, 15), (119, 439, 103, 29, 17),
            (164, 438, 104, 23, 18), (180, 438, 102, 20, 20),
            (193, 439, 95, 16, 18), (208, 441, 81, 14, 6),
            (219, 437, 78, 13, 3), (222, 432, 84, 12, 2),
            (225, 426, 108, 12, 0), (228, 419, 130, 14, 0),
            (230, 416, 135, 18, 0)):
        h = top + door.crown - 278
        b = bottom + door.crown - 278
        a = min(x+13, 495.5)
        mid = .5*(498+a)
        profile = [(509,h+1), (498,h+1), (mid+0.34*(498-a), h-hollow),
                   (mid,h-hollow-2), (mid-.33*(498-a),h-hollow),
                   (a,h), (x+4,h-.8), (x+1,h-4), (x,h-11),
                   (x+4,b+9), (x+8,b+2), (x+13,b), (508,b)]
        # The cheek sweeps forward on the inboard side of the release.
        # Keep the back at the seam so the heel passes the fixed stile.
        lead = np.clip((y-216)/14, 0., 1.)
        ring = []
        for u,z in profile:
            reach = lead*(max(0., 477-u)**2*.012 + 29)
            # Roll the nose back down to the wall at the dish.
            drop = 27*lead*np.clip((u-425)/72, 0., 1.)*np.clip((z-b)/(h-b), 0., 1.)
            ring.append((side*u, door.along(y)+reach, z-drop))
        rings.append(ring)
    rows = .001*np.array(rings)
    section(leaf("CardVinyl", "Armrest"), rows)
    # Pressed witness just below the rounded shoulder, easing out
    # before the release dish. It moves with the moulding.
    witness = .83*rows[1:12, 8] + .17*rows[1:12, 9]
    leaf("PressLine", "ArmrestLine").sweep(witness, .00078, X, 5)
    # Black lever emerges through the back wall of the hollow.
    pin = side*.492*X + .001*door.along(110)*Y + .001*(door.crown-178)*Z
    leaf("WindowTaupe", "LatchCup").revolve(pin,-side*X,[
        (-.013,.013), (.002,.012), (.003,.010), (.001,.008)],12)
    leaf("HardRubber").bar(pin, pin-.005*side*X, .008, 10)
    nose = pin - side*.057*X + .121*Y - .005*Z
    leaf("BluedSteel").bar(pin, nose-.014*Y, .0056, 10, .009)
    leaf("Yoke","Latch").box(nose,(.041,.029,.022),.009,3,AXES,.004)


def window(leaf, side, door):
    """Top hinge, folded stay and lower cam latch (IPC 56-30-00, 0399)."""
    out = side*X
    p = .001*(515*out + door.along(-110)*Y + (door.crown+9)*Z)
    leaf("Brushed","WindowStriker").box(p-.005*Z,(.059,.029,.0035),.001,1,AXES)
    leaf("WindowTaupe","CamPlate").box(p+.019*out+.010*Z,(.034,.023,.029),.007,2,AXES)
    leaf("AnodizedBlack").bar(p+.013*Z+.010*out, p-.012*out+.013*Z, .009, 10)
    leaf("HardRubber","WindowCatch").box(p+.025*Y+.016*Z-.014*out,
                                         (.062,.014,.014),.005,2,AXES,.002)
    # Stowed stay beside the aft stile, below the hinge line.
    foot = .512*out - .518*Y + .421*Z
    stay = leaf("Brushed","Stay")
    stay.bar(foot-.005*out,foot+.028*out,.006,10)
    stay.box(foot+.074*Z,(.012,.003,.157),.004,1,AXES)
    stay.box(foot+.087*Z+.004*out,(.012,.003,.137),.004,1,AXES)
    stay.bar(foot+.150*Z-.004*out,foot+.150*Z+.018*out,.004,8)


def pocket(leaf, side, door):
    """Open-topped map sleeve with a turned front edge and scuffed kick strip."""
    rows = []
    for y, depth in ((-488, -2), (-477, 4), (-451, 12), (-350, 17),
                     (-120, 19), (105, 15), (190, 8), (234, 4), (246, 0)):
        top = 496-depth
        profile = [(top,-150), (top-1,-156), (483,-312), (485,-338),
                   (490,-333), (top+4,-156), (top+4,-150)]
        rows.append([(side*x,door.along(y),z+door.bottom+368) for x,z in profile])
    section(leaf("CardVinyl","LowerPocket"), .001*np.array(rows))
    leaf("WindowTaupe","LowerWelt").sweep(.001*np.array(rows)[:,0],.0022,Z,6)
    scuff = []
    for y,h in ((-479,1),(-440,9),(-182,13),(72,15),(176,12),(246,5),(258,1)):
        scuff.append([(side*x,door.along(y),door.bottom+z) for x,z in
                      [(476,21),(477,21+h),(482,22+h),(481,19)]])
    section(leaf("ShoeWear","Skid"),.001*np.array(scuff))


def hardware(leaf, side, door, rims):
    """Fold the aft edge over the card return and carry the bolt and stop spring."""
    out = side*X
    hand = "Right" if side > 0 else "Left"
    flange = rims["flange"+hand]
    edge = flange[flange[:,1] < flange[:,1].min()+.004]
    j = edge[np.argsort(edge[:,2])]
    y = door.rear*.001
    rows = []
    for h in (-.285,-.185,.04,.141,.22,.297,.451,.562):
        x = side*np.interp(h,j[:,2],j[:,0])
        rows.append([(side*u,y+v,h) for u,v in (
            (.512 if h<.255 else .521,.004), (x+.009,.004),
            (x+.009,-.002), (x+.006,-.002), (x+.004,.0002), (.514,.0002))])
    section(leaf("CardVinyl","EdgeReturn"),rows)
    seal = np.array(rows)[:,3] + .001*out + .0018*Y
    leaf("GlazingRubber","EdgeSeal").sweep(seal,.003,X,6)
    bolt = .517*out+(y+.00145)*Y+.141*Z
    leaf("Brushed","BoltFace").box(bolt,(.029,.003,.059),.004,2)
    leaf("HardRubber","BoltSlot").box(bolt-.0018*Y,(.022,.001,.014),.003,1)
    leaf("StrikeSteel","Bolt").box(bolt-.0029*Y,(.017,.0025,.009),.002,1)
    # Compact spring strip turning out to the lower hinge pin, Fig 02,
    # detail A of 52-10-00. Shown at rest, without modelling spring load.
    from skin_doors import PIN, PIN_HEIGHTS
    pin = PIN*[side,1,1] + (PIN_HEIGHTS[-1]-.026)*Z
    stop = leaf("StrikeSteel","CheckArm")
    stop.bar(pin-.004*Z,pin+.005*Z,.005,10)
    stop.sweep([pin, pin-.024*Y-.004*out, pin-.061*Y-.005*out,
                pin-.076*Y-.011*out, pin-.084*Y-.019*out],
               .001,Z,section=[(-1.3,-5),(1.3,-5),(1.3,5),(-1.3,5)])
    leaf("Enamel","StopFoot").box(pin-.081*Y-.018*out,(.015,.035,.006),.002,1)


def fittings(leaf, side, door, rims):
    """Install the mirrored pressed door assemblies. Port detail follows 0399."""
    armrest(leaf,side,door)
    pocket(leaf,side,door)
    window(leaf,side,door)
    hardware(leaf,side,door,rims)
    # Keep the finishing cups on the moving side of the parting line.
    # Measure the leading fasteners aft from the raked flange.
    for x,y,z in ((502,door.along(213),277),(502,door.front(217)-28,217),
                  (503,door.front(136)-25,136),(499,door.front(-29)-62,-29),
                  (502,door.along(-476),184),(498,door.along(-478),-111),
                  (484,door.along(167),-340)):
        p = .001*np.array([side*x,y,z+door.crown-278])
        n = -side*X
        leaf("Brushed","Cups").revolve(p,n,[(-.002,.005),(.001,.0055),
             (.0018,.0042),(.0008,.0025),(-.002,.0025)],9,True)
        leaf("Fasteners").bar(p-.001*n,p+.0012*n,.0029,9)
        leaf("Retainer").bar(p+.0013*n-.002*Y,p+.0013*n+.002*Y,.0004,5)


FINISHES.update({
    "CardVinyl": ((.788,.758,.659),0.,.393),
    "PressLine": ((.529,.490,.417),0.,.49),
    "ShoeWear": ((.349,.32,.289),0.,.75),
})
RELIEF["ShoeWear"] = ("handled",.016)
