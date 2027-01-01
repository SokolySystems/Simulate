"""Switch-breaker toggles and seats from 0394, 0408 and 0410.

Lengths local to the machined fittings are in mm. WD 24-61-01 Fig 01
gives the branch ratings. The 5 on H1004 can also be read in 0408.
Groove depth, tool radius and the other stamp dies are inferred.
"""

import numpy as np
from panel_print import GLYPHS
from skin_mesh import patch
from surfaces import X, Y, Z, unit


def seat(part, p, index):
    """Toothed lock ring, inner sleeve and dished seat. The pump ring is lighter."""
    n = 32
    phi = np.arange(2*n)*np.pi/n + .037*index
    ring = np.outer(np.cos(phi), X)+np.outer(np.sin(phi), Z)
    edge = 7.33+.245*np.cos(n*phi-.037*n*index)
    socket = part("NutBrass" if index==0 else "Oxide", "Pump/SeatKnurls" if index==0 else "Switch/SeatKnurls")
    profile = [(-3.48,edge),(-.82,edge),(-.55,7.09),(-.55,6.09),(-3.48,6.09)]
    socket.loft([p+.001*(np.asarray(r)[...,None]*ring-d*Y) for d,r in profile],True)
    rim = part("TurnedSteel","Toggle/SeatKnurls")
    rim.revolve(p,-Y,[(d*.001,r*.001) for d,r in (
        (-2.52,6.07),(-.42,6.06),(-.23,5.94),(-.15,5.63),(-.06,5.54),
        (.18,5.27),(.16,5.12),(.07,4.94),(-.24,3.31),(-.71,2.76),(-2.52,2.76))],24,True)
    # A dark recess behind the ball, proud of the angled label sheet.
    part("BluedSteel","Socket/SeatKnurls").revolve(p,-Y,[
        (-.00108,.00329),(-.00064,.00314),(-.00065,.00248),(-.00123,.00234)],18,True)


def die(text, u, v, pos):
    """Closed positive strokes with clockwise islands inside a 0."""
    width = sum(GLYPHS[ch][0]+3 for ch in text)-3
    left = -.5*width
    for ch in text:
        glyph, source = GLYPHS[ch]
        loops = []
        for j, row in enumerate(source.split("/")):
            points = np.fromstring(row,sep=" ").reshape(-1,2)
            x,z = ((points + [left,-10])*[.135,-.135]).T
            area = (x*np.roll(z,-1)-z*np.roll(x,-1)).sum()
            rim = pos+.001*(np.outer(x,u)+np.outer(z,v))
            loops.append(rim if (area>0)==(j==0) else rim[::-1])
        left += glyph+3
        yield loops


def bat(lever, centre, vector, text):
    """Turn an undercut at the tip and cut the recessed ampere stamp."""
    d = unit(vector)
    h = 1000*np.linalg.norm(vector)
    u = unit(X-X.dot(d)*d)
    v = np.cross(d,u)
    basis = np.array([u,v]).T
    angles = np.arange(22)*np.pi/11
    ring = np.outer(np.cos(angles),u)+np.outer(np.sin(angles),v)
    profile = ((-1.05,1.86),(.46,2.19),(1.42,2.20),(h-2.57,3.14),(h-2.31,3.17),
               (h-2.18,3.075),(h-2.09,3.15),(h-.88,3.155),(h-.28,2.975),(h,2.60))
    sections = [centre+.001*(a*d+r*ring) for a,r in profile]
    lever.loft(sections,caps=False)
    lever.cap(sections[0][::-1])
    glyphs = list(die(text,u,v,centre+vector))
    patch(lever,sections[-1],[r[0] for r in glyphs],axes=basis,chart_scale=8.)
    for loops in glyphs:
        floors = [rim-.000113*d for rim in loops]
        for edge,floor in zip(loops,floors,strict=True):
            lever.loft([edge,floor],caps=False)
        patch(lever,floors[0],floors[1:],axes=basis,chart_scale=8.)
        for island in loops[1:]:
            patch(lever,island,axes=basis,chart_scale=8.)


def lock_ring(ring,c,i):
    """Serrations peep out from behind each hex, especially under GPS1."""
    a = np.arange(60)*np.pi/30+.042*i
    unit_rim = np.outer(np.cos(a),X)+np.outer(np.sin(a),Z)
    r = 7.65+.24*np.cos(30*(a-.042*i))
    ring.loft([c+.001*(np.asarray(rho)[...,None]*unit_rim-h*Y)
               for h,rho in ((-.06,r),(.79,r),(1.01,7.41),(1.01,6.46),(-.06,6.46))],True)
