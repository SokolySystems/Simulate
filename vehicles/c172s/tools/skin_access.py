"""Inspection panels and aerials mounted directly on the station-frame plating."""

import numpy as np
from airframe_map import fs, ws
import wing_rows as layout
from skin_mesh import Cast, grid
from surfaces import Mesh, circle


def plate(parts, host, uv, radius=.055, side=-1):
    """Seat an inspection lip with three captive screws on the local outer face."""
    a = np.stack(circle(40), 1)
    def ring(r, height):
        return np.array([host.point(uv + r*p, side, height) for p in a])
    outer = ring(radius, .0008)
    edge = ring(radius-.0015, .0008)
    grid(parts("Seam", "InspectionSeam"), [outer, edge], side < 0, wrap=True)
    grid(parts("Enamel", "PanelEdge"), [edge, ring(radius-.003, -.0004)], side < 0, wrap=True)
    for i in (0, 14, 26):
        p,n = host.seat(uv + (radius-.007)*a[i], side)
        parts("BrakeSteel", "InspectionScrews").bar(p-.0008*n, p+.001*n, .0032, 16)


def install(assembly):
    """Use the exposed belly, both wing bays and each moving flap as hosts."""
    meshes = assembly.meshes
    service = assembly.group("Airframe/TailServices", "cabin_exterior")
    keel = Cast(meshes["Airframe/GearStruts"],2)
    for x,station in ((0,27), (0,48), (.19,68)):
        plate(service, keel, [x,fs(station)], .064)
    cone = meshes["Airframe/TailCone"]
    plate(service, Cast(cone,2), [0,fs(201)], .047)
    # The lateral inspection discs are cut and seated together by tail_ports.
    # The DME shoe straddles the joint between belly and cone.
    both = Mesh()
    for section in (cone, meshes["Airframe/GearStruts"]):
        both.add(np.vstack(section.points),np.vstack(section.faces),np.vstack(section.normals))
    p,n = Cast(both,2).seat([0,fs(114.5)],-1)
    aerial = assembly.group("Airframe","cabin_exterior")("AntennaWhite","DmeAntenna")
    aerial.box(p+.002*n, (.036,.087,.012), .005, 2)
    aerial.bar(p,p+.077*n, .010, 10, .005)
    wing = Cast(meshes["Airframe/HighWingTrim"],2)
    fixed = assembly.group("Airframe/WingServices","wing_hardware")
    from airframe_hardware import fuel_vent_tube
    fuel_vent_tube(assembly, assembly.stage, mounted=wing)
    belly_valves(service, keel)
    for sign in (1,-1):
        root_strip(fixed, wing, sign)
        cut = {r.id for r,_,_ in layout.circles(sign)}
        for r in layout.records(sign,-1,('cover',)):
            if r.id not in cut:
                plate(fixed,wing,layout.xy(r,sign),r.span_mm/2000)


def upper_joints(assembly):
    """Upper fuel bay panel rolls and measured sheet breaks."""
    from skin_rivets import lap

    # Mount on the finished cap. The cabin and the wing use different
    # station transforms before registration at this interface.
    import antennas
    root = Cast(assembly.meshes["Airframe/WingServices/RootNose"], 2)
    part = assembly.group("Airframe", "cabin_exterior")
    hw = assembly.group("Airframe/AntennaHardware", "cabin_exterior")
    for side, name, rake in ((1, "Com1Whip", (.4571, .3477, .00455)),
                             (-1, "Com2Whip", (.39225, .4412, -.004))):
        socket = (.019, .029, .003) if side < 0 else (0., 0., 0.)
        antennas.communication(part, hw, root, side, name, *rake, socket=socket)
    antennas.gps_and_oat(part, hw, Cast(assembly.meshes["Airframe/CabinTrim"], 2), -.0728, -.186)
    layout.install(assembly)
    host = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    group = assembly.group("Airframe/WingServices", "wing_structure")
    fixed = assembly.group("Airframe/WingServices", "wing_hardware")
    # Across the two skins at the aft spar, then along the folded jamb.
    # The cover changes course around the base of the antenna (0454).
    reveal = group("PaintLap", "TankPanelReveal")
    edge = fixed("PaintLap","UpperSkinJoints")
    roof = Cast(assembly.meshes["Airframe/CabinTrim"],2)
    for s in (-1,1):
        lap(edge,roof,1,(0,-.562),(s*.513,-.562),.68,.025)
        lap(edge,root,1,(s*.513,-.562),(s*.575,-.562),.68,.025)
        lap(edge,host,1,(s*.575,-.562),(s*.594,-.562),.68,.025)
        lap(edge,host,1,(s*.594,-.562),(s*.600,-.579),.68,.006)
        lap(edge,roof,1,(s*.452,-.563),(s*.467,-1.176),.63,.013)
        # 0454. Sealant edges the fixed return and turns onto the spar
        # extension. Match the closing rib without bridging the running gap.
        seal = fixed("HeaderBond","FlapJambSeal")
        stations = [(.5714,.8376),(.5716,.840),(.5728,.844),(.5734,.850),
                    (.5734,.922),(.5734,1.),(.5734,1.075),(.5734,1.147)]
        rows = [[(root if y<=.840 else roof).point((s*x,-y),1,.00056) for x in (u,.57492)]
                for u,y in stations]
        grid(seal,rows,s>0)
        lap(seal,root,1,(s*.572,-.8376),(s*.5747,-.8376),.64,.003)
        lip = Cast(assembly.meshes["Airframe/WingServices/FlapLip"],2)
        lap(seal,host,1,(s*.5751,-.8376),(s*.578,-.8376),.54,.003)
        lap(edge,lip,1,(s*.6001,-.817),(s*.6001,-.832),.65,.004)
        lap(seal,lip,1,(s*.6001,-.832),(s*.595,-.8376),.53,.003)
        lap(seal,lip,1,(s*.5781,-.838),(s*.612,-.838),.72,.006)
    ring = np.column_stack(circle(32))
    ring = np.sign(ring) * np.abs(ring) ** .59
    for side in (-1,1):
        filler(fixed, host, side)
        for r in layout.records(side,1,('cover',)):
            tank_screws(fixed, host, side, r)
            center = layout.xy(r,side)
            radius = np.array([r.span_mm,r.fore_aft_mm])/2000
            rows = []
            for inset, lift in ((0., -.0002), (.0003, .00034), (.00105, .00034), (.00145, -.0002)):
                uv = center + ring * (radius-inset)
                rows.append([host.point(q, 1, lift) for q in uv])
            grid(reveal, rows, wrap=True)


def overlap_tabs(assembly):
    """Chin fastener and fold in 0442, fairing tongue at the aft spar in 0454."""
    from skin_mesh import stud
    from surfaces import unit

    hw = assembly.group("Airframe/CowlHardware", "nose_cowling")
    belly = Cast(assembly.meshes["Airframe/GearStruts"], 2)
    # The wire terminates at the rolled corner of the bent flange.
    line = [(233.,991.),(235.,1005.),(237.6,1028.),(236.5,1031.),(232.,1034.)]
    flange = [*line[-3:],(228.,1043.),(223.,1065.)]
    lip = hw("Enamel","ClipReturn")
    grid(lip,[[belly.point([x*.001,y*.001],-1,h)
               for x,h in ((u,.00003),(u+1.35,.00095),(245.,.0007))] for u,y in flange], True)
    lip.sweep([belly.point(np.array(uv)*.001,-1,.00065) for uv in line],
              .00076, [0,0,1], 6)
    p,n = belly.seat([.233,.991],-1)
    stud(hw("BrakeSteel","ClipScrews"),p,n,.0027)
    # Lug below the edge at the mouth of the slot. Leave daylight through
    # the bottom of the eye and set the bolt higher up on the flange.
    axis = unit(np.array([.83,.55,-.08]))
    base = np.array([.163,1.106,-.6042])
    hw("Oxide","ChinEye").revolve(base,axis,[
        (-.003,.009),(.002,.009),(.002,.0063),(-.003,.0063)],16,True)
    hw("Fasteners","ChinBolt").revolve(base+[0,0,.0001],axis,[
        (-.003,.005),(.005,.005),(.006,.0042)],8)
    nose = assembly.group("Airframe/WingServices","wing_hardware")
    roof = Cast(assembly.meshes["Airframe/CabinTrim"],2)
    for side in (-1,1):
        outline = [(-1176,467,486),(-1196,467,482),(-1211,467,480),
                   (-1219,467,478),(-1222.8,469,475)]
        rows = [[roof.point((side*.001*x,.001*y),1,h)
                 for x,h in ((a,.00014),(a+.55,.00076),(b-.55,.00076),(b,.00016))]
                for y,a,b in outline]
        grid(nose("Enamel","RootTongue"), rows, side>0)
        border = np.array(rows)
        line = np.vstack([border[-1,0],border[::-1,-1]])
        nose("LapEdge","TongueEdge").sweep(line,.00032,[0,0,1],5)
        p,n = roof.seat([side*.471,-1.222],1)
        stud(nose("Fasteners","TongueScrews"),p+.00064*n,n,.00265)


def filler(hw, host, side):
    """Early 28-10-01 neck, with the grip above the skyline in 0445 and 0454."""
    from surfaces import Y, unit

    uv = layout.xy(next(layout.records(side, 1, ("cap",))), side)
    p, n = host.seat(uv, 1)
    x = unit(np.cross(Y, n))
    y = np.cross(n, x)
    hw("Chrome", "CapBezel").revolve(p, n, [
        (-.002, .053), (.0008, .053), (.0016, .051), (.0016, .038),
        (.0028, .037), (.0028, .035), (-.002, .035),
    ], 32, True)
    hw("Heat", "FuelCap").revolve(p, n, [
        (-.002, .035), (.0032, .035), (.005, .032),
    ], 28)
    # Folded grip above the black disc. The small break in the
    # skyline between the two feet is clearest from aft in 0445.
    grip = hw("Oxide", "CapHandle")
    grip.box(p+.018*n, (.031,.051,.005), .0019, 3, (x,y,n), bevel=.0012)
    for sign in (-1,1):
        grip.box(p+.010*n+sign*.012*x, (.005,.047,.013), .0016, 2, (x,y,n), bevel=.0008)
    # Narrow broken rubs where the nozzle drags across the collar.
    for start, stop, radius in ((.46, .95, .054), (.62, .85, .056),
                                (2.9, 3.38, .0545), (4.32, 4.53, .0535)):
        a = np.linspace(start,stop,9)
        trace = np.column_stack((side*np.cos(a),np.sin(a)))
        lines = [[host.point(uv+q*(radius+dr*f),1,.00013)
                  for q,f in zip(trace,[.18,.52,.71,1.,.76,.94,.67,.38,.12])]
                 for dr in (0.,.0014)]
        grid(hw("Patina","FillerWear"),lines,side>0)
    for u,v in zip(*circle(6)):
        q = p + .044*(u*x + v*y)
        hw("BrakeSteel", "FillerScrews").bar(q+.001*n, q+.0027*n, .0037, 16)


def tank_screws(hw, host, side, cover):
    """Measured perimeter pitch on AT and the two clear heads on BT in 0454."""
    if cover.id == "510/610AT":
        offsets = [(i, j) for i in (-74, 74) for j in (-46, 0, 46)]
        offsets.extend((i, j) for i in (-56, -19, 19, 56) for j in (-87, 87))
    elif cover.id == "510/610BT":
        offsets = [(-74, -51), (74, -51)]
    else:
        return
    for a,b in offsets:
        q = layout.xy(cover, side) + np.array([side*a, b])*.001
        p,n = host.seat(q, 1)
        hw("BrakeSteel", "TankScrews").revolve(p,n,[
            (-.001, .0055), (.0008, .0055), (.0014, .0041), (.001, .0012)
        ], 20)

def root_strip(hw, host, side):
    """Fairings 0520016-3/-4. IPC 57-00-00 Fig 01 items 86 to 89."""
    from skin_mesh import stud
    from skin_rivets import lap
    # The three aft finishing washers are visible in 0399. Complete
    # the forward run with the same pitch on the straight portion.
    for x, y in [(623,212),(623,62),(623,-87),(622.5,-239),(618.7,-388),(616.7,-507)]:
        p, n = host.seat([side*x*.001,y*.001],-1)
        hw("BareAlloy","FilletWashers").revolve(p,n,[
            (-.001,.0108),(.00065,.0108),(.0013,.0088),
            (.00125,.0052),(.00055,.0049),(-.001,.0049)
        ],20,True)
        stud(hw("Baffle","FilletScrews"),p,n,.0052)
    # The smaller rear fixing sits astride the short overlap.
    stud(hw("Heat","FilletEndScrews"),*host.seat([side*.6366,-.479],-1),.0049)
    mesh = hw("PaintLap","FilletSeam")
    for a,b in [((.637,.245),(.637,-.318)),((.637,-.318),(.629,-.362)),
                ((.629,-.362),(.629,-.463)),((.629,-.463),(.634,-.484)),
                ((.634,-.484),(.674,-.533))]:
        lap(mesh,host,-1,(side*a[0],a[1]),(side*b[0],b[1]),.43,.018)


def belly_valves(hw, keel):
    """Early selector, reservoir and strainer. MM 28-20-00, IPC 28-21/22."""
    # The selector is under the cabin lever. Approximate the rectangular
    # collector and firewall strainer stations from the plumbing diagram.
    for name, xy in (("Selector",(0,.510)), ("Reservoir",(-.130,.690)),
                     ("Strainer",(-.150,1.090))):
        p,n = keel.seat(xy,-1)
        hw("BareAlloy",name+"Seat").revolve(p,n,[
            (-.002,.013),(.0009,.013),(.002,.011),(.002,.006),(-.002,.006)
        ],16,True)
        hw("Brass",name+"Valve").revolve(p,n,[
            (0,.0068),(.006,.0068),(.006,.0036),(.002,.0036)
        ],6,True)
        hw("Oxide",name+"Drain").bar(p,p+.003*n,.00365,10)
