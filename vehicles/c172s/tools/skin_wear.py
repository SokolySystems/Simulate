"""Small exposed finishes, shaped on the existing facets. All wheel profiles in mm."""

import numpy as np
from skin_mesh import Cast, grid
from surfaces import X, Y, Z, unit


def sidewall(group, nose):
    """Raised mould rings and abraded shoulder on the rolling tyre. No logotype."""
    # The nose section is cut at the same 48 meridians as the sidewall.
    # Main shoulders are 56-sided. Shorten the marks at the tread grooves.
    if nose:
        x = [51.6,55.7,58.4,59.6,58.3,58.,53.,44.,34.]
        r = [86,99,111,121,132,139,152,164,171]
        lands, count = (98, 125), 48
    else:
        x = [66,75,75.51,78.67,75.51,70,62,55]
        r = [89,135,141,165.4,186.5,202,212.8,216]
        lands, count = (139, 177), 32
    ribs = group("MouldRubber", "Ribs/TireSidewall")
    dust = group("WheelDust", "Deposit/TireSidewall")
    for side in (-1, 1):
        for radius in lands:
            row = [(np.interp(radius+d,r,x)+h,radius+d)
                   for d,h in ((1.1,-.25),(.54,.78),(-.43,.82),(-1.05,-.25))]
            ribs.revolve(np.zeros(3), side*X, .001*np.array(row), count, True)
        # IMG_0442, 0430. An interrupted dusting along the side of the
        # tread. Each scuff is inset into one facet, not a floating decal.
        n = 72 if nose else 56
        for j in ([6,8,9,10,11,13,14,15,21,25,26,27,47,50,61] if nose
                  else [1,2,3,4,6,7,8,11,22,26,27,35,44,47,49,54]):
            angle = (j+np.arange(2)+(.0 if side>0 else n//2))*2*np.pi/n
            start, end = np.outer(np.cos(angle),Y)+np.outer(np.sin(angle),Z)
            for k in range(3):
                base = (143 if nose else 192) + 5*k + j%5
                rows = []
                for t,w in ((.05,.4),(.38,1.1+.5*(j%3)),(.72+.08*(j%3),.29)):
                    radius = base + (t-.5)*(j%8-3) + w*np.array([-1.,1.])
                    vec = start+t*(end-start)
                    rows.append(.001*(np.outer(np.interp(radius,r,x)+.42,side*X)
                                      +np.outer(radius+.32,vec)))
                grid(dust,rows,side<0)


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
