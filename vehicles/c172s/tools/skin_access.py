"""Inspection panels and aerials mounted directly on the station-frame plating."""

import numpy as np
from airframe_map import fs, ws
import wing_data as wd
from skin_mesh import Cast, grid
from surfaces import Mesh, circle


def plate(parts, host, uv, radius=.055, side=-1):
    """Seat an inspection lip with three captive screws on the local outer face."""
    a = np.stack(circle(20), 1)
    def ring(r, height):
        return np.array([host.point(uv + r*p, side, height) for p in a])
    outer = ring(radius, .0008)
    edge = ring(radius-.0015, .0008)
    grid(parts("Seam", "InspectionSeam"), [outer, edge], side < 0, wrap=True)
    grid(parts("Enamel", "PanelEdge"), [edge, ring(radius-.003, -.0004)], side < 0, wrap=True)
    for i in (0, 7, 13):
        p,n = host.seat(uv + (radius-.007)*a[i], side)
        parts("BrakeSteel", "InspectionScrews").bar(p-.0008*n, p+.001*n, .0032, 8)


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
    for sign,hand in ((1,"Right"),(-1,"Left")):
        # The off-centre pitot pair replaces two covers on the port side.
        for station in (110,130,150,170,190):
            plate(fixed,wing,[sign*ws(station),-.108],.049)
        for station in (46,65,95):
            if sign > 0 or station != 65:
                plate(fixed,wing,[sign*ws(station),.296],.043)
        path = "ControlSurfaces/Flap"+hand
        body = meshes[path+"/Surface"]
        part = assembly.group(path,assembly.metadata[path+"/Surface"][1])
        # Flap sheets have been transformed into their hinge-local frame.
        mount = assembly.stage.GetPrimAtPath("/C172/"+path)
        x,y,_ = mount.GetAttribute("xformOp:translate").Get()
        for station in (31,57,82,95):
            plate(part,Cast(body,2),[sign*ws(station)-x,-.969-y],.032)


def upper_joints(assembly):
    """Lay out the tank bay and upper skin breaks in plan (POH 1-2, IPC 57-10-03)."""
    from skin_rivets import lap

    host = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    group = assembly.group("Airframe/WingServices", "wing_structure")
    joint = group("LapEdge", "UpperSkinJoints")
    reveal = group("Seam", "TankPanelReveal")
    c, s = circle(32)
    # A rounded oblong. The outer panel surrounds the existing filler neck.
    ring = np.column_stack((c, s))
    ring = np.sign(ring) * np.abs(ring) ** .59
    for side in (-1, 1):
        for x, y in ((.894, -.259), (1.184, -.259), (1.478, -.054)):
            center = np.array([side*x, y])
            radius = np.array([.100,.113] if x>1.3 else [.085,.103])
            rows = []
            for inset, lift in ((0., -.0002), (.0007, .0011), (.0026, .0011), (.0031, -.0002)):
                uv = center + ring * (radius-inset)
                rows.append([host.point(q, 1, lift) for q in uv])
            grid(reveal, rows, wrap=True)
        # The WS 65.125 and 100.5 butt joints are already in SparLaps.
        for root, tip in wd.spars.upper_seams_y:
            mid = (side*wd.BREAK, root)
            lap(joint, host, 1, (side*wd.root.seam_x, root), mid, step=.069)
            lap(joint, host, 1, mid, (side*wd.TIP_STATION, tip), step=.069)

        # Short web behind the tank and the return at its outboard end.
        lap(joint, host, 1, (side*.706, -.571), (side*.706, -.774), step=.032)
        tank = side * (ws(wd.spars.tank_ws) + wd.spars.tank_overlap)
        lap(joint, host, 1, (tank, -.571), (tank, -.518), step=.025)
    # The visible curl of the fin fairing turns forward below the dorsal.
    fin = Cast(assembly.meshes["Airframe/Fin"])
    seam = assembly.group("Airframe/TailServices","cabin_exterior")("Seam","DorsalSeam")
    turn = [(-3.844,.773),(-3.876,.750),(-3.905,.741),(-4.118,.749)]
    for sign in (-1,1):
        for a,b in zip(turn,turn[1:]):
            lap(seam, fin, sign, a, b, step=.012)
