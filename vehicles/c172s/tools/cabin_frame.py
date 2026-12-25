"""Fixed jamb trim, moving glass mouldings and rear surrounds for the 172S."""

import numpy as np

import cabin_returns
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
    # Maintain the correspondence between tangent ends around the live
    # glazing. The narrow rear stile follows the glass longitudinally.
    if len(path) != 48:
        raise ValueError("door opening needs the four tangent arcs")
    heel = bezier([(.204,.266),(.249,.266),(.264,.286),(.251,.337)],9)
    upright = bezier([heel[-1],(.232,.406),(.221,.493),(.211,.552)],5)
    head = bezier([upright[-1],(.205,.584),(.179,.584),(.102,.581)],8)
    rail = bezier([head[-1],(-.075,.587),(-.295,.580),(-.422,.567)],6)
    aft = bezier([rail[-1],(-.461,.563),(-.485,.550),(-.485,.515)],9)
    aft_leg = bezier([aft[-1],(-.486,.460),(-.486,.397),(-.486,.344)],5)
    sill = bezier([aft_leg[-1],(-.486,.293),(-.467,.269),(-.423,.269)],9)
    bottom = bezier([sill[-1],(-.277,.261),(.042,.267),heel[0]],5)
    y,z = np.vstack([arc[:-1] for arc in (heel,upright,head,rail,aft,aft_leg,sill,bottom)]).T
    return np.column_stack((np.full(len(y),side*.521),y,z))


def window(leaf, path, side):
    """Three flutes roll around the opening on the movable leaf, above its card."""
    out = side*X
    t = unit(np.roll(path,-1,axis=0)-np.roll(path,1,axis=0))
    radial = unit(np.cross(out,t))
    if np.sum(radial*(path.mean(0)-path)) < 0:
        radial = -radial
    band(leaf("GlazingRubber","DoorSeal"), path, radial, out,
         [(-.005,-.002),(.007,-.001),(.009,-.009),(.003,-.013),(-.006,-.012)])
    lip = aperture(path,side)
    inside = unit(np.cross(out,np.roll(lip,-1,axis=0)-np.roll(lip,1,axis=0)))
    if np.sum(inside*(lip.mean(0)-lip)) < 0:
        inside = -inside
    folds = []
    for centre in (-.025,-.015,-.005):
        for a in np.linspace(.0,np.pi,3,endpoint=False):
            folds.append(lip+(centre-.005*np.cos(a))*inside-(.013+.004*np.sin(a))*out)
    folds += [lip-.010*out,lip, path-.008*out,
              path-.033*radial-.008*out, lip-.037*inside-.008*out]
    closed(leaf("WindowTaupe","WindowRubber"),np.stack(folds,axis=1),(10,11,12,13))
    # Moving rear stile between the last flute and the jamb. Its back
    # edge travels with the glass and clears the stationary lip.
    rear = path[path[:,1] < path[:,1].min()+.006]
    centre = side*.525*X+(rear[:,1].min()-.012)*Y+.438*Z
    leaf("WindowTaupe","RearStile").box(centre,(.038,.032,.334),.006,2)


def door_path(side):
    """Centreline of the fixed welt. The front radius is visible beyond the screw in 0404."""
    head = bezier([(.138,.613),(.183,.610),(.214,.599),(.226,.567)],13)
    leg = bezier([head[-1],(.240,.535),(.254,.409),(.322,.258)],18)
    y = np.linspace(-.490,.138,21,endpoint=False)
    run = np.column_stack((y,rail(y)[1]-.014))
    rear = bezier([(-.561,.264),(-.560,.394),(-.569,.521),(-.549,.571)],12)
    turn = bezier([rear[-1],(-.539,.596),(-.515,.605),run[0]],10)
    y,z = np.vstack((rear[:-1],turn[:-1],run,head[:-1],leg)).T
    return np.column_stack((side*(rail(y)[0]+.009), y, z))


def door_frame(part, side):
    """Painted frame flange, domed rivets, sewn piping and curved rail below the liner."""
    out = side*X
    path = door_path(side)
    radial = unit(np.cross(np.gradient(path,axis=0), X))
    def trim(mesh, profile):
        section(mesh, np.stack([path + u*radial + v*out for u,v in profile],axis=1))
    # Press the exposed flange nearly flush. Locate the rivets on
    # the actual flange face, along both sides of the corner radius.
    trim(part("FrameGrey","DoorFrame"),[
        (-.012,.005),(-.010,.041),(.026,.041),(.027,.008),
        (.025,.003),(.021,.001),(.007,.001)])
    trim(part("WeltGrey","JambWelt"),[
        (-.010,.009),(-.010,.002),(-.009,-.002),(-.006,-.004),
        (0.,-.0048),(.005,-.004),(.008,-.002),(.009,.001),(.009,.009)])
    trim(part("RailPaint","JambRoll"),[
        (-.025,.023),(-.025,-.002),(-.023,-.006),(-.013,-.006),
        (-.011,-.005),(-.010,-.001),(-.010,.010)])
    seam = path-.006*radial-.00425*out
    length = np.r_[0.,np.cumsum(np.linalg.norm(np.diff(seam,axis=0),axis=1))]
    for s in np.arange(.001,length[-1]-.003,.0048):
        a,b = np.column_stack([np.interp([s,s+.0026],length,v) for v in seam.T])
        part("Ivory","SealStitch").bar(a,b,.00025,5)
    for i,margin in ((48,.014),(52,.014),(55,.014),(55,.023)):
        c = path[i]+margin*radial[i]+.001*out
        part("FrameGrey","FrameRivets").revolve(c, -out, [
            (-.001,.00235),(.0002,.00235),(.0008,.0019),(.0013,.0008)],12)


def channel(part, side):
    """Aluminium screw strip against the rolled shoulder and the fixed B post."""
    y = np.linspace(-.540,.187,24)
    x,z = rail(y)
    rings = []
    for a,b in [(-.004,-.008),(-.004,.009),(-.002,.011),(.005,.011),
                (.012,.008),(.048,.008),(.048,-.010),(-.002,-.010)]:
        rings.append(np.column_stack((side*(x+a),y,z+b)))
    section(part("RailPaint","Rail"),np.stack(rings,axis=1))
    for y in (.1716,-.0031,-.2755,-.500):
        x,z = rail(y)
        if side > 0 or y < .1:
            screw(part, np.array([side*(x-.004),y,z]),-side*X,.00295)
    # Turn the inner face behind the quarter light reveal.
    loops = []
    for t in np.linspace(0.,1.,3):
        u,v = rounded(.109,.045,.013,3).T
        loops.append(np.array([side*(.505-.008*t),-.587,.177+.453*t])
                     + np.outer(u,Y)+np.outer(v,X))
    section(part("PostVinyl","CentrePillar"),loops)
    for z in (.29,.583):
        screw(part, np.array([side*(.4825-.008*(z-.177)/.453),-.593,z]),-side*X,.003)


def quarter_lip(path, side):
    """Rounded moulding at the passenger window. Loft onto the glass along the reveal."""
    if len(path) != 54:
        raise ValueError("quarter light needs its complete bend and straight courses")
    lip = path-.030*side*X
    # The sill radius and the head radius are independent in 0400.
    low = bezier([(-.844,.253),(-.790,.252),(-.735,.264),(-.694,.268)],3)
    foot = bezier([low[-1],(-.669,.272),(-.658,.280),(-.658,.308)],10)
    post = bezier([foot[-1],(-.658,.40),(-.664,.45),(-.666,.529)],3)
    top = bezier([post[-1],(-.663,.571),(-.690,.576),(-.730,.575)],13)
    arch = bezier([top[-1],(-.900,.581),(-1.041,.582),(-1.115,.568)],4)
    lip[45:52,1:] = bezier([arch[-1],(-1.209,.553),(-1.269,.547),lip[52,1:]],8)[:-1]
    lip[17:45,1:] = np.vstack([arc[:-1] for arc in (low,foot,post,top,arch)])
    # Approach the long sides along their original arc length. Avoid
    # twisting the reveal from the short bends to the next long span.
    for start,stop,axis in ((17,19,1),(28,30,2),(42,45,1)):
        chord = np.linalg.norm(np.diff(path[start:stop+1],axis=0),axis=1)
        t = np.cumsum(chord)[:-1]/chord.sum()
        lip[start+1:stop,axis] = lip[start,axis]+t*(lip[stop,axis]-lip[start,axis])
    return lip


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
    width = np.minimum(.006,.4*np.minimum(chord,np.roll(chord,1)))[:,None]
    band(part("GlazingRubber","DoorSeal"),path,radial,out,
         [(-.001,-.003),(width,-.002),(width,-.006),(-.001,-.008)])
    lip = path-.030*out if back else quarter_lip(path,side)
    vec = unit(np.cross(out,np.roll(lip,-1,axis=0)-np.roll(lip,1,axis=0)))
    if np.sum(vec*radial)<0:
        vec = -vec
    closed(part("WindowTaupe", "BacklightTrim" if back else "QuarterTrim"),
           np.stack((path-.007*out,lip,lip-.004*vec,path-.004*radial-.006*out),axis=1),
           () if back else (0,1,2,3))
    return lip


def apron(part, path, side):
    """Ray from the quarter-light centre to the four lands of the one-piece side panel."""
    y,z = path[:,1:].T
    cy,cz = -.966,.429
    dy,dz = y-cy,z-cz
    # Project to the first intersection with the four bordering lands.
    r = np.maximum.reduce((dy/(-.590-cy),dy/(TAIL-cy),dz/(.629-cz),dz/(.218-cz)))
    a,b = dy/r,dz/r
    u = cy+a
    top = rail(u)[1]+.009
    zz = .218 + (cz+b-.218)*(top-.218)/(.629-.218)
    x = rail(u)[0]-.004
    land = np.column_stack((side*x,u,zz))
    closed(part("DoorTrim","QuarterApron"),np.stack(
        (path,land,land+.004*side*X,path+.004*side*X),axis=1),(0,1,2,3))


def rear(part, lip, side):
    """Inner corner from the last shoulder section round to the centre divider."""
    # Corner and top portions of the ordered backlight loop. Trim the
    # head of the post at the last section of the pressed shell.
    run = lip[:32]
    x = abs(run[:,0])
    w = rail(TAIL)[0]
    corner = np.argmax(x[:len(x)//2])
    high = x*w/x[corner]
    line = np.column_stack((side*high,np.full(len(x),TAIL),sheet(high,TAIL)))
    line[corner:,0] = side*w
    line[corner:,2] = rail(TAIL)[1] + run[corner:,2] - run[corner,2]
    # The return changes from an overhead to a vertical strip at the
    # corner. Split the shading normals at both folded edges.
    radial = np.column_stack((line[:,0],np.zeros(len(line)),line[:,2]-.260))
    wall = .003*unit(radial)
    rings = np.stack((run,line,line+wall,run+wall),axis=1)
    part("DoorTrim","RearPost").brow(rings[:,::side], hard_sides=True)
    # Fold the vertical joint over the clipped top corner of the side apron.
    channel = np.array([side*(w+.003), TAIL, (line[-1,2]+line[corner,2])/2])
    part("DoorTrim","CornerBead").box(channel,(.021,.027,line[corner,2]-line[-1,2]+.024),
                                      .008,2,bevel=.003)
    # A rolled retaining strip covers both rear edges and bridges
    # the narrow gap on the centreline beneath the glass divider.
    if side < 0:
        return
    width = np.linspace(-w,w,39)
    strip = np.column_stack((side*width,np.full(len(width),TAIL),sheet(width,TAIL)))
    for x in np.linspace(-.34,.34,5):
        screw(part,[x,TAIL+.002,sheet(x,TAIL)-.004],-Z,.0022)
    section(part("RailPaint","RearRetainer"), np.stack([
        strip + a*Y + b*Z for a,b in [(-.009,.001),(-.008,-.004),
            (-.003,-.005),(.007,-.004),(.009,.001),(.004,.003)]],axis=1))


def guides(part):
    """Slot a rolled two-belt escutcheon below the overhead spine."""
    p = np.array([.0083,-.4312,.711])
    # Fan the exits apart. In 0399 the two grooves form a shallow V,
    # with the webbing emerging through their outer halves.
    loops = []
    for x in .082*np.sin(np.linspace(-np.pi/2, np.pi/2, 17)):
        inset = max(0.,abs(x)-.045)
        half = .055-.038+np.sqrt(.038**2-inset**2)
        y,z = rounded(2*half,.014,.003,2).T
        h = .011*(x/.068)**2 + .52*y
        loops.append(p+np.column_stack((np.full_like(y,x),y,.007+z+h)))
    section(part("PostVinyl","BeltAnchor"),loops)
    for side in (-1,1):
        a = p+.004*side*X-.019*Y-.011*Z
        b = p+.068*side*X-.0046*Y+.0089*Z
        u = unit(b-a)
        v = unit(np.cross(unit(side*.15*X+.52*Y-Z),u))
        part("Retainer","WebSlot").box((a+b)/2,(np.linalg.norm(b-a),.008,.0035),
                                       .0016,3,(u,v,np.cross(u,v)),.001)
        screw(part,p+side*.018*X-.042*Y-.021*Z,.52*Y-Z,.0035)
    screw(part,p+.046*Y+.024*Z,.52*Y-Z,.0042)


def build(assembly,rims):
    """Keep the movable trim on the leaf, the frame and shoulder guides on the fuselage."""
    part = assembly.group("Cabin/Frame")
    glass = assembly.group("Cabin/WindowReveals/QuarterLights")
    backs = []
    for side,hand in ((-1,"Left"),(1,"Right")):
        leaf = assembly.group("Airframe/Doors/"+hand+"/Cabin")
        window(leaf,rims["door"+hand][::side],side)
        door_frame(part,side)
        channel(part,side)
        q = reveal(glass,rims["rear"+hand][::side],side,False)
        b = reveal(glass,rims["back"+hand],side,True)
        apron(part,q,side)
        backs.append(b[::-side])
        rear(part,backs[-1],side)
    cabin_returns.build(part,*backs)
    guides(assembly.group("Cabin/Lining"))
