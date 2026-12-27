"""Fixed jamb trim, moving glass mouldings and rear surrounds for the 172S."""

import numpy as np

import cabin_returns
import upper_trim
from cabin_stations import to_model, to_survey
from canopy import section
from headliner import TAIL, rail, sheet
from surfaces import FINISHES, GRAIN_PITCH_M, X, Y, Z, rounded, triangles, unit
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
    top = np.clip((path[:,2:3]-.51)/.085, 0., 1.)
    top *= np.clip((.184-path[:,1:2])/.072, 0., 1.)
    head = top*np.clip((path[:,1:2]+.454)/.100, 0., 1.)
    # The head bead folds back onto the glass. Its front radius
    # begins before the jamb curve, the heel rolls out at the stile.
    crown = np.clip((path[:, 2:3]-.525)/.082, 0., 1.)
    crown = crown*crown*(3.-2.*crown)*np.clip((.188-path[:,1:2])/.069,0.,1.)
    # Continue the three flutes into one soft arch before the front bend.
    elbow = np.exp(-((path[:,1:2]-.201)/.053)**2-((path[:,2:3]-.593)/.050)**2)
    bead = np.maximum(crown, elbow)
    relief = .0015*elbow
    # Narrow the glass bead at the hinge. The backing stays on the
    # flange. A full-width seal here overlaps the radius of the pane.
    edge = .009+.003*toe-.0029*crown-.0021*elbow
    # The outer weatherstrip at the aft radius of the leaf sits
    # inside the clear line. Carry the black lip round that bend.
    aft = np.exp(-((path[:,1:2]+.515)/.044)**2-((path[:,2:3]-.590)/.036)**2)
    edge += .0019*aft
    band(leaf("GlazingRubber","DoorSeal"), path, radial, out,
         [(-.005,-.002),(edge-.001+.0008*crown,-.001),(edge,-.009+.005*crown),
          (.003-.0045*crown,-.013),(-.006-.003*crown,-.012)])
    lip = aperture(path,side) - (.0081*bead)*radial
    inside = unit(np.cross(out,np.roll(lip,-1,axis=0)-np.roll(lip,1,axis=0)))
    if np.sum(inside*(lip.mean(0)-lip)) < 0:
        inside = -inside
    folds = []
    # The fixed dust bead is the first roll at the head. Continue
    # the second, wider one into the three flutes on the side.
    profile = ((-16,12),(-14,14),(-12,15),(-10,15.5),(-9,15),
               (-7,13),(-5,12),(-3,11),(-1,10))
    head = np.maximum(head, bead)
    for centre in (-.016-.0032*top,-.0095-.0016*top,-.003):
        for a in np.linspace(.0,np.pi,3,endpoint=False):
            d = centre-.00325*np.cos(a)
            t = .012+.0041*np.sin(a)
            width,depth = profile[len(folds)]
            folds.append(lip+(d+head*(.001*width-d))*inside
                         -(t+head*(.001*depth-t)-relief*min(1., len(folds)/4))*out)
    # Carry the moving backing flange under the tight fixed shelf
    # over the port hinge. Retain the three visible flute widths.
    land = .005*elbow*np.clip((path[:,1:2]-.172)/.026,0.,1.) if side < 0 else 0.
    folds += [lip-(.010-relief)*out,lip, path-.002*out,
              path-(.018+land)*radial-.004*out, lip-(.021+.003*toe-.006*bead+land)*inside-.008*out]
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
    # One circular bend tangent to the straight jamb and the head.
    # Reserve the first nine stations on the turn for the rivet row.
    rake = .213 if side > 0 else .232
    radius = .101 if side > 0 else .103
    height = rail(front-.173)[1]-.014
    angle = np.linspace(0., np.arctan2(1., rake), 11)
    end = front+.003
    tangent = height-radius*(1.-np.cos(angle[-1]))
    start = end-rake*(tangent-.273)-radius*np.sin(angle[-1])
    run = np.linspace(p, start, 26)
    crown = np.column_stack((run, rail(run)[1]-.014))
    a = bezier([(rear-.016,.24),(rear-.016,.49),(rear-.014,.573),
                (rear+.014,crown[0,1]),crown[0]],24)
    turn = np.column_stack((start+radius*np.sin(angle), height-radius*(1.-np.cos(angle))))
    drop = np.r_[np.linspace(tangent,.307,11),.298,.290,.285,.281]
    leg = np.column_stack((end-rake*(drop-.273),drop))
    y,z = np.vstack([a[:-1],crown[:-1],turn[:-1],leg]).T
    x = rail(y)[0]+.009+.014*np.clip((rear+.085-y)/.085,0.,1.)
    # Tuck the three ribs into the flange at the height of the sill.
    foot = np.clip((.312-z)/.031,0.,1.) * (y>.14)
    x += .011*foot**2
    y += .011*foot**2
    return np.column_stack((side*x,y,z))


def hinge_fillet(path):
    """Blend the wide hinge land into the concealed header flange."""
    return np.clip((path[:,1:2]-.160)/.06,0.,1.)*np.clip((path[:,2:3]-.265)/.052,0.,1.)


def door_frame(part, side, flange):
    """Painted frame flange, domed rivets, sewn piping and curved rail below the liner."""
    out = side*X
    path = door_path(side, flange)
    tangents = unit(np.diff(path,axis=0))
    tangent = np.vstack((tangents[0], tangents[:-1]+tangents[1:], tangents[-1]))
    radial = unit(np.cross(tangent, X))
    # The aft packing is beneath the stop, with the visible vertical
    # edge carried by the welt. Recess the flange to meet the B post.
    aft = np.clip((-.456-path[:,1:2])/.090,0.,1.)
    # The welt rides on the cabin side of the flange, below the rail.
    # Fade into the vertical run before the door rounds the corner.
    lower = .012 * np.clip((path[:,2:3]-.553)/.076, 0., 1.)
    welt = lower * np.clip(-radial[:,2:3], 0., 1.)
    welt *= np.clip((.24-path[:,1:2])/.10, 0., 1.)

    # Carry the hinge-side flange out to the back of the rubber.
    # End the flat on the binding. Below the shoulder the first
    # gasket flute is visible almost to the bottom of the window.
    foot = np.clip((.332-path[:,2:3])/.055, 0., 1.)
    flare = (.008-.008*foot)*hinge_fillet(path) if side > 0 else 0.

    def trim(mesh, profile, inset=0., facing=None):
        rings = np.stack([path + ((u+inset)*(1-.51*aft))*radial + v*out for u,v in profile],axis=1)
        # Reduce straight runs without moving the stitch and rivet datums.
        # Check every section corner against the replacement chord.
        keep = np.ones(len(path),bool)
        for i in range(1,len(path)-1):
            if not keep[i-1]:
                continue
            line = rings[i+1]-rings[i-1]
            arm = rings[i]-rings[i-1]
            gap = np.linalg.norm(np.cross(arm,unit(line)),axis=1)
            if gap.max() < .00056 and path[i,2] > .309:
                keep[i] = False
        if facing is None:
            section(mesh,rings[keep])
            return
        # End the pale hinge facing at the foot of the riveted bend.
        # Both parts are capped on the shared cross-section.
        joint = np.flatnonzero((leg[:,0] > .75) & keep)[0]
        section(mesh,rings[:joint+1][keep[:joint+1]])
        section(facing,rings[joint:][keep[joint:]])
    # Wide, flat front land in 0403. Turn the outboard edge under
    # the soft dust binding, then narrow the land into the riveted
    # flange in the top corner. The straight land between the
    # two rolls remains visible end on through the opening.
    leg = hinge_fillet(path) * np.clip((.600-path[:,2:3])/.046,0.,1.)
    leg *= 1.-foot
    depth = .020 + .0105*leg - .011*foot
    if side < 0:
        # The rounded port hinge corner exposes the short riveted shelf.
        # The raised jamb surface ends at a rolled hinge shelf.
        # Keep the backing broad above the bend where the leaf closes.
        z = path[:,2:3]
        curve = hinge_fillet(path)*np.clip((z-.488)/.069, 0., 1.)
        curve *= np.clip((.654-z)/.018, 0., 1.)
        rise = np.clip((z-0.566)/.055, 0., 1.)
        shelf = 0.0061 + 0.0028*rise**2*(3.-2.*rise)
        depth += curve*(shelf-depth)
        # Taper the hidden return to the width of the riveted
        # shelf. Keep the exposed face wide enough for both heads.
        flare = -.006*curve
    trim(part("FrameGrey","DoorFrame"),[
        (-.017,.005),(-.015,depth),(-.008,depth),(.024+flare,depth),
        (.026+flare,depth-.001),(.026+flare,.005),
        (.025+flare,.002),(.022+flare*.12,.001),(.007,.001)],
        facing=part("JambGrey","DoorFrame/HingeFacing"))
    welt += .001*leg
    if side < 0:
        welt -= .006*hinge_fillet(path)*np.exp(-((path[:,2:3]-.584)/.042)**2)
    trim(part("PipingGrey","JambWelt"),[
        (-.010,.009),(-.010,.002),(-.009,-.002),(-.006,-.004),
        (0.,-.0048),(.005,-.004),(.008,-.002),(.009,.001),(.009,.009)], welt)
    lining = [
        (-.025,.023),(-.025,-.002),(-.023,-.006),(-.013,-.006),
        (-.011,-.005),(-.010,-.001),(-.010,.010)]
    if side < 0:
        lining = [(-.025,.018),(-.025,.006),(-.022,0.),(-.013,-.002),
                  (-.011,0.),(-.010,.010)]
    trim(part("PipingGrey","JambRoll"),lining)
    seam = path+(welt-.006)*radial-.00425*out
    length = np.r_[0.,np.cumsum(np.linalg.norm(np.diff(seam,axis=0),axis=1))]
    for s in np.arange(.001,length[-1]-.003,.0048):
        a,b = np.column_stack([np.interp([s,s+.0026],length,v) for v in seam.T])
        part("Ivory","SealStitch/Weave").bar(a,b,.00025,5)
    for i,margin in ((45,.014),(47,.014),(49,.014),(52,.014),(54,.014),(56,.014),(57,.022),(57,.013)):
        c = path[i]+margin*radial[i]+.001*out
        if side < 0 and i == 56:
            # The single head follows the jamb below the last bend,
            # above the two smaller spacings on the straight run.
            c += .00835*unit(tangent[i]) - .0013*radial[i]
        if side < 0 and i == 57:
            # Measure from the tangent onto the flat shelf, not from
            # a tessellation knot within the bend.
            along = unit(path[59]-path[58])
            c = path[58] + .005*along + (margin-.0036)*unit(np.cross(along,X)) + .001*out
        part("FrameGrey","FrameRivets/Fasteners").revolve(c, -out, [
            (-.001,.00235),(.0002,.00235),(.0008,.0019),(.0013,.0008)],9)


def dimple(part, p, n, radius=.00315):
    """Shallow pressed cup with a rolled lip and a slightly sunken centre."""
    part("JambEnamel","FrameRivets/Fasteners").revolve(p,n,[
        (-.0006,radius),(.00016,radius),(.00068,.76*radius),
        (.00086,.54*radius),(.00047,.32*radius),(.00031,.14*radius)],12)


def strike_hardware(part, fixings, out, end):
    """Door stop, latch guide and recessed claw on the aft jamb (0399)."""
    face = (end+.006)*Y
    plate = part("StrikeSteel","StrikePlate")
    # Four rivets at 33 by 90 mm centres. The claw turns out over the
    # lip of the black throat, directly below the nylon door stop.
    strike = .512*out + face + .158*Z
    # The inboard end turns over the fixed pillar foot. Press the claw
    # into the mouth of the rebate so the welt passes it at first opening.
    def land(x):
        return .00077 + .00333*np.clip((.523-x)/.021,0.,1.)

    def pressing(mesh, height, width, centre, level, gauge, radius, relief=0.):
        # Section the sheet along the bend, retaining a round plan end.
        path = np.r_[-width/2+.00012,-width/2+.00065,-width/2+radius,
                      .502-centre,.523-centre,width/2-radius,width/2-.00065,width/2-.00012]
        rings = []
        for dx in path:
            x = centre+dx
            r = max(0.,abs(dx)+radius-width/2)
            h = height/2-radius+np.sqrt(max(0.,radius**2-r**2))
            fold = land(x)+relief
            rings.append([face+x*out+(fold+y)*Y+(level+z)*Z
                          for y,z in ((-gauge,-h),(-gauge,h),(0.,h),(0.,-h))])
        section(mesh,rings)

    pressing(plate,.108,.060,.512,.158,.0045,.004)
    pressing(part("HardRubber","LatchThroat"),.014,.046,.518,.141,.0009,.004,.0004)
    # Fit the claw to the curved section. Give its outer end a rolled
    # hook and expose the two ends of the pivot pins on the front.
    jaw = part("AnodizedBlack","StrikePlate/Claw")
    pressing(jaw,.010,.042,.518,.141,.00065,.003,.00083)
    throat = strike+.006*out-.017*Z+.00112*Y
    jaw.box(throat+.019*out+.0011*Y,(.007,.00152,.014),.002,2)
    for x in (.504,.519):
        pin = x*out+face+.141*Z+(land(x)+.0011)*Y
        plate.bar(pin,pin+.0004*Y,.0018,10)
    recess = part("FrameGrey","StrikePlate/Stop")
    recess.box(throat+.018*Z+.005*out,(.023,.00085,.014),.002,2)
    part("Keeper","StrikePlate/Catch").box(throat+.018*Z+.009*out+.00065*Y,
                                            (.018,.0012,.010),.0004,1)
    for x in (.493,.526):
        for z in (.112,.202):
            p = x*out+face+z*Z+land(x)*Y
            fixings("Alloy","Rivets/Fasteners").revolve(p,Y,[
                (-.001,.004),(.00035,.004),(.00095,.003),(.00125,.0019),(.0005,.001)],14)
    # Folded spring bracket on the corner doubler. Its lower pair
    # of rivets can be seen below the central screw on the open door.
    bracket = part("JambEnamel","StrikeFixings/Doubler")
    # Curl into the same bend as the stop, keeping the screw fully
    # seated on its tab above the lower pair of rivets.
    bracket.box(.519*out+face+.0006*Y+.552*Z,(.041,.0017,.042),.004,2)
    for u in (.505,.523):
        dimple(part,u*out+face+.0014*Y+.539*Z,Y)
    # Recess the fixing behind the rear stile when the door shuts.
    stop = .521*out+face+.585*Z+.00025*Y
    plate.box(stop+.003*Y,(.015,.004,.026),.004,2)
    part("JambEnamel","StrikeFixings/Tab").box(stop+.006*Y+.004*Z,(.013,.003,.021),.004,1)
    screw(fixings,stop+.0076*Y,Y,.00245)
    for u,z in ((.506,.50),(.514,.259),(.503,.021)):
        screw(fixings,u*out+face+z*Z,Y,.00245)


def entry(part, fixings, side, flange):
    """Single painted jamb, rolled stop and top row of countersunk rivets."""
    out = side*X
    end = flange[:,1].min()
    top = flange[:,2].max()+.003
    # The shoulder radius blends into a straight, sloping flange. Follow
    # the flare at the bottom of the post instead of ending above the sill.
    radius = .082
    a = np.linspace(0.,np.pi/2,13)
    elbow = np.column_stack((end+radius*(1-np.cos(a)), top-radius*(1-np.sin(a))))
    # Along the port head the visible flange turns into the hinge
    # behind the piping. Keep the row of heads on its flat underside.
    run = np.r_[-.285, -.055, np.linspace(.008,.200,10)] if side < 0 else np.array([-.285,.06,.200])
    line = np.vstack(([end,-.247],[end,.02],[end,.235],[end,.47],elbow,
                      np.column_stack((run, np.full_like(run,top)))))
    y,z = line.T
    normal = np.vstack((np.tile(Y,(4,1)),np.outer(np.cos(a),Y)-np.outer(np.sin(a),Z),
                        np.tile(-Z,(len(run),1))))
    j = np.clip((y-end)/radius,0.,1.)
    inner = .481 - .009*j - .009*np.clip((.24-z)/.22,0.,1.)
    bend = np.clip((y-.06)/.14,0.,1.)
    inner += .046*(bend**3 if side < 0 else bend)
    outer = .545 - .010*np.clip((z-.49)/.15,0.,1.)
    face = y[:,None]*Y + z[:,None]*Z + .006*normal
    if side < 0:
        # Turn the painted shelf down to the flange at the A post.
        face -= np.outer(.010*bend**3, Z)
    strips = []
    # The back of the roll laps over the entry return. In the bend
    # the quarter garnish sees the outside of this fold from behind.
    lap = -.009-.017*4*j*(2-j)*(1-j)**2
    for u,v in ((0,lap[:,None]),(0,-.003),(.05,0.),(.96,0.),(1,-.002),(1,lap[:,None])):
        strips.append(face+np.outer(inner+u*(outer-inner),out)+v*normal)
    section(part("JambEnamel","JambFacing"),np.stack(strips,axis=1))
    bead = face+np.outer(inner+.002,out)
    gauge = np.full(len(face), .0065)
    if side < 0:
        # The dust bead is pressed into the rebate under the port
        # channel. Bury its end before the flange turns away (0403).
        seat = np.clip((y+.155)/.23,0.,1.)
        bead += np.outer(seat,.005*Z-.0004*out)
        gauge -= .0038*seat
    else:
        # Push the upper bead onto the edge of the seal where the
        # strip tapers down to the front screw. Overlap the backing.
        gauge += .00105*j
        # Compress the head of the stop against the fixed flange.
        bead += np.outer(np.clip((y-end-.056)/.08,0.,1.), .001*Z)
        gauge -= .0004*j
    part("EdgeRubber" if side < 0 else "PipingGrey","JambSeal").sweep(bead,gauge,out,10)
    # Run the dust strip continuously around the elbow, moving it
    # towards the skin to clear the rear stile during initial travel.
    lip = face+np.outer(outer-.003+.0016*np.sin(np.pi*j),out)
    # Set the bead back below the rolled face in the tightest
    # part of the corner and emerge again at the head.
    lip -= .0058*np.sin(np.pi*j)[:,None]*normal
    part("EdgeRubber","StrikeFixings/DustLip").sweep(lip,.00165,out,7)
    # Worn primer at the inner edge of the latch return. Break the
    # narrow band at the striker plate and ease its ends into the paint.
    primer = part("Primer","StrikeFixings/Wear")
    for lo,hi in ((.018,.104),(.211,.39)):
        levels = np.linspace(lo,hi,6)
        gauge = .00045 + .00135*np.sin(np.linspace(0,np.pi,len(levels)))**2
        strip = []
        for h,d in zip(levels,gauge):
            u = .538-.0006*np.cos(198*h)
            strip.append([out*(u+du)+(end+.0048+v)*Y+h*Z
                          for du,v in ((-d,0.),(d,0.),(d,.0015),(-d,.0015))])
        section(primer,strip)
    # Exposed paint at the chafed corner of the upper stop.
    primer.box(.485*out-.349*Y+(top-.0061)*Z,(.003,.024,.0005),.00022,2)
    primer.box(.521*out+(end+.0139)*Y+.601*Z,(.008,.0006,.004),.0005,1)
    # Measured projected spacing on the forward-facing flange of 0399.
    for y0 in np.arange(-.459, 0. if side < 0 else .141, .041):
        p = (.513+.014*(y0+.46))*out+(y0+.005)*Y+(top-.006)*Z
        dimple(part,p,-Z)
    if side < 0:
        # Broader rolled heads in the light-coloured hinge channel.
        for y0 in (.059, .094, .129):
            drop = .010*np.clip((y0-.060)/.14,0.,1.)**3
            p = .491*out + y0*Y + (top-.006-drop)*Z
            fixings("Ivory","Heads/Fasteners").revolve(p,-Z,[
                (-.001,.00265),(.0002,.00265),(.00074,.0021),(.001,.0012)], 10)
    for i in (4,8,12,16):
        dimple(part,face[i]+.498*out,normal[i])
    for z0 in (.045,.237,.462):
        dimple(part,.491*out+(end+.006)*Y+z0*Z,Y,.0026)
    front = flange[(flange[:,1]>.21)&(flange[:,2]>.247)]
    front = front[np.argsort(front[:,2])]
    # A thin binding runs out under the metal at the hinge. Feather
    # its return where the flange turns up under the roof (0404).
    taper = np.clip((front[:,2:3]-.556)/.051, 0., 1.)
    reach = .0175 - taper*.0135
    section(part("PipingGrey","HingeReturn"),np.stack([
        front+u*out+v*Y for u,v in [(-.029,.007),(-.029,.002),(.001,.002),
                                     (reach-.002,-.001),(reach,.001),(reach,.007)]],axis=1))
    for p in front[1:-1:3]:
        dimple(part,p-.012*out+.002*Y,-Y)
    strike_hardware(part,fixings,out,end)


def channel(part, side):
    """Aluminium screw strip against the rolled shoulder and the fixed B post."""
    y = np.linspace(-.488 if side > 0 else -.496,.190,26)
    if side < 0:
        y = np.r_[y[:-4], np.linspace(y[-4], .190, 9)]
    x,z = rail(y)
    # The port extrusion has a deeper lower lip by the forward
    # screw (0399/0403). Return to the common land at the joint.
    drop = .0075*np.exp(-((y-.052)/.108)**4) if side < 0 else 0.
    # Port strip rolls down at the A pillar, passing under the
    # screw tongue. Its outboard land stays on the airframe.
    bend = .0128*np.exp(-((y-.125)/.046)**2) if side < 0 else .0032*np.exp(-((y-.120)/.087)**2)
    rings = []
    for a,b in [(-.004,-.008),(-.004,.009),(-.002,.011),(.005,.011),
                (.012,.008),(.048,.008),(.048,-.010),(-.002,-.010)]:
        # The outer flange stays on the jamb head, the inner on the liner.
        land = np.column_stack((side*(x+a), y, z+b-(drop if b<0 else 0.)-bend*(a<.008)))
        if side < 0 and a < .008 and b > 0:
            # Follow the two visible tangents to the port strip. The
            # top folds under the liner at the screw, then turns into
            # the crown. Leave the screw land and flange fixed.
            land[:, 2] += np.interp(y, [-.122,-.031,.025,.056,.080,.100,.112,.126,.147,.170],
                                   [0.,-.0098,-.0088,-.0064,-.0026,.0018,.0038,.0003,-.0024,-.0045])
        rings.append(to_survey(land) if a == .048 else land)
    section(part("RailPaint","Rail"),np.stack(rings,axis=1))
    # Return over the quarter apron and the joint at the aft end
    # of the door rail. The folded lip sits behind the headliner land.
    y = np.linspace(-.895,-.422,15)
    x,z = rail(y)
    loops = [np.column_stack((side*(x+a),y,z+b)) for a,b in
             ((-.003,-.003),(.005,-.006),(.008,.004),(.008,.048),(-.002,.048))]
    section(part("RailPaint","RailReturn"),np.stack(loops,axis=1))
    # The upper quarter garnish wraps the wing shoulder. End the
    # exposed flange at the joint with the raked rear pillar.
    y = np.linspace(TAIL,-.588,25)
    x,z = rail(y)
    spring = np.sin(np.pi*(y-y.min())/np.ptp(y))**.7
    # The thin edge of the quarter garnish follows the pressed shoulder.
    # Only the return behind it is wide at the joint with the B post.
    width = .006 + .027*spring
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
    # The painted face flares forward over the seal at the door elbow
    # and sits just proud of the quarter apron (0400 and 0405).
    height = np.linspace(.174,.657,7)
    t = (height-.174)/.483
    face = .459-.024*t**2
    loops = []
    for z, inset, f in zip(height, face, t, strict=True):
        # Keep the outboard return against the painted flange even
        # where the inboard face turns in to meet the rail.
        depth = .489-.004*f**3-inset
        # The fixed padded nose covers the dark joint behind the
        # moving stile. Keep its aft tangent on the quarter trim.
        nose = .016*np.sin(np.pi*f)**2
        u,v = rounded(.054+.037*f**3+nose,depth,.006,3).T
        loops.append(np.array([side*(inset+.5*depth),-.604-.004*f+.5*nose,z])
                     + np.outer(u,Y)+np.outer(v,X))
    section(part("PostVinyl","CentrePillar"),loops)
    # Both harnesses feed from above. Seat the flush blank and screw
    # heads on the actual land, including its forward cant.
    out = side*X
    slope = (face[-1]-face[-3])/(height[-1]-height[-3])
    normal = unit(out-slope*Z)
    axes = (Y,-normal,side*unit(Z+slope*out))
    p = np.interp(.569,height,face)*out-.603*Y+.569*Z
    part("PostVinyl","BeltBezel").box(p+.0017*normal,(.042,.0038,.018),.006,3,axes)
    part("PostVinyl","BeltPassage").box(p-.0002*normal,(.034,.0006,.006),.002,2,axes)
    for y,z in ((-.587,.594), (-.604,.330), (-.604,.605)):
        x = np.interp(z,height,face)
        screw(part, np.array([side*x,y,z]),-out,.0021 if y > -.6 else .003)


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
    # Narrow lip at the upper forward radius, where the quarter
    # reveal meets the post. Leave the outside glass and seal alone.
    head = np.clip((path[:,2]-.405)/.164, 0., 1.)
    bead = .006 + .008*foot*nose - .0045*head
    depth = .020 - .006*head*nose + .010*np.exp(-((path[:,1]+1.19)/.175)**2)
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
    return TAIL - (1.393+TAIL)*np.clip((rail(TAIL)[1]-z)/(rail(TAIL)[1]-.337),0.,1.)


def apron(part, path, side):
    """Ray from the quarter-light centre to the four lands of the one-piece side panel."""
    y,z = path[:,1:].T
    cy,cz = -.966,.429
    dy,dz = y-cy,z-cz
    # Project to the first intersection with the four bordering lands.
    r = np.maximum.reduce((dy/(-.590-cy),dy/(-1.393-cy),dz/(.629-cz),dz/(.218-cz)))
    # Clip to the sloping jamb before mapping the end of each ray
    # to the rail. Clamping Y afterwards folds the transom back on itself.
    slope = (1.393+TAIL)/(rail(TAIL)[1]-.337)
    r = np.maximum(r,(slope*dz-dy)/(cy-jamb(cz)))
    a,b = dy/r,dz/r
    u = cy+a
    top = rail(u)[1]+.009
    zz = .218 + (cz+b-.218)*(top-.218)/(.629-.218)
    # The aft post rakes forward under the new single-piece backlight.
    u = np.maximum(u, jamb(zz))
    # Tuck both returns behind the baggage lining. The starboard
    # transom otherwise pokes through the carpet opposite the hatch.
    turn = np.clip((-u-1.072)/.112, 0., 1.)
    zz = np.maximum(zz, .218 + .075*turn)
    x = rail(u)[0]-.008-.009*np.exp(-((zz-.241)/.056)**2)
    # Tuck the sill behind the rolled edge of the sidewall. Its half-width
    # is constant to the bench shoulder, then tapers aft by 120 mm/m.
    belt = .494 - .120*.040*np.logaddexp(0., (-u-.797)/.040)
    x += (belt-x)*np.clip((.325-zz)/.085, 0., 1.)
    x = np.maximum(x, .431 * turn * np.clip((.345-zz)/.048, 0., 1.))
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
    # Turn under the retainer before returning to the higher glass
    # flange. Progressively shorten the leg down the raked post.
    # The header hangs lower under the centre hanger and rises
    # over each seat before the short turn down to the pillar.
    radius = abs(line[:,0])
    dip = .010 * np.exp(-(radius/.138)**2)
    rise = .0076 * np.exp(-((radius-.254)/.069)**2)
    drop = (.022 + dip - rise)*np.clip((line[:,2]-.547)/.063,0.,1.)
    fold = line-.001*Y-drop[:,None]*Z
    return np.stack((line, fold, run), axis=1)


def backlight_band(part, left, right):
    """Join the two returns with a common gauge around the rear corners."""
    band = np.concatenate((rear(left,-1)[:0:-1], rear(right,1)))
    # The upper glass edge sits forward of the retainer. Offset
    # perpendicular to the return, including the two raked legs.
    along = np.gradient(band.mean(axis=1), axis=0)
    inward = unit(np.cross(along, band[:,2]-band[:,0]))
    wall = .003*inward[:,None,:]
    rings = np.concatenate((band, band[:,::-1]+wall), axis=1)
    part("RailPaint","RearPost").brow(rings, hard_sides=True)
    rear_retainer(part, to_survey(band))


def rear_retainer(part, band):
    """Seat the trim and fasteners on the cabin face of the folded return."""
    mid = len(band)//2
    span = np.argmax(band[mid:,0,0])
    # The glazing flange returns forward over the rear of the liner.
    # Lay the strip across that flange, turning up towards the dogleg.
    start, stop = band[mid-span:mid+span+1,1:].transpose(1,0,2)
    # Cut the strip back before the vertical reveal. Leave the
    # support and the glazing lip continuous into the corner.
    start, stop = start.copy(), stop.copy()
    for run in (start, stop):
        run[[0,-1]] = .34*run[[0,-1]] + .66*run[[1,-2]]
    u = start[:,0]/start[-1,0]
    # The 0399 section passes on the glazing side of the hanger,
    # the 0400 screw lands on the folded side. Blend across the mount.
    t = .10 + .10*u**6 + .64/(1.+np.exp((u+.026)/.081))
    cross = unit(stop-start)
    normal = unit(np.cross(cross, np.gradient(start, axis=0)))
    land = start + t[:,None]*(stop-start)
    section(part("Ivory","RearRetainer"), np.stack([
        land + a*cross + b*normal for a,b in [(-.0055,-.001),(-.0055,.001),
            (-.004,.0025),(.004,.0025),(.0055,.001),(.0055,-.001)]],axis=1))
    for x in (-.226,-.128,.128,.226):
        i = np.argmin(abs(land[:,0]-x))
        screw(part,land[i]+.0025*normal[i],normal[i],.0022)
    # Aft moulding hanger and two screws, IPC 25-20-10 fig. 01, 20–21.
    mount = land[span] + .0025*normal[span]
    hook = part("DoorTrim", "CoatHook")
    hook.box(mount-.001*Z, (.042,.015,.004), .003, 1)
    hook.sweep([mount, mount-.013*Z, mount-.019*Z+.005*Y,
                mount-.019*Z+.018*Y, mount-.012*Z+.021*Y],
               .001, X, section=[(-5,-2),(5,-2),(5,2),(-5,2)])
    for dx in (-.014,.014):
        part("Brushed", "HookScrews").revolve(
            mount+dx*X, -Z, [(.002,.0024),(.004,.002)], 5, seated=True)


def aft_channels(part):
    """Finish the corner beads between the rear window and the side aprons."""
    for side in (-1,1):
        z = np.linspace(.337,rail(TAIL)[1],12)
        y = jamb(z)
        path = np.column_stack((side*rail(y)[0],y,z))
        part("DoorTrim","CornerBead").sweep(path,.0055,X,8)


def guides(part):
    """Press the curved belt plate and cut two angled slots through its full thickness."""
    radii = np.array([.004,.006,.009,.034,.051,.061,.0647,.068,.073,.076,.078,.079,.0798])
    x = np.r_[-radii[::-1], 0., radii]
    half = .016 + np.sqrt(.038**2 - np.maximum(0.,abs(x)-.042)**2)
    slot = upper_trim.slot_axis(x)
    width = np.where((abs(x)<.005)|(abs(x)>.063),.0034,.0053)
    # Round the forward corners away from the exposed screw boss.
    nose = half-.005*np.clip((x-.010)/.040,0.,1.)
    nose -= .004 * np.clip((-x-.012)/.042,0.,1.)**2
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
        # The raised cheek extends beyond the end of each web slot.
        # Keep the bores and screw lands fixed when rolling the ends.
        cheek = np.clip((abs(u)-.0647)/.0151, 0., 1.)
        cheek *= cheek*(3.-2.*cheek)
        return upper_trim.plate(u+.008*np.sign(u)*cheek,v,h-.004*cheek).reshape(-1,3)
    base, rim, back = layer(.0032,0),layer(0,.0038),layer(0,.0097)
    n = len(base)
    faces = np.vstack((face[:,::-1],face+2*n,triangles(left,right,right+n,left+n),
                       triangles(left+n,right+n,right+2*n,left+2*n)))
    # Keep the walls of the bores sharp, independent of the broad face.
    plate = part("GuideIvory","BeltAnchor")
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
        # A return on the long walls of each bore. Keep the lining
        # open right through the plate so that the web can turn.
        for lip in (-1,1):
            run = []
            for span in (.006, .009, .034, .051, .061, .063):
                x = span*side
                run.append([upper_trim.plate(x,upper_trim.slot_axis(x)+lip*d,h)
                            for d,h in ((.0042,.001),(.0056,.001),(.0056,.009),(.0042,.009))])
            section(part("Retainer","WebSlot"), run)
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
    backlight_band(part, left, right)
    aft_channels(part)
    cabin_returns.parcel(part, to_survey(left), to_survey(right))
    guides(assembly.group("Cabin/Lining"))
    upper_trim.build(assembly)


# Local trim recipes, linear colour, metal fraction and roughness.
FINISHES.update({
    "GuideIvory": ((.792,.778,.732),0.,.43),
    "JambGrey": ((.325,.318,.310), .01,.65),
    "PipingGrey": ((.308,.291,.284), 0.,.82),
    "JambEnamel": ((.772,.725,.684), .02,.49),
    "EdgeRubber": ((.199,.174,.163), 0.,.52),
    "Primer": ((.55,.416,.164), .04,.61),
    "StrikeSteel": ((.315,.296,.280), .55,.36),
    "Keeper": ((.243,.188,.114), .29,.51),
})
GRAIN_PITCH_M.update({"PipingGrey":.00024,"JambGrey":.00019,"JambEnamel":.00049,"EdgeRubber":.00033})
