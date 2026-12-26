"""Separate the removable leaves from the fixed body without editing the interior layer."""

import numpy as np
from pxr import Gf, UsdGeom
from skin_mesh import grid, patch, inside, stud
from skin_baggage import fillet
from surfaces import X, Y, Z, unit


def oil_flange(assembly, rim, host):
    """Fixed countersunk flange and rolled hinge barrel visible in 0460."""
    part = assembly.group("Airframe/CowlHardware", "nose_cowling")
    foot = rim - .004 * Z
    aperture = foot.copy()
    aperture[:, :2] += (rim[:, :2].mean(0) - rim[:, :2]) * .069
    grid(part("Enamel", "OilFlange"), [foot, aperture, aperture - .003 * Z], True, True)
    # The hinge pin stays in the fixed flange when the cover opens.
    # The straight hinge edge is the last segment of the oil-door outline.
    p = (rim[0] + rim[-11]) * .5 - .007 * Z
    axis = rim[-11] - rim[0]
    axis /= np.linalg.norm(axis)
    # Offset toward the aft corner. The turned leaf lies under the deck.
    p -= .0027 * axis
    normal = np.cross(axis, Z)
    # 0460 sees the cream hinge return projecting past the rebate.
    # Keep the crown below the closed lid and the moving knuckles on it.
    p += .0068 * normal - .00045 * Z
    q = p - .0045 * normal - .003 * Z
    part("Enamel", "HingePlate").box(
        q, (.020, .101, .002), axes=(normal, axis, Z)
    )
    part("Brushed", "OilPin").bar(p - .053 * axis, p + .053 * axis, .003, 10)
    for i in (-2, 0, 2):
        q = p + i * .020 * axis
        part("Enamel", "OilHinge").bar(q - .0095 * axis, q + .0095 * axis, .004, 10)
    lid = assembly.group("Airframe/Doors/Oil", "nose_cowling")
    # A fan from the mean rim height pierces the dished cover near the latch.
    # Re-sample the deck after shrinking the footprint of the backing sheet.
    def underside(x, y):
        return host.point((x, y), 1) - .0032 * Z

    xy = rim[:, :2]
    back = np.array([underside(*q) for q in xy + .067 * (xy.mean(0) - xy)])
    liner = lid("Shield", "InnerPanel")
    patch(liner, back, flip=True, fill=underside, pitch=.018)
    grid(liner, [back, back + .0018 * Z], False, True)
    for i in (-1, 1):
        q = p + i * .020 * axis
        lid("Shield", "Knuckles").bar(q - .0095 * axis, q + .0095 * axis, .004, 10)


# Common port and starboard drawing in millimetres. Start at the upper
# forward radius and run aft. Keep the head under the root lower skin.
SHUT = [[263,651],[-582,651],[-578,-354],[426,-418]]
FRAME = [[226,632],[-548,630],[-548,255],[286,259]]
# POH 6-10, table 6-4. Dimensions are to the extended tangents at the webs.
CLEAR = [[255.5,637],[-570,640],[-570,-350.6],[369.8,-391.7]]
PIN = np.array([.582,.379,0.])


def loop(corners, radii):
    """Keep corresponding samples on the webs and all four corner arcs."""
    q = np.array(corners, float)
    arcs = [fillet(p,q[i-1],q[(i+1)%4],radii[i]) for i,p in enumerate(q)]
    return np.vstack([np.vstack((a,np.linspace(a[-1],b[0],n)[1:-1]))
                      for a,b,n in zip(arcs,arcs[1:]+arcs[:1],(14,18,16,18))])


def inset(p, distance):
    """Constant offset along the bisectors in the stamping plane."""
    t = unit(p-np.roll(p,1,axis=0))
    return p+distance*unit(t+np.roll(t,-1,axis=0))[:,::-1]*[-1,1]


def form(q,side,depth=0):
    """Longitudinal taper with a shallow turn under the cant rail."""
    y,z = np.asarray(q).T
    a = np.clip((250-z)/650,0,1)
    b = np.clip((z-300)/360,0,1)
    width = 555 + .008*y + (8+.008*y)*a - (11+.004*y)*b*b
    return .001*np.stack((side*(width-depth), y, z),-1)


def prepare(assembly):
    """Carry the shared rail to the underside of the surveyed root."""
    from skin_body import WALL_EDGE, RAIL
    from skin_foils import wing_row, CAP_EDGE
    from airframe_map import map_point

    m = assembly.meshes
    rib = map_point('wing', wing_row(CAP_EDGE, "Flap"))[:17]
    for j,side in enumerate((-1,1)):
        rail = m["Airframe/CabinWhite"].points[2*j][:WALL_EDGE][-len(RAIL)+2:]
        rail[2:,2] = np.interp(rail[2:,1],rib[:,1],rib[:,2])-.0018
        # The rolled underwing flange is inboard of the door. The wall
        # needs a narrow web above the top of the rebate even where that
        # flange runs below the usual 1.8 mm rail allowance.
        y = rail[2:,1]*1000
        web = .001*(SHUT[0][1]+1.25+np.minimum(9.,.000040*(y-8)**2)+2.2)
        rail[2:,2] = np.maximum(rail[2:,2],web)
        rail[2:,0] = form(rail[2:,1:]*1000, side)[:,0]
        rows = m["Airframe/CabinTrim"].points[j].reshape(-1,33,3)
        # Finish the underside above the sweep of the door return.
        rows[:,-1] = rail[2:]
        rows[:,-5:-1,2] = rows[:,-1:,2]+[.011,.006,.003,.0013]
        jig = m["Airframe/CabinGlass"].points[0].reshape(19,65,3)
        jig[-1,32::side][-6:] = rows[0,-6:]
    assembly.group("Airframe","cabin_exterior")("DoorSeal","DoorRebates")


def front(assembly, glass, wall, blank, side):
    """Cut the finished wall, its doubler and its leaf on the same fixture."""
    from skin_body import WALL_EDGE
    hand = "Left" if side < 0 else "Right"
    fixed = assembly.group("Airframe/Jambs", "cabin_exterior")
    leaf = assembly.group("Airframe/Doors/"+hand, "cabin_exterior")
    outline = blank[:WALL_EDGE]
    # Form the A post on the final windshield curve before piercing the
    # larger leaf. The transport jig has a narrower head.
    from skin_screen import _form_jamb, POST
    original = assembly.meshes["Airframe/CabinGlass"].points[0].reshape(19,65,3)
    _, jamb = _form_jamb(original)
    base = len(outline)-13-POST-1
    outline[base:base+len(jamb)] = jamb * [side,1,1]
    outline[base-1] = [side*.555,.424,.246]
    post = form(np.array([[-598,-360],[-600,-250],[-600,-120],[-600,0],[-600,170],
                          [-600,265],[-600,365],[-600,480],[-600,589],[-607,630]]),side)
    seam = loop(SHUT,(94,99,111,154))
    # Follow the last few millimetres of rise in the lower wing skin.
    y,z = seam.T
    z += np.minimum(9.,.000040*(y-8)**2)*np.clip((z-555)/96,0,1)**2
    cut, edge = [form(inset(seam,d),side) for d in (-1.25,1.25)]
    throat = form(loop(CLEAR,(85,92,107,132)),side,25)
    if not inside(throat[:,1:],edge[:,1:]).all():
        raise ValueError("Cabin flange outside door")
    rim = np.vstack((outline,post[::-1]))
    # Preserve the transported cheek stations in front of the cut.
    q = blank[WALL_EDGE:]
    guides = q[(q[:,1]>.431) & inside(q[:,1:],rim[:,1:])]
    guides = np.vstack((guides,[side*.557,.416,.241]))
    patch(wall,rim,[cut],(1,2),side<0,guides=guides)
    rebate = assembly.meshes["Airframe/DoorRebates"]
    n = side*X
    grid(rebate,[cut,cut-.003*n,edge-.003*n],side<0,True)
    grid(leaf("DoorSeal","DoorRebates"),[edge-.003*n,edge],side<0,True)
    grid(fixed("Enamel","EntryReturn"),[cut-.003*n,cut-.025*n,throat],side<0,True)
    seal = .52*(cut-.025*n)+.48*throat
    grid(fixed("DoorSeal"),[seal,seal+.004*n,throat],side<0,True)
    back = .64*edge+.36*(throat+.025*n)-.017*n
    grid(leaf("Enamel","EntryFold"),[edge-.003*n,back],side<0,True)
    grid(leaf("Enamel","EntryFlange"),[back,.38*back+.62*throat+.004*n],side<0,True)
    frame = loop(FRAME,(68,71,72,79))
    window = form(inset(frame,18),side)
    def section(y,z):
        return form(np.array([y,z])*1000,side)
    patch(leaf("WhitePaint","CabinStripe"),edge,[window],(1,2),side<0,section,.076)
    pane = assembly.group("Airframe/Doors/"+hand,"cabin_glass")("CabinGlass")
    patch(pane,window,(),(1,2),side<0,section,.094)
    trim = assembly.group("Airframe/Doors/"+hand+"/WindowSurrounds","cabin_exterior")
    def strip(material,profile):
        rows = [form(inset(frame,d),side,-h) for d,h in profile]
        grid(trim(material),rows,side<0,True)
    strip("DoorSeal", [(-1,-1),(-1,1),(2,1),(2,-1)])
    strip("WhitePaint", [(1,0),(1,3),(17,3),(17,-2)])
    strip("DoorSeal", [(16,0),(17,2),(23,1),(23,-3)])
    for name,p in (("opening",cut),("leaf",edge),("flange",throat),
                   ("frame",form(frame,side)),("seal",form(inset(frame,23),side))):
        glass[name+hand] = p
    glass[side,"door"] = window[::side]
    return post


def pivots(stage):
    """Left rotation is negative about the vertical hinge, right positive."""
    for hand,s in (("Left",-1),("Right",1)):
        door = UsdGeom.Xform.Define(stage,"/C172/Airframe/Doors/"+hand)
        pin = Gf.Vec3d(*(PIN*[s,1,1]))
        door.AddTranslateOp(UsdGeom.XformOp.PrecisionDouble,"pivot").Set(pin)
        door.AddRotateZOp(UsdGeom.XformOp.PrecisionDouble).Set(0.)
        door.AddTranslateOp(UsdGeom.XformOp.PrecisionDouble,"back").Set(-pin)


def hinges(part, fixed, wall, side):
    """Support the two measured straps on one vertical bearing line."""
    n = side*X
    for z in (.195,-.254):
        pin = PIN*[side,1,1]+z*Z
        # Leave an annulus around the pin and axial clearance at knuckle ends.
        fixed("Chrome","HingePins").bar(pin-.027*Z,pin+.027*Z,.0032,12)
        for j in (-1,0,1):
            host = fixed if j==0 else part
            a = pin+j*.017*Z
            host("WhitePaint","Knuckles").revolve(a,Z,[
                (-.0077,.0036),(-.0077,.007),(.0077,.007),(.0077,.0036)
            ],16,True)
            flag = 1 if j==0 else -1
            host("WhitePaint","HingeWeb").box(a+flag*.009*Y,(.005,.009,.013))
            depth = .005 if j == 0 else .009
            host("WhitePaint","HingeWeb").box(a+flag*.012*Y-depth*n,(2*depth+.001,.004,.013))
        base = wall.point(pin[1:]+[.049,0],side,.0025)
        # The lower leaf sweeps under the web. Extend the fixed pad
        # outward at its aft edge, clear of the leading corner.
        fixed("WhitePaint","HingeWeb").box(pin+.022*Y-.008*n,(.004,.024,.013))
        fixed("WhitePaint","HingeWeb").box(pin+.033*Y-.014*n,(.015,.005,.013))
        fixed("WhitePaint","HingePads").box(base,(.045,.006,.044),.014,5,(-side*Y,n,Z),.001)
        for dy,dz in ((.028,.012),(.045,.006),(.035,-.013)):
            stud(fixed("Fasteners"),base+.003*n+(dy-.038)*Y+dz*Z,n,.0047)
