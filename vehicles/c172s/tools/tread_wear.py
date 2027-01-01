"""Toe casting and heel returns in 0393, 0395, 0406 and 1833.

The two vertex channels are local rub exposure and intensity of service,
both on [0,1]. They move with the individual casting. The co-pilot
treads are less abraded. Do not project a photograph onto the surface.
"""

import numpy as np


def paint(mesh, first, amount, service):
    """Preserve sharp edges and fan centres as separate wear samples."""
    for points in mesh.points[first:]:
        contact = np.clip(amount(points), 0., 1.)
        mesh.wear.append(np.column_stack((contact, np.full(len(points),service))))


def throat(plate, first, pivot, rise, face, service):
    """Chipped crescent below the pads, behind the transverse heel ledge."""
    def exposure(points):
        height = 1000*((points-pivot) @ rise)
        depth = 1000*((points-pivot) @ face)
        return (np.interp(height, [-72,-59,-52,-45,-41,-34], [.12,.19,.34,.684,.54,.16])
                * np.interp(depth, [-7,-2.5],[.09,1.]))
    paint(plate, first, exposure, service)


def block(pedal, p, pitch, frame, row, col, service):
    """The raised centre retains paint while the four corners rub through."""
    across, back, rise = frame
    use = service * (.967-.039*(abs(col)-.5)-.066*row)
    rim = pedal("PedalBlack", "WornEdges")
    first = len(rim.points)
    rim.box(p+.002*back,(pitch-.002,.004,.026),.0035,2,frame,.001,seated=True)

    def annulus(q):
        depth = (q-p) @ back
        return np.interp(depth,[0.,.001,.003],[.965,.635,.12])
    paint(rim, first, annulus, use)

    top = pedal("PedalBlack", "Pads")
    first = len(top.points)
    top.box(p,(pitch-.005,.003,.023),.003,2,frame,.001,seated=True)

    def crown(q):
        x = (q-p) @ across / ((pitch-.005)*.5)
        y = (q-p) @ rise / .0115
        return .05+.47*np.maximum(np.abs(x),np.abs(y))+.111*np.abs(x*y)-.105*y
    paint(top, first, crown, use)


def heel_pad(pedal, centre, axes, port, service):
    """Cast footrest, the two high end fences, and the three worn lands."""
    across, back, up = axes
    heel = pedal("PedalBlack","Heel")
    first = len(heel.points)
    if port:
        centre = centre - .002*back
    heel.box(centre,(.120,.037,.034),.007,4,axes,.004)

    def ledge(q):
        depth = 1000*((q-centre) @ back)
        height = 1000*((q-centre) @ up)
        return (np.interp(height,[-17,0,17],[.27,.14,.645])
                * np.interp(depth,[-18.5,-10.,12.,18.5],[.55,.48,1.,.87]))
    paint(heel, first, ledge, service)
    for sign in (-1,1):
        edge = centre + sign*.0595*across + .003*up
        # The near corner projects past the ribs in 1833.
        rim = [(-30,-12),(-22,-18),(14,-18),(27,-11),(31,12),
               (26,20),(-20,20),(-31,11)]
        loops = [edge+x*across+.001*np.array([b*back+z*up for b,z in rim])
                 for x in (-.002,.002)]
        pedal("Retainer","HeelCheeks").loft(loops)
    ribs = pedal("PedalBlack","HeelRibs")
    for z in (-.009,0,.009):
        first = len(ribs.points)
        ribs.box(centre+z*up-.018*back,(.110,.004,.005),.0015,2,axes,.001)
        paint(ribs, first, lambda q: np.interp((q-centre)@back,[-.020,-.018],[.708,.24]),
              service)
