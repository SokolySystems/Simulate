"""Small exposed finishes, shaped on the existing facets. All wheel profiles in mm."""

import numpy as np
from skin_mesh import Cast, grid
from surfaces import Mesh, X, Y, Z, unit


def casing(nose):
    """Free tyre section in mm, from the bead to the centre rib.

    Tangent circles with centres on the equator and on the axis of
    symmetry. The groove depths are measured from the uncut crown.
    """
    radius, width, turn, crown = ((177.5, 59., 53., 77.) if nose
                                  else (222.3, 78.4, 49., 275.))
    sine = (width-turn)/(crown-turn)
    level = radius-crown + (crown-turn)*np.sqrt(1-sine*sine)

    def height(x):
        if x <= crown*sine:
            return radius-crown + np.sqrt(crown*crown-x*x)
        return level + np.sqrt(turn*turn-(x-width+turn)**2)

    if nose:
        bead = [(42,63.5), (49,81), (55,99)]
        cuts = [(56,0),(48,0),(37,0),(26,0),(20,0),(19,3.2),
                (15,3.7),(14,0),(3,0),(2,3.5)]
    else:
        bead = [(53,79), (66,89), (75,135)]
        cuts = [(75.8,0),(69,0),(61,0),(55.2,0),(54,1.8),(52,2.3),
                (51,0),(39,0),(25,0),(24,2.7),(19,2.7),(18,0)]
    # Flat land at the centre groove preserves the specified nose diameter.
    tread = [(x, (radius if nose and x == 3 else height(x)) - depth) for x, depth in cuts]
    return bead + [(width, level)] + tread


def tread(mesh, profile, nose):
    """Bridge from bead to shoulder under the separate rubber sidewalls.

    Keep the uncut section for smoothing at the two exposed shoulders.
    Both faces of each sidewall reach the same shoulder circle.
    """
    original = Mesh()
    original.revolve(np.zeros(3), X, profile, 92, True)
    shoulder = 4 if nose else 5
    last = len(profile) - 1
    keep = np.r_[0, shoulder:last-shoulder+1, last]
    mesh.revolve(np.zeros(3), X, np.asarray(profile)[keep], 92, True)
    normals = original.normals[-1].reshape(-1, 92, 3)
    mesh.normals[-1][:] = normals[keep].reshape(-1, 3)


def sidewall(group, nose):
    """Raised mould rings and abraded shoulder on the rolling tyre. No logotype."""
    # Use the same facet pitch as the casing. Match each contact
    # point to its own section before applying the in-flight wheel pose.
    x, r = np.array(casing(nose)[:9 if nose else 8]).T
    x[:5] += .35
    lands, count = ((98, 125), 92) if nose else ((139, 177), 92)
    ribs = group("MouldRubber", "Ribs/TireSidewall")
    dust = group("WheelDust", "Deposit/TireSidewall")
    for side in (-1, 1):
        for radius in lands:
            row = [(np.interp(radius+d,r,x)+h,radius+d)
                   for d,h in ((.72,-.13),(.27,.26),(-.23,.32),(-.68,-.13))]
            ribs.revolve(np.zeros(3), side*X, .001*np.array(row), count, True)
        # 0442 and 0430. A rubbed edge with varying breadth where
        # road film trails off the tread. Keep the grooves clean.
        theta = 2*np.pi*np.arange(count)/count
        wave = np.sin(3*theta+side)+.48*np.cos(11*theta)+.28*np.sin(20*theta)
        width = np.maximum(.0, 3.4+4.5*wave)
        limits = (162.6 if nose else 211.8) + .85*np.sin(5*theta)
        radial = np.outer(np.cos(theta),Y)+np.outer(np.sin(theta),side*Z)
        rows = []
        for f,h in ((-.16,-.4),(.05,.17),(.48,.2),(.96,.12),(1.1,-.4)):
            radius = limits + (f-.6)*(width+.8)
            axial = np.interp(radius,r,x)
            rows.append(.001*(np.outer(axial+h,side*X)+(radius+h)[:,None]*radial))
        grid(dust,rows,True,True)


def fork_finish(fork, white, heel):
    """Feathered loss on the crown and tow lug, strongest at the starboard joint."""
    chart = Cast(white,0)
    for side in (-1,1):
        for x, radius in ((88,21.5), (91,18.9)):
            fork("JointOil","AxleStain").revolve(np.zeros(3), side*X, .001*np.array([
                (x-1,radius+.55),(x+.2,radius-.05),(x+.28,radius-1.7),(x-1,radius-2)
            ]),28,True)
        for j in range(63 if side>0 else 17):
            # 0442. Patchy exposed primer just below the collar, tapering
            # into short streaks along the blade. No dirt over clean paint.
            z = 150 + 41*np.sin(4.31*j) if j%4 else 27+j*1.85
            y = np.interp(z,[25,62,109,155,195],[-2,-10,-20,-29,-36])+np.sin(j*1.32)*12
            w = .5 + .23*(j%6)
            delta = np.array([[-w,-1],[.1,-1.5],[w,.7],[.27*w,.8],[-.35*w,1.6]])
            delta[:,1] *= .6 + .31*(j%5)
            shape = np.array([chart.point(.001*uv, side,.00032)
                              for uv in delta+[y,z]])
            chip = fork("Patina" if j%5 else "WornCoat","ForkDust" if j%5 else "ForkChips")
            chip.add(shape[::side], [[0,1,2],[0,2,3],[0,3,4]])
        fork("JointOil","KnuckleStain").revolve(.001*heel,side*X,
            [(.017,.0104),(.0194,.009),(.0196,.0065),(.017,.006)],18,True)


def blade_wear(prop, rings):
    """Nicks on the advancing edge visible in 0437. Leave the heel and white tip alone."""
    exposed = prop("WornEdge","EdgeRub")
    for j in range(6,14):
        a,b = rings[j:j+2]
        for k in range(3):
            rows = []
            for t,width in ((.02,.08),(.16,.36),(.27,.12)):
                t += k*.32
                p = a + t*(b-a)
                q = p[7]
                out = unit(q-.5*(p[6]+p[8]))
                rows.append([q+.00023*out+t*(p[6]-q) for t in (width,0)])
            grid(exposed, rows)
