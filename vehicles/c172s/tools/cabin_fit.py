"""Binding on the surveyed door opening."""

import numpy as np
from canopy import section
from surfaces import X, unit


def door_returns(assembly, rims):
    """Bridge the skin flange to the upholstery, leaving the parting gap on the leaf."""
    for side, tag in ((-1, 'Left'), (1, 'Right')):
        # All coordinates below are taken directly from the new skin rings.
        path = rims['flange'+tag]
        outward = side * X
        normal = unit(np.cross(path, np.roll(path, -1, axis=0)).sum(0))
        tangent = unit(np.roll(path, -1, axis=0) - np.roll(path, 1, axis=0))
        radial = unit(np.cross(normal, tangent))
        # Turn towards the aperture, regardless of path winding.
        if np.mean(np.sum(radial*(path.mean(0)-path), axis=1)) < 0:
            radial = -radial
        part = assembly.group("Cabin/Frame")
        # One binding under the sill and up the hinge stile to the header.
        # The moulded stop owns the full aft jamb, down past the strike.
        start = np.flatnonzero(path[:,2]<-.206)[0]
        turn = np.flatnonzero(path[:,2]>.63)[0] + 6
        lower = np.r_[start:len(path),:turn]
        p = path[lower]
        section(part("WindowTaupe", "DoorBinding"), np.stack([
            p + u*radial[lower] + v*outward for u,v in
            [(-.009,.001),(.002,.001),(.004,-.004),(0.,-.010),
             (-.007,-.012),(-.012,-.006)]],axis=1))
