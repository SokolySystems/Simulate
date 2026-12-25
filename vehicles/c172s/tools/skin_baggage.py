"""Port luggage hatch, measured against the fixed post and quarter light.

Stations are millimetres aft of the aircraft origin. The outer cut, the
movable pressing and the clear throat are three separate nested curves.
"""

import csv
from pathlib import Path

import numpy as np

from skin_mesh import Cast, grid, patch, stud
from surfaces import X, Y, Z, unit

# Top forward, top aft, bottom aft, bottom forward. The seam is 2.2 mm.
SHUT = np.array([[1210,278],[1623,277],[1616,-290],[1205,-332]],float)
# 15.25 inches wide, 22 inches forward and 21 inches aft, at the web.
CLEAR = np.array([[1219,256],[1606.35,256],[1606.35,-277.4],[1219,-302.8]])
PIN = np.array([-.493,-1.207,0.])


def fillet(q, before, after, radius):
    """Sample an arc tangent to the two adjoining lines of a tapered jamb."""
    u, v = unit(before-q), unit(after-q)
    h = (u+v)*radius/(1+u@v)
    angle = np.arccos(-u@v)
    t = np.linspace(0,angle,11)[:,None]
    return (q+h + (np.sin(angle-t)*(u*(u@h)-h) + np.sin(t)*(v*(v@h)-h))/np.sin(angle))


def perimeter(corners, radii):
    """Pair the radii and the straight runs for every section of the reveal."""
    arcs = [fillet(q,corners[i-1],corners[(i+1)%4],radii[i]) for i,q in enumerate(corners)]
    runs = zip(arcs,arcs[1:]+arcs[:1],(6,15,8,15))
    return np.vstack([np.vstack((a,np.linspace(a[-1],b[0],n+1)[1:-1])) for a,b,n in runs])


def roll(s,z):
    """Bring the port sill onto the forward and aft longeron tangents."""
    # Fall away below the belt. At both ends return to the tangent of the
    # unchanged post or cone. The 0446 silhouette bounds the lower roll.
    t = np.clip((s-620)/585,0,1)*np.clip((1679.107-s)/332,0,1)
    return 43*t*t*(3-2*t)*np.maximum(0,(75-z)/400)**2.5


def jambs(flank):
    """Seat both sides of the reveal on the same formed skin."""
    p = perimeter(SHUT,(55,56,56,54))
    t = unit(p-np.roll(p,1,axis=0))
    normal = unit(t+np.roll(t,-1,axis=0))[:,::-1]*[1,-1]
    def sheet(path):
        s,z = path.T
        return .001*np.column_stack((-flank(s,z),-s,z))
    cut = sheet(p-1.1*normal)
    edge = sheet(p+1.1*normal)
    throat = sheet(perimeter(CLEAR,(44,47,49,47)))+.021*X
    return cut,edge,throat


def lower_corner(mesh, floor):
    """Form the port half of the keel and share the longeron with the side."""
    shape = (len(mesh.points[0])//12,12,3)
    rows = mesh.points[0].reshape(shape)
    for row in rows[:len(floor)]:
        s,z = row[-1,1:]*[-1000,1000]
        if s <= 620 or s >= 1679:
            continue
        # Start at the unchanged inner pan and roll onto the side.
        rail = row[-1,0]+roll(s,z)*.001
        x0,z0 = row[5,[0,2]]
        # A quarter ellipse in a sheared chart preserves the floor
        # tangent and meets the curved side at its actual approach angle.
        a = np.linspace(0,np.pi/2,7)
        height = row[-1,2]-z0
        dx = height*(roll(s,z+.5)-roll(s,z-.5))
        row[5:,0] = x0+(rail-x0+dx)*np.sin(a)-dx*(1-np.cos(a))
        row[5:,2] = z0+height*(1-np.cos(a))
    floor[:] = rows[:len(floor),-1]
    # Use the new cross-section tangents through the corner.
    n = unit(np.cross(*np.gradient(rows,axis=(0,1))))
    normals = mesh.normals[0].reshape(shape)
    if np.sum(normals*n)<0:
        n = -n
    normals[1:len(floor)-1,5:] = n[1:len(floor)-1,5:]


def hinges(leaf,fixed):
    """Two coaxial hinges with the pin and outer knuckles on the fixed jamb."""
    for z in (.146,-.061):
        p = PIN+z*Z
        fixed("Brushed","HingePins").bar(p-.038*Z,p+.038*Z,.0021,12)
        for i in (-1,0,1):
            host = leaf if i==0 else fixed
            q = p+i*.024*Z
            host("Enamel","Knuckles").bar(q-.0117*Z,q+.0117*Z,.0036,14)
            d = 1 if i else -1
            web = host("Brushed","HingeWeb")
            web.box(q+.0024*X+d*.0065*Y,(.0018,.013,.022),.0004,2)
            # Stand off the pin where the lower side turns towards the floor.
            depth = .0058 if q[2] > 0 else .0105
            web.box(q+(.0025+.5*depth)*X+d*.009*Y,(depth,.007,.022),.00035,2)


def install(assembly,flank,section):
    """Make the stationary surround, open well, moving skin and backed lock."""
    fixed = assembly.group("Airframe/Jambs","cabin_exterior")
    leaf = assembly.group("Airframe/Doors/Baggage","cabin_exterior")
    cut,edge,throat = jambs(flank)
    rebate = assembly.meshes["Airframe/DoorRebates"]
    grid(rebate,[cut,cut+.003*X],True,True)
    grid(rebate,[cut+.003*X,edge+.003*X],True,True)
    grid(leaf("DoorSeal","DoorRebates"),[edge+.003*X,edge],True,True)
    bed = cut+.021*X
    grid(fixed("Enamel","LuggageReturn"),[cut+.003*X,bed,throat],True,True)
    # The export reads the throat at the far side of this rubber strip.
    lip = .46*bed+.54*throat
    # Relieve the bulb below the latch so the bolt can slide into its keeper.
    rise = np.where((lip[:,1]<-1.58)&(abs(lip[:,2]+.086)<.038),.0004,.004)
    grid(fixed("DoorSeal"),[lip-rise[:,None]*X,throat],True,True)
    grid(fixed("BayPaint","BaggageBay"),[throat,throat+.019*X],True,True)
    panel = leaf("WhitePaint","CabinStripe")
    patch(panel,edge,(),(1,2),True,section,.043)
    back = .73*edge+.27*(throat-.021*X)+.015*X
    liner = leaf("Enamel","InnerPanel")
    patch(liner,back,(),(1,2),False,lambda y,z:section(y,z)+.015*X,.075)
    grid(liner,[back,edge+.003*X],True,True)
    hinges(leaf,fixed)
    return cut


def luggage_latch(hw, fixed, door, marks):
    """0446 closed. In 0466 the aft release has been pulled out of its seat."""
    cylinder, n = door.seat(marks["bagLock"], -1)
    hw("Chrome").revolve(cylinder, n, [
        (-0.002, 0.0103), (0.001, 0.0103), (0.0015, 0.0097), (.005, .0093), (.006, .008),
        (.006, .0075), (.004, .0071), (.002, .0071)
    ], 32, True)
    hw("Oxide").bar(cylinder + 0.002 * n, cylinder + 0.0041 * n, 0.0072, 24)
    tangent = unit(np.cross(n, Z))
    hw("Chrome").box(cylinder + 0.0042 * n, (0.0006, 0.008, 0.0012),
                     axes=(n, tangent, np.cross(n, tangent)))
    for (y, z), r in ((marks["bagCoin"], .016), (marks["bagKey"], .0105)):
        seat, n = door.seat((y, z), -1)
        hw("Oxide").bar(seat - 0.002 * n, seat + 0.0011 * n, r, 32)
        hw("Brushed").revolve(seat, n, [
            (0.0008, r - 0.0005), (0.0016, r - 0.0005), (0.002, r - 0.0012)
        ], 32)
    # Closed position of the folding pull. Its round thumb rest sits in
    # the larger recess in 0446. In 0466 the same arm is swung outward.
    a, n = door.seat(marks["bagKey"], -1)
    b, _ = door.seat(marks["bagCoin"], -1)
    arm = unit(b - a)
    hw("Brushed", "BaggageRelease").box(
        .5 * (a + b) + .003 * n, (np.linalg.norm(b-a), .009, .004), .0016, 2,
        (arm, unit(np.cross(n, arm)), n), .0004
    )
    hw("Brushed", "ThumbRest").revolve(b, n, [
        (.002, .014), (.004, .014), (.005, .0125), (.0052, .010)
    ], 24)
    stud(hw("Fasteners"), a + .0045 * n, n, .0032)
    a,b,c = [marks[f"bagPin{i}"] for i in range(1,4)]
    for uv in (a,b,c,b+c-a):
        stud(hw("Brass"),*door.seat(uv,-1),.0026)
    # The catch and its pocket lie on opposite sides of the closed reveal.
    p,_ = door.seat(marks["bagKey"],-1)
    slide = unit(.113*X-Y)
    axes = (unit(np.cross(Z,slide)),slide,-Z)
    tip = p+.0173*X+.052*slide
    hw("Brushed","LatchTongue").box(tip-.026*slide,(.002,.052,.012),.0006,2,axes)
    # Keeper cheeks at the aft edge of the throat. The bolt withdraws
    # 12 mm along the slide before the leaf turns.
    keeper = fixed("Brushed","StrikePlate")
    for side in (-1,1):
        keeper.box(tip-.002*slide+.008*side*Z+.001*X,(.004,.008,.002),.0004,2,axes)
    keeper.box(tip-.002*slide+.0025*X,(.0015,.008,.016),.0004,2,axes)


def details(assembly,wall,edge,heads,lap):
    """Index all the measured hardware against the finished fixed or moving skin."""
    fixed = assembly.group("Airframe/ExteriorHardware","cabin_exterior")
    leaf = assembly.group("Airframe/Doors/Baggage","cabin_exterior")
    marks = {}
    survey = Path(__file__).resolve().parents[1]/"design/baggage_features.csv"
    with survey.open() as stream:
        for row in csv.DictReader(stream):
            key = row["id"]
            uv = .001*np.array([float(row["y_mm"]),float(row["z_mm"])])
            if row["host"]=="bag":
                marks[key] = uv
                continue
            p,n = wall.seat(uv,-1)
            if p[0] > -.26:
                raise ValueError(f"baggage fastener missed the port skin at {key}")
            if key in ("bagBolt","bagTop"):
                stud(fixed("Fasteners"),p,n,.005 if key=="bagTop" else .004,recessed=True)
            else:
                heads.head(p,n,.00255)
    luggage_latch(leaf,fixed,Cast(leaf("WhitePaint","CabinStripe")),marks)
    for run in (
        [(569,170),(837,183),(1012,190),(1203,199)],
        [(1518,338),(1571,375),(1624,402),(1664,424),(1694,449)],
        [(1694,449),(1680,411),(1669,375),(1651,307),(1640,271),(1633,265)],
        [(1222,277),(1264,294),(1519,297),(1616,298),(1631,300),(1634,293),(1633,265)],
        [(1625,179),(1638,179),(1652,187),(1718,225),(1790,270)],
        [(1622,-119),(1686,-116),(1768,-113)],
        [(569,-277),(877,-293),(1134,-301),(1199,-302)],
    ):
        lap(edge,heads,wall,-1,run,[])
