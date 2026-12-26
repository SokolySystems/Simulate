"""Small exposed finishes, shaped on the existing facets. All wheel profiles in mm."""

import numpy as np
from skin_mesh import Cast, grid
from surfaces import X, Y, Z, unit


def sidewall(group, nose):
    """Raised mould rings and abraded shoulder on the rolling tyre. No logotype."""
    # Use the same facet pitch as the casing. Match each contact
    # point to its own section before applying the in-flight wheel pose.
    if nose:
        x = [51.6,55.7,58.4,59.65,58.7,57.8,52.6,43,33,22]
        r = [86,99,111,121,132,139,151.8,162.6,169.6,174.9]
        lands, count = (98, 125), 72
    else:
        x = [66.4,75.4,79.15,74.4,69.7,61,55.2]
        r = [89,135,165.7,186.4,201.1,211.8,216.2]
        lands, count = (139, 177), 56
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
