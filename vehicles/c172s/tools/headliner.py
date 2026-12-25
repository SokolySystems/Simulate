"""Pressed one-piece roof shell in station space, with independent overhead fittings."""

import numpy as np

from cabin_stations import station
from canopy import section
from surfaces import X, Y, Z, rounded, triangles, unit
from windscreen_trim import screw

# Carpet to the actual liner sheet, beneath the roof and above the removable console.
FRONT = station(42)
BACK = station(76)
FORWARD_HEIGHT = 48*.0254 - .466
AFT_HEIGHT = 43*.0254 - .4512
NOSE = .234
TAIL = -1.368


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
    x = .487 - .0145*inside(-.067-y, .132) - .212*aft**2
    z = .613 + .022*bell(y+.105, .369) + .014*bell(y+1., .35) + .002*bell(y-.18,.093)
    return x, z


def field(x, y):
    """Draws on either side of the central spine. Flash sections in 0403–0405."""
    a = abs(x)
    # Broad sunken panel between longitudinal ribs. The front corners
    # turn at a substantially larger radius than the inner pocket.
    pan = rectangle(a-.262, y+.181, .244, .6662, .069)
    opening = rectangle(a-.262, y+.234, .186, .488, .041)
    # The two front flash crests imply 56 and 27 degree slopes on the
    # roll. Fall back to the gentler side radius behind the corner.
    front = bell(y-.1521,.071)
    radius = .019 - .0071*front
    mould = (.024-.0016*front)*inside(pan,radius) - (.013+.0018*front)*bell(pan,radius)
    mould -= .0104*front
    mould -= .011*bell(a-.133,.021)*inside(abs(y+.168)-.262,.061)
    mould += .011*inside(opening,.008) - .007*bell(opening,.009)
    # A smaller starboard pocket has a rolled rim on both long sides.
    tray = rectangle(x-.228, y+.149, .215, .328, .035)
    mould += .011*inside(tray,.006) - .006*bell(tray,.008)
    return mould


def cross_members(y, z, clearance=0.):
    """A flat transverse land with fourth-order tangent runout beneath each spar."""
    for centre, half, level in ((-.0214, .030, .690), (-.5094, .043, .682)):
        z = z + (level - clearance - z)*np.exp(-((y-centre)/half)**4)
    return z


def forming_height(x, y):
    """Cabin face of the liner, metres. Press depths are estimated from flash contours."""
    a = abs(x)
    rear = inside(y+.602,.083)
    # Centre heights are independent of the console. Use a cubic shoulder
    # across the cabin, with its two edges held under the retainer.
    crown = .769 - .0158*bell(y-FRONT,.047) + field(x,y)
    crown -= .017*bell(y+.426,.102)
    crown += .006*bell(y-.164,.042)
    crown = crown*(1-rear) + rear*(.652 + .020*bell(y+.702,.092)
                                  - .029*bell(y-BACK,.077) + .012*bell(y+1.25,.19))
    # Backing for the two flood sockets and the dome. The dome land
    # continues down to the height datum at the rear of the console.
    spine = inside(a-.077,.012)
    crown += spine*(.007*bell(y+.140,.10) + .009*bell(y+.696,.062))
    crown = cross_members(y,crown)
    return crown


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
    top = .760 + .002*bell(x,.240)
    crown += inside(.209-y,.010)*(top-crown)
    width = .161 - .069*inside(.166-y,.027) + .013*inside(y+.602,.083)
    u = np.maximum(0, 1-(half-a)/width)
    z = crown + (bottom-crown)*u**2.45
    # Recess the outlet and turn a narrow annular lip down around it.
    cup = np.hypot((a-.441)*1.96, y+.420)
    return z + .027*bell(cup,.048) - .003*bell(cup-.048,.013)


def courses():
    """Concentrate samples at the drawing tools and across the pocket rim."""
    return np.unique(np.round(np.r_[np.linspace(TAIL,-.86,9), BACK,
        np.linspace(-.79,-.575,7), np.linspace(-.55,-.46,6),
        np.linspace(-.445,-.36,6), np.linspace(-.35,-.285,6),
        np.linspace(-.27,-.085,8), np.linspace(-.072,.022,17),
        np.linspace(.031,.139,8), FRONT, np.linspace(.144,.162,5), np.linspace(.174,NOSE,4)],7))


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


def shell(part):
    """One closed 2 mm pressing. Keep the folded edge hard at both tangent breaks."""
    y = courses()[:,None]
    s = np.linspace(-1,1,75)[None,:]
    x = rail(y)[0]*(1.18*s-.18*s**3)
    x,y = np.broadcast_arrays(x,y)
    z = sheet(x,y)
    ids = np.arange(x.size-x.shape[1]).reshape(x[:-1].shape)
    f = triangles(ids[:-1,:-1],ids[1:,:-1],ids[1:,1:],ids[:-1,1:])
    end,fan = boundary(x)
    p = np.vstack((np.stack((x,y,z),axis=2)[:-1].reshape(-1,3),end))
    f = np.vstack((f,fan))
    outer = p+.002*Z
    liner = part("Headlining","Headliner")
    liner.add(p,f)
    liner.add(outer,f[:,::-1],-liner.normals[0])
    loop = np.r_[ids[0,:-1],ids[:,-1],np.arange(len(p)-1,ids.size-1,-1),ids[:0:-1,0]]
    rim = np.vstack((p[loop],outer[loop]))
    a = np.arange(len(loop))
    b = np.roll(a,-1)
    liner.add(rim,triangles(a,b,b+len(a),a+len(a)))


def fascia(y):
    """Dished face on the central raised console, including the rear dome seat."""
    front = .754 - .0108*inside(.0-y,.012) + .001*bell(y+.140,.102)
    rear = .660 + .013*np.tanh((y+.737)/.053)
    front -= .0026*bell(y+.153,.039)
    # The dome sits on an inclined circular land, with a sharp return
    # to the aft fastener beyond its rim.
    seat = .670 + .12*(y+.697)
    rear += (seat-rear)*inside(abs(y+.697)-.039,.003)
    rear -= .0045*bell(y+.749,.012)
    z = front + (rear-front)*inside(y+.482,.066)
    return cross_members(y,z,.008)


def console(part):
    """Rolled rim swept around a tapered tray, with plan radii at both ends."""
    run = np.unique(np.r_[np.linspace(-.794,-.765,7), -.7487, -.729, -.697, -.665, courses(), np.linspace(.147,.176,8)])
    loops = []
    for y in run[(run>=-.794)&(run<=.176)]:
        radius = .036
        t = max(0.,y-.141, -.759-y)
        width = .087 - .011*inside(y+.434,.138) - radius + np.sqrt(radius**2-t*t)
        h = fascia(y)
        # The skirt vanishes into the liner. The bottom radius carries
        # the narrow specular line along the perimeter of the cover.
        top = max(h+.008,sheet(0.,y)+.001)
        u,v = rounded(2*width, top-h, .005, 3).T
        loops.append(np.column_stack((u, np.full_like(u,y), (top+h)/2-v)))
    section(part("ConsoleIvory","Console"),loops)
    screw(part, np.array([.0009,.1584,fascia(.1584)+.00065]), -Z, .00465)
    screw(part, np.array([.0003,-.1535,fascia(-.1535)]), -Z, .00355)
    screw(part, np.array([-.0681,-.7487,fascia(-.7487)]), -Z, .0035)
    speaker = np.array([.0019,.0769,.742])
    part("ConsoleIvory","SpeakerFlange").revolve(speaker,-Z,[
        (-.002,.0555),(.0003,.0548),(.0007,.0538),(.0002,.052),(-.002,.052)],56,True)
    part("Speaker").bar(speaker+.0015*Z,speaker-.0005*Z,.0527,56)
    # Interlaced wires run at 45 degrees in 0405, over a dark backing.
    for sign in (-1,1):
        u = unit(X+sign*Y)
        for d in np.arange(-.051,.052,.0015):
            half = np.sqrt(.052**2-d*d)
            p = speaker + d*np.cross(Z,u) - (.00083+sign*.00006)*Z
            part("BluedSteel","Weave").bar(p-half*u,p+half*u,.00024,5)


def light(assembly, name, pos, switch, tilt):
    """Individual black socket, swivel, reflector, clear lens and push switch."""
    lamp = assembly.group("Cabin/Lining/"+name)
    dome = name=="Dome"
    axis = unit(tilt-Z)
    c = np.array(pos)
    n = unit(.12*Y-Z) if dome else -Z
    rim = .031 if dome else .032
    lamp("AnodizedBlack","Ring").revolve(c,n,[
        (-.007,rim),(-.002,rim),(.0005,rim-.001),(.001,rim-.003),
        (.001,.025),(0,.023),(-.007,.022)],36,True)
    lamp("BlackGloss","Socket" if dome else "Swivel").revolve(c,axis,[
        (-.007,.0235),(.001,.0235),(.003,.022),(.0035,.019),(-.007,.019)],32,True)
    lamp("Brushed","Reflector").revolve(c,axis,[
        (-.004,.019),(.0035,.019),(.0037,.018),(-.002,.014),(-.004,.014)],32,True)
    lamp("WhiteJewel","Lens").revolve(c,axis,[
        (-.004,.017),(.001,.0175),(.003,.014),(.0041,.007),(.0044,.001)],32)
    x,y = switch
    p = np.array([x,y,fascia(y)+(.0 if dome else .0016)])
    lamp("AnodizedBlack","Switch").revolve(p,n,[
        (-.002,.009),(.0007,.009),(.0015,.008),(.0016,.0045),
        (.005,.0045),(.006,.0039),(.0063,.001)],20)


def outlets(part):
    """Recessed ball nozzles on a pressed seat normal to each shoulder."""
    for side in (-1,1):
        p = np.array([.4385*side,-.4201,.6978])
        n = unit(-side*X-.52*Z)
        part("Headlining","OutletCup").revolve(p,n,[
            (-.031,.036),(-.010,.038),(-.003,.035),(.001,.030),
            (.001,.026),(-.003,.024),(-.020,.024)],32,True)
        part("AnodizedBlack","OutletRing").revolve(p,n,[
            (-.012,.026),(.001,.026),(.004,.024),(.004,.021),(-.012,.020)],32,True)
        part("Yoke","AirBall").revolve(p,n,[
            (-.016,.021),(.001,.021),(.006,.018),(.007,.015),(.003,.012)],28)


def build(assembly):
    """Install the station-space headlining and preserve the light signal paths."""
    part = assembly.group("Cabin/Lining")
    shell(part)
    console(part)
    light(assembly,"FloodLeft",(-.0011,-.0907,.7504),(-.0318,-.1539),.083*X-.056*Y)
    light(assembly,"FloodRight",(.0008,-.2176,.7484),(.0314,-.1521),.095*X+.113*Y)
    light(assembly,"Dome",(-.0233,-.697,.6685),(.017,-.651),.075*X+.05*Y)
    outlets(part)
