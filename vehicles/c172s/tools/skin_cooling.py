"""Visible cooling-inlet sections. Dimensions below the public hub use mm."""

import numpy as np
from stations import DISC_Y

# Joint visual fit to 0436–0440 and 0457. The barrel, nose drive and
# blade centres share this basis. The plate rim runs to local Y +7.7,
# with a 3.500 inch extension behind it (equipment list 61-01-R).
YAW, TILT = 1.18, -1.31
HUB = np.array([-.007, DISC_Y-.050, .047])
ARM = 25.4*3.5-7.7


def basis():
    x, z = np.deg2rad([TILT, YAW])
    c, s, u, v = np.cos(x), np.sin(x), np.cos(z), np.sin(z)
    return np.array([[u, v, 0], [-c*v, c*u, -s], [-s*v, s*u, c]])


def installed(coordinates):
    """Place the abbreviated inlet details in the finished skin frame."""
    return HUB + .001*((np.asarray(coordinates)-[0., ARM, 0.])@basis().T)


def ring(assembly):
    """Outer rim and tooth flanks seen through the rolled inboard lips."""
    from skin_mesh import grid
    from surfaces import Y
    group = assembly.group("Powerplant/PropellerHub", "propeller_spinner")
    pitch = 2*np.pi/149
    center = -(ARM+41.35)*.001*Y
    # 72566, 12/14 DP. Keep the projected crest and backlash. Four
    # stations per pitch suffice here. The full drive has involute flanks.
    angle = (np.pi+.281 + np.deg2rad(32.66) +
             pitch*(np.arange(149)[:, None]+[-.36,-.122,.122,.36])).ravel()
    radial = np.stack((np.cos(angle),np.zeros(len(angle)),-np.sin(angle)),1)
    radii = .001*np.tile([155.15,159.512,159.512,155.15],149)[:,None]
    edge = center+radial*radii
    back = center+radial*.15085
    half = (.440*.0254*.5)*Y
    gear = group("InletIron","StarterRing")
    # Split normals at both edges of the band. The conical skirt
    # covers the bore. Its rear face never faces an inlet.
    for a,b in ((back-half,edge-half),(edge-half,edge+half),(edge+half,back+half)):
        grid(gear,[a,b],wrap=True)
    group("InletCast","StarterRingSeat").revolve(center,Y,.001*np.array([
        (-5.59,150.85),(6.1,150.85),(7.95,148.8),(7.95,107.3),
        (9.95,104.4),(39.55,84.6),(41.35,81.6),(41.35,75.),(-5.59,75.)]),80,closed=True)


def cylinder(part,s,y):
    """Camera-facing sectors only. End the returns behind the rim and shield."""
    from skin_mesh import grid
    a = np.linspace(-.94,1.66,18)
    co, sn = np.cos(a), np.sin(a)
    def row(x,r):
        return installed(np.stack([np.full_like(a,s*x), y+r*co, r*sn],1))
    def casting(name,finish,profile):
        grid(part(finish,name),[row(x,r) for x,r in profile],reverse=s<0)

    # PC 9 at 3.59 px/mm across the covers, checked against 0437.
    casting("InletCylinder","InletIron",[
        (91,85),(122,85),(123,91),(132,91),(133,69.8),(241,69.8)])
    casting("InletHead","InletRubber",[
        (241,74),(253,81),(306,82),(328,76),(338,72)])
    for j in range(18):
        x = 157.85+j*4.455
        casting("CoolingFinsInner","InletIron",[
            (x-.76,69.8),(x-.76,82.5),(x+.76,82.5),(x+.76,69.8)])
    for j in range(17):
        x = 243.2+j*5.575
        outer = ((co/90)**4+(sn/(95+7*s*co))**4)**(-.25)
        outer = np.minimum(outer,91./np.maximum(.01,co))
        outer -= 13*np.exp(-((x-303)/22)**4-(co/.37)**4)
        r0,r1 = np.interp([x,x+1.95],[241,253,306,328,338],[74,81,82,76,72])
        outer = np.maximum(outer,max(r0,r1)+2.)
        casting("CoolingFins","InletCast",[(x,r0),(x,outer-.8),
             (x+.38,outer),(x+1.57,outer),(x+1.95,outer-.8),(x+1.95,r1)])


def fasteners(part,s,y):
    """Stud seats, split case bosses and the front pushrod shroud."""
    def tube(name,finish,x0,x1,dy,z,r,n=14):
        a,b = installed([[s*x0,y+dy,z],[s*x1,y+dy,z]])
        part(finish,name).bar(a,b,r*.001,n)

    # The front foot on PC 18 and side flange on PC 64 show paired
    # crowns and two wider shoulders, not an equally clocked bolt circle.
    for dy,z in [(59.,56.),(23.,79.),(59.,-56.)]:
        n = 9.5 if dy>50 else 7.6
        tube("InletStudLands","InletIron",97,123,dy,z,n+4)
        tube("InletStudLands","InletIron",132,134,dy,z,n+1.3)
        tube("InletStuds","InletCast",134,142,dy,z,n,6)
        tube("InletStuds","InletIron",142,144,dy,z,n*.61)
    tube("InletStudLands","InletIron",82,111,119,79,12.)
    tube("InletStuds","InletCast",111,119,119,79,9.,6)
    tube("InletStuds","InletIron",119,120.5,119,79,5.)
    # The lip in front of the case is visible inside the tooth line.
    axes = basis().T
    for x,dy,z,w,h,thick,r in [(66,94,39,69,134,62,10),
           (93,103,21,14,133,32,5),(106,63,61,12,87,44,5)]:
        p = installed([s*x,y+dy,z])
        part("InletIron","InletCase").box(p,.001*np.array([w,thick,h]),
            r*.001,3,axes,.0017)
    # Forward pushrod shroud. Centreline slope estimated from PC 9,18.
    # Only the straight visible run is needed up to the first head fin.
    def at(x):
        return installed([s*x,y+31.1,131.1-.1875*x])
    def sleeve(x0,x1,r,n,finish,name):
        part(finish,name).bar(at(x0),at(x1),.001*r,n)
    sleeve(62,102,18,16,"InletIron","InletSleeve")
    sleeve(102,112,14,16,"InletCast","InletSeal")
    sleeve(112,243.2,9.79,16,"InletCast","InletShroud")
    for x in (130.,211.):
        sleeve(x-8.,x+8.,12,16,"InletRubber","InletCushions")
        sleeve(x-2.25,x+2.25,12.35,16,"InletCadmium","InletClamps")


def install(assembly):
    """Apply the calibrated shaft frame once, after exterior loft corrections."""
    part = assembly.group("Airframe/NoseBowl","nose_cowling")
    for s,y in [(-1,-294.6),(1,-234.6)]:
        cylinder(part,s,y)
        fasteners(part,s,y)
    ring(assembly)
    alternator(assembly,part)
    starter(part)
    forward_sheets(part)
    shroud(part)


def shroud(part):
    """One recessed back wall serving both inlets and the spinner opening.

    Join the three folded edges after fairing the exterior body. The raised
    centre clears the moving ring, drive support and starter. Dimensions
    bound the visible recess, not the complete firewall or pressure seals.
    """
    from skin_mesh import grid,patch
    strip = part("Baffle")
    holes = [strip.points[i][-n:] for i,n in strip.lip_edges]
    # X,Y,Z in the propeller frame, from the front face of the support.
    edge = np.array([
        [399,-88,-54],[374,-80,60],[351,-74,106],[311,-45,129],[260,-33,142],
        [138,-25,163],[0,-20,171],[-138,-25,164],[-248,-34,148],[-305,-53,140],
        [-343,-74,110],[-361,-84,63],[-369,-88,-48],[-345,-77,-110],
        [-280,-75,-164],[-193,-62,-216],[-116,-47,-255],[0,-44,-274],
        [116,-46,-267],[222,-54,-235],[314,-78,-179],[375,-88,-125]])
    # Form a shallow relief ahead of the starter shoe, tapering out
    # towards the filter below. No transverse sheet across either inlet.
    guides = np.array([
        [-115,-12,-116],[-73,0,-133],[-29,-1,-137],[34,-13,-134],
        [87,-22,-143],[139,-27,-121],[-149,-23,-164],[-111,-9,-161],
        [-69,-2,-161],[-17,-7,-162],[48,-19,-169],[122,-28,-172],
        [-109,-12,-201],[-64,-12,-206],[0,-17,-207],[90,-24,-204]])
    front = installed(edge)
    mesh = part("InletRubber","HardRubber")
    patch(mesh,front,holes,axes=basis()[:,[0,2]],guides=installed(guides),chart_scale=3.)
    aft = edge.astype(float)
    aft[:,0] *= 1.115
    aft[:,2] *= 1.04
    aft[:,1] = -395.
    back = installed(aft)
    grid(mesh,[front,back],True,True)
    mesh.cap(back[::-1])


# IPC 24-20-00 Fig 01 #1B and #7. Effective pitch radii in ratio
# 3.20 (OM 25). Centre distance from the 37.8 in effective loop and
# outer tangents. Height and face recess fitted against 0440.
ALT = np.array([133.02268, -65.4, -176.2])
SHEAVE = 37.
SPEED = 3.2


def belt(part):
    """The two exposed runs disappear behind the ring. Do not build the hidden wrap."""
    from skin_mesh import grid
    from surfaces import Y, unit
    arm = ALT-Y*ALT[1]
    x = unit(arm)
    z = np.cross(Y,x)
    a = np.arccos(((SPEED-1)*SHEAVE)/np.linalg.norm(arm))
    q = np.linspace(-a,a,24)
    directions = x*np.cos(q[:,None])+z*np.sin(q[:,None])
    def run(dr):
        arc = ALT+directions*(SHEAVE+dr)
        low,high = Y*ALT[1]+directions[[0,-1]]*(SPEED*SHEAVE+dr)
        return np.vstack([low,arc,high])
    back = run(3.4)
    root = run(.27)
    half = 7.12*Y
    target = part("InletRubber","InletBelt")
    # Split the thin shoulder from the broad outside and the rib return.
    for p,q in [(root-half,back-half),(back-half,back+half),
                (back+half,root+half),(root+half,root-half)]:
        grid(target,installed([p,q]))


def alternator(assembly,part):
    """Open-backed surfaces seen in 0440. The inspection layer supplies the rotor."""
    from surfaces import X, Y, Z, unit
    belt(part)
    forward = basis()[:,1]
    def lathe(finish,key,profile,n=32):
        part(finish,key).revolve(installed(ALT),forward,.001*np.array(profile),n,closed=True)
    # Axially symmetric turned faces, without a painted phase mark on the pulley.
    lathe("InletIron","InletPulley",[
        (-8,36.4),(-7.4,37.),(7.4,37.),(8,36.4),
        (8,33.),(6,31.),(-1,30.),(-4,23),(-4,10),(-8,10)])
    lathe("InletCast","InletFlange",[(-4,15),(-1.9,15),(-1.9,7),(-4,7)],24)
    lathe("WhipSteel","InletDriveNut",[(-1.9,11.5),(6.5,11.5),(7.3,10.5),
         (7.3,7.25),(-1.9,7.25)],18)
    # The cover and fan are visible obliquely beneath the tensioning arm.
    # The buried case, rotor, windings and slip rings stay in the service layer.
    nose = part("InletCast","InletCasting")
    for dy,r,n in [(8.,7.25,24),(-31.2,64.,52),(-42.,67.,52)]:
        nose.revolve(installed(ALT+dy*Y),forward,
                     .001*np.array([(-12,r),(-1.,r),(0.,r-1.)]),n,seated=True)
    fan(assembly)
    bracket(part,nose)


def fan(assembly):
    """Ten folded tabs at rest. Only the inspection assembly drives the rotor."""
    from skin_mesh import grid
    from surfaces import X,Y,Z
    c = ALT-9.5*Y
    part = assembly.group("Airframe/NoseBowl","nose_cowling")
    mesh = part("InletCast","InletFan")
    pitch = 2*np.pi/10
    a,r = np.array([(k*pitch+t,r) for k in range(10) for t,r in [
        (.069,67.),(.18,67.),(.29,67.),(.40,67.),(.5,67.),
        (.52,66.),(.54,43.),(.56,39.8),(.59,39.),(.65,39.),(.684,41.5)
    ]]).T
    d = np.cos(a[:,None])*X-np.sin(a[:,None])*Z
    rim = c+r[:,None]*d
    grid(mesh,installed([rim-1.6*Y,rim]),wrap=True)
    grid(mesh,installed([rim,c+14*d]),wrap=True)
    for theta in np.arange(10)*pitch:
        v = np.cos(theta)*X-np.sin(theta)*Z
        u = np.cross(Y,v)
        rings = []
        for x,z in ((40.,4.),(52.,10.),(62.,12.5),(66.5,12.5)):
            p = c+x*v
            rings.append([p-z*Y,p-3*Y,p+.86*u-.86*Y,p+3*u,p+5*u])
        grid(mesh,installed(rings),reverse=True)


def bracket(part,nose):
    """IPC 24-20-00 Fig 01. Through-slot and adjuster below the top bridge."""
    from skin_mesh import patch,grid
    from surfaces import X,Y,Z,unit,rounded
    arm = unit(X+.11*Z)
    adjust = ALT+86.5*arm-33.7*Y
    eye = np.array([107.,-99.1,-51.])
    path = [eye,np.array([157.,-99.1,-62.]),np.array([196.,-99.1,-91.])]
    t = np.cross(Y,arm)
    path.append(adjust-28*t)
    for a,b in zip(path,path[1:]):
        e = unit(b-a)
        axes = basis()@np.stack([e,Y,np.cross(e,Y)],1)
        size = .001*np.array([np.linalg.norm(a-b)+16.6,4.88,17])
        nose.box(installed((a+b)*.5),size,.007,3,axes.T,.00054)
    chart = np.stack([t,-arm])
    face = basis()@chart.T
    axis = basis()[:,1]
    def loop(w,h,r):
        return installed(adjust+2.5*Y+rounded(w,h,r,5)@chart)
    edge = loop(56.,27.,9.)
    slot = loop(41.,10.1,5.)
    patch(nose,edge,[slot],axes=face,chart_scale=10)
    grid(nose,[edge-.005*axis,edge],wrap=True)
    grid(nose,[slot,slot-.005*axis],wrap=True)
    dark = part("InletIron","InletMount")
    dark.revolve(installed(adjust),axis,.001*np.array([
        (-28.,11.7),(-3.,11.7),(-2.5,11.)]),20,seated=True)
    hardware = part("InletCadmium","InletAdjuster")
    for p in (adjust,eye):
        hardware.revolve(installed(p),axis,.001*np.array([(2.5,11.1),(4.53,11.1)]),20,seated=True)
        hardware.revolve(installed(p),axis,.001*np.array([(4.53,8.23),(10.,8.23),
                    (10.53,7.53)]),6,seated=True)
    tie = np.array([[-8,0],[-7,5],[0,9],[7,5],[9,0],[24,0]])
    rod = adjust+7.54*Y+tie@chart
    rod = np.vstack([rod,rod[-1]-7.54*Y])
    from skin_mesh import chain
    part("InletCast","InletTie").sweep(installed(chain(rod,3.)),.00038,
                                       axis+.47*face[:,1],6)


def starter(part):
    """Front shoe, bearing and exposed terminal. MM 80-10-00 Fig 201."""
    from surfaces import X,Y,Z,unit
    from skin_mesh import grid
    shaft = basis()[:,1]
    v = unit(-114*X-257.5*Z)
    center = v*158*25.4/24-14.6*Y
    shoe = part("InletCadmium","InletStarter")
    for profile in [[(-133,39),(-127,34),(-53,34),(-53,28),(-133,28)],
                    [(-17.8,27),(-15,27),(-14,20),(-11,16),(-6,16),(-5,15),(-5,8),(-17.8,8)]]:
        shoe.revolve(installed(center),shaft,.001*np.array(profile),32,closed=True)
    lip = [(-53,34),(-31,34),(-20.5,31),(-15,27),(-15,21),(-24,25),(-53,28)]
    arcs = np.linspace(-1.61,1.61,23)
    d = np.cos(arcs[:,None])*v+np.sin(arcs[:,None])*np.cross(Y,v)
    grid(shoe,installed([center+y*Y+r*d for y,r in lip]))
    for a,b,r0,mat in [(-53,-5,5.04,"InletIron"),(-17.75,-5.15,8.,"InletCast"),
                       (-252,-132.9,43.,"InletIron")]:
        part(mat,"InletSpindle" if a==-53 else "InletBearing" if a> -20 else "InletMotor").revolve(installed(center),shaft,
                           .001*np.array([(a,r0),(b-1,r0),(b,r0-1)]),24,seated=True)
    p = center-223*Y
    part("ChippedRed","InletBoot").revolve(installed(p),-basis()[:,0],
              .001*np.array([(42.,12.),(49.,12.),(51.,11.),(61.,11.),(64.,8.6)]),18,seated=True)
    path = [p-63*X,p-123*X,[-300.,-171.6,-164.],[-416.,-157.6,-151.]]
    part("InletRubber","InletCable").sweep(installed(path),.00445,basis()[:,2],10)


def forward_sheets(part):
    """IPC 71-11-00 Fig 01 sheet 3, behind the ring and belt.

    In the 0437 bank chart +a measures outboard from the spinner
    axis and +b upwards. Keep the measured fastener pattern on the
    inclined engine, independent of the airframe skin fairing pass.
    """
    from skin_nose import bowl_seat
    from skin_mesh import stud
    from surfaces import X,Y,Z
    axes = basis()
    normal = axes[:,1]

    def seat(name):
        a,b = bowl_seat(-1,name,"bank")
        return (-a*X+b*Z)*1000.-196.1*Y

    def panel(name,finish,west,east,y,z0,z1,depth,r):
        # Subdivide the long lips before cutting the cap. A fan from the
        # centre to each fillet corner generates sub-pixel needle triangles.
        from skin_mesh import chain,grid,patch
        from surfaces import rounded
        width,height = east-west,z1-z0
        p = np.array([(west+east)*.5,y,(z0+z1)*.5])
        mesh = part(finish,name)
        if min(width,height)<3.:
            mesh.box(installed(p-depth*.5*Y),.001*np.array([width,depth,height]),
                     axes=axes.T)
            return
        chart = np.stack([X,-Z])
        def rim(inset):
            size = rounded(width-2*inset,height-2*inset,r-inset,3)
            # Keep both lips at the same stations through a rounded return.
            return installed(p+chain(size,24.,True)@chart)
        outside = rim(0.)
        face = rim(.3)
        grid(mesh,[outside-.001*depth*normal,outside-.0003*normal],wrap=True)
        grid(mesh,[outside-.0003*normal,face],wrap=True)
        patch(mesh,face,axes=axes@chart.T,chart_scale=10.)

    # The accessory end is set back a flange thickness. The closeout
    # continues down to the rubber return under the No. 2 cylinder.
    panel("Shield","Shield",-389.,-144.,-196.1,-121.,-32.2,3.,3.)
    panel("Shield","Shield",-146.,-113.,-197.8,-119.,-32.2,1.3,3.)
    panel("Fold","Baffle",-145.,-143.9,-196.,-111.,-32.3,3.2,.42)
    panel("Shield","Shield",-196.,-113.,-194.9,-122.,-91.,1.2,1.9)
    panel("Fold","Baffle",-195.5,-114.,-194.7,-91.8,-90.6,.9,.5)
    panel("Fold","Baffle",-196.,-194.8,-194.7,-121.,-91.,.8,.42)
    base = np.array([-116.,-197.,-66.])
    part("Baffle","Fold").revolve(installed(base),normal,
          .001*np.array([(-1.4,11.),(8.,11.),(9.,9.8)]),20,seated=True)
    part("OldZinc","UnionNut").bar(installed(base+9.*Y),installed(base+13.*Y),.0072,6)
    pitch = seat("shieldPitch")+196.1*Y
    for j in range(6):
        stud(part("InletIron","ShieldButtons"),installed(seat("shieldTop")+j*pitch),
             normal,.00215)
    for key,dy in (("shieldUpper",0.),("shieldLower",1.2)):
        stud(part("Fasteners","ShieldHeads"),installed(seat(key)+dy*Y),normal,.0055)

    # Starboard is 60 mm further forward on the staggered cylinders.
    # The short tongue follows the top of the tensioning bracket in 0440.
    panel("Shield","Shield",239.,389.,-136.1,-118.,-3.,3.,4.)
    panel("Shield","Shield",178.,241.,-137.3,-32.,-3.,1.8,6.)
    panel("Fold","Baffle",238.,239.5,-136.,-113.,-4.,3.2,.45)
    for x in (252.,353.):
        stud(part("Fasteners","ShieldHeads"),installed([x,-136.1,-38.]),normal,.0042)
    for west,east,y,z in ((-388.,-118.,-196.1,-32.),(185.,383.,-136.1,-3.2)):
        mid = (west+east)*.5
        for start,stop in ((west,mid),(mid,east)):
            panel("Shield","Shield",start,stop,y+15,z-1.,z+1.,16.,.7)
    aprons(part)


def aprons(part):
    """Pressed bottom returns and flexible lower edges under the two heads."""
    from surfaces import X,Y,Z,unit
    ramp = unit(Y-.37*Z)
    axes = (basis()@np.stack([X,np.cross(ramp,X),ramp],1)).T
    for x,depth,base,width,rise in ((-282.,-197.6,-121.,211.,69.),
                                    (313.,-137.6,-113.,150.,78.)):
        p = np.array([x,depth,base])
        fold = part("Shield","Shield")
        fold.box(installed(p+.5*rise*ramp),(.001*width,.003,rise*.001),
                 .012,3,axes,.001)
        strip = part("Baffle","DuctReturn")
        strip.box(installed(p+rise*ramp),(.001*(width+2.),.006,.022),
                  .007,3,axes,.001)
