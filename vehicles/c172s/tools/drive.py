"""Recessed cross drives on the panel, mic clip and flap cover."""

import numpy as np
from surfaces import X, Y, Z


def recessed(part, p, angle, radius, metal, name, *, flush=False):
    """Press a tapered recess into the crown, with a dark root and chipped lip."""
    scale = radius / 3.87
    cross = []
    for direction in np.arange(4)*np.pi/2 + angle:
        u = np.cos(direction)*X + np.sin(direction)*Z
        v = np.cross(-Y,u)
        cross.extend(x*u+z*v for x,z in [(2.26,-.46),(2.26,.46),(1.33,.46),(.68,.68),(.46,1.33)])
    key = np.array(cross)
    spoke = key/np.linalg.norm(key,axis=1,keepdims=True)
    face = part(metal, name + "/Fasteners")
    profile = ((.36,3.65),(1.71,3.87),(2.22,3.61),(2.39,3.2))
    if flush:
        # Countersunk heads sit within the nylon ring on the grey sheet.
        profile = ((.10,2.65),(.94,3.23),(1.69,3.86),(2.06,3.81),(2.31,3.2))
    rings = [p+scale*(r*spoke-h*Y) for h,r in profile]
    rings.extend(p+scale*(r*key-h*Y) for h,r in ((2.48,1.086),(2.31,1.),(.79,.6)))
    face.loft(rings)
    part("HardRubber","DriveSockets/Fasteners").loft(
        [p+scale*(factor*key-h*Y) for factor,h in ((.606,.78),(.613,.897))])
    for i in (1,7,11,16):
        q = p + scale*(1.066*key[i]-2.49*Y)
        part("Brushed","DriveNicks/Fasteners").bar(q,q+.35*scale*spoke[i],.092*scale,5,tip=.028*scale)
