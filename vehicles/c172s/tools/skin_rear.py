"""Fixed quarter lights and one-piece rear glazing, IPC 56-20-00 figure 01.

Work directly in the final station frame after forming the entrance jambs and before
cutting the baggage door. Dimensions on the section drawing below are in mm, positive aft.
"""
import numpy as np
import skin_baggage

from airframe_map import map_point, fs
from canopy import surround
from skin_body import POST_FLOOR
import skin_doors
from skin_foils import CAP_EDGE, wd, wing_control, wing_edges, wing_row
from skin_mesh import Cast, Fasteners, grid, patch, stud
from surfaces import Mesh, X, Y, Z, unit

def cubic(t, data, samples, closed=False, start=None):
    """Interpolate on nonuniform stations with common second derivatives."""
    n = len(t)
    h = np.diff(t)
    slope = np.diff(data, axis=0) / h[:, None]
    a = np.eye(n)
    b = np.zeros_like(data, dtype=float)
    i = np.arange(1, n-1)
    a[i,i-1], a[i,i], a[i,i+1] = h[:-1], 2*(h[1:]+h[:-1]), h[1:]
    b[i] = 6*np.diff(slope, axis=0)
    if closed:
        a[0, [n-2, 0, 1]] = [h[-1], 2*(h[0]+h[-1]), h[0]]
        b[0] = 6*(slope[0]-slope[-1])
        a[-1,0] = -1
    elif start is not None:
        a[0,:2] = [2*h[0], h[0]]
        b[0] = 6*(slope[0]-start)
    second = np.linalg.solve(a,b)
    j = np.clip(np.searchsorted(t,samples)-1, 0, n-2)
    v = ((samples-t[j])/h[j])[:,None]
    u = 1-v
    return (u*data[j]+v*data[j+1] + h[j,None]**2/6 *
            ((u**3-u)*second[j] + (v**3-v)*second[j+1]))


def flank(s, z):
    """Half breadth in mm at the quarter land. Fade into the post, roll and hatch."""
    def ease(x):
        u = np.clip(x, 0, 1)
        return u*u*(3-2*u)

    s, z = np.broadcast_arrays(s, z)
    width = skin_baggage.flank(s, z)
    fade = ease((s-580)/63)*ease((1470-s)/171)
    fade *= ease((z-131-154*ease((s-920)/230))/124)*ease((690-z)/130)
    # The three rows below the sill are independent depth ties in
    # 0435/0445/0446. Retain their section below the aperture.
    fade *= 1-ease((s-700)/130)*ease((354+.11*(s-846)-z)/99)
    # Cubic along the fuselage, quadratic through each section. IMG_0399
    # constrains X, 0435 and 0445 the front tangent, 0446 the lower land.
    u = np.clip((s-635)/675, 0, 1)
    v = (z-435)/168
    a = -.4 + 2.35*v + 1.05*v*v
    b = -5.32 - 8.48*v - .47*v*v
    c = -6.02 - 8.48*v - 1.96*v*v
    d = 1.00 - 8.48*v - .15*v*v
    return width + fade*(a*(1-u)**3 + 3*u*(1-u)*(b*(1-u)+c*u) + d*u**3)


def side_points(y,z,side):
    """Evaluate a section in aircraft metres, including the return at the post."""
    return np.array([side*.001*flank(-1000*y,1000*z), y, z])


def side_light(side):
    """Virtual corners in station and height, mm. Clockwise seen from starboard."""
    a, b, c, d = np.array([[627.0,267.80], [1397.7,369.95],
                            [1197.84,583.83], [622.5,596.0]])
    def arc(q, before, after, radius):
        return skin_baggage.fillet(q, before, after, radius)

    def span(lo, hi, count, camber=0., skew=0., length=1.):
        t = np.linspace(0,1,count+2)[1:-1,None]
        run = lo+t*(hi-lo)
        factor = ((hi[0]-lo[0])/length)**2
        run[:,1] += (factor*t*(1-t)*(4*camber+skew*(2*t-1))).ravel()
        return run

    # Match the incoming and outgoing sill slopes instead of rounding the
    # entire front post with a spline. The two forward punches have R38/31.
    fore = arc(a, d, a+.04*(b-a)+[0,-3.44], 38)
    heel = arc(b, b-.09*(b-a)+[0,-10.82], c, 65.71)
    rake = arc(c, b, c+.14*(d-c)+[0,1.00], 61.76)
    head = arc(d, d-.04*(d-c)+[0,.32], a, 31)
    s,z = np.vstack((fore, span(fore[-1],heel[0],18,-28.03,-24.45,b[0]-a[0]),
                     heel, span(heel[-1],rake[0],7),
                     rake, span(rake[-1],head[0],13,2.08,0,c[0]-d[0]),
                     head, span(head[-1],fore[0],7))).T
    return np.column_stack((side*flank(s,z), -s, z))[::(-side)]*.001


def wing_datum():
    """Use the actual inboard rib and flap hem, both in aircraft coordinates."""
    x = wd.plan.panel_start
    section = map_point('wing',wing_row(x, 'Flap'))
    hem = map_point('wing',[x,wing_edges(x)[1],wing_control(x,True)[3]])
    return section[len(section)//2:][::-1], hem


def rear_sheet():
    """Loft the full pane through the crown, both raked pillars and lower arc."""
    # The cabin datum locates the glass retainer independently of the flap hem.
    # Both triangular returns belong to this pane.
    r = np.linspace(0,1,33)
    top = np.empty((len(r),3))
    top[:,1] = -1.1824260169966395-.044*r**4
    top[:,2] = .6874899077494808-.020*r**2-.018*r**8
    top[:,0] = r*side_points(*top[-1,1:],1)[0]
    # The lower frame turns into the cabin on the two sides. Its soft bend
    # is seen nearly end-on in 0451 and close to tangent in 0467.
    shape = np.array([
        (0,1718,505), (94,1714,503), (185,1706,499), (267,1688,493),
        (339,1667,480), (394,1632,460), (432,1583,441), (453,1529,426),
        (flank(1469,416),1469,416),
    ])
    foot = cubic(np.linspace(0,1,len(shape)),shape,r,start=[756,0,0])*[.001,-.001,.001]
    t = np.linspace(0,1,19)[:,None,None]
    rows = top + t*(foot-top)
    # Oblique rays in 0467 graze the middle of the sheet before
    # reaching the lower frame. Ease the crown into the fixed deck
    # without moving the side tangent or dipping under the cone.
    v = t[:,:,0]
    bow = .021+.215*r**2-.095*r**4-.016*v*(1-r**2)**2
    bow += .21*r**2*(1-r**2)*(1-v)**2
    rows[:,:,2] += bow*v*(1-v)
    # In side views the front edge leans into the sill. The oblique
    # 0467 view constrains the tangent at the very end of that turn.
    sweep = .050*r**2-.180*r**4*v**3+.102*r**2*(1-r**2)*(1-v)
    rows[:,:,1] -= sweep*v*(1-v)
    y,z = rows[:,-1,1:].T
    edge = .001*flank(-1000*y,1000*z)
    rows[:,:,0] += (edge-rows[:,-1,0])[:,None]*r**5
    # 0453 sees the return end-on. Ease into the sharp fall towards
    # the post earlier, retaining the post and centreline tangents.
    turn = np.sin(np.pi*np.clip((r-.36)/.64, 0, 1))**2 * v**2
    # The left-hand grazing view (0467) constrains the fore-and-aft
    # component as the same lip rolls down into the corner.
    rows[:,:,1] += turn*np.interp(r, [.36, .50, .625, .75, .875, 1.],
                                [-.0009, .0022, .0066, .0116, .019, .031])
    rows[:,:,2] -= .007*turn
    # Final sill offsets (Y, Z) in mm at equal half-girth stations. The
    # exposed lip in 0467 and clamped edge in 0453 agree through the turn.
    lip = cubic(np.linspace(0,1,6),np.array([
        [-.77,-.39], [.90,-3.15], [.81,-8.90], [8.50,-8.61],
        [5.14,-2.76], [1.16,.31]]), r, start=[0,0])
    arch = 4*v*(1-v)*(1-r*r)
    rows[:,:,1] += .001*(v*v*lip[:,0] + .52*arch*r*r)
    rows[:,:,2] += .001*(v*v*lip[:,1] + arch*(1.60-11.40*r*r))
    y,z = rows[:,-1,1:].T
    rows[:,:,0] += (.001*flank(-1000*y,1000*z)-rows[:,-1,0])[:,None]*r**5
    return np.concatenate((rows[:,:0:-1]*[-1,1,1],rows),axis=1)


def cap(trim, front, top, post, side):
    """Continue the metal skin to the flap jamb and the unchanged rear retainer."""
    from wing_joint import return_edge, deck
    # The top of the cant rail belongs to the side-light survey. Hold the
    # original rail from the door post to the upper rear-window corner.
    t = np.linspace(0,1,13)
    y = top[0,1]*t + front[0,1]*(1-t) + (top[-1,1]-top[0,1])*t**3
    z = front[-1,2]*(1-t)+top[-1,2]*t+.008*np.sin(np.pi*t)
    wall = np.column_stack((side*.001*flank(-1000*y,1000*z),y,z))
    wall[0],wall[1],wall[-1] = front[-1],post,top[-1]
    edge = return_edge(side,top)
    edge[0] = front[23]
    # A single chart for the upper skin. The short transverse run at
    # the opening meets the wing lip along its full width.
    rim = np.vstack((front[:23],edge[:-1],top[::-1],
                     [[0,-s,deck(0,s)] for s in edge[-2:0:-1,1]*-1
                      if s<1.17 and s!= -edge[4,1]]))
    guides = []
    for s in np.r_[np.arange(.59,1.14,.05),1.125,1.15]:
        width = .513 if s<.845 else .575
        for x in np.arange(.052,width-.016,.052):
            guides.append([side*x,-s,deck(x,s)])
    patch(trim,rim,axes=np.stack((side*X,Y),axis=1),flip=side<0,guides=guides)
    q = trim.points[-1]
    x,s = abs(q[:,0]),-q[:,1]
    dx = (deck(x+.0001,s)-deck(x-.0001,s))/.0002
    dy = (deck(x,s+.0001)-deck(x,s-.0001))/.0002
    trim.normals[-1][:] = unit(np.column_stack((-side*dx,dy,np.ones(len(s)))))
    # The web is folded under the eave. The closing wedge dies into
    # the pillar at the retainer, without moving the glass perimeter.
    web = []
    for i,(a,b) in enumerate(zip(edge[:-1],wall[:-1])):
        if i==0:
            web.append(front[23:])
            continue
        c = a.copy()
        c[0] = side*.575
        c[2] = np.interp(-a[1],[.54,.58155,.84,1.15,1.226],[.665,.666,.679,.682,.649])
        if i>=10:
            c = a - Z*max(.002,(a[2]-b[2])*.14)
        if i<=4:
            c[1] = min(-.58155,a[1]+.035)
        # A short radius turns the underside into the side stamping.
        run = c-b
        web.append([a, a*.68+c*.32, a*.35+c*.65, c, c-.12*run, c-.4*run,
                    b+.3*run+.004*Z, b+.12*run+.003*Z,b+.045*run+.002*Z,b])
    grid(trim,web,side>0)
    r = np.vstack((web[-1],top[-1]))
    f = [[j,j+1,10] for j in range(9)]
    trim.add(r,np.array(f)[:,::-side])
    return wall


def retainers(outer,rim,n,back):
    """Form the seal and folded edge on the local glass tangent plane."""
    tangent = unit(np.roll(rim,-1,axis=0)-np.roll(rim,1,axis=0))
    inward = unit(np.cross(n,tangent))
    if not back:
        # Fold the metal back under the sheet. Only a 1.8 mm dark line
        # shows on the outside (0399, 0445), without a raised rubber bead.
        surround(outer("WhitePaint", "QuarterFold"), rim, inward, n,
                 [(-.005,-.0028),(-.0003,-.003),(-.0003,.0003)],closed=True)
        surround(outer("HardRubber", "QuarterBedding"), rim, inward, n,
                 [(-.0004,-.002),(.0018,-.002),(.0018,.00068),(-.0004,.00084)],closed=True)
        return
    surround(outer("QuarterSeal"), rim, inward, n,
             [(-.001,-.002),(.010,-.002),(.010,.0006),(-.001,.001)],closed=True)
    surround(outer("WhitePaint"), rim, inward, n,
             [(-.010,-.003),(-.001,-.003),(-.001,.0013),(-.010,.0006)],closed=True)


def install_back(assembly,glass,sheet):
    """One connected disc across X=0. Export complementary rim runs only."""
    pane = assembly.meshes['Airframe/CabinGlass']
    grid(pane,sheet,True)
    # grid runs right then aft, so the outward face uses reverse winding.
    n = unit(np.cross(*np.gradient(sheet,axis=(0,1))))
    pane.normals[-1] = n.reshape(-1,3)
    def border(a):
        return np.vstack((a[0,:-1],a[:-1,-1],a[-1,:0:-1],a[:0:-1,0]))
    rim = border(sheet)[::-1]
    outer = assembly.group('Airframe/WindowSurrounds','cabin_exterior')
    retainers(outer,rim,border(n)[::-1],True)
    for side in (-1,1):
        half = sheet[:,32::side]
        path = np.vstack((half[0,:-1],half[:-1,-1],half[-1,::-1]))
        glass[side,'back'] = path[::-side]


def header_screws(outer, trim, sheet):
    """Project all five fasteners onto the exposed face of the folded header."""
    metal = Mesh()
    for part in (trim, outer("WhitePaint")):
        metal.add(np.vstack(part.points), np.vstack(part.faces), np.vstack(part.normals))
    host = Cast(metal, axis=2)
    heads = outer("Enamel", "UpperRetainerScrews")
    for station in sheet[0,8::12]:
        point, normal = host.seat((station + .006*Y)[:2], 1)
        if normal[2] <= 0:
            raise ValueError("rear retainer screw landed inside the roof")
        stud(heads, point, normal, .0032, recessed=True)


def build(assembly,glass):
    """Replace both drilling blanks with pierced, sectioned final sheets."""
    m = assembly.meshes
    sheet = rear_sheet()
    install_back(assembly,glass,sheet)
    wall = Mesh()
    fixed = m['Airframe/CabinTrim']
    trim = Mesh()
    pane = m['Airframe/CabinGlass']
    outer = assembly.group('Airframe/WindowSurrounds','cabin_exterior')
    framing = m['Airframe/CabinWhite']
    # The common lower curve of each wall is part of the keel. The aft ring
    # comes directly from the uncut front edge of the tailcone.
    count = POST_FLOOR+1
    from wing_joint import register_crown
    register_crown(fixed)
    for j,side in enumerate((-1,1)):
        i = 2*j
        post = skin_doors.front(assembly, glass, wall, framing.points[i], side)
        boundary = np.vstack((framing.points[i+1][:count],post))
        skin_baggage.form_pan(m["Airframe/GearStruts"], m["Airframe/TailCone"], boundary[:count], j, side)
        aft = m['Airframe/TailCone'].points[0][(side*np.arange(11,33))%64]
        half = sheet[:,32::side]
        rows = fixed.points[j].reshape(-1,33,3)
        grid(trim,rows[:-1],side>0)
        front = rows[-2]
        rail = cap(trim,front,half[0],rows[-1,-1],side)
        # Form the narrow return between the rear sill and the cone.
        turn = np.linspace(half[-1,-1],aft[12],10)[1:-1]
        # At the bottom corner carry the slope of the flank through to the
        # fixed bulkhead instead of interpolating a long diagonal chord.
        turn[:,0] = side*.001*flank(-1000*turn[:,1],1000*turn[:,2])
        turn[:,0] += np.linspace(0,1,10)[1:-1]**3 * (
            aft[12,0]-side*.001*flank(-1000*aft[12,1],1000*aft[12,2]))
        deck = np.vstack((half[-1],turn,aft[12:]))
        patch(trim,deck,axes=np.stack((X-side*.7*Z,Y+.54*Z),axis=1))
        edge = np.vstack((boundary,rail[1:],half[1:,-1],turn,aft[12:0:-1]))
        rim = side_light(side)
        glass[side,'rear'] = rim
        holes = [rim]
        def section(y,z):
            return side_points(y,z,side)
        if side < 0:
            holes.append(skin_baggage.install(assembly,flank,section))
            for key,run in zip(("opening","leaf","flange"),skin_baggage.jambs(flank)):
                glass[key+"Baggage"] = run
        patch(wall,edge,holes,(1,2),side<0,section,.028)
        patch(pane,rim,(),(1,2),side<0,section,.044)
        for mesh in (wall,pane):
            p = mesh.points[-1]
            s,z = -p[:,1]*1000,p[:,2]*1000
            ds = flank(s+.5,z)-flank(s-.5,z)
            dz = flank(s,z+.5)-flank(s,z-.5)
            mesh.normals[-1] = unit(np.column_stack((np.full(len(p),side),ds,-dz)))
        # The belly roll ends at the first lengthwise edge of the side.
        # Share the analytic tangent with the pan at every formed section.
        floor = m["Airframe/GearStruts"].normals[j].reshape(-1,12,3)
        floor[:count-1,-1] = wall.normals[-1][:count-1]
        retainers(outer,rim,pane.normals[-1][:len(rim)],False)
        # Match the rolled roof edge and deck to the common flank tangent.
        start = len(boundary)-1
        start += len(rail)+len(half)-2
        join = slice(len(half[-1])-1,len(half[-1])+len(turn)+1)
        trim.normals[-1][join] = wall.normals[-1][start:start+len(turn)+2]
        cone = m['Airframe/TailCone']
        normals = cone.normals[0][24:33]*[side,1,1]
        trim.normals[-1][-len(normals):] = normals
    m['Airframe/CabinWhite'] = wall
    m['Airframe/CabinTrim'] = trim
    header_screws(outer, trim, sheet)
    laps(assembly)
    pan_turn(m)


def pan_turn(meshes):
    """Carry the complete formed lower arc down to the 0453 belly line."""
    from skin_loft import keel

    def ease(t):
        t = np.clip(t, 0., 1.)
        return t*t*(3-2*t)

    def drop(x,y,z):
        s = (1.10728-y)/.0254
        depth = .011*ease((s-64)/39)*ease((152-s)/49)
        # Fade into the port jamb and the forward door sockets.
        return depth*ease((keel(s)+.246-z)/.16)*ease((x+.366)/.15)*ease((.538-x)/.060)

    # Apply after the pan is formed, across the common lower fold.
    # Work in the installed frame. The luggage hatch has its own pivot.
    for key in ("CabinWhite", "TailCone", "GearStruts", "Rivets/Cone"):
        mesh = meshes.get("Airframe/" + key)
        if mesh is None:
            continue
        for p, normal in zip(mesh.points, mesh.normals):
            x,y,z = p.T
            dist = drop(x,y,z)
            if not np.any(dist):
                continue
            dx = (drop(x+.0001,y,z)-drop(x-.0001,y,z))/.0002
            dy = (drop(x,y+.0001,z)-drop(x,y-.0001,z))/.0002
            dz = (drop(x,y,z+.0001)-drop(x,y,z-.0001))/.0002
            normal[:,2] /= 1-dz
            normal[:,0] += normal[:,2]*dx
            normal[:,1] += normal[:,2]*dy
            normal[:] = unit(normal)
            z -= dist


def lap_run(edge, heads, host, side, knots, rows, pitch=33):
    """Develop one continuous lap and its parallel drill lines in the side chart."""
    controls = np.asarray(knots, float)
    length = np.r_[0,np.cumsum(np.linalg.norm(np.diff(controls,axis=0),axis=1))]
    def run(steps, inset=0):
        path = cubic(length,controls,np.linspace(inset,length[-1]-inset,steps))
        normal = unit(np.gradient(path,axis=0))[:,::-1]*[-1,1]
        return path,normal
    def seat(q):
        p,n = host.seat(q*[-.001,.001],side)
        if side*p[0] < .25 or side*n[0] <= 0:
            raise ValueError(f"rear lap left the skin at {q}")
        return p,n
    p,n = run(round(length[-1]/6)+1)
    sections = []
    for w,h in ((0,-.18),(0,.53),(.48,.53),(1.1,.08)):
        sections.append([x+.001*h*z for x,z in map(seat,p+w*n)])
    grid(edge, sections, side>0)
    p,n = run(round(length[-1]/pitch)+1,7)
    for offset in rows:
        for q in p+offset*n:
            heads.head(*seat(q),.00245)


def laps(assembly):
    """Seat the window doubler, sill and pillar seams after forming the sheets."""
    metal = Mesh()
    for name in ('CabinWhite','CabinTrim','TailCone'):
        m = assembly.meshes['Airframe/'+name]
        metal.add(np.vstack(m.points),np.vstack(m.faces),np.vstack(m.normals))
    host = Cast(metal)
    hardware = assembly.group('Airframe/ExteriorHardware','cabin_exterior')
    edge = hardware('LapEdge','QuarterLap')
    group = assembly.group('Airframe/Rivets','cabin_exterior')
    heads = Fasteners(group('Rivet','QuarterLight'))
    for side in (-1,1):
        # 0467 and N345B. The rear flange turns up around the sill.
        if side > 0:
            lap_run(edge,heads,host,side,[(1476,400),(1489,378),(1504,353),
                    (1518,338),(1546,312),(1585,285),(1617,270),(1623,266),
                    (1624,261),(1624,241),(1621,236),(1615,235),(1578,234)],[-9],pitch=27)
        else:
            lap_run(edge,heads,host,side,[(1476,400),(1489,378),(1504,353),
                    (1518,338),(1540,326),(1578,314),(1610,311)],[])
        if side > 0:
            lap_run(edge,heads,host,side,[(1518,338),(1559,351),(1597,365),
                    (1627,382),(1644,396),(1657,413),(1663,421)],[10,-11],pitch=26)
        # The top flange has a separate, short straight run below the root.
        lap_run(edge,heads,host,side,[(606,619),(910,624),(1100,616),
                (1179,609),(1213,597),(1247,573),(1313,505),(1372,441),(1405,414),(1468,398)], [10])
        if side > 0:
            lap_run(edge,heads,host,side,[(584,152),(902,157),(1216,162),
                    (1498,167),(1758,172)],[10],pitch=33)
            lap_run(edge,heads,host,side,[(1219,221),(1396,229),(1578,234)],
                    [12],pitch=35)
    skin_baggage.details(host,edge,heads,lap_run)
