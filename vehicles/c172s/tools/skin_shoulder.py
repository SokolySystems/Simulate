"""Section changes in the windshield apron, expressed in cabin metres."""

import numpy as np


def ease(t):
    """Cubic transition clamped at both ends."""
    t = np.clip(t, 0., 1.)
    return t*t*(3.-2.*t)


def form(points):
    """Carry the lip and both cheeks on the same continuous former."""
    x,y,z = points.T
    u = abs(x)
    # The measured section at the shoulder is shorter than the old one.
    # Pull the side inward, roll the upper quadrant down, leave the crown.
    a = .056 * np.exp(-((y-.821)/np.where(y>.821,.071,.113))**2)
    a *= ease((1.02-y)/.064)*ease((y-.57)/.070)*ease((z-.207)/.114)*ease((u-.310)/.235)
    b = .034*np.exp(-((u-.36)/.136)**4)*ease((z-.305)/.084)
    b *= ease((.996-y)/.110)*ease((y-.68)/.130)*ease(u/.25)
    return points + np.column_stack((-np.sign(x)*a, b, -.20*a*ease((z-.26)/.08)))


# Millimetres at the flange, and fitted forming offsets across the three intermediate courses.
SHIFT = np.array([
    [-0.3967, 0.0185, 0.1509],
    [-0.1413, 3.0434, 0.3908],
    [-0.1898, 8.5289, 0.5631],
    [0.4996, 15.7384, 0.8839],
    [0.196, 23.9473, 1.0594],
    [-0.3229, 32.829, 1.5042],
    [-1.2562, 41.3735, 2.3284],
    [-2.8046, 48.2352, 3.1587],
    [-6.27, 50.7174, 2.9448],
    [-9.859, 49.3962, 2.3181],
    [-15.305, 44.679, 1.3874],
    [-19.7833, 36.8136, -0.0401],
    [-22.9052, 27.1965, -1.4915],
    [-23.6313, 17.3048, -2.1149],
    [-22.1103, 8.5877, -2.4264],
    [-19.5484, 1.3738, -2.3062],
    [-16.1534, -2.2214, -1.9705],
    [-12.1407, -3.4064, -1.715],
    [-8.2441, -2.7598, -1.486],
    [-5.1919, -1.0847, -1.106],
    [-3.1748, -0.0858, -0.5246],
    [-1.8491, -0.0701, -0.0689],
    [-0.8622, 0.1014, 0.0044],
]) * .001
NET = np.array([
    [-3.17361, 0.78041, 2.21056],
    [1.24237, -3.23898, -2.38698],
    [1.59922, 0.64083, 0.57639],
    [-2.34885, 4.95674, 0.5266],
    [-1.27623, 5.7022, 0.80034],
    [-1.1531, -0.01281, -0.77682],
    [-0.81471, -1.72363, -1.10531],
    [-4.07062, -6.52514, -0.54942],
    [-2.02878, -10.22705, -0.03909],
    [-1.01887, -2.02032, -0.4781],
    [-4.62997, -1.60069, 3.29239],
    [0.9415, -0.50683, 0.40458],
    [-4.20234, 0.75498, 1.29732],
    [-0.02762, -4.98946, -0.78371],
    [0.58095, -1.71234, -0.88703],
]) * .001


def allowance():
    """Change in free edge from the original jig to the clamped lower edge."""
    return np.pad(SHIFT, ((1, 9), (0, 0)))


def shape(rows):
    """Fan the shoulder into the notch and spring the intermediate sections."""
    u = np.arange(33)
    for i, t in enumerate(np.linspace(0, 1, 12)):
        row = rows[i]
        run = np.column_stack([np.interp(u-6*t, u, a) for a in allowance().T])
        row += run*(1-t)**1.35
        if i in (0, 11):
            continue
        peaks = [np.exp(-((u-x)/3.)**2-((i-y)/3.)**2)
                 for y in (2, 5.5, 9) for x in (8, 11, 14, 17, 20)]
        change = np.array(peaks).T @ NET
        row[4:26] += change[4:26]*min(1, i/2, (11-i)/2)
        row[:10,2] -= .00046*np.exp(-((u[:10]-4)/2.25)**2-((i-7)/3.)**2)


def temper(rows):
    """Concentrate the wrap on the observed streak, easing it into the notch."""
    end = rows[-1][-1]
    drop = end[2]-.840
    for i,row in enumerate(rows[1:],1):
        x,y,z = row.T
        # Keep the photographed sill and both wing-contact polygons fixed.
        z -= (drop*ease((end[0]-x)/.224)*np.clip((.520-y)/(.520-end[1]),0,1)**2
              + .005*ease((.455-x)/.19)*ease((.954-y)/.16)*ease((y-.42)/.26))
        if 0 < i < 11:
            reach = min(1., i/3, (11-i)/3)
            # In a section normal to the streak the roll is measured
            # transversely, not by raw column number on the fanned loft.
            v = (y+z)*.70710678
            d = v-np.interp(COURSE[i],np.arange(len(v)),v)
            # Press the central roll along the line picked in the two
            # three-quarter plates. Ease towards the near-planar cheek.
            x += .0038*reach*np.exp(-(d/.026)**2)*ease((.543-x)/.024)
        if 11 <= i < len(rows)-1:
            # Match the rib at the top and eliminate the return hook.
            b = row[10:17]
            t = ((b[:,0]-b[0,0])/(b[-1,0]-b[0,0]))[:,None]
            straight = b[0,1:] + t*(b[-1,1:]-b[0,1:])
            b[:,1:] += ease((i-12)/3)*(straight-b[:,1:]+.0015*4*t*(1-t))
            # Ease the last meridians onto the shallower crown.
            z += .0045*ease((.543-x)/.18)*np.exp(-((y-.352)/.085)**2)
    # Fair at fixed buttocks, excluding the clamped opening and lip.
    for _ in range(5):
        for i in range(1,11):
            mid = rows[i][10:22]
            x = mid[:,0]
            a,b = [np.column_stack([np.interp(x,r[:,0],v) for v in r[:,1:].T])
                   for r in (rows[i-1],rows[i+1])]
            m = mid[:,1:]
            u,v = [np.linalg.norm(d-m,axis=1)[:,None] for d in (a,b)]
            m += .25*ease((x[:,None]-.43)/.055)*ease((.54-x[:,None])/.022)*((a-m)*v+(b-m)*u)/(u+v)
    # Ease the last two courses toward the apex tangent of the cut.
    for i in range(8,14):
        row = rows[i]
        a = np.arange(16)
        rise = .0035*np.exp(-((a-14.5)/2.4)**2-((i-11)/2.2)**2)
        row[:16,2] += rise
        row[:16,0] += .0048*np.exp(-((a-15)/1.9)**2-((i-11)/.90)**2)


COURSE = [14.25,14.4,14.55,14.65,14.75,14.9,15.,15.2,15.5,15.8,16.,16.]


def bend(rows):
    """Cross the centre of the high curvature band on each transverse course."""
    return np.array([[np.interp(u,np.arange(len(row)),a) for a in row.T]
                     for row,u in zip(rows,COURSE)])


def web(y):
    """Common half-breadth through the upper stringers and apron tangent."""
    # Port and opposite views share the firewall reference. The lower
    # stringer is below the swell and returns independently to the cowl.
    return np.interp(y,[.410,.550,.650,.73,.80,.84,.876,.914,.958,1.01],
                     [.559,.557,.556,.554,.549,.546,.543,.539,.535,.533])


def press(assembly):
    """Reform the two apron strips, retaining all common wall and flange edges."""
    apron = assembly.meshes['Airframe/NoseCowlingWhite']
    rim = abs(apron.points[0][:33]) + allowance()
    for name, mesh in assembly.meshes.items():
        if not name.startswith('Airframe/') or name == 'Airframe/CabinGlass':
            continue
        for j,p in enumerate(mesh.points):
            if mesh is apron and j < 2:
                grid = p.reshape(8,33,3)
                sign = [np.sign(grid[0,-1,0]),1,1]
                lip = grid[0] + allowance()*sign
                p[:] = form(p)
                grid[:4,:24] += (1-np.arange(4)/4)[:,None,None]*(lip-grid[0])[:24]
                p[33:] = fair(p[33:],rim)
                continue
            x,y,z = p.T
            ix = (y>.53)&(y<1.021)&(z>.207)&(z<.44)&(abs(x)<.6)
            if not np.any(ix):
                continue
            if name.startswith('Airframe/WindowSurrounds/'):
                # Near the retainer, use the exact flange mapping, not a
                # second projection through the neighbouring fairing.
                continue
            if '/Rivets/' in name or name.endswith('/Fasteners'):
                blocks = p.reshape(-1,25,3) if '/Rivets/' in name else p[None]
                middle = blocks.mean(1)
                blocks += (fair(form(middle),rim) - middle)[:,None]
            else:
                p[ix] = fair(form(p[ix]),rim)
    for key in ('CabinWhite','NoseCowlingWhite'):
        for p in assembly.meshes['Airframe/'+key].points:
            x,y,z = p.T
            gate = ease((y-.55)/.15)*ease((1.008-y)/.07)*ease((abs(x)-.485)/.045)
            gate *= ease((z+.26)/.31)*ease((.258-z)/.045)
            x += np.sign(x)*gate*(web(y)-abs(x))


def fair(points, lip):
    """Round each transverse reveal between the flange and the lower cheek.

    Normalized rise runs from zero at the vertical tangent to one at
    the rim. Intersect along a diagonal so neither slope is singular.
    """
    x,y,z = points.T
    u = abs(x)
    sx,sz = [np.interp(y, lip[::-1,1], v[::-1]) for v in lip.T[::2]]
    width = web(y)
    power = np.interp(y,[.62,.70,.76,.82,.846,.891,.92],[3.,3.6,4.5,4.75,4.4,3.7,3.4])
    lo,hi = np.zeros_like(z),np.ones_like(z)
    for _ in range(25):
        h = (lo+hi)/2
        tx = width-(width-sx)*h**power
        tz = .215+(sz-.215)*h
        low = tx-tz > u-z
        lo,hi = np.where(low,h,lo),np.where(low,hi,h)
    fade = ease((y-.545)/.110)*ease((.958-y)/.070)*ease((z-.217)/.04)
    change = (tx-u)*fade*ease((u-z-sx+sz+.005)/.010)
    return points + np.column_stack((np.sign(x)*change, np.zeros_like(x), change))


# Clamped cut relative to the original lower former, in millimetres.
CORNER = .001 * np.array([
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 0.0),
    (0.0, 0.0, 0.5),
    (1.0, 0.0, 2.0),
    (3.0, 0.2, 3.9),
    (7.0, 0.0, 6.1),
    (13.0, 0.0, 9.0),
    (22.0, 0.0, 13.0),
    (35.0, 0.0, 17.61),
    (50.0, 0.0, 19.38),
    (63.0, 0.0, 17.02),
    (74.0, 0.0, 11.4),
    (78.0, 0.0, 4.39),
    (75.4, 0.0, 0.27),
    (67.2, 0.0, -1.77),
    (56.0, 0.0, -1.39),
    (44.45, 0.0, -0.7),
    (34.15, 0.0, -0.02),
    (25.77, 0.0, 0.22),
    (19.36, 0.0, -0.41),
    (14.44, 0.0, -1.62),
    (10.52, 0.0, -2.7),
    (7.23, 0.0, -3.04),
    (5.15, 0.0, -3.03),
    (3.25, 0.0, -2.27),
    (2.11, 0.0, -1.42),
    (1.18, 0.0, -0.91),
    (0.53, 0.0, -0.68),
])


def installed(rows,rim):
    """Carry the sharper bottom turn up the panel to the fixed wing cut."""
    high = rows[11]
    for i in range(1,11):
        t = i/11
        row = rows[i]
        start = rim + t*(high-rim)
        turn = np.clip((np.arange(33)-12)/6,0,1)
        side = np.clip((np.arange(33)-21)/9,0,1)
        bow = 4*t*(1-t)
        start[:,1] += bow*(.004+.002*turn)
        start[:,2] += bow*np.interp(np.arange(33), [0,5,10,14,16,18,24], [.040,.034,.022,.007,.003,.003,.002])
        row[:] += ((1-side)*np.clip((np.arange(33)-4)/6,0,1))[:,None]*(start-row)
    rows[1][4:12,2] += np.array([0,.4,.65,.82,1.04,1.1,.55,0])*.001
    rows[0] = rim
    return rows


def edge(half, side):
    """Exposed edge of paint. The front of the plexiglass is buried."""
    scale = [.49,.49,.49,.49,.48,.47,.435,.385,.315,.228,.145,.075,.028,.009]
    if side > 0:
        scale = [.49,.455,.39,.35,.331,.312,.277,.236,.170,.116,.094,.060,.028,.009]
    h = np.pad(scale,(0,33-len(scale)))[:,None]
    lip = half[0] + h * (half[1]-half[0])
    # The sheet covers the buried rubber as the overlap runs out.
    # Taper the gauge to zero at the exposed glass on the side.
    normal = np.cross(half[1]-half[0], np.gradient(half[0],axis=0))
    normal /= np.linalg.norm(normal,axis=1,keepdims=True)
    lip += .0012*normal*ease((14-np.arange(33))/2)[:,None]
    lip[0,0] = 0
    return lip


def _apron_stations(g,side):
    """Space the apron mesh between the fixed boundaries in Y and |X| minus Z."""
    # Distribute stations on the diagonal chart. Side rows cross
    # the old tangent and would otherwise double back below the rim.
    chart = np.stack((g[:,:,1], side*g[:,:,0]-g[:,:,2]),axis=2)
    for _ in range(90):
        c = chart[1:-1,13:32]
        c[:] = (.5*(chart[:-2,13:32]+chart[2:,13:32])+
                2*(chart[1:-1,12:31]+chart[1:-1,14:33]))/5
    index = np.arange(13,32)
    # Distances along the diagonal in mm. Use equal pitch in
    # the narrow strip out to the fixed door flange.
    anchors = ([140,187,217,240,253,261,267,272,276,279,282],
               [126,162,191,215,233,246,256,265,272,278,282],
               [112,145,173,197,218,235,248,259,268,276,282])
    chart[1:4,13:24,1] = np.array(anchors)*.001
    chart[4,13:20,1] = .001*np.array([100,119,138,156,174,190.5,207])
    chart[1:5,30:32,1] = .001*np.array([[299.5,303],[300,302],[315,319],[335.5,342]])
    chart[1,13:32,0] -= .023*ease((index-13)/4)*ease((31-index)/6)
    chart[3,29:32,0] = [.742,.735,.726]
    for j,target in enumerate([.298,.298,.311,.329],1):
        chart[j,24:30,1] = np.linspace(chart[j,23,1],target,7)[1:]
    chart[4,20,1] = .249
    chart[4,21:30,1] = np.linspace(.249,.329,10)[1:]
    chart[2,27:32,0] = [.684,.673,.662,.651,.641]
    band = g[1:-1,13:32]
    band[:,:,1] = chart[1:-1,13:32,0]
    band[:,:,2] = side*band[:,:,0]-chart[1:-1,13:32,1]
    return chart


def apron(assembly, half):
    """Use the wall, firewall and visible cut as the boundaries of one sheet."""
    from surfaces import unit
    sheet = assembly.meshes["Airframe/NoseCowlingWhite"]
    for p,n in zip(sheet.points[:2], sheet.normals[:2]):
        g = p.reshape(8,33,3)
        side = np.sign(g[0,-1,0])
        sign = [side,1,1]
        rim = edge(half,side)
        g[0] = rim*sign
        y = g[1:-1,:,1]
        t = ((y-rim[:,1])/(g[-1,:,1]-rim[:,1]))[...,None]
        ref = rim*sign + t*(g[-1]-rim*sign)
        ref[...,2] += .002*4*t[...,0]*(1-t[...,0])
        part = g[1:-1]
        part += (1-ease((np.arange(33)-18)/11))[None,:,None]*(ref-part)
        chart = _apron_stations(g,side)
        # Use the two rims and the return to the side as boundary data
        # for a thin plate on the diagonal chart. The additional rail
        # follows the row of fasteners below the foot in 0436 and 0462.
        guide = .001*np.array([[551,600,258],[553,680,263],[551,744,275],
                                [546,780,289],[534,811,307],[518,840,326],
                                [496,868,344],[468,894,362],[429,918,380]])
        rails = np.vstack((rim, g[-1]*sign, g[1:-1,-1]*sign, guide))
        u,v,w = rails.T
        knots = np.c_[u-w,v]
        def basis(q):
            r2 = np.sum((q[:,None]-knots)**2,axis=2)
            return np.c_[r2*np.log(r2+1e-16),q,np.ones(len(q))]
        lhs = basis(knots)
        lhs = np.vstack((lhs,np.c_[lhs[:,-3:].T,np.zeros((3,3))]))
        coef = np.linalg.solve(lhs,np.r_[u+w,[0.,0.,0.]])
        part = g[1:-1,1:-1]
        q = chart[1:-1,1:-1].reshape(-1,2)[:,::-1].copy()
        # Across the centre crown use transverse spacing from the
        # actual rulings rather than the diagonal chart.
        p = part.reshape(-1,3).copy()
        q[:,0] = side*p[:,0]-p[:,2]
        total = basis(q) @ coef
        d = .5*(total-side*p[:,0]-p[:,2])*ease((abs(p[:,0])-.165)/.134)
        p += d[:,None]*[side,0,1]
        part[:] = p.reshape(part.shape)
        normal = unit(np.cross(*np.gradient(g,axis=(0,1))).reshape(-1,3))
        n[:] = -side*normal
        n[::33,0] = 0
        n[:] = unit(n)
    # Turn under the crown to the physical pane cut. Keep the exposed
    # line as the shared crease and close the two triangular ends.
    for side in (-1,1):
        sign = np.array([side,1,1])
        a,b = half[0][:15],edge(half,side)[:15]
        run = unit(np.gradient(a,axis=0))
        axis = unit(np.cross(half[1][:15]-a,run))
        c = .5*(a+b)+.001*axis
        c[0,0] = 0
        belt = np.vstack([a,c[:-1],b[:-1]])*sign
        f = []
        for i,j in ((0,15),(15,29)):
            for k in range(13):
                f.extend([(i+k,i+k+1,j+k+1),(i+k,j+k+1,j+k)])
            f.append((i+13,14,j+13))
        sheet.add(belt,np.array(f)[:,::side])
