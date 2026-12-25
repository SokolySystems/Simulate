"""One thermoformed windscreen with paired wing cutouts (56-10-00, figure 201)."""

import numpy as np
import skin_shoulder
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
    low[-1] = low[-2] + (low[-1]-low[-2])*.94
    run = np.empty((17, 3))
    run[:9:2] = low[:5]
    run[1:8:2] = .5*(low[1:5] + low[:4])
    run[9:12] = np.linspace(low[4], low[5], 4)[1:]
    run[12:15] = np.linspace(low[5], low[6], 4)[1:]
    run[-2:] = [.5*(low[-1] + post), post]
    return run, wing[16:23]


def wrap(sill, post):
    """Loft the front and cheek on a common grid, terminating at the wing nose."""
    lower, upper = notch(post[-1])
    sill = sill - skin_shoulder.allowance()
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
            # Reduce spring-back next to the wing by 3 mm at mid-height.
            row[:,1] -= .003*rise*np.exp(-((np.arange(len(row))-15)/5)**2)
            if i == 1:
                span = np.arange(len(row))
                row[:,1] += .00245*np.exp(-((span-13.8)/2.1)**2)
            row[-1] = post[i]
        rows.append(row)
    # Fan the courses into the rounded nose. The lip is the minimax
    # intersection of the cabin rays subject to the surveyed root section.
    # Travel measured along the flank avoids a change of speed at the nose.
    arc = np.r_[0,np.cumsum(np.linalg.norm(np.diff(upper,axis=0),axis=1))]
    for t, corner in zip(arc[1:]/arc[-1], upper[1:]):
        y = .532 + t*(.338-.532)
        z = profile(.532) + (.813-profile(.532))*t + .026*t*(1-t)
        rows.append(np.column_stack((x, y+weight*(corner[1]-y),
                    z+weight*(corner[2]-z)+.070*(1-t)*weight*(1-weight))))
    rows[-1][:,1:] = upper[-1,1:]
    skin_shoulder.shape(rows)
    # Fair the meridians over the knuckle, with the notch and sill clamped.
    for _ in range(6):
        for k in range(8, len(rows)-1):
            a,b,c = (r[:TURN] for r in rows[k-1:k+2])
            u,v = np.linalg.norm(b-a,axis=1),np.linalg.norm(c-b,axis=1)
            b[:,1:] += .37*((a-b)*v[:,None]+(c-b)*u[:,None])[:,1:]/(u+v)[:,None]
    return rows


def _form_jamb(old):
    """Leave the door cut untouched. Roll the cheek into a 40 mm lower corner."""
    post = old[:POST+1,-1].copy()
    sill = old[0,32:].copy()
    # The tangent lines meet at the old corner. Centre the joining circular
    # arc on the angle bisector in elevation, where the cheek is nearly flat.
    z = np.linspace(.316, .648, POST)
    post[1:,1] = .4082 - .205*(z-.281) - .093*(z-.281)**2
    post[1:,2] = z
    post[1:,0] = .552 - .009*((z-.281)/.367)**1.6
    foot = sill[-1]
    f = unit(sill[-3]-foot)
    u = unit(post[1]-foot)
    half = .5*np.arccos(f@u)
    center = foot + unit(u+f)*.040/np.sin(half)
    t = .040/np.tan(half)
    ray = np.linspace(foot+t*f-center, foot+t*u-center, 4)
    arc = center + .040*unit(ray)
    sill[-3:] = arc[:3]
    post[:2] = arc[2:]
    # A continuous change of slope around the coaming rather than the
    # sequence of small flats left by the old transverse section stations.
    for _ in range(6):
        sill[10:26] += .25*np.diff(sill[9:27], n=2, axis=0)
    # The head-on and side plates put the shoulder further forward. Fair
    # the centre and shoulder separately and fade out before the jamb radius.
    i = np.arange(29)
    shoulder = np.exp(-((i-17)/5)**2)
    sill[:29,1] += .010*np.exp(-(i/9)**2) + .017*shoulder
    sill[:29,2] += .006*(1+1.6*(i/10)**2)*np.exp(-(i/10)**4)-.007*shoulder
    return sill, post


def _apron(assembly, old, sill, post):
    """Pair the cut, deck and side-wall rims, preserving the door opening."""
    sign = np.array([-1,1,1])
    src = np.vstack((old[0,32:],old[1:POST+1,-1]))
    dst = np.vstack((sill,post[1:]))
    for name in ('CabinWhite','NoseCowlingWhite','WindowSurrounds/WhitePaint','WindowSurrounds/DoorSeal'):
        sheet = assembly.meshes.get('Airframe/'+name)
        if sheet is None:
            continue
        for p in sheet.points:
            ix = np.flatnonzero((p[:,1]>.22)&(p[:,2]>.22)&(p[:,2]<.68))
            if not len(ix):
                continue
            q = p[ix].copy()
            side = np.where(q[:,0:1]<0,sign,1.)
            q *= side
            # Carry the outer foot gasket and metal strip across the corner.
            trim = name.startswith('Window')
            rim = src[:33] if trim else src
            distance = np.linalg.norm(q[:,None]-rim,axis=2)
            j = distance.argmin(1)
            take = distance[np.arange(len(j)),j] < (.011 if trim else .00001)
            shift = (dst-src)[j[take]]
            if trim:
                shift += skin_shoulder.allowance()[j[take]]
            p[ix[take]] += side[take]*shift


def _tangent(a, axis):
    """Derivative of the local quadratic through unequal chord stations."""
    a = np.moveaxis(a,axis,0)
    d = np.diff(a,axis=0)
    h = np.maximum(1e-9,np.linalg.norm(d,axis=-1,keepdims=True))
    v = d/h
    middle = (h[:-1]*v[1:]+h[1:]*v[:-1])/(h[:-1]+h[1:])
    t = np.concatenate((2*v[:1]-middle[:1],middle,2*v[-1:]-middle[-1:]))
    return np.moveaxis(t,0,axis)


def _form_normals(rows):
    """Use the tangent planes of the forming curves across the common knuckle."""
    lower = np.array(rows[:POST+1])
    middle = np.array([r[(len(r)-33)//2:(len(r)+33)//2] for r in rows])
    a = _tangent(lower,0)
    a[:,TURN:-TURN] = _tangent(middle,0)[:POST+1]
    n = unit(np.cross(a,_tangent(lower,1)))
    top = unit(np.cross(_tangent(middle,0),_tangent(middle,1)))
    return np.vstack((n.reshape(-1,3),top[POST+1:].reshape(-1,3)))


def _roll_corner(wall, grid):
    """Re-space the first bay where the rounded sill turns onto the post."""
    # A line from the old first station to the post cuts across the new
    # opening. Carry the joint and its wall-side support under the arc.
    hand = np.sign(grid[0,-1,0])
    joint = grid[1,-1].copy()
    grid[1,-5:,1:] = [[.592,.291], [.556,.281], [.516,.271], [.475,.265], [.435,.257]]
    grid[1,-2:,0] = hand * np.array([.553,.555])
    offset = 0
    for p,f in zip(wall.points, wall.faces):
        end = np.linalg.norm(p-grid[0,-1],axis=1) < 1.e-6
        start = np.linalg.norm(p-joint,axis=1) < 1.e-6
        edges = f-offset
        adjacent = edges[end[edges].any(1) & start[edges].any(1)]
        if len(adjacent):
            support = adjacent[~(start | end)[adjacent]].item()
            p[support] = [hand*.557, .416, .241]
            p[start] = grid[1,-1]
            return
        offset += len(p)
    raise ValueError("missing common apron and wall edge")


def _fair_apron(assembly, delta):
    """The first two strips run from the sill to the firewall, in opposite hands."""
    apron = assembly.meshes["Airframe/NoseCowlingWhite"]
    for p, n in zip(apron.points[:2], apron.normals[:2]):
        grid = p.reshape(8,33,3)
        # Fade to zero at the firewall, including both copies of the centreline.
        grid[1:-1,:29] += (1-np.arange(1,7)/7)[:,None,None]*delta[:29]
        grid[1:-1,1:-1] += .25*np.diff(grid[:,1:-1],n=2,axis=0)
        _roll_corner(assembly.meshes['Airframe/CabinWhite'], grid)
    skin_shoulder.press(assembly)
    for p,n in zip(apron.points[:2], apron.normals[:2]):
        grid = p.reshape(8,33,3)
        t = np.cross(_tangent(grid,0),_tangent(grid,1)).reshape(-1,3)
        n[:] = unit(t)*np.where(np.sum(n*t,axis=1,keepdims=True)<0,-1.,1.)


def _fair_wall(assembly):
    """Differentiate a local quadratic X(Y,Z) on the formed cheek."""
    sheet = assembly.meshes['Airframe/CabinWhite']
    for p,n in zip(sheet.points,sheet.normals):
        for side in (-1,1):
            x,y,z = p.T
            wall = (x*side>.49)&(y>.14)&(y<.98)&(z>.04)&(n[:,0]*side>.44)
            support = p[wall]
            if len(support)<12:
                continue
            for i in np.flatnonzero(wall&(y>.23)&(y<.84)&(z>.11)):
                dx,u,v = ((support-p[i])/.085).T
                b = np.exp(-.65*(u*u+v*v))
                design = np.column_stack((u,v,u*u,u*v,v*v,u*0+1))
                system = design.T@(b[:,None]*design)+np.diag([.02,.02,.1,.1,.1,.001])
                du,dv = np.linalg.solve(system,design.T@(b*dx))[:2]
                w = min(1.,(y[i]-.23)/.08,(.84-y[i])/.10,(z[i]-.11)/.11)
                n[i] = unit((1-w)*n[i]+w*side*unit(np.array([1.,-du,-dv])))


def glazing(old, assembly):
    """Use common vertex indices around each turn. Leave both notches open."""
    sill, post = _form_jamb(old)
    _apron(assembly, old, sill, post)
    _fair_apron(assembly, sill-old[0,32:])
    _fair_wall(assembly)
    sill += skin_shoulder.allowance()
    half = wrap(sill, post)
    rows = [np.vstack((r[:0:-1]*[-1, 1, 1], r)) for r in half]
    faces = []
    start = 0
    for row, above in zip(rows, rows[1:]):
        i = start + (len(row)-len(above))//2 + np.arange(len(above))
        start += len(row)
        j = start + np.arange(len(above))
        faces.extend(triangles(i[:-1], j[:-1], j[1:], i[1:]))
    panel = Mesh()
    normals = _form_normals(rows)
    panel.add(np.vstack(rows), faces, normals)
    right = np.vstack((half[POST][:TURN:-1], [r[TURN] for r in half[POST:]]))
    jamb = np.array([r[-1] for r in half[:POST+1]])
    bend = skin_shoulder.bend(half)
    rim = np.vstack((jamb[:-1], right[:-1]))
    loops = dict(screen=np.vstack((rim*[-1,1,1], rows[-1], rim[::-1], rows[0][-2:0:-1])),
                 sill=rows[0], header=rows[-1], roofRetainer=rows[-1]+.0015*Z)
    for hand, sign in (("Left", -1), ("Right", 1)):
        for name, path in (("post", np.vstack((jamb, right[1:3]))), ("bend", bend), ("bead", right[2:])):
            loops[name+hand] = path*[sign,1,1]
    from wing_joint import interfaces
    interfaces(loops, rows, normals)
    return panel, rows, loops


def crown(assembly, old, loops):
    """Close the cabin between the cap, top strap and the first existing roof bay."""
    trim = assembly.meshes["Airframe/CabinTrim"]
    front = loops["header"]
    rear = old[-1, 9:56]
    from wing_joint import crown_sheet
    border = crown_sheet(trim,front,rear)
    for hand, side in (("Left", -1), ("Right", 1)):
        arch = old[-1, 55:] if side > 0 else old[-1, 9::-1]
        rail = old[-2:POST:-1, -1 if side > 0 else 0]
        outline = np.vstack((loops["post"+hand][-3:-1], loops["bead"+hand], border[side], arch, rail))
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
    fore = unit(rows[-2]-top)
    n = unit(np.cross(_tangent(top,0),fore))
    surround(outer("WhitePaint"), top, fore, n,
             [(-.018, -.002), (-.018, .0015), (.009, .002), (.009, -.004)])
    for s in np.linspace(-.51, .51, 19):
        seat, axis = [np.array([np.interp(s,top[:,0],a) for a in path.T])
                      for path in (top-.007*fore+.0016*n,n)]
        stud(outer("Enamel"), seat, unit(axis), .0024)
    # The opaque primer stops just past the 9 mm retainer. Measure on
    # each meridian, independently of tessellation and the root cut.
    band = np.stack((top + .0105*unit(rows[-2]-top), top))
    u, v = np.gradient(band, axis=(0,1))
    print_border(assembly.group("Airframe", "cabin_exterior")("HeaderBond"), band, unit(np.cross(u,v)))


def install(assembly, glass):
    """Exchange the forming jig for the cut pane. Preserve the other glass batches."""
    original = assembly.meshes["Airframe/CabinGlass"]
    old = original.points[0].reshape(19,65,3)
    pane, rows, loops = glazing(old, assembly)
    pane.add(np.vstack(original.points[1:]), np.vstack(original.faces[1:])-len(original.points[0]),
             np.vstack(original.normals[1:]))
    assembly.meshes["Airframe/CabinGlass"] = pane
    crown(assembly, old, loops)
    retainers(assembly, rows, loops)
    glass.update(screen=loops["screen"], windscreen=loops)
