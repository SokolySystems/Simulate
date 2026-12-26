"""Upper seat trim, overhead harness exits and loose rear belt fittings in 0399–0400."""

import numpy as np

from cabin_stations import FLOOR
from seat_trim import AHEAD, UP, BACK_SEAMS, leather
from surfaces import Mesh, X, Y, Z, rounded, unit
from windscreen_trim import bezier


def shoulder_welts(part, centre):
    """Sew the two long shoulder joins on each side of the centre bolster."""
    half = (.4125, .2525)
    weld = -.084

    def stitch(u, v, gauge):
        x, h, pad = leather(u, v, weld, half, False)
        edge = np.clip(1-(half[1]-v)/.054, 0., 1.)
        depth = .0695 - .051*(1-np.sqrt(1-edge*edge)) + pad
        path = centre - np.outer(x,X) + np.outer(h,UP) + np.outer(depth,AHEAD)
        part("Piping","ShoulderWelt").sweep(path,gauge,AHEAD,6)

    for side in (-1, 1):
        # Turn at the top of the pleats on the actual seat pattern.
        # Pick up its easing at both the weld and the shoulder radius.
        inner, _, outer = BACK_SEAMS
        for seam in (inner, outer):
            v = np.r_[weld+.0055,weld+.011,np.linspace(weld+.017,.192,14),.204,.211]
            stitch(np.full_like(v,side*(seam+.0055)),v,.00125)
        u = np.linspace(inner+.0055,outer-.0055,15)
        stitch(side*u,np.full_like(u,weld+.0055),.00115)


def lap_joint(assembly, part, datum):
    """Span the central bolster with one length of web between the two lap fittings."""
    # Both tails on the cushion belong to the same web. Route the whole
    # named strap here so there is no second run buried inside the foam.
    key = "Cabin/RearBench/Webbing"
    assembly.meshes[key] = Mesh()
    arch = bezier([(.159,-.868,-.230),(.140,-.868,-.207),
                   (.084,-.854,-.201),(.006,-.854,-.201)], 11)
    end = bezier([arch[-1],(-.065,-.854,-.201),(-.166,-.859,-.209),
                  (-.196,-.853,-.242)], 12)
    path = np.vstack((arch, end[1:]))
    part("Webbing").sweep(path, 1., Y, section=rounded(.044,.0036,.0014,2))
    for side, index in ((1,0), (-1,-1)):
        p = datum + path[index]
        u = unit(side*X - .72*Z)
        v = np.cross(u,Y)
        part("Brushed","LapSlide").box(p-.026*u+.004*Z,(.022,.039,.004),
                                       .0018,2,(u,Y,v))
        part("BlackGloss","LapTongue").box(p+.014*Z, (.043,.048,.017),
                                           .008,3,(u,Y,v),.003)


def upper_harness(part):
    """Turn the stamped tongue over the doubled webbing at the rear shoulder loops."""
    for side in (-1,1):
        offset = .096 if side < 0 else 0.
        c = np.array([side*(.240+offset),-.889,FLOOR+.502])
        axis = unit(-side*.17*X-.35*Y+Z)
        across = unit(np.cross(Y,axis))
        normal = np.cross(axis,across)
        centre = c+.020*axis
        part("AnodizedBlack","TongueBar").bar(
            centre-.022*across,centre+.022*across,.0032,10)
        for sign in (-1,1):
            corner = centre+sign*.021*across
            part("AnodizedBlack","TongueBar").bar(corner,corner-.017*axis,.0026,8)
        # A short sewn loop runs from the slider back onto the shoulder web.
        line = bezier([centre+.003*normal,c+.037*axis+.004*Y,
                       c+.056*axis-.004*Y,c+.072*axis-.010*Y],8)
        part("Strap","BeltFold").sweep(line, 1., across, section=rounded(.036,.004,.0016,2))
        for q in line[4:6]:
            a = q + .002*normal
            part("Piping","WebStitch/Weave").bar(a-.016*across,a+.016*across,.00055,6)


def slot_axis(x):
    """Slot centreline in plate coordinates, mirrored about the screw line."""
    return -.022 + .0182*(abs(x)-.004)/.0607


def plate(x, y, height):
    """World surface shared by the cover, webbing, slot returns and screw heads."""
    z = .7439 + .522*y + .0081*(x/.0647)**2 + height
    z -= .006*np.maximum(0.,-x/.0647)**2
    return np.stack((x-.0145, y-.4207, z),axis=-1)


def fan(assembly):
    """Route the crossed overhead runs to the moving guides, preserving the lap webs."""
    key = "Cabin/FrontSeats/Strap"
    original = assembly.meshes[key]
    part = assembly.group("Cabin/FrontSeats")
    assembly.meshes[key] = Mesh()
    assembly.meshes[key+"Warp/Weave"] = Mesh()
    profile = rounded(.045,.0036,.0014,2)
    # The seat cutter supplies the lower run and the carriage position.
    # Only the shoulder web starts overhead. Lap belts remain on the seat.
    # Mesh.loft emits the swept strip and two end faces as one group.
    for i in range(0,len(original.points),3):
        points = original.points[i]
        if points[:,2].max()<.4:
            for j in range(i,i+3):
                faces = original.faces[j]
                part("Strap").add(original.points[j], faces-faces.min(), original.normals[j])
            continue
        path = points.reshape(-1,len(profile),3).mean(1)
        port = path[-1,0]<0
        x = .030 if port else -.033
        start = plate(x,slot_axis(x),.006) - assembly.origins[key]
        # The near belt crosses ahead of the other in 0399. Keep space
        # between the broad faces, including at the forward detent.
        guide = np.flatnonzero(path[:,2] < (.30 if port else .245))[0]
        # Lead vertically through the aperture before the diagonal run.
        if not port:
            # Bear on the forward inside edge of the oblique guide.
            path[guide] = path[guide] + .013*X + .015*Y
        path[0] = start + .004*Z
        path[1:guide] = np.linspace(start-.018*Z,path[guide],guide-1,endpoint=False)
        through = np.arange(len(path))[:,None]
        twist = np.clip((guide-through)/(guide-1),0.,1.)
        # Feed the port length ahead of the opposite web as both
        # leave the V. Unwind to the guide axis before the shoulder.
        arc = np.sin(np.pi*twist)
        path += (.015 if port else -.015)*arc*Y
        axis = X + twist**4*(.30 if port else -.30)*Y
        part("Strap").sweep(path, 1., axis, section=profile)
        for offset in (-.008,.008):
            stripe = rounded(.007,.0042,.0005,2)+[offset,0]
            part("StrapWarp","StrapWarp/Weave").sweep(path,1.,axis,section=stripe)


def build(assembly):
    """Dress the bench above the cushion, leaving the seat and carriage geometry intact."""
    fan(assembly)
    part = assembly.group("Cabin/RearBench")
    datum = (FLOOR+.536)*Z
    shoulder_welts(part, datum + [0.,-1.054,-.020])
    lap_joint(assembly, part, datum)
    upper_harness(part)
