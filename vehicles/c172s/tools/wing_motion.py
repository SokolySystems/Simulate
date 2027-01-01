"""Wing bearing relief, track hardware and flap-angle channel in the surveyed jig."""
import numpy as np

from surfaces import X,Y,Z,unit
import wing_data as wd
import wing_survey as foil


def pressing_grid(mesh, rows, entries, reverse):
    """At the foot of a bead use the tangent of the adjoining flat sheet."""
    from skin_mesh import grid
    from surfaces import weighted_normals
    grid(mesh, rows, reverse)
    flat = np.array([height == 0 for _, height in entries])
    # Only use faces between unraised stations for the web. Keep the
    # shoulder normals on the crown, and the existing nose and hem rolls.
    land = np.repeat(flat, rows.shape[1])
    points = mesh.points[-1]
    faces = mesh.faces[-1] - (mesh.count - len(points))
    faces = faces[land[faces].all(axis=1)]
    ids, local = np.unique(faces.ravel(), return_inverse=True)
    if len(ids):
        mesh.normals[-1][ids] = weighted_normals(points[ids],local.reshape(-1,3))


def sections(part,name,samples,side,origin):
    """Cap every open bay and bridge only the hem behind each bracket."""
    from skin_mesh import grid
    flap = name=='Flap'
    mesh = part("Enamel","Surface")
    width = foil.gear(flap).slot_half_width
    centers = sorted(foil.slots(flap))
    # The flat shoulder can end at a rib. Retain the crest on the
    # aft pressing even when the drive cut comes close to the last land.
    entries = [(x,h) for x,h in samples if abs(h-.0023)>1e-6 and
               all(abs(x-u)>width+(.0008 if h else .004) for u in centers)]
    for u in centers:
        entries.extend([(u-width,0),(u+width,0)])
    entries.sort()
    rows = np.array([foil.moving(side*x,flap,h)-origin for x,h in entries])
    # Separate folded edge from the skin. Its visible return catches light
    # from above and a recessed crease runs continuously along its top.
    from skin_foils import rolled_edge
    rolled_edge(part, rows, side, .01255 if flap else .00255)
    # 0454 and 0455. A short, dark reveal where the die fades into
    # the folded land. Follow the local crown even on a tapered panel.
    for i in range(1,len(entries)-1):
        a,b,c = [h for _,h in entries[i-1:i+2]]
        if b <= a or b < c:
            continue
        p = rows[i:i+2,-1].mean(0)
        crest = rows[i:i+2,-2].mean(0)
        tangent = unit(crest-p)
        lip = p+.31*(crest-p)+.00018*Z
        across = .0037*X
        part("LapEdge","DieReturn").cap(np.array([
            lip-across, lip-.0013*tangent, lip+across, lip+.0026*tangent]))

    slots = [entries.index((x-width,0)) for x in centers]
    reverse = side<0
    if flap:
        return flap_wells(part,mesh,rows,slots,entries,side)
    # IPC 57-60. Carry the underside of the stamping to the rolled nose
    # between the hinge ribs. Only the upper return is cut back for the fork.
    from skin_mesh import patch
    # The flat lower land departs from its chord by under 0.02 mm.
    # Avoid two redundant subdivisions along every pressing.
    rows = np.delete(rows,[2,3],axis=1)
    pressing_grid(mesh,rows[:,:7],entries,reverse)
    pressing_grid(mesh,rows[:,-5:],entries,reverse)
    grid(mesh,rows[:,[-1,0]],reverse)
    for i in slots:
        folds = np.array([pocket(row) for row in rows[i:i+2]])
        for k in range(folds.shape[1]-1):
            grid(mesh,folds[:,k:k+2],reverse)
    for a,b in zip([0]+[i+1 for i in slots],slots+[len(rows)-1]):
        pressing_grid(mesh,rows[a:b+1,6:-4],entries[a:b+1],reverse)
        for i,flip in ((a,reverse),(b,not reverse)):
            row = rows[i]
            if i not in (0,len(rows)-1):
                row = np.vstack((row[6:-4],pocket(row)[-2:0:-1]))
            patch(mesh,row,axes=(1,2),flip=not flip)


def pocket(row):
    """Lower skin folded inward below the bearing, then up the rear face."""
    return np.vstack((row[6], row[5]+.004*Z, row[2]+.004*Z, row[-5]))


def flap_wells(part,mesh,rows,slots,entries,side):
    """Nose cutouts. The roller tracks enter below, the drive above the bend."""
    from skin_mesh import patch,grid
    reverse = side<0
    lids = part("HeelSheet","WellLids")
    width = wd.fixtures["flap_track"]["rim_half_mm"]*.001
    grid(mesh,rows[:,[-1,0]],reverse)
    for i in slots:
        u = .5*(entries[i][0]+entries[i+1][0])
        drive = abs(u-wd.flap.push_ws*wd.INCH)<1e-6
        start = 16 if drive else 8
        wall = []
        for j,sign in ((i,-1),(i+1,1)):
            row = rows[j]
            if not drive:
                # Round the two aft corners. Open out to full roller clearance
                # above the visible turn at the mouth of the track.
                inset = wd.flap.slot_half_width-width
                # The nose kicks forward locally around the flange in
                # 0478, then returns to the unbroken lower pressing.
                row[13:17,1] += [.00035,.00155,.00185,.00055]
                row[13:17,2] -= [.00025,.00135,.00155,.0005]
                bias = wd.fixtures["flap_track"]["rim_offset_mm"]
                t = np.clip((row[8:17,1]-row[8,1])/.039,0.,1.)
                row[8:17,0] += side*.001*(bias-.15+.86*t)
                row[8:17,1] += .001*(-.50+1.51*t)
                # Match the turned shoulder at the mouth to the survey.
                row[8:17,2] += .001*np.array([-3.01,-2.98,-2.93,-2.69,-2.28,-1.78,-.93,1.65,-2.99])
                row[15,1] -= .0013+.014*np.clip(u-.9906,-.16,.16)
                if u < 1.2:
                    # Roll the rim under the forward cheek. Preserve the
                    # two tangents and keep the moving nose clear of the cove.
                    row[13:15,1] += [.00116,.00418]
                    row[11:16,2] -= [.0002,.001,.00395,.00644,.00314]
                    # The inboard corner rises sooner, with a wider
                    # land behind the wing lip. Leave the side gap open.
                    if sign < 0:
                        row[14,1] -= .00152
                        row[14,2] += .00151
                        row[15,2] -= .00046
                row[8:17,0] -= side*sign*(inset+np.array([.0032,.00095,0,0,0,0,0,0,0]))
            low = row[start:3:-1]+.00165*Z
            low[:,0] = row[0,0]
            if drive:
                low[0,1] -= .0015
            inner = np.vstack((low,row[-5:-10:-1]-.00165*Z))
            wall.append(np.vstack((row[start],inner,row[-9])))
            patch(lids,np.vstack((row[start:-8],inner[::-1])),axes=(1,2),
                  flip=(sign<0)==reverse)
        grid(lids,wall,reverse)
        grid(mesh,rows[i:i+2,:start+1],reverse)
        if u < 1.2:
            grid(mesh,rows[i:i+2,-9:],reverse)
        else:
            # 0445, 0454 and 0455. Only the nose and lower skin are
            # slotted here. Stamp the remaining top sheet behind the slot.
            top_bridge(part, mesh, rows[i:i+2,-9:], side, u)
    for a,b in zip([0]+[i+1 for i in slots],slots+[len(rows)-1]):
        pressing_grid(mesh,rows[a:b+1],entries[a:b+1],reverse)
    patch(mesh,rows[0],axes=(1,2),flip=not reverse)
    patch(mesh,rows[-1],axes=(1,2),flip=reverse)


def top_bridge(part, mesh, edges, side, centre):
    """Close on the two original end edges so neither the hem nor well has a T joint."""
    from skin_mesh import grid
    x = 1.4446 if centre < 2 else 2.1786
    station = (x-centre+wd.flap.slot_half_width+np.array([-.008,-.002,.002,.008]))
    f = station[:,None,None]/(2*wd.flap.slot_half_width)
    rows = np.concatenate((edges[:1], edges[:1]*(1-f)+edges[1:]*f, edges[1:]))
    rows[2:4,-5:-1,2] += .0033
    dies = list(enumerate((0, 0, .0033, .0033, 0, 0)))
    pressing_grid(mesh, rows[:,1:-1], dies, side < 0)
    for a,b,flip in [(0,1,side<0),(-1,-2,side>0)]:
        # Start on the unsplit edge, walk up the next course, fan back.
        p = np.vstack((rows[0,a],rows[:,b],rows[-1,a]))
        t = [[0,j,j+1] for j in range(1,len(p)-1)]
        mesh.add(p,np.array(t)[:,::-1] if flip else np.array(t))
    peak, end = rows[2:4,-2:].mean(0)
    lip = end+.31*(peak-end)+.00018*Z
    along = unit(peak-end)
    part("LapEdge","DieReturn").cap(np.array([
        lip-.0037*X,lip-.0013*along,lip+.0037*X,lip+.0026*along]))


def roller(x,j):
    """The front and rear wheels of each support follow different slots."""
    p = foil.pin(x,True)
    d = wd.flap.roller_depths[j]
    return p+[0,d-wd.flap.pivot_depth,.017]


def travel(x,p,t):
    """World-space path under the two flap transforms on this side."""
    a = foil.mount('FlapRight' if x>0 else 'FlapLeft')[1]
    v = p-foil.pin(x,True)
    angle = np.deg2rad(30*t)
    return (p+np.sin(angle)*np.cross(a,v)+(1-np.cos(angle))*np.cross(a,np.cross(a,v))
            +t*np.array(wd.flap.travel_m))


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
        hw("Forging","TrackAnchor").bar(*foil.jig([p,q]),r,4)
    for side in (-1,1):
        mid = end+side*.00805*a
        path = np.array([travel(x,mid,t) for t in np.linspace(0,1,9)])
        t = unit(np.gradient(path,axis=0))
        path[0] -= .008*t[0]
        path[-1] += .008*t[-1]
        normal = unit(np.cross(a,t))
        for sign in (-1,1):
            curve = path+sign*.0068*normal
            hw("Forging","TrackAnchor").sweep(foil.jig(curve[::2]),.00145,a,4)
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
            pts = [foil.bank(s*x,foil.depth(x,False)+.018,-1)+.008*Z for x in xs]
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
            yield (1000*p[0],1000*y,1000*p[2]-(21 if flap else 30)),(24,30,33 if flap else 39)


def tongue(hw,x):
    """Returned track extension and angled backing cheek inside the short mouth."""
    side = np.sign(x)
    ref = foil.pin(x,True)
    # Coordinates relative to the roller datum. Bend beneath the nose
    # into the two track cheeks, leaving the pressed lips free to move.
    def pt(y,z,u=0.):
        # The 0478 guide is deeper at the nose. The heel turns toward
        # the inboard wall of the slot without displacing the roller.
        reach = min(1.,max(0.,-z/36.))
        toe = reach*min(1.,max(0.,(98-y)/41.))
        offset = np.array([side*(u-1.-1.35*reach), y-3.-.75*toe, z+17*reach-2.35*toe])
        if abs(x) < 1.5:
            # The end of the inboard channel tucks down behind the
            # rolled wing lip in 0478. Carry the cheek with the two
            # flanges, preserving the track anchor and the free end.
            turn = np.clip((y-57.)/41.45, 0., 1.)*reach
            offset += turn*np.array([side*2.8, -.74, -6.65])
        return foil.jig(ref + .001*offset)
    arm = hw("Enamel","GuideBlade")
    # Lower flange, angled cheek and return up to the guide channel.
    def plate(mesh,points,w):
        from skin_mesh import grid,patch
        loop = [np.array([pt(y,z,u+edge*w/2) for y,z,u in points]) for edge in (-1,1)]
        grid(mesh,loop,side<0,True)
        patch(mesh,loop[0],axes=(1,2),flip=side>0)
        patch(mesh,loop[1],axes=(1,2),flip=side<0)
    # The pale folded lip and the exposed edge of the inclined flange are
    # distinct in the reverse view. Both are part of the stationary guide.
    stop = 98.45 if abs(x)<1.5 else 101.
    # Carry the lower flange around the upper corner as a bent
    # channel under the fixed lip. The roller datum stays put.
    plate(arm,[(57,-47,-.7),(stop-4,-43,-.7),(stop-1,-43.1,-.7),
               (stop,-43.7,-.7),(stop,-41.4,-.7),(stop-4,-41.5,-.7),
               (57,-45.5,-.7)],11.6)
    plate(hw("BayPaint","GuideCheek"),[(57.5,-46,4.9),(98,-41.5,4.9),
                                      (96,8,4.9),(69,8,4.9)],1.45)
    flange = hw("HeelSheet","GuideFlange")
    plate(flange,[(57.2,-48,2),(stop,-44.1,5),(stop,-42.85,5),(57.2,-46.75,2)],4.)
    plate(flange,[(57.2,-47.35,-6.1),(stop,-43.5,-6.1),
                  (stop,-37,-6.1),(65,-43,-6.1)],1.)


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
    drive_guide(hw,s*wd.flap.push_ws*wd.INCH)
    for x in wd.HINGES['Flap']:
        tracks(hw,s*x)
        tongue(hw,s*x)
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
        channel = 'flap_left_angle' if mount == 'FlapLeft' else 'flap_right_angle'
        joints = ((channel,np.zeros(3),unit(stroke),np.linalg.norm(stroke)/30,True),
                  (channel,np.zeros(3),X,np.pi/180,False))
        assembly.metadata[path] = mat,'cabin_exterior',joints,label
