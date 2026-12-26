"""Pressed one-piece roof shell in station space, with independent overhead fittings."""

import numpy as np

from cabin_stations import CEILING, HEADER, carpet, station
from canopy import section
from surfaces import X, Y, Z, rounded, triangles, unit
from windscreen_trim import screw

# Carpet to the actual liner sheet, beneath the roof and above the removable console.
FRONT = station(42)
BACK = station(76)
FORWARD_HEIGHT = CEILING
AFT_HEIGHT = carpet(BACK) + 43*.0254
NOSE = HEADER[1] - .031
TAIL = -1.146


def bell(d, width):
    """Round the crest of a drawn bead."""
    return np.exp(-(d/width)**2)


def inside(distance, width):
    """A rolled transition centred on a forming line."""
    return .5 - .5*np.tanh(distance/width)


def rectangle(x, y, w, h, radius):
    """Distance to a rounded rectangular die, negative in the field."""
    a = abs(x) - w/2 + radius
    b = abs(y) - h/2 + radius
    return np.hypot(np.maximum(a, 0), np.maximum(b, 0)) + np.minimum(np.maximum(a,b), 0) - radius


def rail(y):
    """Continuous land for the fixed door trim and rear apron, from the rail screw rays."""
    aft = np.logaddexp(0, (-y-.744)/.051)*.051
    front = inside(-.17-y, .24)
    x = .438 + .036*front + .004*bell(y+.135,.22) + .038*inside(y+.684,.127) - .212*aft**2
    z = .631 + .025*front + .027*inside(-.561-y,.135)
    z += .004*bell(y+.17,.21) - .005*bell(y-.21,.08)
    # Roll the shelf below the wing fairing at the quarter window.
    # Tangency to the B post and to the rear header is continuous.
    z -= (.012 + .007*inside(y+.80,.11))*inside(y+.595,.061)*inside(-1.108-y,.082)
    return x, z


def field(x, y):
    """Broad seat draws, with a small second return inside the port recess."""
    a = abs(x)
    # Shared 0403–0405 highlight sections. The two tool centres are
    # independent so that the inner return clears the speaker shoulder.
    pan = rectangle(a-.2713, y+.16695, .2834, .6161, .0695)
    front = inside(.065-y,.025)
    # Tighten the return where the front roll turns beside the console.
    # Port side sections in both views show the two crests separately.
    shoulder = inside(a-.188,.021)
    pan -= .004*shoulder + .00045*(1-shoulder)
    draw = .020*inside(pan,.0163-.006*shoulder)
    draw -= .0121*bell(pan-.006,.0272-.008*shoulder)
    draw -= .0049*bell(pan+.0369,.0098)*front
    draw += .0067*inside(pan+.0519,.010)*front
    step = rectangle(a-.2708, y+.22615, .2164, .4317, .037)
    fine = inside(a-.177,.017)
    step -= .001*fine
    draw += .01155*inside(step,.00865-.002*fine)-.0081*bell(step-.003,.012)
    draw -= .005*bell(a-.112,.025)*inside(abs(y+.155)-.256,.05)
    draw -= (.0137+.0044*(a-.252))*inside(.110-a,.035)
    # The shallow starboard well replaces the inner draw. Its floor
    # follows the fall of the shoulder. Keep the rim a single closed roll.
    well = rectangle(x-.205, y+.149, .156, .357, .042)
    rim = .016*inside(well,.008) - .008*bell(well-.004,.010)
    tray = .001 + .020*y + rim - .009*bell(x-.328,.051)
    blend = inside(y-.075,.053)*inside(.094-x,.016)
    return draw+(tray-draw)*blend


def forming_height(x, y):
    """Cabin face of the liner, metres. Press depths are estimated from flash contours."""
    a = abs(x)
    rear = inside(y+.602,.083)
    # Centre heights are independent of the console. Use a cubic shoulder
    # across the cabin, with its two edges held under the retainer.
    crown = CEILING-.002 - .010*bell(y-.067,.052)*inside(a-.106,.015) + field(x,y)
    crown -= .012*bell(y+.426,.084)
    crown += .002*bell(y-.164,.042)
    crown = crown*(1-rear) + rear*(AFT_HEIGHT-.010 + .020*bell(y+.702,.092)
                                  - .006*bell(y-BACK,.077) - .012*bell(y+1.32,.19))
    # Backing for the two flood sockets and the dome. The dome land
    # continues down to the height datum at the rear of the console.
    spine = inside(a-.077,.012)
    crown += spine*(.007*bell(y+.140,.10) + .009*bell(y+.696,.062))
    # Spring of the rear arch, behind the inlet plinth. The top of
    # the B post flows into the roof instead of ending at a flat step.
    arch = y + .607 + .100*bell(a-.331,.112)
    crown += .035*bell(arch,.070)*bell(a-.366,.111)
    # Leave room beneath the spar and over the quarter light. The
    # centre of each land remains independent of these shoulder radii.
    limit = CEILING + .017 - .037*inside(y+.302,.093) - .038*inside(y+.658,.025)
    limit -= .033*bell(y+.712,.095)*bell(a-.355,.137)
    limit -= .085*bell(y+1.054,.176)
    limit -= .092*bell(y+1.392,.120)
    crown = limit - .002*np.logaddexp(0, (limit-crown)/.002)
    # Recess the dome on the same offset centreline as the console.
    # The pocket must also clear the starboard return of the plate.
    pocket = .028*bell(y+.768,.056) + .013*bell(y+.792,.022)
    return crown + pocket*inside(abs(x-.0346)-.100,.011)


def sheet(x, y):
    """Press to the two headroom datums before drawing the rolled shoulders."""
    a = abs(x)
    half, bottom = rail(y)
    crown = forming_height(x, y)
    spine = inside(a-.077,.012)/inside(-.077,.012)
    # The centreline is dimensioned at FS42 and 76. Cut the die from
    # those two datums, with zero slope at the centre of each land.
    crown += spine*((FORWARD_HEIGHT-forming_height(0.,FRONT))*bell(y-FRONT,.032)
                    + (AFT_HEIGHT-forming_height(0.,BACK))*bell(y-BACK,.045))
    # Each shoulder rolls progressively downwards. End the press at
    # the straight strip before turning the lip onto the A trim.
    top = HEADER[2]+.004 + .002*bell(x,.240)
    crown += inside(NOSE-.025-y,.010)*(top-crown)
    # Tighten the roll above the pivot so the side-facing visor clears
    # the full shoulder, including its padded tip.
    width = .150 - .084*inside(-.035-y,.048) + .020*inside(y+.602,.083)
    u = np.maximum(0, 1-(half-a)/width)
    # Terminate the rear shoulder tangentially against the quarter
    # reveal. The landing broadens under the wing-root fairing.
    landing = inside(y+.842,.065)*inside(-1.212-y,.061)
    turn = (1-landing)*u**2.45 + landing*(1-(1-u*u)**4)
    # Continue the shallow crown in one radius at the aft retainer.
    spring = inside(y+1.045,.020)
    turn = turn*(1-spring) + spring*(a/half)**3
    # The cover turns inboard from the quarter pane. End the shoulder
    # before the cover, with a horizontal land above the reveal.
    seat = inside(y+.542,.029)*inside(-1.09-y,.026)
    shelf = inside(.374-a,.031)
    turn += (1-turn)*seat*shelf
    z = crown + (bottom-crown)*turn
    # Recess the outlet and turn a narrow annular lip down around it.
    cup = np.hypot((a-.396)*2.12, y+.407)
    seat = .735 - 1.9*(a-.396)
    cup_draw = (seat-z)*inside(cup-.038,.016)
    return z + cup_draw - .010*bell(cup-.054,.018)


def courses():
    """Concentrate samples at the drawing tools and across the pocket rim."""
    return np.unique(np.round(np.r_[np.linspace(TAIL,-.82,12), BACK,
        -.795, -.782, np.linspace(-.77,-.58,9), np.linspace(-.55,-.37,10),
        np.linspace(-.36,-.32,5), np.linspace(-.30,-.04,14),
        np.linspace(-.029,.038,13), FRONT, .061, .079, .092,
        np.linspace(.098,.133,7), np.linspace(.137,.162,7), np.linspace(.162,NOSE,6)[1:]],7))


def boundary(x):
    """Round the two short draw corners under the front rail with extra transverse chords."""
    u = x[-1]
    n = len(u)
    indices = [0]
    extra = []
    faces = []
    for j, (a,b) in enumerate(zip(u[:-1],u[1:],strict=True)):
        count = 7 if max(abs(a),abs(b)) > .355 else 1
        extra.extend(np.linspace(a,b,count,endpoint=False))
        indices.append(len(extra))
    extra.append(u[-1])
    points = np.column_stack((extra,np.full(len(extra),NOSE),sheet(np.array(extra),NOSE)))
    base = x.size - n
    for j,(a,b) in enumerate(zip(indices[:-1],indices[1:],strict=True)):
        left = base-n+j
        centre = (a+b)//2
        faces.extend((left,base+k,base+k+1) for k in range(a,centre))
        faces.append((left,base+centre,left+1))
        faces.extend((left+1,base+k,base+k+1) for k in range(centre,b))
    return points, np.asarray(faces)


def refine_bends(p, f):
    """Bisect shared chords where the normal changes fastest round a front radius."""
    edges = np.vstack([f[:,[k,(k+1)%3]] for k in range(3)])
    edges = np.unique(np.sort(edges,axis=1),axis=0)
    a,b = p[edges].transpose(1,0,2)
    x,y = ((a+b)*.5)[:,:2].T
    # Protect the perimeter. Neither the die nor the boundary vertices
    # depend on this tessellation pass.
    turn = ((abs(x)>.114) & (abs(x)<.435) & (y>-.074) & (y<.176))
    ids = edges[turn]
    x,y = x[turn],y[turn]
    z = sheet(x,y)
    normals = tangents(p)
    chord = np.linalg.norm(normals[ids[:,0]]-normals[ids[:,1]],axis=1)
    sag = np.abs(z-(a[turn,2]+b[turn,2])*.5)
    priority = chord + 250*sag
    chosen = np.argsort(-priority,kind="stable")[:590]
    split = {tuple(ids[i]):len(p)+j for j,i in enumerate(chosen)}
    vertices = np.vstack((p,np.column_stack((x,y,z))[chosen]))
    faces = []
    for tri in f:
        parts = [tuple(tri)]
        while parts:
            u,v,w = parts.pop()
            for a,b,c in ((u,v,w),(v,w,u),(w,u,v)):
                mid = split.get((min(a,b),max(a,b)))
                if mid is not None:
                    parts.extend(((a,mid,c),(mid,b,c)))
                    break
            else:
                faces.append((u,v,w))
    return vertices,np.asarray(faces)


def tangents(p):
    """Inward normals of the pressing, averaged across 8 mm of tool surface."""
    x,y = p[:,:2].T
    h = .004
    dx = sheet(x+h,y)-sheet(x-h,y)
    dy = sheet(x,y+h)-sheet(x,y-h)
    return unit(np.column_stack((dx,dy,np.full(len(p),-2*h))))


def shell(part):
    """One closed 2 mm pressing. Keep the folded edge hard at both tangent breaks."""
    y = courses()[:,None]
    # Divide each tool radius into several chords without wasting
    # courses under the centre cover or in the flat floor of the well.
    half = rail(y)[0]
    a = np.r_[0., .034, .068, .088, np.linspace(.099,.18,12),
              np.linspace(.194,.269,5), np.linspace(.274,.305,6),
              np.linspace(.322,.405,6), np.linspace(.414,.456,6), .472, .487]
    x = np.r_[-a[:0:-1],a] * (half/.487)
    x,y = np.broadcast_arrays(x,y)
    z = sheet(x,y)
    ids = np.arange(x.size-x.shape[1]).reshape(x[:-1].shape)
    # Choose the diagonal that runs along the highlight.
    a,b,c,d = ids[:-1,:-1],ids[1:,:-1],ids[1:,1:],ids[:-1,1:]
    h = z.ravel()
    along = abs(h[a]-h[c]) <= abs(h[b]-h[d])
    f = np.vstack((triangles(a[along],b[along],c[along],d[along]),
                   triangles(b[~along],c[~along],d[~along],a[~along])))
    end,fan = boundary(x)
    p = np.vstack((np.stack((x,y,z),axis=2)[:-1].reshape(-1,3),end))
    edge_count = len(p)
    p,f = refine_bends(p,np.vstack((f,fan)))
    outer = p+.002*Z
    liner = part("Headlining","Headliner")
    # Use the tangent planes of the die on the broad faces. The
    # narrow cut edge has its own normals at the sheet boundary.
    normals = tangents(p)
    liner.add(p,f,normals)
    liner.add(outer,f[:,::-1],-liner.normals[0])
    loop = np.r_[ids[0,:-1],ids[:,-1],np.arange(edge_count-1,ids.size-1,-1),ids[:0:-1,0]]
    rim = np.vstack((p[loop],outer[loop]))
    a = np.arange(len(loop))
    b = np.roll(a,-1)
    liner.add(rim,triangles(a,b,b+len(a),a+len(a)))


def fascia(y):
    """Dished face on the central raised console, including the rear dome seat."""
    # Shallow draw across the speaker partition. The screw and both
    # lamp lands share the same uninterrupted surface.
    front = .802 - .002*bell(y+.08,.076) - .003*inside(.004-y,.026)
    front -= .0011*bell(y-.003,.007) + .0105*inside(y+.16,.055)
    # Recess the aft end of the moulding around the dome and draw
    # the shoulder harness seat into the declining face.
    rear = .711 + .026*np.tanh((y+.721)/.094)
    rear += (.725-rear)*inside(abs(y+.756)-.047,.0045)
    z = front + (rear-front)*inside(y+.397,.091) + .006*bell(y+.421,.065)
    return z


def console(part):
    """Rolled rim swept around a tapered tray, with plan radii at both ends."""
    # Independent courses for the rolled central spine. Extra stations
    # belong at the dome shoulder, shallow partition and the end radii.
    run = np.r_[np.linspace(-.850,-.818,6), -.81, -.803, -.798, -.792, -.785, -.758, -.718, -.705, -.697,
                -.665, -.657, -.649, np.linspace(-.634,-.343,14),
                np.linspace(-.32,-.04,13), -.023,-.011,-.004,.003,.010,.021,
                np.linspace(.034,.141,7), np.linspace(.147,.176,7)]
    loops = []
    for y in run:
        radius = .0355
        t = max(0.,y-.141, -.815-y)
        width = .0815 - .0055*inside(y+.434,.138) - radius + np.sqrt(radius**2-t*t)
        h = fascia(y)
        # The skirt vanishes into the liner. The bottom radius carries
        # the narrow specular line along the perimeter of the cover.
        top = max(h+.014, sheet(0.,y)+.005, sheet(width,y)+.004, sheet(-width,y)+.004)
        u,v = rounded(2*width, top-h, .006, 4).T
        # The moulding sweeps to the right behind the belt plate.
        axis = .0346*inside(y+.636,.086) - .009*bell(y+.16,.177)
        loops.append(np.column_stack((u+axis, np.full_like(u,y), (top+h)/2-v)))
    section(part("ConsoleIvory","Console"),loops)
    screw(part, np.array([.0002,.1635,fascia(.1635)+.0006]), -Z, .00465)
    screw(part, np.array([-.01295,-.1516,fascia(-.1516)-.0012]), -Z, .00355)
    screw(part, np.array([-.0096,-.8259,fascia(-.8259)]), -Z, .0035)
    speaker = np.array([.0020,.0809,fascia(.0809)-.0025])
    part("ConsoleIvory","SpeakerFlange").revolve(speaker,-Z,[
        (-.004,.0555),(.0003,.0548),(.0007,.0538),(.0002,.052),(-.002,.052)],56,True)
    part("Speaker").bar(speaker+.0064*Z,speaker-.0005*Z,.0527,56)
    # Interlaced wires run at 45 degrees in 0405, over a dark backing.
    for sign in (-1,1):
        u = unit(X+sign*Y)
        for d in np.arange(-.051,.052,.0015):
            half = np.sqrt(.052**2-d*d)
            p = speaker + d*np.cross(Z,u) - (.00083+sign*.00006)*Z
            part("GrilleWire","Weave").bar(p-half*u,p+half*u,.00024,5)


def light(assembly, name, pos, switch, tilt):
    """Individual black socket, swivel, reflector, clear lens and push switch."""
    lamp = assembly.group("Cabin/Lining/"+name)
    dome = name=="Dome"
    axis = unit(tilt-Z)
    c = np.array(pos)
    n = unit(.10*X-.035*Y-Z) if dome else (unit(.13*Y-Z) if name=="FloodRight" else -Z)
    rim = .038 if dome else (.0335 if name=="FloodRight" else .03185)
    lamp("AnodizedBlack","Ring").revolve(c,n,[
        (-.004,rim),(-.001,rim),(.0003,rim-.001),(.0006,rim-.003),
        (.0006,.025),(0,.023),(-.004,.022)],36,True)
    # The swivel runs within the bore, with the lens recessed
    # from the near edge of the bezel. Keep its local axis independent.
    if dome:
        c += .0026*axis
    else:
        c += (.0014*X-.001*Y if name=="FloodLeft" else .0012*X-.0024*Y)
        c -= .0016*axis
    lamp("BlackGloss","Socket" if dome else "Swivel").revolve(c,axis,[
        (-.007,.0235),(.001,.0235),(.003,.022),(.0035,.019),(-.007,.019)],32,True)
    lamp("Brushed","Reflector").revolve(c,axis,[
        (-.004,.019),(.0035,.019),(.0037,.018),(-.002,.014),(-.004,.014)],32,True)
    lamp("WhiteJewel","Lens").revolve(c,axis,[
        (-.010,.017),(.001,.0175),(.003,.014),(.0041,.007),(.0044,.001)],32)
    x,y = switch
    p = np.array([x,y,fascia(y)+(.0 if dome else .0016)])
    lamp("AnodizedBlack","Switch").revolve(p,n,[
        (-.002,.009),(.0007,.009),(.0015,.008),(.0016,.0045),
        (.005,.0045),(.006,.0039),(.0063,.001)],20)


def outlets(part):
    """Recessed ball nozzles on a pressed seat normal to each shoulder."""
    for side in (-1,1):
        p = np.array([.395*side,-.407,.732])
        n = unit(-side*X-.06*Y-.395*Z)
        part("Headlining","OutletCup").revolve(p,n,[
            (-.031,.036),(-.010,.038),(-.003,.035),(.001,.030),
            (.001,.026),(-.003,.024),(-.020,.024)],32,True)
        part("AnodizedBlack","OutletRing").revolve(p,n,[
            (-.012,.030),(.001,.030),(.004,.026),(.004,.021),(-.012,.020)],32,True)
        part("Yoke","AirBall").revolve(p,n,[
            (-.016,.021),(.001,.021),(.006,.018),(.007,.015),(.003,.012)],28)


def build(assembly):
    """Install the station-space headlining and preserve the light signal paths."""
    part = assembly.group("Cabin/Lining")
    shell(part)
    console(part)
    light(assembly,"FloodLeft",(-.0112,-.090,.7921),(-.0442,-.15105),.083*X-.056*Y)
    light(assembly,"FloodRight",(-.0161,-.2131,.78365),(.0187,-.1512),.095*X+.113*Y)
    light(assembly,"Dome",(.03495,-.7582,.72415),(-.005,-.706),.075*X+.05*Y)
    outlets(part)
