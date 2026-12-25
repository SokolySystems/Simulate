"""Continuous rear window return and parcel shelf."""

import numpy as np
from baggage import LEDGE
from surfaces import Z


def perimeter(left, right):
    """Join the two sampled arcs of a single rear pane without a centre bar."""
    return np.vstack((left,right[-2:0:-1]))


def parcel(part, left, right):
    """Fold a single, uninterrupted shelf up to the bottom glazing bead."""
    turn = np.argmin(left[:,2])
    rim = np.vstack((left[turn:],right[-2:turn-1:-1]))
    tread = np.column_stack((rim[:,0],np.full(len(rim),-1.365),
                             np.full(len(rim),LEDGE)))
    tread[0,0],tread[-1,0] = -.404,.404
    edge = np.stack((tread, rim, rim-.007*Z, tread-.007*Z), axis=1)
    part("Liner","RearDeck").brow(edge,hard_sides=True)
