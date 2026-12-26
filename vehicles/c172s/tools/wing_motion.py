"""Wing bearing relief, track hardware and flap-angle channel in the surveyed jig."""
import numpy as np

from surfaces import X,Y,Z,unit
import wing_data as wd
import wing_survey as foil


def sections(mesh,name,samples,side,origin):
    """Cap every open bay and bridge only the hem behind each bracket."""
    from skin_mesh import grid
    flap = name=='Flap'
    width = foil.gear(flap).slot_half_width
    centers = sorted(foil.slots(flap))
    entries = [(x,h) for x,h in samples if abs(h-.0023)>1e-6 and
               all(abs(x-u)>width+.004 for u in centers)]
    for u in centers:
        entries.extend([(u-width,0),(u+width,0)])
    entries.sort()
    rows = np.array([foil.moving(side*x,flap,h)-origin for x,h in entries])
    slots = [entries.index((x-width,0)) for x in centers]
    reverse = side<0
    # Lower and upper sheets behind the rectangular well are continuous.
    grid(mesh,rows[:,:4],reverse)
    grid(mesh,rows[:,-4:],reverse)
    grid(mesh,rows[:,[-1,0]],reverse)
    for i in slots:
        grid(mesh,rows[i:i+2, [3,-4]],reverse)
    for a,b in zip([0]+[i+1 for i in slots],slots+[len(rows)-1]):
        grid(mesh,rows[a:b+1,3:-3],reverse)
        for i,flip in ((a,reverse),(b,not reverse)):
            row = rows[i] if i in (0,len(rows)-1) else rows[i,3:-3]
            n = len(row)
            j = np.arange(n//2)
            from surfaces import triangles
            f = triangles(j[:-1],n-1-j[:-1],n-2-j[:-1],j[1:])
            f = np.vstack((f,[j[-1],n-1-j[-1],j[-1]+1]))
            mesh.add(row,f[:,::-1] if flip else f)


def roller(x,j):
    """The front and rear wheels of each support follow different slots."""
    p = foil.pin(x,True)
    d = wd.flap.roller_depths[j]
    return p+[0,d-wd.flap.pivot_depth,(.020,.001)[j]]


def travel(x,p,t):
    """World-space path under the two existing flap_angle transforms."""
    a = foil.mount('FlapRight' if x>0 else 'FlapLeft')[1]
    v = p-foil.pin(x,True)
    angle = np.deg2rad(30*t)
    return (p+np.sin(angle)*np.cross(a,v)+(1-np.cos(angle))*np.cross(a,np.cross(a,v))
            +t*np.array(wd.flap.travel_m))


def shields(part, origin, side, flap):
    """Blind the hardware wells with folded access plates fastened to the end ribs."""
    from skin_mesh import grid
    from surfaces import triangles
    width = foil.gear(flap).slot_half_width
    plate = part("Enamel","WellLids")
    for u in foil.slots(flap):
        # Roll the flap cover over the rail. On the aileron the hinge and
        # drive enter from above the lower return instead.
        sections = []
        for x in (side*u-width, side*u+width):
            row = foil.moving(x,flap,0)-origin
            edge = row[::-1][3:6] if flap else row[3:8]
            v = Z if flap else -Z
            outer = edge-.001*v
            inner = outer-.0014*v
            inner[-1] -= (.001 if flap else .005)*v
            sections.append(np.vstack([outer,inner[::-1]]))
        sections = np.array(sections)[::1 if flap else -1]
        grid(plate,sections,True,True)
        j = np.arange(len(edge)-1)
        n = len(sections[0])-1
        faces = triangles(j,j+1,n-j-1,n-j)
        plate.add(sections[0],faces)
        plate.add(sections[1],faces[:,::-1])


def rod_ends(x):
    """The drive tube is carried with the carriage. Its aft eye spans the well."""
    aft = foil.pin(x,True)-.042*Y
    return aft,aft+wd.flap.rod_length*unit(Y-.15*Z)


def drive_guide(hw,x):
    """Reconstructed clevis ways on the forward end of the actuator.

    The photo set hides the drive inside the cove. Capturing its stroke
    between two cheeks keeps the 8.83 inch eye spacing without another
    simulator channel. The moving eye runs on the same stroke as the trucks.
    """
    a = foil.mount('FlapRight' if x>0 else 'FlapLeft')[1]
    end = rod_ends(x)[1]
    def strut(p,q,r):
        hw("Forging","TrackAnchor").bar(*foil.jig([p,q]),r,6)
    for side in (-1,1):
        mid = end+side*.008*a
        path = np.array([travel(x,mid,t) for t in np.linspace(0,1,9)])
        t = unit(np.gradient(path,axis=0))
        path[0] -= .008*t[0]
        path[-1] += .008*t[-1]
        normal = unit(np.cross(a,t))
        for sign in (-1,1):
            curve = path+sign*.0068*normal
            hw("Forging","TrackAnchor").sweep(foil.jig(curve),.00145,a,6)
        for i in (0,-1):
            strut(path[i]-.0068*normal[i],path[i]+.0068*normal[i],.00145)
        # Anchor above the slot in the web, under the upper return.
        boss = foil.bank(x+side*.008,wd.flap.web_depth-.0036,1)
        boss[2] = foil.pin(x,True)[2]+.011
        strut(boss-.009*Z,boss+.012*Z,.0035)
        strut(boss,path[0],.0026)
        strut(boss+.009*Z,path[3]-.0068*normal[3],.0022)


def carriages(part,origin,s,flap):
    """Moving cheek plates and wheels, or upper hinge barrels and lower balance strip."""
    shields(part,origin,s,flap)
    def tube(label,material,start,end,r):
        a,b = foil.jig([start,end])-origin
        part(material,label).bar(a,b,r,8)
    a = foil.mount(('Flap' if flap else 'Aileron')+('Right' if s>0 else 'Left'))[1]
    if not flap:
        for x in wd.HINGES['Aileron']:
            p = foil.pin(s*x,False)
            tube('Hinges','Forging',p-.022*a,p+.022*a,.004)
        bounds = [wd.CONTROLS['Aileron'][0],*sorted(foil.slots(False)),wd.CONTROLS['Aileron'][1]]
        for left,right in zip(bounds,bounds[1:]):
            xs = np.linspace(left+.019,right-.019,6)
            pts = [foil.bank(s*x,foil.depth(x,False)+.018,-1)+.001*Z for x in xs]
            part('Forging','BalanceWeight').sweep(foil.jig(pts)-origin,.004,Y,6)
        return
    for x in wd.HINGES['Flap']:
        for j,k in enumerate((-1,1)):
            p = roller(s*x,j)
            hub = p+k*.006*a
            tube('FlapRollers','Chrome',hub-.0022*a,hub+.0022*a,.0064)
            tube('FlapHangers','Forging',hub+k*.0022*a,p+k*.017*a,.0032)
    # Push-pull rod from the centre station clevis to the rear spar passage.
    p,end = rod_ends(s*wd.flap.push_ws*wd.INCH)
    tube('FlapHangers','Forging',p-.018*a,p+.018*a,.006)
    tube('FlapRod','Chrome',p,end,.0048)
    tube('FlapRod','Chrome',end-.0108*a,end+.0108*a,.0038)


def passages():
    """Cut the lower flange and the two drive penetrations at their local heights."""
    for s in (-1,1):
        for x in wd.HINGES['Flap']:
            p = foil.bank(s*x,foil.lower_depth(x,True)+.012,-1)
            yield p*1000+Y,(33,27,38)
        for flap,x in ((True,wd.flap.push_ws*wd.INCH),(False,wd.sockets.rod_mm[0][0]*.001)):
            p = foil.pin(s*x,flap)
            y = foil.bank(s*x,foil.gear(flap).web_depth,1)[1]
            yield (1000*p[0],1000*y,1000*p[2]-(24 if flap else 30)),(24,30,39)


def guide_heads(part, origin, sheet):
    """Return the lower skin to the aft roller way at the 0478 opening."""
    from skin_mesh import Cast, Fasteners

    bed = wd.fixtures["guide_bed"]
    rail = wd.HINGES["Flap"][0]
    width = wd.flap.slot_half_width
    # The rear roller is 6 mm outboard of the track axis. Fold a cheek
    # into the well, leaving the measured guide width and running clearance.
    edge = rail + .006 - bed["width_mm"]*.0005 - .001
    left = rail - width
    cheek = part("Enamel", "GuideCheek")
    strips = []
    for u in (left-.0004, edge):
        lower = foil.moving(u, True, 0)[3:9]-origin
        lower[-1] = .62*lower[-2] + .38*lower[-1]
        strips.append(lower)
    loops = [[a-.0003*Z, a+.001*Z, b+.001*Z, b-.0003*Z]
             for a,b in zip(*strips)]
    cheek.loft(loops)
    # Close the well ahead of the shoe. Keep the aft end open for the
    # rollers throughout deployment, including the first 5 degrees.
    strips = []
    for u in (edge-.0003, rail+width+.0004):
        row = foil.moving(u, True, 0)[6:9]-origin
        strips.append([.15*row[0]+.85*row[1], row[1], .62*row[1]+.38*row[2]])
    cheek.loft([[a-.0002*Z, a+.0012*Z, b+.0012*Z, b-.0002*Z]
                for a,b in zip(*strips)])
    casts = Cast(cheek, 2), Cast(sheet, 2)
    heads = Fasteners(part("Rivet", "GuideRivets"))
    for x,y in .001*np.array(wd.fixtures["guide_right"]["xy_mm"]):
        # Preserve the pitch from 0478 and seat each row on its own bank.
        xy = foil.jig([x,y,0.])[:2]-origin[:2]
        heads.head(*casts[int(x>rail)].seat(xy, -1))


def guide_bed(hw, rail):
    """Fold the measured shoe against the underside of the aft roller way."""
    bed = wd.fixtures["guide_bed"]
    half = bed["width_mm"]*.0005
    reach = bed["length_mm"]*.0005
    y = bed["xy_mm"][1]*.001
    # The old survey used a solid wing box here. Retain the plan length
    # and width but follow the new rail in height and lateral position.
    def base(v):
        return np.array([np.interp(v,rail[::-1,1],q[::-1]) for q in rail.T])
    bottom = unit(np.cross(X, base(y-reach)-base(y+reach)))
    for label,mat,left,right,d0,d1 in (
        ("GuideBed","Oxide",-half,half,.0016,.0031),
        ("GuideLips","Enamel",-half,-half+.0014,.0028,.004),
        ("GuideLips","Enamel",half-.0014,half,.0028,.004),
    ):
        loops = []
        for v in np.linspace(y-reach,y+reach,5):
            # The underside of the shoe follows the shallower flap skin.
            drop = .303*(v-y+reach)
            rear = d0 if label == "GuideBed" else d0+drop
            profile = [left*X+rear*bottom,right*X+rear*bottom,
                       right*X+(d1+drop)*bottom,left*X+(d1+drop)*bottom]
            loops.append(base(v)+profile)
        hw(mat,label).loft(foil.jig(loops))


def tracks(hw,x):
    """Slot flanges swept about both roller loci, including stops at both ends."""
    a = foil.mount('FlapRight' if x>0 else 'FlapLeft')[1]
    def bar(label,start,end,r):
        hw('Forging',label).bar(*foil.jig([start,end]),r,6)
    for j,k in enumerate((-1,1)):
        p = roller(x,j)+k*.006*a
        path = np.array([travel(x,p,t) for t in np.linspace(0,1,9)])
        t = unit(np.gradient(path,axis=0))
        path[0] -= .010*t[0]
        path[-1] += .010*t[-1]
        n = unit(np.cross(a,t))
        h = wd.flap.roller_slot/2+.002
        for side in (-1,1):
            runs = path+side*h*n
            if x == wd.HINGES["Flap"][0] and k == 1 and side == 1:
                guide_bed(hw, runs)
            hw('Forging','TrackRails' if side>0 else 'Guide').sweep(
                foil.jig(runs),1.,a,section=[[-.0016,-.002],[.0016,-.002],[.0016,.002],[-.0016,.002]])
        for i,label in [(0,'TrackWeb'),(-1,'GuideStop')]:
            bar(label,path[i]-h*n[i],path[i]+h*n[i],.0017)
        anchor = foil.bank(x,wd.flap.web_depth-.00365,1)
        anchor[2] = path[0,2]+.004
        anchor[0] = path[0,0]
        bar('TrackAnchor',anchor,path[0],.003)
        bar('TrackBed',anchor-.014*Z,anchor+.014*Z,.0035)
        bar('Runner',anchor-.014*Z,path[0]-h*n[0],.0018)
    for sign in (-1,1):
        line = [foil.bank(x+sign*.018,d,-1)-.0014*Z for d in np.linspace(foil.lower_depth(x,True),wd.flap.web_depth-.006,3)]
        hw('Oxide','SlotReturn').sweep(foil.jig(line),.001,X,6)


def linkage(hw,s):
    """Attach the two guides and the aileron clevises to their respective spar faces."""
    drive_guide(hw,s*wd.flap.push_ws*wd.INCH)
    for x in wd.HINGES['Flap']:
        tracks(hw,s*x)
    for x in wd.HINGES['Aileron']:
        p = foil.pin(s*x,False)
        q = foil.bank(s*x,wd.aileron.web_depth-.00415,1)
        q[2] = p[2]-.013
        for label,start,end,r in [('BearingShoe',q-.014*Z,q+.014*Z,.004),
                                  ('BearingStem',q,p+.013*Y-.004*Z,.0035),
                                  ('BearingFork',p+.013*Y-.004*Z,p+.007*Y,.003)]:
            hw('Forging',label).bar(*foil.jig([start,end]),r,8)
    x = s*wd.sockets.rod_mm[0][0]*.001
    q = foil.pin(x,False)-.030*Z
    hw("Chrome","Pushrod").bar(*foil.jig([q+.171*Y,q-.010*Y]),.004,10)


def schedule(assembly):
    """Compose translation followed by rotation in the inclined local bearing frame.

    FlapLeft/Right roles implement rotation alone. Use the exterior joint
    stack so the carriage moves with the flap. The two slot curves are
    sampled in the same frame as the pivots and the commanded stroke.
    """
    for path,(mat,role,_,label) in assembly.metadata.items():
        if not path.startswith('ControlSurfaces/Flap'):
            continue
        mount = path.split('/')[1]
        from pxr import Gf
        a = foil.mount(mount)[1]
        rotation = np.array(Gf.Matrix3d(Gf.Rotation(Gf.Vec3d.XAxis(),Gf.Vec3d(*a))))
        stroke = np.array(wd.flap.travel_m) @ rotation.T
        joints = (('flap_angle',np.zeros(3),unit(stroke),np.linalg.norm(stroke)/30,True),
                  ('flap_angle',np.zeros(3),X,np.pi/180,False))
        assembly.metadata[path] = mat,'cabin_exterior',joints,label
