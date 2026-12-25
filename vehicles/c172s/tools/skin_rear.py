"""Fixed quarter lights and one-piece rear glazing, IPC 56-20-00 figure 01.

Work directly in the final station frame after forming the entrance jambs and before
cutting the baggage door. Dimensions on the section drawing below are in mm, positive aft.
"""
import numpy as np
import skin_baggage

from airframe_map import map_point, fs
from canopy import surround
from skin_body import POST_EDGE, POST_FLOOR
from skin_foils import CAP_EDGE, ROOT_RIB, wing_control, wing_edges, wing_row
from skin_mesh import Cast, Fasteners, grid, patch, stud
from surfaces import Mesh, X, Y, Z, unit

# Ordered tangencies from the common port/starboard photo fit. The side light
# has a small aft bottom radius and a much longer transition at its top.
SIDE = np.array([
    (617,338), (620,308), (635,281), (664,273), (756,275), (916,284),
    (1098,304), (1240,328), (1303,344), (1333,370), (1339,403),
    (1323,432), (1263,506), (1197,571), (1127,593), (969,605),
    (800,607), (674,605), (640,597), (624,572), (618,532), (616,440),
], float)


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


def flank(s,z):
    """Develop the side on the straight lower generators of the FS 108 frame."""
    # The 108 and 205.812 frames set the straight taper through the baggage bay.
    width = 440 + (-1000*fs(108)-s)*282/(97.812*25.4)
    # Relax the 9 mm change from the fixed jamb through the floor frame
    # at 80 to the forward baggage frame. Match both derivatives there.
    end = -1000*fs(90)
    turn = np.maximum(0, (end-s)/(end-568))
    roll = (9 + 30*np.exp(-((s-1280)/355)**2))*np.maximum(0,(z-215)/400)**3
    return width - 9*turn**3 - roll


def port(s,z):
    """Follow the common upper wall and turn in at the port sill."""
    return flank(s,z)-skin_baggage.roll(s,z)


def side_points(y,z,side):
    """Evaluate a section in aircraft metres, including the return at the post."""
    form = port if side < 0 else flank
    return np.array([side*.001*form(-1000*y,1000*z), y, z])


def side_light(side):
    """Sample the closed cubic more densely at the small radii."""
    knots = np.vstack((SIDE, SIDE[0]))
    t = np.r_[0, np.cumsum(np.linalg.norm(np.diff(knots,axis=0),axis=1))]
    steps = [3,4,4,3,5,6,5,4,5,5,4,4,5,4,6,6,5,4,4,3,3,3]
    r = np.concatenate([np.linspace(a,b,count,endpoint=False)
                        for a,b,count in zip(t,t[1:],steps)])
    s,z = cubic(t,knots,r,closed=True).T
    return np.column_stack((side*flank(s,z), -s, z))[::(-side)]*.001


def wing_datum():
    """Use the actual inboard rib and flap hem, both in aircraft coordinates."""
    x = ROOT_RIB
    section = map_point('wing',wing_row(x, 'Flap'))
    hem = map_point('wing',[x,wing_edges(x)[1],wing_control(x,True)[3]])
    return section[len(section)//2:][::-1], hem


def rear_sheet(hem):
    """Loft the full pane through the crown, both raked pillars and lower arc."""
    # The upper retainer sits just behind the fold. The triangular returns
    # are part of the same transparent sheet as the central field.
    r = np.linspace(0,1,33)
    top = np.empty((len(r),3))
    top[:,1] = hem[1]-.029-.037*r**4
    top[:,2] = hem[2]-.011-.020*r**2-.040*r**8
    top[:,0] = r*side_points(*top[-1,1:],1)[0]
    # The lower frame turns into the cabin on the two sides. Its soft bend
    # is seen nearly end-on in 0451 and close to tangent in 0467.
    shape = np.array([
        (0,1748,517), (94,1745,515), (185,1735,510), (267,1715,499),
        (336,1684,483), (390,1643,462), (427,1594,439), (447,1540,419),
        (flank(1482,408),1482,408),
    ])
    foot = cubic(np.linspace(0,1,len(shape)),shape,r,start=[756,0,0])*[.001,-.001,.001]
    t = np.linspace(0,1,19)[:,None,None]
    rows = top + t*(foot-top)
    rows[:,:,2] += (.021*(1-r**2))[None,:]*t[:,:,0]*(1-t[:,:,0])
    rows[:,:,1] -= .038*r[None,:]**2*t[:,:,0]*(1-t[:,:,0])
    y,z = rows[:,-1,1:].T
    edge = .001*flank(-1000*y,1000*z)
    rows[:,:,0] += (edge-rows[:,-1,0])[:,None]*r**5
    return np.concatenate((rows[:,:0:-1]*[-1,1,1],rows),axis=1)


def roof_joint(trim, old, side):
    """Split the bay at FS 65.33, preserving its diagonals up to the cut."""
    fixed = old.reshape(-1,33,3)
    grid(trim, fixed[:-1], side>0)
    a,b = fixed[-2:]
    # At the outer end the fixed post rail goes to the original end of
    # the bay. Carry that exact edge right through to the return.
    station = fs(65.33)
    u = ((station-a[:,1])/(b[:,1]-a[:,1]))[:,None]
    cut = a + u*(b-a)
    u = ((station-a[:-1,1])/(b[1:,1]-a[:-1,1]))[:,None]
    diagonal = a[:-1] + u*(b[1:]-a[:-1])
    cut[-1] = b[-1]
    ring = np.empty((2*len(a)-1,3))
    ring[::2],ring[1::2] = cut,diagonal
    # The cut and the clipped roof panel share every diagonal crossing.
    i = np.arange(len(a)-1)
    j = len(a)+2*i
    faces = np.vstack((np.c_[i,i+1,j+2], np.c_[i,j+2,j+1], np.c_[i,j+1,j]))
    trim.add(np.vstack((a,ring)),faces[:,::-1] if side>0 else faces)
    trim.normals[-1][:len(a)] = trim.normals[-2][-len(a):]
    return ring,b


def bridge(trim,ring,row,side):
    """Join the station cut to the first full section, closing at the post."""
    i = np.arange(len(row)-1)*2
    j = np.arange(len(row)-1)+len(ring)
    faces = np.vstack((np.c_[i,i+1,j], np.c_[i+1,j+1,j], np.c_[i+1,i+2,j+1][:-1]))
    # Use the last point of the cut for the common corner.
    faces[faces==j[-1]+1] = len(ring)-1
    trim.add(np.vstack((ring,row[:-1])),faces[:,::-1] if side>0 else faces)
    normal = unit(trim.normals[-2][-len(ring):]+trim.normals[-1][:len(ring)])
    trim.normals[-2][-len(ring):] = trim.normals[-1][:len(ring)] = normal


def cap(front,top,rib,hem,side):
    """Form the cabin roof on the root section between the fixed post and the lip."""
    # Lower edge and upper surface travel with the wing. The post cut
    # stays in place when the adjoining section changes.
    t = np.linspace(0,1,13)
    s = -front[0,1]*(1-t)-top[0,1]*t
    station = np.r_[-rib[::-1,1], -hem[1], -top[0,1]]
    heights = np.r_[rib[::-1,2], hem[2]+.0014,top[0,2]]
    peak = cubic(station,heights[:,None],s)[:,0]
    # Carry the forward crown tangent through the first bay. A short
    # correction here would give the roof a second local maximum.
    a = np.clip(t/.86,0,1)
    peak += (front[0,2]-peak[0])*(1-a)**3*(1+3*a)
    u = np.linspace(0,1,len(top))
    v = (front[:,0]/front[-1,0])[None,:]*(1-t[:,None])+t[:,None]*u
    # Broaden the turn under the fixed trailing fairing.
    rise = np.clip((t-.48)/.52,0,1)
    rise = rise**3*(10-15*rise+6*rise**2)
    drop = peak-(front[-1,2]*(1-t)+top[-1,2]*t+.008*np.sin(np.pi*t))
    roll = (.32*v**2+.68*v**8)
    # Stay on the section up to the inner face of the root rib. A
    # rounded return then tucks under the flange and meets the post.
    turn = np.clip((v-.91)/.09,0,1)
    flat = turn**3*(10-15*turn+6*turn**2)
    roll = (1-rise[:,None])*flat+rise[:,None]*roll
    z = peak[:,None]-drop[:,None]*roll
    y = -s[:,None]+(top[:,1]-top[0,1])*t[:,None]**3
    w = .001*flank(-1000*y[:,-1],1000*z[:,-1])
    # Leave a short overlap inside the closing rib, even at the narrow
    # end. Width comes from its actual section and the cabin generators.
    root = wing_row(CAP_EDGE, "Flap")[-1,0]
    width = np.maximum(0, (root+.007)/.92-w)
    lip = np.clip((s+rib[0,1]+.03)/.17,0,1)
    width *= 1-lip**3*(10-15*lip+6*lip**2)
    x = v*(w[:,None]+width[:,None]*(1-flat))
    x[0] = (1-flat[0])*x[0]+flat[0]*v[0]*front[-1,0]*side
    rows = np.stack((side*x,y,z),axis=2)
    b = np.clip((1-t)/.35,0,1)
    rows += ((1-b)**3*(1+3*b))[:,None,None]*(top-rows[-1])
    rows[0,-1],rows[-1] = front[-1],top
    return rows


def roof_panel(trim,roof,side):
    """Keep the perimeter and full shoulder sampling, strip flat interior columns."""
    base = trim.count
    grid(trim,roof,side>0)
    # Retain the analytic section normals. In the forward flat field one
    # station in four suffices. Halve the spacing as the crown turns down.
    ids = np.arange(roof.size//3).reshape(roof.shape[:2])
    for i,row in enumerate(ids[1:-1],1):
        step = 4 if i < .5*(len(roof)-1) else 2
        j = np.arange(28 if step==4 else 24)
        row[j] = row[j-j%step]
    f = ids.ravel()[trim.faces[-1]-base]
    trim.faces[-1] = base+f[(f!=np.roll(f,1,axis=1)).all(1)]


def retainers(outer,rim,n,back):
    """Form the seal and folded edge on the local glass tangent plane."""
    tangent = unit(np.roll(rim,-1,axis=0)-np.roll(rim,1,axis=0))
    inward = unit(np.cross(n,tangent))
    # Combined inside and outside edges in the side views, 0446 and 0467.
    width = .010 if back else .013
    surround(outer("QuarterSeal"), rim, inward, n,
             [(-.001,-.002),(width,-.002),(width,.0006),(-.001,.001)],closed=True)
    if back:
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
    rib,hem = wing_datum()
    sheet = rear_sheet(hem)
    install_back(assembly,glass,sheet)
    wall = Mesh()
    fixed = m['Airframe/CabinTrim']
    trim = Mesh()
    pane = m['Airframe/CabinGlass']
    outer = assembly.group('Airframe/WindowSurrounds','cabin_exterior')
    framing = m['Airframe/CabinWhite']
    # The common lower curve of each wall is part of the keel. The aft ring
    # comes directly from the uncut front edge of the tailcone.
    count = POST_FLOOR+2 + len(range(POST_EDGE.start, POST_EDGE.stop, POST_EDGE.step))
    for j,side in enumerate((-1,1)):
        i = 2*j
        base = sum(map(len,framing.points[:i]))
        wall.add(framing.points[i],framing.faces[i]-base,framing.normals[i])
        boundary = framing.points[i+1][:count]
        aft = m['Airframe/TailCone'].points[0][11:33]*[side,1,1]
        half = sheet[:,32::side]
        ring,front = roof_joint(trim,fixed.points[j],side)
        roof = cap(front,half[0],rib,hem,side)
        bridge(trim,ring,roof[0],side)
        roof_panel(trim,roof,side)
        count_top = len(roof[0])-1
        normal = unit(trim.normals[-2][-count_top:]+trim.normals[-1][:count_top])
        trim.normals[-2][-count_top:] = trim.normals[-1][:count_top] = normal
        # Form the narrow return between the rear sill and the cone.
        turn = np.linspace(half[-1,-1],aft[12],10)[1:-1]
        # At the bottom corner carry the slope of the flank through to the
        # fixed bulkhead instead of interpolating a long diagonal chord.
        turn[:,0] = side*.001*flank(-1000*turn[:,1],1000*turn[:,2])
        turn[:,0] += np.linspace(0,1,10)[1:-1]**3 * (
            aft[12,0]-side*.001*flank(-1000*aft[12,1],1000*aft[12,2]))
        deck = np.vstack((half[-1],turn,aft[12:]))
        patch(trim,deck,axes=np.stack((X-side*.7*Z,Y+.54*Z),axis=1))
        if side < 0:
            skin_baggage.lower_corner(m["Airframe/GearStruts"],boundary[:POST_FLOOR+1])
        edge = np.vstack((boundary,roof[:,-1],half[1:,-1],turn,aft[12:0:-1]))
        rim = side_light(side)
        glass[side,'rear'] = rim
        holes = [rim]
        def section(y,z):
            return side_points(y,z,side)
        if side < 0:
            holes.append(skin_baggage.install(assembly,port,section))
        patch(wall,edge,holes,(1,2),side<0,section,.056)
        patch(pane,rim,(),(1,2),side<0,section,.044)
        for mesh in (wall,pane):
            p = mesh.points[-1]
            s,z = -p[:,1]*1000,p[:,2]*1000
            form = port if side < 0 else flank
            ds = form(s+.5,z)-form(s-.5,z)
            dz = form(s,z+.5)-form(s,z-.5)
            mesh.normals[-1] = unit(np.column_stack((np.full(len(p),side),ds,-dz)))
        retainers(outer,rim,pane.normals[-1][:len(rim)],False)
        # Match the rolled roof edge and deck to the common flank tangent.
        start = len(boundary)
        trim.normals[-2].reshape(roof.shape)[:,-1] = wall.normals[-1][start:start+len(roof)]
        start += len(roof)+len(half)-2
        join = slice(len(half[-1])-1,len(half[-1])+len(turn)+1)
        trim.normals[-1][join] = wall.normals[-1][start:start+len(turn)+2]
        cone = m['Airframe/TailCone']
        normals = cone.normals[0][24:33]*[side,1,1]
        trim.normals[-1][-len(normals):] = normals
    m['Airframe/CabinWhite'] = wall
    m['Airframe/CabinTrim'] = trim
    header_screws(outer, trim, sheet)
    laps(assembly)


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
            lap_run(edge,heads,host,side,[(1486,399),(1495,377),(1506,352),
                    (1518,338),(1546,312),(1585,285),(1617,270),(1623,266),
                    (1624,261),(1624,241),(1621,236),(1615,235),(1578,234)],[-9],pitch=27)
        else:
            lap_run(edge,heads,host,side,[(1486,399),(1495,377),(1506,352),
                    (1518,338),(1540,326),(1578,314),(1610,311)],[])
        if side > 0:
            lap_run(edge,heads,host,side,[(1518,338),(1559,351),(1597,365),
                    (1627,382),(1644,396),(1657,413),(1663,421)],[10,-11],pitch=26)
        # The top flange has a separate, short straight run below the root.
        lap_run(edge,heads,host,side,[(606,627),(910,630),(1100,623),
                (1179,613),(1213,603),(1237,581),(1295,514),(1351,446),(1395,405),(1468,398)], [10])
        if side > 0:
            lap_run(edge,heads,host,side,[(569,152),(902,157),(1216,162),
                    (1498,167),(1758,172)],[10],pitch=38)
            lap_run(edge,heads,host,side,[(1219,221),(1396,229),(1578,234)],
                    [12],pitch=35)
    skin_baggage.details(assembly,host,edge,heads,lap_run)
