"""Alternate static source knob and countersunk mounting cups in IMG_0068."""

import numpy as np

from drive import recessed
from surfaces import X, Y, Z


def fastener(part, base, angle):
    """Black dished washer and a cross recess cut into the crown."""
    p = .001*np.array(base)
    collar = [(0.,5.35),(.48,5.86),(1.3,5.68),(2.15,5.01),(2.41,4.29),
              (2.27,3.94),(1.88,3.82),(0.,3.82)]
    part("BluedSteel","StaticCup/Washer").revolve(p,-Y,.001*np.array(collar),24,True)
    recessed(part, p, angle, .00387, "FlexNickel", "StaticDrive")


def install(part):
    """Screw and knob centres at the intersection of the older and recent views."""
    fastener(part,(16.9,593.77,-114.10),.41)
    fastener(part,(48.88,593.77,-113.86),-.387)
    base = np.array([.03338,.595,-.11382])
    part("PolishedRod","AlternateShaft").bar(base, base-.0148*Y, .003)
    part("BakeliteOrange","StaticKnob").revolve(base,-Y,.001*np.array([
        (5.2,5.62),(6.1,6.3),(15.56,6.22),(16.48,6.71),(17.22,7.97),
        (17.83,8.39),(19.83,8.38),(20.75,7.96),(21.04,7.44),(21.16,5.17),
        (21.43,4.78),(21.2,4.16)]),32,seated=True)
    part("SatinNickel","StaticButton").revolve(base,-Y,[
        (.02103,.00426),(.02137,.00426),(.02152,.00409),(.02159,.00375)],28,seated=True)
