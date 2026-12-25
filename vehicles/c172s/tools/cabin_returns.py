"""Rear glass lower return and rolled centre divider, in the frame of the parcel shelf."""

import numpy as np

from canopy import section
from surfaces import X, Y, Z


def parcel(part, left, right):
    """Continuous rolled return from the existing shelf to both backlight lips."""
    # The fixed tread stops just behind the partition. Join the two
    # hands across the rib with a single run, without doubled end caps.
    rim = np.vstack((left[31:57],right[56:30:-1]))
    tread = np.column_stack((rim[:,0],
                             np.full(len(rim),-1.365),np.full(len(rim),.298)))
    # Preserve the lateral position along the long sloping portions.
    tread[0,0], tread[-1,0] = -.404, .404
    edge = np.stack((tread, rim, rim-.007*Z, tread-.007*Z), axis=1)
    part("Liner","RearDeck").brow(edge,hard_sides=True)


def centre_reveal(part, left, right):
    """Roll the return under the divider, engaging the glazing on either side."""
    from baggage import BOTTOM, INCH
    from cabin_stations import station
    p = (left+right)[np.r_[56:64,0:2]]/2
    p = np.vstack((p, [0.,-1.364,.66]))
    # At FS105 the face of the return is 34 inches above the hold.
    y = np.sort(np.r_[p[:,1],station(105)])
    z = np.interp(y,p[:,1],p[:,2])
    gap = np.interp(station(105),y,z) - (BOTTOM+34*INCH)
    depth = .012 + (gap-.012)*np.exp(-((y-station(105))/.099)**2)
    rings = []
    for j,h,d in zip(y,z,depth,strict=True):
        centre = j*Y+h*Z
        rings.append([centre+u*X+(v-w*d)*Z for u,v,w in [
            (-.035,.002,0.),(-.035,-.004,0.),(-.024,0.,.5),(-.014,0.,1.),
            (.014,0.,1.),(.024,0.,.5),(.035,-.004,0.),(.035,.002,0.)]])
    section(part("Liner","RearDivider"),rings)


def build(part, left, right):
    """Both lips arrive in divider-to-corner order."""
    parcel(part,left,right)
    centre_reveal(part,left,right)
