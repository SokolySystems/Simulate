"""One thermoformed windscreen with paired wing cutouts (56-10-00, figure 201)."""

import numpy as np
import skin_shoulder
from airframe_map import map_point
from canopy import section, surround
from skin_foils import CAP_EDGE, nose_rib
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
    wing = map_point("wing", nose_rib(CAP_EDGE))
    wing[:, 0] -= .001
    low = wing[16:9:-1]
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
    # Fan the courses into the rounded nose. Keep the lip at the
    # intersection with the surveyed roof and the rolled end cap.
    # Travel measured along the flank avoids a change of speed at the nose.
    arc = np.r_[0,np.cumsum(np.linalg.norm(np.diff(upper,axis=0),axis=1))]
    for t, corner in zip(arc[1:]/arc[-1], upper[1:]):
        y = .532 + t*(upper[-1,1]-.532)
        z = profile(.532) + (upper[-1,2]-profile(.532))*t + .026*t*(1-t)
        rows.append(np.column_stack((x, y+weight*(corner[1]-y),
                    z+weight*(corner[2]-z)+.070*(1-t)*weight*(1-weight))))
    rows[-1][:,1:] = upper[-1,1:]
    skin_shoulder.shape(rows)
    # Fair the meridians over the knuckle, with the notch and sill clamped.
    for _ in range(7):
        for k in range(1, len(rows)-1):
            a,b,c = (r[:TURN] for r in rows[k-1:k+2])
            u,v = np.linalg.norm(b-a,axis=1),np.linalg.norm(c-b,axis=1)
            shift = ((a-b)*v[:,None]+(c-b)*u[:,None])/(u+v)[:,None]
            b[:,1:] += (.19 if k < 8 else .35)*shift[:,1:]
    # On the shoulder the columns fan out. Fair longitudinal sections
    # at equal X instead of following a column across several buttocks.
    for _ in range(5):
        for k in range(1, POST):
            x = rows[k][:24,0]
            a,b,c = [np.stack([np.interp(x,r[:,0],v) for v in r[:,1:].T],1)
                     for r in rows[k-1:k+2]]
            u,v = np.linalg.norm(b-a,axis=1),np.linalg.norm(c-b,axis=1)
            amount = .37*np.clip((.537-x)/.024,0,1)*np.clip((x-.40)/.08,0,1)
            change = ((a-b)*v[:,None]+(c-b)*u[:,None])/(u+v)[:,None]
            rows[k][:24,1:] += amount[:,None]*change
    # The measured outer washers and the two ends of the demister
    # shelf limit the roll. Carry this transverse radius into the rise,
    # clamping it at the sole, the straight post and the notch.
    for i,r in enumerate(rows[1:POST],1):
        x,y,z = r.T
        turn = np.exp(-((x-.480)/.082)**2-((y-.690)/.086)**2)
        lift = skin_shoulder.ease(i/2)*skin_shoulder.ease((POST-i)/5)
        x += .0085*turn*lift*skin_shoulder.ease((y-.41)/.19)
    # Round the last five spans onto the nose. Approach the rib from
    # the tangent of the preceding span without moving the cut itself.
    for i in range(9, len(rows)-1):
        band = rows[i][11:17]
        t = (band[:,0:1]-band[0,0])/(band[-1,0]-band[0,0])
        slope = band[0]-rows[i][10]
        tangent = slope*((band[-1,0]-band[0,0])/slope[0])
        chord = band[-1]-band[0]
        arc = band[0]+t*chord+t*(1-t)*(tangent-chord)
        band[:,1:] += .58*skin_shoulder.ease((i-8)/3)*(arc-band)[:,1:]
    skin_shoulder.temper(rows)
    return rows


def _form_jamb(old):
    """Leave the door cut untouched. Roll the cheek into a 40 mm lower corner."""
    post = old[:POST+1,-1].copy()
    sill = old[0,32:].copy()
    # The tangent lines meet at the old corner. Centre the joining circular
    # arc on the angle bisector in elevation, where the cheek is nearly flat.
    z = np.linspace(.316, .648, POST)
    # The aft edge of the rubber is most clearly defined in 0435
    # and 0457. Keep the upper end on the wing seat.
    post[1:,1] = .3922 - .205*(z-.281) - .093*(z-.281)**2
    post[1:,1] += .014*((z-.281)/.367)**2
    post[1:,2] = z
    post[1:,0] = .552 - .009*((z-.281)/.367)**1.6
    # Start the bend at the foot of the side glass, below the front
    # retaining flange. Recompute both tangencies on the lowered ledge.
    sill[:,2] -= .015*skin_shoulder.ease((np.arange(33)-12)/7)
    sill[-1,1] -= .013
    post[1:4,2] -= [.014,.009,.004]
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
    # The two side views resolve the post above the curved foot.
    # Let it run aft into the wing, closing onto the original cut at
    # the rib. Keep the lower jamb tangent across the common corner.
    post[:, 1] += .001*np.array([4, 2, -1, -5, -8, -12, -15, -19, -22, -23, -20, 0])
    sill[-3:, 1] += [.001, .002, .004]
    sill[-5:, 2] += [.0006, .0017, .0033, .0042, .004]
    post[:2, 2] += [.004, .002]
    return sill, post


def _apron(assembly, old, sill, post):
    """Pair the cut, deck and side-wall rims, preserving the door opening."""
    sign = np.array([-1,1,1])
    src = np.vstack((old[0,32:],old[1:POST+1,-1]))
    dst = np.vstack((sill,post[1:]))
    for name in ('CabinWhite','NoseCowlingWhite'):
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
            distance = np.linalg.norm(q[:,None]-src,axis=2)
            j = distance.argmin(1)
            take = distance[np.arange(len(j)),j] < .00001
            shift = (dst-src)[j[take]]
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
    field = np.vstack((n.reshape(-1,3),top[POST+1:].reshape(-1,3)))
    # At the root the cheek courses terminate on the fore courses.
    # Use the tangent planes on both sides of this transition over a
    # 22 mm radius. Weight by chord so short nose chords do not dominate.
    p = np.vstack(rows)
    width = np.concatenate([np.linalg.norm(np.gradient(r,axis=0),axis=1) for r in rows])
    turn = skin_shoulder.ease((abs(p[:,0])-.395)/.085)*skin_shoulder.ease((p[:,2]-.54)/.12)
    normal = field.copy()
    for i in np.flatnonzero(turn):
        d = np.sum((p-p[i])**2,axis=1)
        local = d < .066**2
        w = width[local]*np.exp(-.5*d[local]/.022**2)
        normal[i] += turn[i]*(w@field[local]/w.sum()-field[i])
    # At a cut, the normal must be perpendicular to its tangent. The two
    # branches share the nose point, so differentiate the complete cut once.
    start = np.cumsum([0]+[len(r) for r in rows])
    for side in (-1,1):
        end = start[POST]+len(rows[POST])//2
        flank = end+side*np.arange(2*TURN,TURN,-1)
        lip = start[POST:-1]+TURN*(side+1)
        lip[0] = end+side*TURN
        cut = np.r_[flank,lip]
        tangent = unit(_tangent(p[cut],0))
        normal[cut] -= (tangent*normal[cut]).sum(1)[:,None]*tangent
    return unit(normal)


def _roll_corner(grid):
    """Re-space the first bay where the rounded sill turns onto the post."""
    # A line from the old first station to the post cuts across the new
    # opening. Carry the joint and its wall-side support under the arc.
    hand = np.sign(grid[0,-1,0])
    grid[1,-5:,1:] = [[.592,.270], [.556,.266], [.515,.261], [.468,.254], [.424,.246]]
    # Walk from the lower tangent to the preserved post foot. Keep
    # the next row below the tangent through the first, including the
    # transition between the cheek and the cowling.
    grid[1,24:28,2] = [.297,.292,.285,.278]
    grid[2,28:32,2] = [.287,.275,.262,.252]
    grid[3,28:31,2] = [.290,.279,.265]
    grid[1,-2:,0] = hand * np.array([.553,.555])


def _fair_apron(assembly, delta):
    """The first two strips run from the sill to the firewall, in opposite hands."""
    apron = assembly.meshes["Airframe/NoseCowlingWhite"]
    for p, n in zip(apron.points[:2], apron.normals[:2]):
        grid = p.reshape(8,33,3)
        # Fade to zero at the firewall, including both copies of the centreline.
        grid[1:-1,:29] += (1-np.arange(1,7)/7)[:,None,None]*delta[:29]
        grid[1:-1,1:-1] += .25*np.diff(grid[:,1:-1],n=2,axis=0)
        _roll_corner(grid)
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
            wall = (x*side>.49)&(y>.14)&(y<1.02)&(z>-.29)&(n[:,0]*side>.44)
            support = p[wall]
            if len(support)<12:
                continue
            for i in np.flatnonzero(wall&(y>.23)&(y<1.)&(z>-.22)):
                dx,u,v = ((support-p[i])/.085).T
                b = np.exp(-.65*(u*u+v*v))
                design = np.column_stack((u,v,u*u,u*v,v*v,u*0+1))
                system = design.T@(b[:,None]*design)+np.diag([.02,.02,.1,.1,.1,.001])
                du,dv = np.linalg.solve(system,design.T@(b*dx))[:2]
                w = min(1.,(y[i]-.23)/.08,(1.-y[i])/.08,(z[i]+.22)/.11)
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


def foot_retainer(assembly, outer, rows):
    """Fold the outer shoe over the pane, then return onto the actual apron."""
    # Read the first course on each side of the slot. The cheek carries
    # only the rubber from the ends of the shoe to the post (0435, 0457).
    pan = assembly.meshes["Airframe/NoseCowlingWhite"]
    left, right = sorted((p.reshape(8,33,3) for p in pan.points[:2]),
                         key=lambda g: g[0,-1,0])
    sill = rows[0]
    deck = np.vstack((left[1,:0:-1],right[1]))
    run = unit(deck-sill)
    up = unit(rows[1]-sill)
    t = unit(_tangent(sill,0))
    out = unit(np.cross(t,run))
    n = unit(np.cross(up,t))
    # Set the overlap by vertical rise, measured at each formed station.
    # The overlap narrows as the strip turns around the shoulder.
    # Sight the exposed retainer, not the concealed cut. The port
    # doubler shows below it in 0435. The right strip rides higher in
    # 0457. They share the crown and die away at the two side seals.
    height = np.interp(np.arange(-32,33),
                       [-32,-29,-24,-20,-17,-15,-13,-10,-7,-3,0,5,8,10,12,14,16,18,21,25,32],
                       [1,1,1,1,4,10,17,21,20,19,18,15,18,25,30,29,20,9,1,1,1])
    reach = .001*height/np.maximum(.35,up[:,2])
    line = sill + reach[:,None]*up
    # Black bedding between the white folded edge and the clear face
    # keeps the underside of the flange dark when seen over the deck.
    bed = np.stack((sill[12:53],line[12:53]+.001*up[12:53]))
    grid(outer("DoorSeal","SillBond"),bed-.00065*n[None,12:53])
    edge = sill + .019*run
    lip = line + .0018*n
    heel = sill + .0017*unit(out+n)
    end = edge + .0012*out
    shoe = np.stack([edge-.001*out,end,heel,lip,line-.001*n,sill-.001*unit(out+n)],1)
    section(outer("WhitePaint"),shoe[14:53])
    for p,axis in zip((sill+.011*run+.0014*out)[20:45:2],out[20:45:2]):
        stud(outer("Enamel"),p,axis,.003)
    # Keep the folded lip over the glass down to the low portion of
    # the side band. The new outer strip carries its own lower return.
    # One narrow bedding bead. Its visible edge runs continuously around
    # the two lower corners, including the stepped ends of the metal.
    surround(outer("DoorSeal"),line,unit(np.cross(t,n)),n,
             [(-.002,-.001),(-.002,.0012),(.003,.0013),(.004,-.001)])


def retainers(assembly, rows, loops):
    """Bed the edge in rubber, with an outer retainer across the header and posts."""
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
    foot_retainer(assembly,outer,rows)
    for hand, sign in (("Left", -1), ("Right", 1)):
        bead = loops["bead"+hand]
        # The narrow fillet closes the cap-to-pane gap, with the
        # painted return on the rib side and soft bedding inboard.
        tangent = unit(np.gradient(bead,axis=0))
        radial = unit(np.cross(tangent,X))
        surround(outer("DoorSeal","RootSeal"),bead,np.broadcast_to(sign*X,bead.shape),radial,
                 [(-.004,-.002),(-.004,.001),(.002,.003),(.003,-.002)])
        surround(outer("WhitePaint"),bead,np.broadcast_to(sign*X,bead.shape),radial,
                 [(.002,-.001),(.002,.0032),(.008,.0014),(.008,-.001)])
        path = loops["post"+hand]
        tangent = unit(np.gradient(path, axis=0))
        along = unit(np.cross(tangent, X))
        n = sign*unit(np.cross(along, tangent))
        surround(outer("WhitePaint"), path, along, n,
                 [(-.016, -.002), (-.016, .001), (.001, .002), (.001, -.002)])
        surround(outer("DoorSeal"), path, along, n,
                 [(-.001, -.002), (-.001, .002), (.004, .0015), (.004, -.002)])
        for j in range(2,12,2):
            stud(outer("Enamel"),path[j]-.009*along[j]+.0015*n[j],n[j],.00245)
    top = rows[-1]
    fore = unit(rows[-2]-top)
    n = unit(np.cross(_tangent(top,0),fore))
    surround(outer("WhitePaint"), top, fore, n,
             [(-.018, -.002), (-.018, .0015), (.005, .002), (.005, -.003)])
    for s in np.linspace(-.51, .51, 19):
        seat, axis = [np.array([np.interp(s,top[:,0],a) for a in path.T])
                      for path in (top-.007*fore+.0016*n,n)]
        stud(outer("Enamel"), seat, unit(axis), .0024)
    # The opaque primer stops just past the 5 mm retainer. Measure on
    # each meridian, independently of tessellation and the root cut.
    band = np.stack((top + .0055*unit(rows[-2]-top), top))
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
