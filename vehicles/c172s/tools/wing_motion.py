"""Wing bearing relief, track hardware and flap-angle channel in the surveyed jig."""
import numpy as np

from surfaces import X,Y,Z,unit
import wing_data as wd
import wing_survey as foil


def sections(part,name,samples,side,origin):
    """Cap every open bay and bridge only the hem behind each bracket."""
    from skin_mesh import grid
    flap = name=='Flap'
    mesh = part("Enamel","Surface")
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
    # The flap slot opens only on the nose. Double back inside the
    # pressing to form a blind pocket for the two guide ways (IPC 57-50).
    stop = 8 if flap else 3
    grid(mesh,rows[:,:stop+1],reverse)
    grid(mesh,rows[:,-stop-1:],reverse)
    grid(mesh,rows[:,[-1,0]],reverse)

    def turn(row):
        return np.vstack((row[8:3:-1]+.0016*Z,row[-5:-10:-1]-.0016*Z))

    for i in slots:
        if flap:
            loop = [np.vstack((r[8],turn(r),r[-9])) for r in rows[i:i+2]]
            grid(part("Enamel","WellLids"),loop,reverse)
        else:
            grid(mesh,rows[i:i+2, [3,-4]],reverse)
    for a,b in zip([0]+[i+1 for i in slots],slots+[len(rows)-1]):
        grid(mesh,rows[a:b+1,stop:-stop],reverse)
        for i,flip in ((a,reverse),(b,not reverse)):
            if flap and i not in (0,len(rows)-1):
                from skin_mesh import patch
                patch(mesh,np.vstack((rows[i,8:-8],turn(rows[i])[::-1])),axes=(1,2),flip=not flip)
                continue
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
    return p+[0,d-wd.flap.pivot_depth,.017]


def travel(x,p,t):
    """World-space path under the two existing flap_angle transforms."""
    a = foil.mount('FlapRight' if x>0 else 'FlapLeft')[1]
    v = p-foil.pin(x,True)
    angle = np.deg2rad(30*t)
    return (p+np.sin(angle)*np.cross(a,v)+(1-np.cos(angle))*np.cross(a,np.cross(a,v))
            +t*np.array(wd.flap.travel_m))


def shields(part, origin, side):
    """Blind the hardware wells with folded access plates fastened to the end ribs."""
    from skin_mesh import grid
    from surfaces import triangles
    width = wd.aileron.slot_half_width
    plate = part("Enamel","WellLids")
    for u in foil.slots(False):
        # The hinge and drive enter above the lower return.
        sections = []
        for x in (side*u-width, side*u+width):
            edge = foil.moving(x,False,0)[3:8]-origin
            outer = edge+.001*Z
            inner = outer+.0014*Z
            inner[-1] += .005*Z
            sections.append(np.vstack([outer,inner[::-1]]))
        sections = np.array(sections)[::-1]
        grid(plate,sections,True,True)
        j = np.arange(len(edge)-1)
        n = len(sections[0])-1
        faces = triangles(j,j+1,n-j-1,n-j)
        plate.add(sections[0],faces)
        plate.add(sections[1],faces[:,::-1])


def rod_ends(x):
    """The drive tube is carried with the carriage. Its aft eye spans the well."""
    aft = foil.pin(x,True)+.004*Y+.017*Z
    return aft,aft+(wd.flap.rod_length-.044)*unit(Y-.26*Z)


def drive_guide(hw,x):
    """Reconstructed clevis ways on the forward end of the actuator.

    The photo set hides the drive inside the cove. Capturing its stroke
    between two cheeks leaves 44 mm concealed inside the spar without another
    simulator channel. The moving eye runs on the same stroke as the trucks.
    """
    a = foil.mount('FlapRight' if x>0 else 'FlapLeft')[1]
    end = rod_ends(x)[1]
    def strut(p,q,r):
        hw("Forging","TrackAnchor").bar(*foil.jig([p,q]),r,6)
    for side in (-1,1):
        mid = end+side*.00805*a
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
    if not flap:
        shields(part,origin,s)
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
    tube('FlapRod','Chrome',p,end,.00305)
    tube('FlapRod','Chrome',end-.011*a,end+.011*a,.0038)


def passages():
    """Pierce the two rear webs for the control drives only."""
    for s in (-1,1):
        for flap,x in ((True,wd.flap.push_ws*wd.INCH),(False,wd.sockets.rod_mm[0][0]*.001)):
            p = foil.pin(s*x,flap)
            y = foil.bank(s*x,foil.gear(flap).web_depth,1)[1]
            yield (1000*p[0],1000*y,1000*p[2]-(24 if flap else 30)),(24,30,39)


def lower_apron(hw,s):
    """Fixed lower lip with short open-ended rebates for the guide tongues."""
    from skin_mesh import patch,grid,Fasteners
    bed = wd.fixtures["guide_bed"]
    span,y = np.array(bed["xy_mm"])*.001
    delta = span-wd.HINGES["Flap"][0]
    # The lower sheet continues the last generator of the wing to the
    # tangent under the retracted nose. Carry the dihedral to both cuts.
    def point(u,v):
        x = s*u
        root = foil.bank(x,foil.lower_depth(x,True),-1)
        z = root[2] + (root[1]-v)*.0541
        return np.array([x,v,z])
    # Keep the exposed fold at the surveyed lower station (GLLCH
    # and N345B). Only the two shoes and the shorter actuator guard
    # project aft. The return over each bearing hides the mouth of
    # the nose slot from below with the flap retracted.
    apron = hw("Enamel","LowerApron")
    def guard(uv):
        ring = foil.jig(np.array([point(a,b) for a,b in uv]))
        patch(apron,ring,flip=True)
        patch(apron,ring+.0012*Z)
        grid(apron,[ring,ring+.0012*Z],s<0,True)

    def fold(u):
        return foil.bank(s*u,foil.lower_depth(u,True),-1)[1]

    rod = wd.flap.push_ws*wd.INCH
    guard([(rod-.019,fold(rod-.019)),(rod-.017,-.710),
           (rod+.017,-.710),(rod+.019,fold(rod+.019))])
    for x in wd.HINGES["Flap"]:
        u = x+delta
        a,b = x-.019,u+.017
        guard([(a,fold(a)),(a,-.705),(u-.017,-.778),
               (u-.016,-.811),(u-.007,-.811),(u-.007,-.765),
               (u+.007,-.765),(u+.007,-.811),(u+.016,-.811),
               (b,-.705),(b,fold(b))])
        # Axes are in the fitting jig. Transport adds 0.0232 slope
        # along the shoe and 0.028 across it at the first station.
        along = unit(Y-.01944*Z)
        across = unit(X+s*.0049*Z)
        n = unit(np.cross(across,along))
        axes = (np.cross(along,n),along,n)
        center = point(u,y)-.0019982*Z
        w,h = bed["width_mm"]*.001,bed["length_mm"]*.001
        hw("Enamel","GuideBed").box(foil.jig(center),(w,h,.0028),.001,3,axes)
        for sign in (-1,1):
            foot = center+sign*(w-.0014)*.5*axes[0]-.00025*Z
            hw("PaintLap","GuideLips").box(foil.jig(foot),(.0014,h,.004),0,1,axes)
        hw("Enamel","SlotReturn").box(foil.jig(center+.022*along+.001*n),
                                      (.012,.007,.004),0,1,axes)
    heads = Fasteners(hw("Enamel","GuideRivets"))
    for x,v in .001*np.array(wd.fixtures["guide_right"]["xy_mm"]):
        heads.head(foil.jig(point(x,v)),unit([s*.037,-.0541,-1]))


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


def linkage(hw,s):
    """Attach the two guides and the aileron clevises to their respective spar faces."""
    lower_apron(hw,s)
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
