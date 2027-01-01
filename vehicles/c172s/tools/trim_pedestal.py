"""Formed cover and trim wheel in the installed 172S pedestal.

MM 27-31-00 fig 204 and IPC 27-30-01 fig 01 detail C show the separate
retainer, pointer and wheel. The 0068 and 1828–30 views resolve the two
open slots, worn edges and arrow. The hidden recess depths are inferred.
"""

import numpy as np

from skin_mesh import chain, grid, patch
from surfaces import X, Y, Z, rounded, triangles, unit

# Panel-frame fit to the bead centres, at the reference wheel angle.
WHEEL = np.array([-.04516, .61272, -.23479])
RIM = .07981
BEADS = 24
POINTER = np.array([-.06185, .564, -.235])
SLIDE = unit(Z + .182*Y)
INTO = np.cross(SLIDE, X)

# Height, formed depth at the microphone, width, in millimetres.
DIE = np.array([
    (-582, 570, 158), (-456, 570, 158), (-452.3, 571.9, 158),
    (-438, 580.8, 158), (-436.1, 581.9, 158), (-434, 582, 158),
    (-390, 579, 157), (-302, 567.9, 157), (-236, 574, 157),
    (-178, 589.98, 157), (-161, 592., 157), (-149, 592.6, 157),
    (-146, 594, 156), (-144.6, 596, 155), (-144, 598, 154),
]) * .001


def surface(x, z):
    """Slightly raised left cheek at the trim indicator, measured in 0395 and 0406."""
    front = np.interp(z, DIE[:, 0], DIE[:, 1])
    cheek = np.interp(z, [-.315, -.302, -.268, -.235, -.201, -.178, -.161, -.149],
                      [.56954, .5669, .558, .564, .5702, .584, .592, .5926])
    weight = np.interp(x, [-.081, -.073, -.065, -.054, -.044, -.030], [0., .62, 1., 1., .58, 0.])
    fade = np.interp(z, [-.320, -.302, -.178, -.149], [0., 1., 1., 0.])
    return np.stack(np.broadcast_arrays(x, front + (cheek-front)*weight*fade, z), axis=-1)


def slot(cx, cz, width, height, radius):
    """Subdivide both long runs to follow the two folds in the sheet."""
    x, z = chain(rounded(width, height, radius, 5), pitch=.013, loop=True).T
    return surface(cx + x, cz + z)


def cover(part):
    """A closed shell with two independent drawn wells and a roll on each lip."""
    loops = []
    for z, front, width in DIE:
        u, v = rounded(width, .708 - front, .006, 5).T
        inset = np.interp(z, [-.49, -.452, -.436, -.390], [0., .0029, .0029, 0.])
        flare = np.interp(z, [-.56, -.46, -.35, -.26, -.17], [.011, .010, .009, .006, 0.])
        x = u + .004 + (inset-flare)*np.clip(-u / .068, 0., 1.)
        y = (.708 + front) / 2 + v
        # Feather the cheek into the port return.
        y += (surface(x,z)[:,1]-front) * np.clip(1.-(y-front)/.013, 0., 1.)
        loops.append(np.column_stack([x, y, np.full_like(u, z)]))
    body = part("Crackle", "Pedestal")
    side = np.roll(np.array(loops), -18, axis=1)
    grid(body, side)
    body.cap(loops[0][::-1])
    body.cap(loops[-1])
    outline = np.vstack([side[:, 0], side[::-1, -1]])
    opening = slot(WHEEL[0], -.23085, .0167, .1681, .0067)
    indicator = slot(POINTER[0], POINTER[2], .0069, .0684, .00326)
    guides = [surface(x,z) for x in (-.0679,-.05575,-.035,-.030,.004,.042,.072)
              for z in (-.4523,-.438,-.434,-.39,-.302,-.268,-.236,-.201,-.178,-.161,-.149)]
    patch(body, outline, [opening, indicator], axes=(0, 2), guides=guides)
    for hole, deep in ((opening, True), (indicator, False)):
        centre = np.mean(hole, axis=0)
        rim = (hole-centre)*[.933,1.,.996]+centre+.00063*Y
        if deep:
            # Leave the entire 85.6 mm wheel envelope open behind the
            # shorter visible slot. The lower return undercuts the bevel.
            flare = (hole-centre)*[1.11,0.,1.092]+WHEEL
            flare[:,1] = rim[:,1]+.005
            rear = (hole-centre)*[1.19,0.,1.092]+WHEEL+.006*Y
            bottom = rear+.0807*Y
            grid(body, [hole, rim, rim+.001*Y, flare, rear, bottom], wrap=True)
        else:
            bottom = rim+.012*Y
            grid(body, [hole, rim, bottom], wrap=True)
        patch(body, bottom, axes=(0, 2))
    # Chipped coating along the two rolled corners of the plinth.
    for row, j, start, end in ((6,12,.08,.30),(6,12,.46,.52),(7,12,.1,.46),
                               (7,17,.4,.72),(9,17,.4,.75)):
        a, b = loops[row][j], loops[row+1][j]
        part("Alloy", "RubMarks").bar(a + start*(b-a), a + end*(b-a), .00038, 5, tip=.00014)


def mouldings(mesh):
    """Twenty-four thumb stops on 0713656-1. Keep the parting ridge (1829)."""
    theta = np.array([-1.264, -.948, -.632, -.316, -.036, 0., .036, .316, .632, .948, 1.264])
    r = .00568 * np.cos(theta)
    r[5] += .000012
    n = 16
    around = np.arange(n)*2*np.pi/n
    radial = np.outer(np.cos(around), Y) + np.outer(np.sin(around), Z)
    points = np.outer(.00582*np.sin(theta), X)[:, None, :] + r[:, None, None]*radial
    grid = np.arange(len(theta)*n).reshape(len(theta), n)
    pair = np.roll(grid, -1, axis=1)
    faces = triangles(grid[:-1], pair[:-1], pair[1:], grid[1:])
    last = grid.size
    faces = np.vstack((faces, np.column_stack((pair[0], grid[0], np.full(n, last))),
                       np.column_stack((grid[-1], pair[-1], np.full(n, last+1)))))
    points = np.vstack((points.reshape(-1, 3), -.00582*X, .00582*X))
    for angle in (np.arange(BEADS)+.65)*(2*np.pi/BEADS):
        center = WHEEL + RIM*(np.cos(angle)*Y + np.sin(angle)*Z)
        mesh.add(center+points, faces)


def wheel_wear(mesh):
    """Distance to the mould split and radius, in a material frame that rotates."""
    points = np.vstack(mesh.points) - WHEEL
    mesh.wear.append(np.column_stack((.5+points[:, 0]/.012,
                                     np.linalg.norm(points[:, 1:], axis=1)/.086)))


def wheel(assembly, part, trim_turn):
    """Finger mouldings and exposed turns of the indicator cam."""
    trim = assembly.group(
        "Cabin/Controls/Trim", "cockpit_control",
        [("trim_elevator_turns", WHEEL, -X, trim_turn, False)],
    )
    # The narrow waist runs between all the stops, with the same axial seam.
    profile = [(-3.08, 74.4), (-3.96, 76.43), (-4.32, 78.24),
               (-3.71, 80.28), (-2.18, 81.76), (-.22, 82.20), (0., 82.23),
               (.22, 82.20), (2.18, 81.76), (3.71, 80.28), (4.32, 78.24),
               (3.96, 76.43), (3.08, 74.4)]
    trim("WheelPhenolic", "Yoke").revolve(WHEEL, X, .001*np.array(profile), 96)
    mouldings(trim("WheelPhenolic", "HardRubber"))
    # Only the outer runs of the continuous spiral can clear the pedestal.
    # The pitch and wall profile are estimated from the loose assembly.
    angles = np.linspace(.38, .38 + 6*np.pi, 169)
    reach = np.linspace(.0584, .07265, len(angles))
    shape = np.array([(-2.9, -.95), (-4.57, -.78), (-5.14, 0.),
                      (-4.57, .78), (-2.9, .95)])*.001
    loops = []
    for a, radius in zip(angles, reach, strict=True):
        out = np.cos(a)*Y + np.sin(a)*Z
        loops.append(WHEEL + np.outer(shape[:, 0], X) + np.outer(radius+shape[:, 1], out))
    trim("WheelPhenolic", "Grooves").loft(np.array(loops)[:, ::-1])
    for name in ("Yoke", "HardRubber", "Grooves"):
        wheel_wear(trim("WheelPhenolic", name))
    for sign in (-1, 1):
        # The metal return peeks out of the dark seal at the edge of the slot.
        x = WHEEL[0] + sign*.00757
        part("BrowFelt", "TrimSlot").box((x,.612,-.232), (.00098,.060,.154), .00042, 2)
        edge = part("RimPlate", "GuideEdge")
        # Facing the pilot, on the right side the exposed strip has a broad
        # area of chipped plating at wheel height in 1828, 1829 and 1830.
        side = x-sign*.00072
        layers = []
        for z in (-.304,-.298,-.277,-.256,-.244,-.226,-.211,-.188,-.162,-.157):
            # The port lip is visible only obliquely. Leave a dark step
            # behind the taller inboard return of the casting.
            depth = np.interp(z,[-.304,-.28,-.253,-.235,-.217,-.191,-.157],
                              [.012,.0034,.0037,.0092,.0048,.0105,.012])
            p = surface(side,z) + (.0105 if sign<0 else depth)*Y
            layers.append([p+dx*X+dy*Y for dx,dy in
                           ((-.00057,.0003),(-.00036,0.),(.00036,0.),(.00057,.0003),
                            (.00057,.013),(-.00057,.013))])
        edge.loft(layers)
    pts = np.vstack(edge.points)
    tarnish = np.interp(pts[:,2],[-.30,-.283,-.263,-.25,-.245,-.223,-.213,-.19,-.173,-.16],
                        [.8,.5,.05,.1,.83,1.,.62,.33,.1,.8])
    loss = np.where(pts[:,0]>WHEEL[0],tarnish,1.)
    edge.wear.append(np.column_stack((loss, np.zeros_like(loss))))
    for a, b in ((-.1469, -.153), (-.164, -.179), (-.202,-.214), (-.238,-.264), (-.302,-.314)):
        p = surface(-.03691,a)
        q = surface(-.03691,b)
        part("Sleeve", "SlotWear").bar(p+.0003*Y,q+.0003*Y,.0006,6,tip=.00023)


def scale(assembly, part, fascia, half_travel):
    """Inset indicator with an open sight line at both stops, MM 27-31-00 p212."""
    labels = (
        ("Down", "NOSE\nDOWN", -.0636, -.1692, .016, .0095),
        ("Up", "NOSE\nUP", -.0622, -.3088, .0149, .0091),
        ("Take", "T\nA\nK\nE", -.0694, -.22451, .0053, .02024),
        ("Off", "O\nF\nF", -.0694, -.25034, .00548, .01465),
    )
    for name, words, x, z, w, h in labels:
        path = fascia + "/Placards/Trim" + name
        assembly.display(path, np.zeros(3), w, h, words)
        assembly.stencils[path] = fascia + "/Surround/Pedestal"
        face = assembly.meshes[path]
        pts = face.points[0]
        pts[:] = surface(pts[:,0]+x, pts[:,2]+z) - .00054*Y
        face.normals[0][:] = unit(np.cross(pts[1]-pts[0],pts[3]-pts[0]))
    triangle = np.array([surface(x,z) for x,z in
                         ((-.0714,-.2401),(-.0659,-.23735),(-.0714,-.23465))])
    part("Ivory", "TrimReference").loft([triangle+.00053*Y, triangle-.00052*Y])
    # The drive is positive nose down. The top of the wheel goes
    # forward, the pointer goes up and the tab's trailing edge rises.
    slide = assembly.group(
        "Cabin/Controls/TrimPointer", "cockpit_control",
        [("trim_elevator_pointer", (0,0,0), SLIDE, half_travel, True)],
    )
    axes = X, INTO, SLIDE
    # The index is the painted bent end of a wire, IPC 27-30-01 7A
    # (0713642-3). Show the worn guide through the sight opening. Only
    # the exposed tip and return travel here, on a straight approximation
    # to the spring arc. The cam follower is behind the closed pedestal.
    part("BluedSteel", "IndicatorGroove").box(
        POINTER+.0074*INTO, (.00625,.00283,.067), .00265, 3, axes)
    insert = part("GuideInset", "IndicatorRecess")
    # The dark break in the lining is visible just above the wire on
    # 0395 and 1828. Its extent behind the lever is not resolved.
    insert.box(POINTER+.00525*INTO+.00016*X+.01838*SLIDE, (.0052,.00153,.02896),
               .00125, 3, axes, .00025)
    insert.box(POINTER+.00525*INTO+.00016*X-.01646*SLIDE, (.0052,.00153,.03287),
               .00137, 3, axes, .00025)
    wire_edge = POINTER+.00546*INTO-.00185*X
    insert.bar(wire_edge-.00024*SLIDE, wire_edge+.00428*SLIDE, .00058, 8)
    pts = np.vstack(insert.points) - POINTER
    insert.wear.append(np.column_stack((.5+(pts@SLIDE)/.066, np.ones_like(pts[:,0]))))
    guide = slide("GuidePatina", "Carriage")
    guide.box(POINTER+.00328*INTO-.00052*SLIDE, (.00487,.00215,.0057),
              .00048, 2, axes, .00034)
    # Bent up rather than square at its starboard end. Projection of
    # the coating is 1.9 mm high in the 1828 and 1830 close-ups.
    wire = [(-2.59, 1.13), (.67, 1.13), (1.21, 1.27), (1.63, 1.67),
            (1.82, 2.25), (1.82, 3.75)]
    slide("Selector").sweep([POINTER+.001*(x*X+y*INTO-2.18*SLIDE)
                             for x, y in wire], .000955, SLIDE, 12)
    tab = slide("Cadmium", "Tab")
    tab.box(POINTER+.00214*INTO+.00181*SLIDE, (.00459,.00051,.00083),
            .00029, 2, axes)
    tab.box(POINTER+.00211*INTO+.00095*SLIDE+.00187*X, (.00086,.00054,.00178),
            .00031, 2, axes)
