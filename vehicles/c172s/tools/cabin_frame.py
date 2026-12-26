"""Fixed jamb trim, moving glass mouldings and rear surrounds for the 172S."""

import numpy as np

import cabin_returns
import upper_trim
from cabin_stations import to_model, to_survey
from canopy import section
from headliner import TAIL, rail, sheet
from surfaces import X, Y, Z, rounded, triangles, unit
from windscreen_trim import bezier, screw


def closed(mesh, rings, folds=()):
    """Orient a closed run of small convex sections about its local path."""
    p = np.asarray(rings)
    mid = p.mean(1)
    normal = np.cross(p, np.roll(p,-1,axis=1)).sum(1)
    sense = np.sum(normal*(np.roll(mid,-1,axis=0)-mid))
    if not folds:
        mesh.loft(p if sense > 0 else p[:,::-1], closed=True)
        return
    # Split the normals at the creases in the splayed returns. Keep
    # the section closed and smooth along each tangent of the opening.
    for a,b in zip(folds, (*folds[1:],folds[0]+p.shape[1]),strict=True):
        block = p[:,np.arange(a,b+1)%p.shape[1]]
        ids = np.arange(block.size//3).reshape(block.shape[:2])
        other = np.roll(ids,-1,axis=0)
        f = triangles(ids[:,:-1],ids[:,1:],other[:,1:],other[:,:-1])
        mesh.add(block,f if sense > 0 else f[:,::-1])


def band(mesh, path, radial, out, profile):
    """Wrap a section around a glazing path, preserving every glass tangent point."""
    rings = [path + width*radial + depth*out for width,depth in profile]
    closed(mesh, np.stack(rings,axis=1))


def aperture(path, side):
    """Inboard corners of the fluted gasket, independent of the exterior door flange."""
    tangent = unit(np.roll(path,-1,axis=0)-np.roll(path,1,axis=0))
    inward = unit(np.cross(side*X,tangent))
    if np.sum(inward*(path.mean(0)-path)) < 0:
        inward = -inward
    # The frame curves away from the door at eye level. Carry the
    # lower flute over the shoulder of the card at the sill.
    low = np.exp(-((path[:,2]-.281)/.066)**2)[:,None]
    top = np.exp(-((path[:,2:3]-.625)/.072)**2)
    return path-(.020+.001*low)*side*X + (.004+.002*low-.0025*top*(1.-np.exp(-((path[:,1:2]-.178)/.118)**2)))*inward


def window(leaf, path, side):
    """Three flutes roll around the opening on the movable leaf, above its card."""
    out = side*X
    t = unit(np.roll(path,-1,axis=0)-np.roll(path,1,axis=0))
    radial = unit(np.cross(out,t))
    if np.sum(radial*(path.mean(0)-path)) < 0:
        radial = -radial
    toe = np.exp(-((path[:,2:3]-.310)/.081)**2)
    # Thin upper lip and a deeper backing under the jamb. The
    # sightline from the far door passes between the two returns.
    edge = .009+.003*toe
    band(leaf("GlazingRubber","DoorSeal"), path, radial, out,
         [(-.005,-.002),(edge-.001,-.001),(edge,-.009),(.003,-.013),(-.006,-.012)])
    lip = aperture(path,side)
    inside = unit(np.cross(out,np.roll(lip,-1,axis=0)-np.roll(lip,1,axis=0)))
    if np.sum(inside*(lip.mean(0)-lip)) < 0:
        inside = -inside
    folds = []
    # Broader first rib at the head closes the reveal against the
    # bottom of the fixed felt. Keep its glass land on the door.
    head = np.clip((path[:,2:3]-.51)/.085, 0., 1.)
    head *= np.clip((.184-path[:,1:2])/.072, 0., 1.)
    for centre in (-.016-.0032*head,-.0095-.0016*head,-.003):
        for a in np.linspace(.0,np.pi,3,endpoint=False):
            folds.append(lip+(centre-.00325*np.cos(a))*inside-(.012+.003*np.sin(a))*out)
    folds += [lip-.010*out,lip, path-.002*out,
              path-.018*radial-.004*out, lip-(.021+.003*toe)*inside-.008*out]
    closed(leaf("WindowTaupe","WindowRubber"),np.stack(folds,axis=1),(10,11,12,13))
    # Moving rear stile between the last flute and the jamb. Its back
    # edge travels with the glass and clears the stationary lip.
    rear = path[path[:,1] < path[:,1].min()+.006]
    height = np.ptp(path[:,2])
    centre = side*.525*X+(rear[:,1].min()-.009)*Y+path[:,2].mean()*Z
    leaf("WindowTaupe","RearStile").box(centre,(.036,.030,height-.032),.006,2)


def door_path(side, flange):
    """Run the welt along the upper arc of the fixed jamb from rear to front."""
    # Fair the two corner radii independently of flange vertex density.
    # Use the flange at the sill to pick up the door's actual rake.
    side_edges = flange[(flange[:,2]>.185)&(flange[:,2]<.30),1]
    rear, front = side_edges.min(),side_edges.max()
    p = rear+.079
    q = front-.173
    run = np.linspace(p,q,26)
    crown = np.column_stack((run,rail(run)[1]-.014))
    a = bezier([(rear,.24),(rear,.49),(rear,.573),
                (rear+.014,crown[0,1]),crown[0]],24)
    b = bezier([crown[-1],(q+.095,crown[-1,1]),(front-.082,.57),
                (front-.042,.432),(front,.262)],24)
    y,z = np.vstack([a[:-1],crown,b[1:]]).T
    return np.column_stack((side*(rail(y)[0]+.009),y,z))


def door_frame(part, side, flange):
    """Painted frame flange, domed rivets, sewn piping and curved rail below the liner."""
    out = side*X
    path = door_path(side, flange)
    radial = unit(np.cross(np.gradient(path,axis=0), X))
    # The welt rides on the cabin side of the flange, below the rail.
    # Fade into the vertical run before the door rounds the corner.
    lower = .016 * np.clip((path[:,2:3]-.553)/.076, 0., 1.)
    welt = lower * np.clip(-radial[:,2:3], 0., 1.)
    welt *= np.clip((.24-path[:,1:2])/.10, 0., 1.)

    def trim(mesh, profile, inset=0.):
        rings = np.stack([path + (u+inset)*radial + v*out for u,v in profile],axis=1)
        # Reduce straight runs without moving the stitch and rivet datums.
        # Check every section corner against the replacement chord.
        keep = np.ones(len(path),bool)
        for i in range(1,len(path)-1):
            if not keep[i-1]:
                continue
            line = rings[i+1]-rings[i-1]
            arm = rings[i]-rings[i-1]
            gap = np.linalg.norm(np.cross(arm,unit(line)),axis=1)
            if gap.max() < .00035:
                keep[i] = False
        section(mesh,rings[keep])
    # Press the exposed flange nearly flush. Locate the rivets on
    # the actual flange face, along both sides of the corner radius.
    trim(part("FrameGrey","DoorFrame"),[
        (-.012,.005),(-.010,.020),(.026,.020),(.027,.008),
        (.025,.003),(.021,.001),(.007,.001)])
    trim(part("WeltGrey","JambWelt"),[
        (-.010,.009),(-.010,.002),(-.009,-.002),(-.006,-.004),
        (0.,-.0048),(.005,-.004),(.008,-.002),(.009,.001),(.009,.009)], welt)
    trim(part("RailPaint","JambRoll"),[
        (-.025,.023),(-.025,-.002),(-.023,-.006),(-.013,-.006),
        (-.011,-.005),(-.010,-.001),(-.010,.010)])
    seam = path+(welt-.006)*radial-.00425*out
    length = np.r_[0.,np.cumsum(np.linalg.norm(np.diff(seam,axis=0),axis=1))]
    for s in np.arange(.001,length[-1]-.003,.0048):
        a,b = np.column_stack([np.interp([s,s+.0026],length,v) for v in seam.T])
        part("Ivory","SealStitch/Weave").bar(a,b,.00025,5)
    for i,margin in ((48,.014),(52,.014),(55,.014),(55,.023)):
        c = path[i]+margin*radial[i]+.001*out
        part("FrameGrey","FrameRivets/Fasteners").revolve(c, -out, [
            (-.001,.00235),(.0002,.00235),(.0008,.0019),(.0013,.0008)],12)


def entry(part, fixings, side, flange):
    """Fixed jamb facing, stop, slotted strike and riveted header visible with the door open."""
    out = side*X
    end = flange[:,1].min()
    top = flange[:,2].max()+.003
    # Wrap from the aft door edge over the corner into the header.
    a = np.linspace(0.,np.pi/2,12)
    r = .058
    elbow = np.column_stack((end+r-r*np.cos(a),top-r+r*np.sin(a)))
    line = np.vstack(([end,.002],[end,.31],elbow,[.06,top],[.200,top]))
    y,z = line.T
    normal = unit(np.cross(np.gradient(line @ np.stack([Y,Z]),axis=0),X))
    normal[0:3] = Y
    normal[-3:] = -Z
    mid = y[:,None]*Y + z[:,None]*Z + (.520+.009*(y-end))[:,None]*out
    profile = [(-.029,-.003),(-.029,.003),(-.026,.006),(.019,.006),(.022,.003),(.022,-.003)]
    # Tuck the forward end behind the stitched piping at the A post.
    tuck = .023*np.maximum(0.,(y-.06)/.140)[:,None]*out
    # Above the stop the skin rolls inward. Narrow the outer return
    # and lap the inside face over the curved corner of the door card.
    taper = .008*np.clip((z-.49)/.08, 0., 1.)[:,None]
    corner = np.clip(1.-abs(z-(top-.031))/.020, 0., 1.)
    face = []
    for u,v in profile:
        depth = u - taper if u > 0 else u
        overlap = .017*corner[:,None] if v > 0 else 0.
        face.append(mid+depth*out+(v+overlap)*normal+tuck*(u<0))
    section(part("PaintedIvory","JambFacing"), np.stack(face,axis=1))
    part("GlazingRubber","JambSeal").sweep(mid+tuck-.028*out+.0055*normal,.0065,out,8)
    def rivet(p, axis):
        part("FrameGrey","FrameRivets/Fasteners").revolve(p,axis,[
            (-.001,.0033),(.0005,.0033),(.0017,.0022),(.002,.001)],10)
    for y in np.arange(end+.087,.141,.037):
        rivet((.511+.009*(y-end))*out+y*Y+(top-.006)*Z,-Z)
    for i in (5,8,11):
        rivet(mid[i]+.006*normal[i]-.009*out,normal[i])
    for z in (.023,.256,.49,.57,.604):
        rivet(.505*out+(end+.006)*Y+z*Z,Y)
    # A second facing on the hinge stile shares the true rake of the flange.
    front = flange[(flange[:,1]>.21)&(flange[:,2]>.247)]
    front = front[np.argsort(front[:,2])]
    section(part("PaintedIvory","HingeReturn"),np.stack([
        front+u*out+v*Y for u,v in [(-.029,.007),(-.029,.002),(.014,.002),(.014,.007)]],axis=1))
    for p in front[1:-1:3]:
        rivet(p-.012*out+.002*Y,-Y)
    # The outside edge stops inside the jamb skin at the latch.
    strike = .515*out+(end+.008)*Y+.165*Z
    plate = part("Brushed","StrikePlate")
    plate.box(strike,(.064,.005,.111),.004,2)
    throat = strike-.020*Z+.003*Y
    part("HardRubber","LatchThroat").box(throat+.007*out,(.047,.003,.016),.007,3)
    plate.bar(throat+.004*Y-.003*out,throat+.017*Y-.003*out,.004,10)
    plate.bar(throat+.017*Y-.003*out,throat+.017*Y+.023*out,.0042,10)
    for u in (-.023,.023):
        for v in (-.046,.046):
            screw(fixings,strike+u*out+v*Z+.0025*Y,Y,.0042)
    stop = .514*out+(end+.008)*Y+.577*Z
    plate.box(stop,(.015,.006,.035),.006,2)
    screw(fixings,stop+.003*Y,Y,.004)


def channel(part, side):
    """Aluminium screw strip against the rolled shoulder and the fixed B post."""
    y = np.linspace(-.496,.187,24)
    x,z = rail(y)
    # The port extrusion has a deeper lower lip by the forward
    # screw (0399/0403). Return to the common land at the joint.
    drop = .0075*np.exp(-((y-.052)/.108)**4) if side < 0 else 0.
    # Port strip rolls down at the A pillar, passing under the
    # screw tongue. Its outboard land stays on the airframe.
    bend = .0128*np.exp(-((y-.125)/.046)**2) if side < 0 else 0.
    rings = []
    for a,b in [(-.004,-.008),(-.004,.009),(-.002,.011),(.005,.011),
                (.012,.008),(.048,.008),(.048,-.010),(-.002,-.010)]:
        # The outer flange stays on the jamb head, the inner on the liner.
        land = np.column_stack((side*(x+a), y, z+b-(drop if b<0 else 0.)-bend*(a<.008)))
        rings.append(to_survey(land) if a == .048 else land)
    section(part("RailPaint","Rail"),np.stack(rings,axis=1))
    # Return over the quarter apron and the joint at the aft end
    # of the door rail. The folded lip sits behind the headliner land.
    y = np.linspace(-.895,-.422,20)
    x,z = rail(y)
    loops = [np.column_stack((side*(x+a),y,z+b)) for a,b in
             ((-.003,-.003),(.005,-.006),(.008,.004),(.008,.048),(-.002,.048))]
    section(part("RailPaint","RailReturn"),np.stack(loops,axis=1))
    # The upper quarter garnish wraps the wing shoulder. End the
    # exposed flange at the joint with the raked rear pillar.
    y = np.linspace(-1.145,-.588,25)
    x,z = rail(y)
    spring = np.sin(np.pi*(y-y.min())/np.ptp(y))**.7
    width = .006 + .064*spring
    loops = [np.column_stack((side*(x-a*width),y,z+b)) for a,b in (
        (-.10,-.007),(.83,-.004),(.98,-.002),(1.,.002),(.99,.005),(.90,.007),(-.10,.004))]
    section(part("RailPaint","QuarterHeader"),np.stack(loops,axis=1))
    for index in (6,14,21):
        screw(part,[side*(x[index]-.79*width[index]),y[index],z[index]-.004],-Z,.0021)
    for y in ((.1714,-.0052,-.270,-.4847) if side > 0 else (.1714,.054,-.270,-.4847)):
        x,z = rail(y)
        if side < 0 and 0 < y < .1:
            screw(part, np.array([side*(x-.004),y,z-.0083]),-side*X,.0025)
        elif y < .1:
            screw(part, np.array([side*(x-.004),y,z]),-side*X,.00295)
    # Turn the inner face behind the quarter light reveal.
    loops = []
    for t in np.linspace(0.,1.,7):
        u,v = rounded(.076+.022*t**4,.031,.013,3).T
        loops.append(np.array([side*(.481-.025*t**3),-.591-.002*t,.177+.480*t])
                     + np.outer(u,Y)+np.outer(v,X))
    section(part("PostVinyl","CentrePillar"),loops)
    # Moulded shoulder-belt exit on the fixed post, between the
    # rail return and the bevelled corner of the quarter light.
    out = side*X
    p = .453*out-.596*Y+.569*Z
    part("WindowTaupe","BeltBezel").box(p,(.046,.006,.022),.007,3,(Y,-out,side*Z))
    part("HardRubber","BeltPassage").box(p-.003*out,(.036,.003,.007),.003,2,(Y,-out,side*Z))
    for z in (.29,.605):
        x = .470-.025*((z-.177)/.469)**3
        screw(part, np.array([side*x,-.597,z]),-side*X,.003)


def quarter_curve(path):
    """Reduce long chords on the rails and retain the native points in the tight bends."""
    active = np.arange(len(path))
    while len(active)>8:
        p = path[active]
        a = np.roll(p,1,axis=0)
        b = np.roll(p,-1,axis=0)
        gap = np.linalg.norm(np.cross(p-a,unit(b-a)),axis=1)
        # Bound both deviation from the live seam and the width of
        # each interpolation interval in the baked light field.
        gap[np.linalg.norm(b-a,axis=1)>.100] = np.inf
        # The short tangent at the B post is visible through both doors.
        gap[(p[:,1]>-.664)&(p[:,2]>.566)] *= 5
        k = gap.argmin()
        if gap[k]>.0012:
            break
        active = np.delete(active,k)
    return path[active]


def quarter_lip(path, side):
    """Rounded moulding at the passenger window. Loft onto the glass along the reveal."""
    tangent = unit(np.roll(path,-1,axis=0)-np.roll(path,1,axis=0))
    inside = unit(np.cross(side*X,tangent))
    if np.sum(inside*(path.mean(0)-path)) < 0:
        inside = -inside
    # The bottom front corner is a drawn reveal. Its sill turns
    # inward ahead of the transparent edge on both sides.
    foot = np.exp(-((path[:,2]-.275)/.075)**2)
    nose = np.exp(-((path[:,1]+.628)/.19)**2)
    # Return the welt further inboard at the aft pillar. At the B post
    # the sill rolls into the reveal in one broad round above the insert.
    bead = .006 + .008*foot*nose
    depth = .020 + .010*np.exp(-((path[:,1]+1.19)/.175)**2)
    lip = path-depth[:,None]*side*X + bead[:,None]*inside
    # Fair the projected junctions of the four runs on the forming die.
    for _ in range(2):
        a,b = np.roll(lip,1,axis=0), np.roll(lip,-1,axis=0)
        u = np.linalg.norm(lip-a,axis=1,keepdims=True)
        v = np.linalg.norm(lip-b,axis=1,keepdims=True)
        lip = .52*lip + .48*(a*v+b*u)/(u+v)
    return lip


def inside_rear(path):
    """Lift the rubber past the outside bead at the long bottom edge."""
    return np.clip((-path[:,1:2]-1.37)/.18,0.,1.)


def reveal(part, path, side, back):
    """Small inner glass bead with a splayed taupe return to the fixed wall."""
    if back:
        # Local normal ranges from vertical at the roof to horizontal
        # across the hooked corners and the return by the parcel shelf.
        out = unit(np.column_stack((path[:,0]*1.9,np.full(len(path),-.68),
                                    2.2*(path[:,2]-.34))))
    else:
        out = np.broadcast_to(side*X,path.shape)
    t = unit(np.roll(path,-1,axis=0)-np.roll(path,1,axis=0))
    radial = unit(np.cross(out,t))
    if np.sum(radial*(path.mean(0)-path)) < 0:
        radial = -radial
    # Keep the seal within the bend radius at the hooked rear corners.
    chord = np.linalg.norm(np.roll(path,-1,axis=0)-path,axis=1)
    limit = .018 if back else .016
    width = np.minimum(limit,.86*np.minimum(chord,np.roll(chord,1)))[:,None]
    if back:
        width = np.maximum(width, .014*inside_rear(path))
    else:
        # Cover the outer seal at grazing incidence from the rear seats.
        front = np.exp(-((path[:,1:2]+.633)/.080)**2)
        aft = np.clip((-path[:,1:2]-1.09)/.09, 0., 1.)
        width = np.maximum(width,.011+.007*front+.014*aft)
    # Seat the rear rubber on the cabin side of the new curved sill.
    land = path-.0006*out
    if back:
        # At the bottom the pane slopes across the sill. Drop the
        # rubber into the sill as the lip turns towards horizontal.
        drop = np.clip((-path[:,1]-1.405)/.16,0,1)
        land = path-.007*out-.005*drop[:,None]*Z
    band(part("GlazingRubber","DoorSeal"),land,radial,out,
         [(-.001,-.003),(width,-.004),(width,-.009),(-.001,-.010)])
    lip = path-.030*out if back else quarter_lip(path,side)
    vec = unit(np.cross(out,np.roll(lip,-1,axis=0)-np.roll(lip,1,axis=0)))
    if np.sum(vec*radial)<0:
        vec = -vec
    if not back:
        # Integral cove, half-round welt and narrow black sealing edge.
        # The split at the backing keeps the vinyl face tangent at the roll.
        closed(part("WindowTaupe","QuarterTrim"), np.stack((
            land-.0004*out, lip+.003*out, lip+.001*vec, lip-.001*out-.001*vec,
            lip-.001*out-.003*vec, lip-.005*vec, land-.004*radial-.002*out),
            axis=1), (0,1,5,6))
        part("GlazingRubber","InnerBead").sweep(lip+.002*vec+.002*out,.00175,X,7,closed=True)
        part("WindowTaupe","QuarterWelt").sweep(lip-.003*vec-.0008*out,.0021,X,7,closed=True)
        return lip
    closed(part("WindowTaupe", "BacklightTrim"),
           np.stack((land-.001*out,lip,lip-.004*vec,land-.004*radial-.002*out),axis=1),
           ())
    return lip


def jamb(z):
    """Raked inboard land shared by the quarter apron and the backlight."""
    return TAIL - .247*np.clip((rail(TAIL)[1]-z)/(rail(TAIL)[1]-.337),0.,1.)


def apron(part, path, side):
    """Ray from the quarter-light centre to the four lands of the one-piece side panel."""
    y,z = path[:,1:].T
    cy,cz = -.966,.429
    dy,dz = y-cy,z-cz
    # Project to the first intersection with the four bordering lands.
    r = np.maximum.reduce((dy/(-.590-cy),dy/(-1.393-cy),dz/(.629-cz),dz/(.218-cz)))
    # Clip to the sloping jamb before mapping the end of each ray
    # to the rail. Clamping Y afterwards folds the transom back on itself.
    slope = .247/(rail(TAIL)[1]-.337)
    r = np.maximum(r,(slope*dz-dy)/(cy-jamb(cz)))
    a,b = dy/r,dz/r
    u = cy+a
    top = rail(u)[1]+.009
    zz = .218 + (cz+b-.218)*(top-.218)/(.629-.218)
    # The aft post rakes forward under the new single-piece backlight.
    u = np.maximum(u, jamb(zz))
    x = rail(u)[0]-.008-.009*np.exp(-((zz-.241)/.056)**2)
    # Tuck the sill behind the rolled edge of the sidewall. Its half-width
    # is constant to the bench shoulder, then tapers aft by 120 mm/m.
    belt = .494 - .120*.040*np.logaddexp(0., (-u-.797)/.040)
    x += (belt-x)*np.clip((.325-zz)/.085, 0., 1.)
    land = to_model(np.column_stack((side*x,u,zz)))
    closed(part("RailPaint","QuarterApron"),np.stack(
        (path,land,land+.004*side*X,path+.004*side*X),axis=1),(0,1,2,3))


def rear(lip, side):
    """Inner corner from the last shoulder section round to the continuous rear header."""
    # Corner and top portions of the ordered backlight loop. Trim the
    # head of the post at the last section of the pressed shell.
    run = lip[:np.argmin(lip[:,2])+1]
    x = abs(run[:,0])
    w = rail(TAIL)[0]
    corner = np.searchsorted(x,.404)
    high = x*w/x[corner]
    line = np.column_stack((side*high,np.full(len(x),TAIL),sheet(high,TAIL)))
    line[corner:,0] = side*w
    distance = np.r_[0.,np.cumsum(np.linalg.norm(np.diff(run[corner:],axis=0),axis=1))]
    line[corner:,2] = rail(TAIL)[1] - distance/distance[-1]*(rail(TAIL)[1]-.337)
    line[corner:,1] = jamb(line[corner:,2])
    line[corner:,0] = side*rail(line[corner:,1])[0]
    # The return changes from an overhead to a vertical strip at the
    # corner. Split the shading normals at both folded edges.
    line = to_model(line)
    radial = np.column_stack((line[:,0],np.zeros(len(line)),line[:,2]-.260))
    wall = .003*unit(radial)
    rings = np.stack((run,line,line+wall,run+wall),axis=1)
    return rings


def aft_channels(part):
    """Corner beads at the joint to the side apron and one full roof strip."""
    w = rail(TAIL)[0]
    for side in (-1,1):
        z = np.linspace(.337,rail(TAIL)[1],12)
        y = jamb(z)
        path = np.column_stack((side*rail(y)[0],y,z))
        part("DoorTrim","CornerBead").sweep(path,.009,X,8)
    width = np.linspace(-w,w,39)
    strip = np.column_stack((width,np.full(len(width),TAIL),sheet(width,TAIL)))
    for x in np.linspace(-.34,.34,5):
        screw(part,[x,TAIL+.002,sheet(x,TAIL)-.004],-Z,.0022)
    section(part("RailPaint","RearRetainer"), np.stack([
        strip + a*Y + b*Z for a,b in [(-.009,.001),(-.008,-.004),
            (-.003,-.005),(.007,-.004),(.009,.001),(.004,.003)]],axis=1))


def guides(part):
    """Press the curved belt plate and cut two angled slots through its full thickness."""
    radii = np.array([.004,.006,.009,.034,.051,.061,.0647,.068,.073,.076,.078,.079,.0798])
    x = np.r_[-radii[::-1], 0., radii]
    half = .016 + np.sqrt(.038**2 - np.maximum(0.,abs(x)-.042)**2)
    slot = upper_trim.slot_axis(x)
    width = np.where((abs(x)<.005)|(abs(x)>.063),.0036,.0056)
    # Round the forward corners away from the exposed screw boss.
    nose = half-.007*np.clip((x-.010)/.040,0.,1.)
    nose -= .008 * np.clip((-x-.012)/.042,0.,1.)**2
    y = np.stack((-half,slot-width,slot+width,nose),axis=1)
    grid = np.arange(y.size).reshape(y.shape)
    i = abs(np.diff(x)*.5+x[:-1])
    land = (i<.004)|(i>.0647)
    a,b,c,d = grid[:-1,:-1],grid[1:,:-1],grid[1:,1:],grid[:-1,1:]
    keep = np.ones_like(a, dtype=bool)
    keep[:,1] = land
    face = triangles(a[keep],b[keep],c[keep],d[keep])
    # Return the walls down the two bores as well as the outside edge.
    # The rolled edge is tangent to the face along both long sides.
    edge = np.vstack([face[:,[j,(j+1)%3]] for j in range(3)])
    _,index,count = np.unique(np.sort(edge,axis=1),axis=0,return_index=True,return_counts=True)
    left,right = edge[index[count==1]].T
    def layer(inset,h):
        u = np.broadcast_to(x[:,None], y.shape).copy()
        v = y.copy()
        v[:,0] += inset
        v[:,-1] -= inset
        v[:,1] -= .30*inset
        v[:,2] += .30*inset
        u -= np.sign(u)*np.maximum(0.,(abs(u)-.042)/.038)*inset
        return upper_trim.plate(u,v,h).reshape(-1,3)
    base, rim, back = layer(.0025,0),layer(0,.003),layer(0,.0085)
    n = len(base)
    faces = np.vstack((face[:,::-1],face+2*n,triangles(left,right,right+n,left+n),
                       triangles(left+n,right+n,right+2*n,left+2*n)))
    # Keep the walls of the bores sharp, independent of the broad face.
    plate = part("PostVinyl","BeltAnchor")
    plate.add(base,face[:,::-1])
    plate.add(back,face)
    wall = faces[2*len(face):]
    used, index = np.unique(wall,return_inverse=True)
    plate.add(np.vstack((base,rim,back))[used],index.reshape(-1,3))
    for side in (-1,1):
        # Dark tunnel lining visible through the slot around the web.
        u,v = rounded(.059,.009,.003,2).T
        u = side*(u+.03435)
        edge = upper_trim.plate(u,upper_trim.slot_axis(u)+v,.001)
        part("Retainer","WebSlot").sweep(edge,.0009,X+Y,5,closed=True)
        depth = upper_trim.plate(u,upper_trim.slot_axis(u)+v,.016)
        section(part("Retainer","WebSlot"),[depth,depth+.001*Z])
        screw(part,upper_trim.plate(side*.018,-.042,0),.50*Y-Z,.0035)
    screw(part,upper_trim.plate(0.,.046,0),.50*Y-Z,.0042)


def build(assembly,rims):
    """Keep the movable trim on the leaf, the frame and shoulder guides on the fuselage."""
    part = assembly.group("Cabin/Frame")
    glass = assembly.group("Cabin/WindowReveals/QuarterLights")
    backs = []
    for side,hand in ((-1,"Left"),(1,"Right")):
        leaf = assembly.group("Airframe/Doors/"+hand+"/Cabin")
        window(leaf,rims["door"+hand][::2*side],side)
        door_frame(part,side,rims["flange"+hand])
        channel(part,side)
        entry(part, assembly.group("Cabin/Frame/StrikeFixings"), side, rims["flange"+hand])
        q = reveal(glass,quarter_curve(rims["rear"+hand][::side]),side,False)
        apron(part,q,side)
        backs.append(rims["back"+hand][::-2*side])
    rim = cabin_returns.perimeter(*backs)
    lip = reveal(glass,rim,1,True)
    left,right = lip[:len(lip)//2+1],lip[np.r_[0,len(lip)-1:len(lip)//2-1:-1]]
    rings = np.concatenate((rear(left,-1)[:0:-1], rear(right,1)))
    part("RailPaint","RearPost").brow(rings,hard_sides=True)
    aft_channels(part)
    cabin_returns.parcel(part, to_survey(left), to_survey(right))
    guides(assembly.group("Cabin/Lining"))
    upper_trim.build(assembly)
