"""One thermoformed windscreen with paired wing cutouts (56-10-00, figure 201)."""

import numpy as np
from airframe_map import map_point
from canopy import surround
from skin_foils import CAP_EDGE, wing_row
from skin_mesh import grid, patch, stud
from skin_windows import print_border
from surfaces import Mesh, X, Y, Z, triangles, unit

TURN = 16
POST = 11


def profile(y):
    """Centre meridian from the POH, leveling view and photo tangencies, metres."""
    t = (.944 - y) / .657
    return .403 + .4225*t + t*(1-t)*(.446 - .033*(1-t))


def notch(post):
    """Share the root polygon including every tangent break along the rubber."""
    wing = map_point("wing", wing_row(CAP_EDGE, "Flap"))
    wing[:, 0] -= .001
    low = wing[16:9:-1]
    run = np.empty((17, 3))
    run[:9:2] = low[:5]
    run[1:8:2] = .5*(low[1:5] + low[:4])
    run[9:12] = np.linspace(low[4], low[5], 4)[1:]
    run[12:15] = np.linspace(low[5], low[6], 4)[1:]
    run[-2:] = [.5*(low[-1] + post), post]
    return run, wing[16:22]


def wrap(sill, post):
    """Loft the front and cheek on a common grid, terminating at the wing nose."""
    lower, upper = notch(post[-1])
    base = sill[:TURN+1]
    radius = base[:, 0] / base[-1, 0]
    # The outer columns carry the tighter radius at the coaming into the bend.
    x = radius * upper[0, 0]
    weight = (.944 - base[:, 1]) / (.944 - base[-1, 1])
    end = np.column_stack((x, .532 + weight*(upper[0, 1] - .532),
                            profile(.532) + weight*(upper[0, 2] - profile(.532)) + .070*weight*(1-weight)))
    rows = []
    for i, t in enumerate(np.linspace(0, 1, POST+1)):
        fore = (1-t)*base + t*end
        bow = profile(.944-.412*t) - ((1-t)*.403+t*profile(.532))
        fore[:, 2] += bow*(1-weight)
        side = (1-t)*sill[TURN:] + t*lower
        side += np.linspace(0, 1, len(side))[:, None]*(post[i] - side[-1])
        # The broad front rolls into an almost planar hanging cheek. Ease the
        # wrap to zero at both fixed boundaries without moving a seal vertex.
        rise = 4*t*(1-t)
        fore[:, 1] += .023*rise*weight
        fore[:, 2] += .011*rise*weight
        side[:, 1] += .023*rise*np.linspace(1, 0, len(side))**2
        side[:, 2] += .011*rise*np.linspace(1, 0, len(side))**2
        row = np.vstack((fore, side[1:]))
        if 0 < i < POST:
            for _ in range(3):
                region = row[TURN-5:TURN+6]
                region[1:-1] += .22*np.diff(region, n=2, axis=0)
            # Round into the coaming without setting the first course
            # behind the tangent to the second. Keep both notch ends fixed.
            if i == 1:
                span = np.arange(TURN)
                row[:TURN,1] += .0012*np.exp(-((span-13.8)/2.1)**2)
        rows.append(row)
    # Across the upper flank the last meridian follows the full foil radius.
    for t, corner in zip([.15, .33, .54, .76, 1.], upper[1:]):
        y = .532 + t*(upper[-1, 1]-.532)
        z = profile(y) + t*(upper[-1, 2]-profile(upper[-1, 1]))
        rows.append(np.column_stack((x, y+weight*(corner[1]-y), z+weight*(corner[2]-z)+.070*(1-t)*weight*(1-weight))))
    # Carry the knuckle up to the header without a reverse turn.
    x = rows[POST][:TURN,0]
    rows[POST][:TURN,2] += .00045*np.exp(-((x-.514)/.030)**2)
    return rows


def glazing(old):
    """Use common vertex indices around each turn. Leave both notches open."""
    half = wrap(old[0, 32:], old[:POST+1, -1])
    rows = [np.vstack((r[:0:-1]*[-1, 1, 1], r)) for r in half]
    faces = []
    start = 0
    for row, above in zip(rows, rows[1:]):
        i = start + (len(row)-len(above))//2 + np.arange(len(above))
        start += len(row)
        j = start + np.arange(len(above))
        faces.extend(triangles(i[:-1], j[:-1], j[1:], i[1:]))
    panel = Mesh()
    panel.add(np.vstack(rows), faces)
    right = np.vstack((half[POST][:TURN:-1], [r[TURN] for r in half[POST:]]))
    jamb = np.array([r[-1] for r in half[:POST+1]])
    bend = np.array([r[TURN] for r in half[:POST+1]])
    rim = np.vstack((jamb[:-1], right[:-1]))
    loops = dict(screen=np.vstack((rim*[-1,1,1], rows[-1], rim[::-1], rows[0][-2:0:-1])),
                 sill=rows[0], header=rows[-1], roofRetainer=rows[-1]+.0015*Z)
    for hand, sign in (("Left", -1), ("Right", 1)):
        for name, path in (("post", np.vstack((jamb, right[1:3]))), ("bend", bend), ("bead", right[2:])):
            loops[name+hand] = path*[sign,1,1]
    return panel, rows, loops


def crown(assembly, old, loops):
    """Close the cabin between the cap, top strap and the first existing roof bay."""
    trim = assembly.meshes["Airframe/CabinTrim"]
    front = loops["header"]
    rear = old[-1, 11:54]
    # Triangulate the side returns in elevation and the roof in plan.
    patch(trim, np.vstack((front, rear[::-1])))
    for hand, side in (("Left", -1), ("Right", 1)):
        arch = old[-1, 53:] if side > 0 else old[-1, 11::-1]
        rail = old[-2:POST:-1, -1 if side > 0 else 0]
        outline = np.vstack((loops["post"+hand][-3:-1], loops["bead"+hand], arch, rail))
        patch(trim, outline, axes=(1, 2), flip=side < 0)


def retainers(assembly, rows, loops):
    """Bed the edge in rubber, with an outer retainer across the header and posts."""
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
    for hand, sign in (("Left", -1), ("Right", 1)):
        bead = loops["bead"+hand]
        outer("DoorSeal", "RootSeal").sweep(bead, .0034, X, 8)
        path = loops["post"+hand]
        tangent = unit(np.gradient(path, axis=0))
        along = unit(np.cross(tangent, X))
        n = sign*unit(np.cross(along, tangent))
        surround(outer("WhitePaint"), path, along, n,
                 [(-.008, -.002), (-.008, .001), (.002, .002), (.002, -.002)])
        surround(outer("DoorSeal"), path, along, n,
                 [(.001, -.002), (.001, .0015), (.004, .001), (.004, -.002)])
    top = rows[-1]
    surround(outer("WhitePaint"), top, np.tile(Y, (len(top),1)), np.tile(Z, (len(top),1)),
             [(-.018, -.002), (-.018, .0015), (.009, .002), (.009, -.004)])
    for s in np.linspace(-.51, .51, 19):
        stud(outer("Enamel"), top[TURN] + s*X - .007*Y + .0016*Z, Z, .0024)
    band = np.array(rows[-3:])
    u, v = np.gradient(band, axis=(0,1))
    print_border(assembly.group("Airframe", "cabin_exterior")("HeaderBond"), band, unit(np.cross(u,v)))


def install(assembly, glass):
    """Exchange the forming jig for the cut pane. Preserve the other glass batches."""
    original = assembly.meshes["Airframe/CabinGlass"]
    old = original.points[0].reshape(19,65,3)
    pane, rows, loops = glazing(old)
    pane.add(np.vstack(original.points[1:]), np.vstack(original.faces[1:])-len(original.points[0]),
             np.vstack(original.normals[1:]))
    assembly.meshes["Airframe/CabinGlass"] = pane
    crown(assembly, old, loops)
    retainers(assembly, rows, loops)
    glass.update(screen=loops["screen"], windscreen=loops)
