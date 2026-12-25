"""Fixed jamb trim, moving glass mouldings and rear surrounds for the 172S."""

import numpy as np

import cabin_returns
from canopy import section
from headliner import TAIL, rail, sheet
from surfaces import X, Y, Z, rounded, unit
from windscreen_trim import bezier, screw


def closed(mesh, rings):
    """Orient a closed run of small convex sections about its local path."""
    p = np.asarray(rings)
    mid = p.mean(1)
    normal = np.cross(p, np.roll(p,-1,axis=1)).sum(1)
    sense = np.sum(normal*(np.roll(mid,-1,axis=0)-mid))
    mesh.loft(p if sense > 0 else p[:,::-1], closed=True)


def band(mesh, path, radial, out, profile):
    """Wrap a section around a glazing path, preserving every glass tangent point."""
    rings = [path + width*radial + depth*out for width,depth in profile]
    closed(mesh, np.stack(rings,axis=1))


def window(leaf, path, side):
    """Three flutes roll around the opening on the movable leaf, above its card."""
    out = side*X
    t = unit(np.roll(path,-1,axis=0)-np.roll(path,1,axis=0))
    radial = unit(np.cross(out,t))
    if np.sum(radial*(path.mean(0)-path)) < 0:
        radial = -radial
    band(leaf("GlazingRubber","DoorSeal"), path, radial, out,
         [(-.005,-.002),(.007,-.001),(.009,-.009),(.003,-.013),(-.006,-.012)])
    lip = path+.005*radial
    lip[:,0] = side*.506
    folds = []
    for centre in (-.008, .001, .010):
        for a in np.linspace(.0,np.pi,5,endpoint=False):
            folds.append(lip+(centre-.0045*np.cos(a))*radial-.004*np.sin(a)*out)
    folds += [lip+.014*radial, path+.006*radial-.011*out,
              path-.020*radial-.011*out, lip-.023*radial+.009*out]
    closed(leaf("WindowTaupe","WindowRubber"),np.stack(folds,axis=1))
    # Moving rear stile between the last flute and the jamb. Its back
    # edge travels with the glass and clears the stationary lip.
    rear = path[path[:,1] < path[:,1].min()+.006]
    centre = side*.525*X+(rear[:,1].min()-.012)*Y+.438*Z
    leaf("WindowTaupe","RearStile").box(centre,(.038,.032,.334),.006,2)


def door_path(side):
    """Centreline of the fixed welt. The front radius is visible beyond the screw in 0404."""
    head = bezier([(.138,.613),(.183,.610),(.207,.599),(.219,.567)],13)
    leg = bezier([head[-1],(.231,.535),(.254,.409),(.322,.258)],18)
    y = np.linspace(-.490,.138,21,endpoint=False)
    run = np.column_stack((y,rail(y)[1]-.014))
    rear = bezier([(-.561,.264),(-.560,.394),(-.569,.521),(-.549,.571)],12)
    turn = bezier([rear[-1],(-.539,.596),(-.515,.605),run[0]],10)
    y,z = np.vstack((rear[:-1],turn[:-1],run,head[:-1],leg)).T
    return np.column_stack((side*(rail(y)[0]+.009), y, z))


def door_frame(part, side):
    """Painted frame flange, domed rivets, sewn pile and curved rail below the liner."""
    out = side*X
    path = door_path(side)
    radial = unit(np.cross(np.gradient(path,axis=0), X))
    def trim(mesh, profile):
        section(mesh, np.stack([path + u*radial + v*out for u,v in profile],axis=1))
    trim(part("WindowTaupe","DoorFrame"),[
        (-.013,.004),(-.010,.030),(-.010,.042),(.020,.042),
        (.022,.026),(.021,.015),(.016,.011),(.006,.005)])
    trim(part("Pile","JambWelt"),[
        (-.012,.013),(-.011,.004),(-.008,-.001),(-.003,-.004),
        (.004,-.004),(.009,-.002),(.012,.004),(.011,.012)])
    trim(part("PostVinyl","JambRoll"),[
        (-.023,.029),(-.024,-.001),(-.021,-.008),(-.016,-.011),
        (-.011,-.009),(-.008,-.004),(-.010,.008)])
    # Arc-length stitch pitch, including both radii. The white thread is
    # visible on the flange side of the welt, immediately under the lip.
    seam = path-.006*radial-.0034*out
    length = np.r_[0.,np.cumsum(np.linalg.norm(np.diff(seam,axis=0),axis=1))]
    for s in np.arange(.001,length[-1]-.003,.0053):
        a,b = np.column_stack([np.interp([s,s+.0028],length,v) for v in seam.T])
        part("Ivory","SealStitch").bar(a,b,.00032,5)
    for y,z in ((.196,.594),(.216,.569),(.226,.545),(.217,.545),(.159,.608)):
        part("DoorTrim","FrameRivets").revolve(np.array([side*.496,y,z]), -out, [
            (-.006,.0027),(0,.0028),(.0011,.0022),(.0016,.0011)],12)


def channel(part, side):
    """Aluminium screw strip against the rolled shoulder and the fixed B post."""
    y = np.linspace(-.540,.187,24)
    x,z = rail(y)
    rings = []
    for a,b in [(-.004,-.008),(-.004,.009),(-.002,.011),(.005,.011),
                (.012,.008),(.048,.008),(.048,-.010),(-.002,-.010)]:
        rings.append(np.column_stack((side*(x+a),y,z+b)))
    section(part("DoorTrim","Rail"),np.stack(rings,axis=1))
    for y in (.1716,-.0031,-.2755,-.500):
        x,z = rail(y)
        if side > 0 or y < .1:
            screw(part, np.array([side*(x-.004),y,z]),-side*X,.00295)
    # Turn the inner face behind the quarter light reveal.
    loops = []
    for t in np.linspace(0.,1.,9):
        u,v = rounded(.109,.045,.013,3).T
        loops.append(np.array([side*(.505-.008*t),-.587,.177+.453*t])
                     + np.outer(u,Y)+np.outer(v,X))
    section(part("PostVinyl","CentrePillar"),loops)
    for z in (.29,.583):
        screw(part, np.array([side*(.4825-.008*(z-.177)/.453),-.593,z]),-side*X,.003)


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
    lip = path - .030*out
    closed(part("WindowTaupe"),np.stack((path-.007*out, lip, lip-.004*radial,
                                         path-.004*radial-.006*out),axis=1))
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
        (path,land,land+.004*side*X,path+.004*side*X),axis=1))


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
    width = np.linspace(-w,w,77)
    strip = np.column_stack((side*width,np.full(len(width),TAIL),sheet(width,TAIL)))
    section(part("PostVinyl","RearRetainer"), np.stack([
        strip + a*Y + b*Z for a,b in [(-.009,.001),(-.008,-.004),
            (-.003,-.005),(.007,-.004),(.009,.001),(.004,.003)]],axis=1))


def guides(part):
    """Slot a rolled two-belt escutcheon below the overhead spine."""
    p = np.array([.0083,-.4312,.727])
    loops = []
    for z,w,h in ((-.010,.148,.101),(-.008,.158,.109),(-.004,.161,.111),
                  (.003,.161,.111),(.012,.151,.106)):
        x,y = rounded(w,h,.027,5).T
        curve = .005*(x/.080)**2 + .40*y
        loops.append(p+np.column_stack((x,y,z+curve)))
    section(part("PostVinyl","BeltAnchor"),loops)
    part("ConsoleIvory","AnchorBase").box(p+.011*Z,(.124,.087,.033),.012,4,bevel=.003)
    for side in (-1,1):
        u = unit(X+side*.16*Z)
        c = p + side*.034*X - .0061*Y - .0134*Z
        part("Retainer","WebSlot").box(c,(.070,.007,.004),.0018,3,(u,Y,np.cross(u,Y)),.001)
        screw(part,p+side*.018*X-.042*Y-.026*Z,-Z,.0035)
    screw(part,p+.046*Y+.0084*Z,-Z,.0042)


def build(assembly,rims):
    """Keep the movable trim on the leaf, the frame and shoulder guides on the fuselage."""
    part = assembly.group("Cabin/Frame")
    glass = assembly.group("Cabin/WindowReveals/QuarterLights")
    backs = []
    for side,hand in ((-1,"Left"),(1,"Right")):
        leaf = assembly.group("Airframe/Doors/"+hand+"/Cabin")
        window(leaf,rims["door"+hand],side)
        door_frame(part,side)
        channel(part,side)
        q = reveal(glass,rims["rear"+hand],side,False)
        b = reveal(glass,rims["back"+hand],side,True)
        apron(part,q,side)
        backs.append(b[::-side])
        rear(part,backs[-1],side)
    cabin_returns.build(part,*backs)
    guides(assembly.group("Cabin/Lining"))
