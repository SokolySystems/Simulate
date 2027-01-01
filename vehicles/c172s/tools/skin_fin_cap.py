"""Beacon shelf of the moulded fixed cap in installed aircraft coordinates."""

import numpy as np


def crest(p):
    """Trace the raised forward crown and distinct step at the lens in 0448/0452."""
    from skin_shoulder import ease
    x,y,z = p.T
    if z.max() < 1.76 or y.min() > -4.9:
        return p
    # Both views show a return just ahead of the base ring, about one
    # lens height. Leave the beacon seat, rear spar and antenna undisturbed.
    forward = ease((y+5.101)/.011)
    shoulder = ease((z-1.771)/.101)
    dz = .0274*ease((-y-4.990)/.103)*forward*shoulder
    # The leading tangent is farther aft below the crown.
    dy = -.0073*ease((z-1.761)/.036)*ease((y+5.018)/.065)
    return np.column_stack([x, y+dy, z+dz])


def form(meshes):
    from skin_features import fair_section
    fair_section(meshes,["Fin"],crest)
