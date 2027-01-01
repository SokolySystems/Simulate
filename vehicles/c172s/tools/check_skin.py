# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Measure the composed S-model exterior independently of the generating profiles."""

import argparse
from pathlib import Path

import numpy as np
from pxr import Usd, UsdGeom
from airframe_map import map_point
import wing_data as wd
import wing_rows
import wing_survey as survey
import check_tail_seats
import check_engine_bay
import check_tab_channel
from stations import STRUT_X, TIE_X, TIE_Y
from check_gear import check_suspension
from check_canopy import front_survey, intersections
from skin_join import boxes
from check_detail import TAILS, check, verify_mesh, verify_solid

BODY = """CabinWhite CabinStripe CabinGlass CabinTrim HeaderBond DoorRebates GearStruts TailCone
TailServices/Seam TailServices/Enamel NoseCowlingWhite NoseCowlingStripe
CowlHardware/ServiceDoor Doors/Oil/OilDoor CowlHardware/DoorSeal CowlHardware/Heat
CowlHardware/HardRubber NoseBowl/WhitePaint NoseBowl/Enamel NoseBowl/Baffle NoseBowl/HardRubber"""
WING = """HighWingTrim WingLights/LandingLightCover WingServices/Seam WingServices/Enamel
WingServices/ScoopLip WingServices/ScoopMouth WingServices/CoveReturn"""
HUB = "Powerplant/PropellerHub/"
X, Y, Z = np.eye(3)


def collect(stage, keys):
    """Count all skin-layer points and the tail's paint, including every rivet."""
    meshes = {}
    count = np.zeros(2, int)
    paint = np.zeros(2, int)
    rivets = np.zeros(2, int)
    for prim in stage.Traverse():
        key = str(prim.GetPath())[6:]
        decal = prim.GetName().startswith("Livery")
        if key not in keys and not decal and key != "Airframe/CabinGlass":
            continue
        points, faces = verify_mesh(prim)
        mesh = UsdGeom.Mesh(prim)
        normals = (
            np.array(mesh.GetNormalsAttr().Get())
            @ np.array(mesh.ComputeLocalToWorldTransform(0))[:3, :3]
        )
        if "/Baggage/" in key:
            # Closed inclined hinge. The cancelling orientation pair can
            # leave a double-precision residue at the common jamb edge.
            # Require identity before testing exact authored edge mates.
            authored = np.asarray(mesh.GetPointsAttr().Get())
            check(np.max(abs(points-authored)) < 1.e-14, "hatch must close at identity")
            points = authored
        xyz = points[faces]
        cross = np.cross(xyz[:, 1] - xyz[:, 0], xyz[:, 2] - xyz[:, 0])
        dots = np.einsum("ij,ikj->ik", cross, normals[faces])
        check((dots > 0).all(), f"{key} folded corners {np.sum(dots <= 0)}")
        meshes[key.removeprefix("Airframe/").removeprefix("ControlSurfaces/")] = xyz
        if key.endswith("/CabinGlass"):
            continue
        lengths = np.linalg.norm(xyz - np.roll(xyz, 1, axis=1), axis=2)
        aspect = lengths.max(1) ** 2 / np.linalg.norm(cross, axis=1)
        # Slender rods and narrow seams are intentional. Catch near-zero
        # altitudes, especially where paint grazes an edge of its host.
        limit = 225
        if prim.GetName() in {"Com1Whip", "Com2Whip", "VorElementLeft", "VorElementRight"}:
            # The longitudinal edge spans several hundred transverse chords.
            limit = 400
        elif prim.GetName().startswith(("LiverySwoosh", "LiveryFinSwoosh")):
            # At the tapered ends one edge converges to the opposite edge.
            limit = 512
        check(aspect.max() <= limit, f"{key} sliver aspect {aspect.max():.2f}")
        cost = np.array([len(points), len(faces)])
        if decal:
            paint += cost
        else:
            check(mesh.GetDoubleSidedAttr().Get(), f"one-sided sheet {key}")
            count += cost
        if "/Rivets/" in key or key.endswith(("/Pressings", "/GuideRivets")) or "/CuffRivets" in key:
            check(len(faces) * 25 == len(points) * 40, f"unexpected fastener topology on {key}")
            check(prim.GetAttribute("sim:omitOcclusion").Get(), f"baked rivets on {key}")
            rivets += cost
    check(count[0] > 0 and paint[0] > 0 and rivets[0] > 0, "incomplete skin")
    check(stage.GetDefaultPrim().GetAttribute("sim:shareLightProbes").Get(), "shared lighting")
    total = count + paint
    print(
        f"vertices/triangles: skin {count}, paint {paint}, total {total}, "
        f"{rivets[0] // 25} rolled heads {rivets}"
    )
    triangles = sum(
        len(UsdGeom.Mesh(p).GetFaceVertexIndicesAttr().Get()) // 3
        for p in stage.Traverse() if p.IsA(UsdGeom.Mesh)
    )
    print(f"whole aircraft {triangles} triangles")
    # The native analog instrument pack tessellates its round faces at
    # load time. Reserve their observed cost here. The Rust bake checks
    # the actual count on both assembled aircraft.
    reserve = 17_000 if Path(stage.GetRootLayer().identifier).name=="n172sp.usda" else 500
    check(triangles+reserve <= 1_500_000, "over whole-aircraft triangle budget including dials")
    # Stitch the three movable leaves into the same geometric tests as the
    # fixed shell. Keep the leaf keys for the hardware contact probes.
    for name in ("CabinGlass", "CabinStripe", "DoorRebates"):
        meshes[name] = np.vstack([v for k, v in meshes.items() if k.split("/")[-1] == name])
    return meshes


def socket_rims(parts, groups):
    """Require one simple boundary per specified socket and no other free edges."""
    points, ids = np.unique(parts.reshape(-1, 3), axis=0, return_inverse=True)
    ids = ids.reshape(-1, 3)
    edges = np.stack([ids, np.roll(ids, -1, axis=1)], -1).reshape(-1, 2)
    exposed = set(map(tuple, edges)) - set(map(tuple, edges[:, ::-1]))
    links = dict(exposed)
    check(len(links) == len(exposed), "branching socket edge")
    remaining = [tool for group in groups for tool in boxes(group)]
    loops = []
    while links:
        first = min(links)
        ring = [first]
        while True:
            check(ring[-1] in links, "broken socket loop")
            following = links.pop(ring[-1])
            if following == first:
                break
            ring.append(following)
        rim = points[ring]
        for i, tool in enumerate(remaining):
            lo, hi = tool.min((0, 1)), tool.max((0, 1))
            if (rim >= lo-.002).all() and (rim <= hi+.002).all():
                # Only two transverse dimensions need reach both walls.
                span = (rim.min(0) <= lo+.002) & (rim.max(0) >= hi-.002)
                check(span.sum() >= 2, "undersized socket")
                remaining.pop(i)
                break
        else:
            raise ValueError(f"unexpected boundary at {rim.mean(0)}")
        loops.append(rim)
    check(not remaining, "fitting passage missing")
    return loops


def closed(meshes, names, groups=()):
    """Verify exact opposite mates. Close only the measured sockets for the test."""
    parts = np.vstack([meshes[name] for name in names.split()])
    if groups:
        # These fans exist only in the checker. A physical through hole must
        # have one rim here, and the same exact edges with opposite winding.
        fans = []
        for rim in socket_rims(parts, groups):
            mid = np.broadcast_to(rim.mean(0), rim.shape)
            fans.append(np.stack((rim, mid, np.roll(rim, -1, axis=0)), axis=1))
        parts = np.vstack([parts, *fans])
        print(names.split()[0], len(fans), "fitting openings")
    verify_solid(parts.reshape(-1, 3), np.arange(parts.size // 3).reshape(-1, 3), names)


def mirrored_points(left, right):
    """Check paired vertices to two microns despite rounding of rotated USD frames."""
    a = np.unique(left * [-1, 1, 1], axis=0)
    b = np.unique(right, axis=0)
    if a.shape != b.shape:
        return False
    # A floating point round-trip can exchange almost equal X coordinates.
    # Sort by a non-axis-aligned key and recheck any exchanges locally.
    key = np.array([1., .86173, .63149])
    a = a[np.argsort(a @ key)]
    b = b[np.argsort(b @ key)]
    off = np.max(abs(a-b),axis=1) > .000002
    if not off.any():
        return True
    remaining = b[off]
    for point in a[off]:
        dist = np.max(abs(remaining-point), axis=1)
        j = dist.argmin()
        if dist[j] > .000002:
            return False
        remaining = np.delete(remaining, j, axis=0)
    return True


def topology(meshes):
    closed(meshes, BODY + " Fin Stabilizer", ("cab", "fixed", "fin"))
    closed(meshes, WING + " WingServices/RootNose", ("wing",))
    for name in ("GuideBlade","GuideCheek","GuideFlange"):
        closed(meshes,"WingServices/"+name)
    closed(meshes, HUB + "Spinner " + HUB + "SocketReturn " + HUB + "SpinnerSeal")
    closed(meshes, HUB + "PropellerBlades " + HUB + "PropellerSafetyTips")
    for key in meshes:
        if key.endswith("/Surface") or key in (
            "Elevator/BalanceHorn",
            "LiftStrutLeft",
            "LiftStrutRight",
            "MainGearLegLeft",
            "MainGearLegRight",
            "CowlHardware/ExhaustSteel",
        ):
            group = key.split("/")[0]
            shell = key+" "+group+"/WellLids" if group.startswith("Flap") else key
            if key == "CowlHardware/ExhaustSteel":
                shell += "".join(" CowlHardware/"+m for m in
                                 ("BlueOxide", "StrawOxide", "RolledSteel", "Carbon"))
            closed(meshes, shell, (group,) if key in ("Rudder/Surface", "Elevator/Surface") else ())
    for name in ("Aileron", "Flap", "LiftStrut", "MainGearLeg", "NavLight", "Strobe"):
        suffix = "/Surface" if name in ("Aileron", "Flap") else ""
        left, right = [meshes[name + hand + suffix].reshape(-1, 3) for hand in ("Left", "Right")]
        check(mirrored_points(left, right), f"{name} asymmetry")
    print("welded cabin, cowl, wings, tail, legs, struts, blades and spinner verified at socket rims")


def dimensions(stage, meshes):
    wing = meshes["HighWingTrim"].reshape(-1, 3)
    lens = meshes["Rudder/TailLight"]
    points = np.vstack(list(meshes.values())).reshape(-1, 3)
    axles = [
        stage.GetPrimAtPath("/C172/LandingGear/" + name).GetAttribute("xformOp:translate").Get()
        for name in ("NoseWheel", "WheelLeft", "WheelRight")
    ]

    def dim(label, measured, inches, tolerance=0.00001):
        error = measured - inches * 0.0254
        print(f"{label} {measured:.6f} m, residual {1000 * error:+.4f} mm")
        check(abs(error) < tolerance, f"wrong {label}")

    dim("span", np.ptp(points[:, 0]), 433)
    angle = np.arctan2(.0855, 1.651)  # loaded contacts, 75/55 mm compression
    ground = points[:, 1]*np.cos(angle)-points[:, 2]*np.sin(angle)
    print(f"WL length {np.ptp(points[:,1]):.6f} m, parked ground projection {np.ptp(ground):.6f} m")
    check(abs(np.ptp(ground)-326*.0254) < .055, "ground length outside drawing spread")
    from stations import FREE_HALF, GROUND_Z, MAIN_RADIUS, NOSE_RADIUS, TRACK_HALF
    spread = TRACK_HALF - FREE_HALF
    dim("parked track", axles[2][0] - axles[1][0] + 2 * spread, 100.5)
    for axle, radius, bottom in zip(axles, (NOSE_RADIUS, MAIN_RADIUS, MAIN_RADIUS), GROUND_Z):
        check(abs(axle[2] - radius - bottom) < 1e-6, "free axle height")
    dim("tailplane", np.ptp(meshes["Stabilizer"][:, :, 0]), 136)
    # The formed fairing overlaps the inboard sheet as far as WS 23.625.
    # Beyond that rib the complete surveyed leading edge must be present.
    panel = wing[abs(wing[:,0]) >= wd.INCH*23.625]
    # Measure projected chord including incidence and the finite folded hem.
    for x, name, chord in [
        (.6, "inner", panel[:, 1].max() - meshes["FlapRight/Surface"][:, :, 1].min()),
        (wd.TIP_STATION, "tip", np.ptp(wing[abs(wing[:, 0] - wd.TIP_STATION)<1e-5, 1])),
    ]:
        dim(name + " projected chord", chord, np.ptp(survey.surface(x,[0,1,-1])[:,1])/wd.INCH)
    dim("wheelbase", axles[0][1] - 0.5 * (axles[1][1] + axles[2][1]), 65)
    # Diameter along the solid blades, independent of their clocking.
    hub = stage.GetPrimAtPath("/C172/Powerplant/PropellerHub")
    disc = stage.GetPrimAtPath("/C172/Powerplant/PropellerDiscMount")
    poses = UsdGeom.XformCache()
    a,b = [np.array(poses.GetLocalToWorldTransform(h)) for h in (hub,disc)]
    yaw = np.deg2rad(1.18)
    across = np.array([np.cos(yaw), -np.sin(yaw)*np.cos(np.deg2rad(1.31)),
                       np.sin(yaw)*np.sin(np.deg2rad(1.31))])
    clock = np.degrees(np.arccos(np.clip(a[0,:3]@across,-1,1)))
    photo = stage.GetDefaultPrim().GetAttribute("sim:tail").Get()=="N642SP"
    check(abs(clock-(32.66 if photo else 0))<.0001 and a[0,2]>=0,"propeller rest orientation")
    check(np.max(np.abs(a[:3]-b[:3]))<1.e-8,"propeller disc clocking")
    check(np.linalg.norm(np.cross((a-b)[3,:3],a[1,:3]))<1.e-8,"propeller disc eccentric")
    dim("propeller", np.ptp(meshes[HUB + "PropellerSafetyTips"] @ a[0,:3]), 76)
    check(abs(panel[:, 1].max() - survey.surface(.6, 0.)[1]) < 1e-6, "wing datum")
    # 0448 / 0452 triangulate the flexible upper discharge wick aft
    # of the glass in level body coordinates. The POH parked projection
    # still ends at the lens. No rigid part may project past it.
    flexible = {"Rudder/StaticWick", "Rudder/StaticWickTip"}
    aft = min(v[:, :, 1].min() for k,v in meshes.items() if k not in flexible)
    lamp = lens[:, :, 1].min()
    check(abs(lamp - aft) < 1e-6, "rigid projection aft of tail lamp")
    overhang = lamp - meshes["Rudder/StaticWickTip"][:, :, 1].min()
    check(.020 < overhang < .023, "wrong upper wick length")
    end = np.min(lens[:, :, 1]*np.cos(angle)-lens[:, :, 2]*np.sin(angle))
    check(abs(end - ground.min()) < 1e-6, "parked projection aft of tail lamp")
    check(meshes["Rudder/Surface"][:, :, 1].min() - lens[:, :, 1].min() > 0.020,
          "tail lamp buried in rudder cap")


def envelope(triangles, side, front):
    """Section at each span station, including edges passing through that station."""
    edges = np.vstack([triangles[:, [i, i - 1]] for i in range(3)])
    # World-space X recovered from the inclined hinge and float32 child
    # coordinates can split a single span station into many partial cuts.
    edges[:, :, 0] = np.round(edges[:, :, 0], 6)
    lo, hi = edges[:, :, 0].min(1), edges[:, :, 0].max(1)
    x = np.unique(edges[:, :, 0])
    x = x[x * side > 0][::side]
    y = []
    for pos in x:
        a, b = edges[(lo <= pos) & (hi >= pos) & (hi > lo)].transpose(1, 0, 2)
        fraction = (pos - a[:, 0]) / (b[:, 0] - a[:, 0])
        section = a[:, 1] + fraction * (b[:, 1] - a[:, 1])
        y.append((max if front else min)(section))
    return np.column_stack((x * side, y))


def flap_mouth(m, side, hand):
    """Check the rolled lower lip and both short openings on the moving skin."""
    fixed = m["HighWingTrim"].reshape(-1,3)
    skin = m["Flap"+hand+"/Surface"].reshape(-1,3)
    blade = m["WingServices/GuideBlade"].reshape(-1,3)
    for x in wd.HINGES["Flap"]:
        def local(p):
            return p[abs(p[:,0]-side*x)<.015]
        edge = local(fixed)
        low = edge[edge[:,2]<survey.pin(x,True)[2]-.020]
        lip = low[low[:,1].argmin()]
        check(abs(lip[1]-wd.ADVANCE-(-.6486+.014*min(.16,x-.9906)))<.002, hand+" rolled lower edge")
        if x==wd.HINGES["Flap"][0]:
            check(abs(lip[2]-.7014)<.001, hand+" WS 39 lip height")
        q = local(skin)
        slot = q[(abs(q[:,1]-wd.ADVANCE+.6885)<.001) & (abs(q[:,2]-lip[2])<.006)]
        check(len(slot)>0 and .017<np.ptp(slot[:,0])<.021, hand+" track opening")
        guide = local(blade)
        check(.034<lip[1]-guide[:,1].min()<.045, hand+" exposed track length")
        check(guide[:,1].max()>lip[1], hand+" track must run under lip")


def planform(m):
    """Integrate the gross planform across the cabin and control gaps, excluding hardware."""
    wing = np.vstack((m["HighWingTrim"], m["WingLights/LandingLightCover"]))
    # Each projected point has two faces, including the folds inside the cove.
    for name,control in (("Flap",wd.flap),("Aileron",wd.aileron)):
        t = np.vstack([m[name+hand+"/Surface"] for hand in ("Left","Right")])
        area = np.abs(np.cross(t[:,1]-t[:,0],t[:,2]-t[:,0])[:,2]).sum()/4
        print(f"{name} projected pair {area:.5f} m²")
        check(abs(area-control.pair_area_m2)<.0001, name+" moving planform")
    outlines = []
    for side, hand in ((-1, "Left"), (1, "Right")):
        flap_mouth(m, side, hand)
        front = envelope(wing, side, True)
        aft = envelope(wing, side, False)
        trailing = np.vstack(
            (
                envelope(m["Flap" + hand + "/Surface"], side, False),
                envelope(m["Aileron" + hand + "/Surface"], side, False),
                # Start at the full end rib, beyond the short diagonal closure.
                aft[aft[:, 0] >= wd.OUTER+wd.tip.panel_gap-1e-6],
            )
        )
        outlines.append((front, trailing))
    x = np.unique(np.concatenate([[0]] + [curve[:, 0] for pair in outlines for curve in pair]))
    left, right = [np.stack([np.interp(x, *curve.T) for curve in pair]) for pair in outlines]
    check(np.max(abs(left - right)) < 2e-5, "asymmetric wing outline")
    # Gross planform bridges the D-shaped intake, just as it bridges
    # the control gap. Check the physical recess before interpolating.
    # The scoop replaces one nose section. Its triangular shoulders
    # start at the adjacent intact stations, including any extra cuts
    # sampled there by access-panel vertices on the opposite face.
    knots = np.round(dict(wd.panels())["Flap"], 6)
    centre = np.argmin(abs(knots-wd.root.scoop_x))
    intake = (x > knots[centre-1]) & (x < knots[centre+1])
    recess = survey.surface(.6, 0.)[1] - right[0, intake]
    check(.0002 < recess.max() < .001 and recess.min() > -1.e-6, "intake profile")
    right[0, intake] = survey.surface(.6, 0.)[1]
    chord = right[0] - right[1]
    area = 2 * np.trapezoid(chord, x)
    a, b = chord[:-1], chord[1:]
    mac = 2 * np.sum(np.diff(x) * (a * a + a * b + b * b) / 3) / area
    print(
        f"gross wing {area:.5f} m² ({area / 0.3048**2 - 174:+.3f} ft² vs XML), "
        f"geometric MAC {mac:.5f} m ({mac / 0.0254 - 58.80:+.3f} in vs POH)"
    )
    check(np.all(np.diff(chord) < 1e-5), "wing widens outboard")
    # Moment of the edge's retreat over the same strips gives the nose of the mean chord.
    retreat = survey.surface(.6, 0.)[1] - right[0]
    p, q = retreat[:-1], retreat[1:]
    setback = 2 * np.sum(np.diff(x) * (2*a*p + 2*b*q + a*q + b*p) / 6) / area / wd.INCH
    print(f"mean chord begins {setback:.4f} in behind the inner edge")
    check(abs(setback - survey.spec.mean_chord_setback_in) < .005, "mean chord off LEMAC")


def wd_light_seat():
    """Probe the white backing above the lens centre in the terminal section."""
    return np.asarray(wd.survey.lamp)


def contacts(m, survey):
    """A retained mount must straddle the supporting sheet at its design station."""

    def footprint(point, normal, base, mount):
        shell = intersections(point, normal, m[base])
        fittings = intersections(point, normal, m[mount])
        check(
            len(shell) and len(fittings) and fittings.min() < shell.max() < fittings.max(),
            f"{mount} off {base} at {point}: {shell} vs {fittings}",
        )

    for s, hand in ((-1, "Left"), (1, "Right")):
        if survey:
            prefix = "P" if s < 0 else "S"
            latch = survey[prefix + ".pan.0"]
            screw = survey["P.cowl.6" if s < 0 else "S.cowl.4"]
            step = survey[prefix + ".step.0"]
        else:
            latch, screw, step = (-.31, .201), (1.453, .046), (.765, -.427)
        footprint([0, *latch], s * X, "CabinStripe", f"Doors/{hand}/DoorSeal")
        # Early filler neck at WS 36.07 (0445, 0454). Check cap and flange separately.
        footprint([s * .9162, .023, 0], Z, "HighWingTrim", "WingServices/FuelCap")
        for dx in (-.044, .044):
            footprint([s * .9162 + dx, .023, 0], Z, "HighWingTrim", "WingServices/CapBezel")
        for dx, dy in ((0, 0), (-.015, -.027), (-.015, .027), (.015, -.027), (.015, .027)):
            footprint([s*.543+dx, -.4472+dy, 0], Z, "WingServices/RootNose", "AntennaHardware/DoorSeal")
        # Each fitting passes through an aperture. Probe the bearing land
        # beyond both lips and keep checking the actual fit to the sheet.
        for lip in (-1, 1):
            footprint([s*2.535, .231+lip*.046, 1], -Z, "HighWingTrim", "LiftStrut"+hand)
            footprint([0, .422+lip*.039, -.455], s*X, "GearStruts", "LiftStrut"+hand)
            footprint([0, -.467+lip*.069, -.515-.014*lip], s*X, "GearStruts", "MainGearLeg"+hand)
        footprint([0, *screw], s * X, "NoseCowlingWhite", "CowlHardware/Fasteners")
        y,z = wd_light_seat()
        footprint([s * 5.1, y, z+.022], s * X, "HighWingTrim", "WingLights/WhitePaint")
        footprint([s * TIE_X, TIE_Y+.014, 1], -Z, "LiftStrut" + hand, "WingServices/Forging")
        footprint([0.3 * s, *step], s * X, "CabinWhite", "ExteriorHardware/WhitePaint")
    for x, y in ((.15, -.186), (.05, -.0728)):
        footprint([x, y, 0], Z, "CabinTrim", "AntennaHardware/DoorSeal")
    x, y = wing_rows.spec.pitot_xy
    footprint([x + .010, y - .015, 1], -Z, "HighWingTrim", "WingHardware/DoorSeal")
    footprint([0, -5.113, 0], Z, "Fin", "BeaconFoot")
    # The drive passes through a clear aperture, measured in check_engine_bay.
    footprint([0.036, 2.40, 0.055], -Y, HUB + "SpinnerSeal", HUB + "DriveFlange")
    print(
        "doors, steps, fuel caps, tip mounts, tie-downs, pitot, struts, legs, screws, beacon and spinner seated"
    )


def lining(stage, m):
    """The installed header and post trim must stay behind the visible envelope."""
    outer = [
        m[name]
        for name in (
            "CabinWhite",
            "CabinTrim",
            "HeaderBond",
            "CabinGlass",
            "CabinStripe",
            "DoorRebates",
            "HighWingTrim",
            "NoseCowlingWhite",
        )
    ]
    for finish in ("WhitePaint", "DoorSeal"):
        p, f = verify_mesh(stage.GetPrimAtPath("/C172/Airframe/WindowSurrounds/" + finish))
        outer.append(p[f])
        outer.extend(m[f"Doors/{hand}/WindowSurrounds/{finish}"] for hand in ("Left", "Right"))
    for name in ("WingServices/RootNose", "WindowSurrounds/Enamel", "WindowSurrounds/RootSeal"):
        p, f = verify_mesh(stage.GetPrimAtPath("/C172/Airframe/" + name))
        outer.append(p[f])
    outer = np.vstack(outer)
    outer = outer[(outer[:, :, 1].max(1) > 0) & (outer[:, :, 1].min(1) < 0.65)]
    low, high = outer.min(1), outer.max(1)
    tested = 0
    # The split lining puts the brow and posts on their own meshes.
    # DoorTrim then denotes only the foot panel and aft jamb.
    screen = "WindowReveals/Windscreen/"
    if stage.GetPrimAtPath("/C172/Cabin/" + screen + "HeaderReturn"):
        names = [screen + n for n in ("HeaderReturn", "HeaderFelt", "HeaderStrip",
                                       "PostCover", "PostFlange", "PostSeal", "PostCrown")]
    else:
        names = ["Lining/DoorTrim", screen + "DoorTrim"]
    for name in names:
        previous = tested
        roots = ("", "/Airframe/Doors/Left", "/Airframe/Doors/Right")
        trim = [stage.GetPrimAtPath(f"/C172{root}/Cabin/{name}") for root in roots]
        parts = [verify_mesh(prim)[0] for prim in trim if prim]
        check(parts, f"missing {name} door trim")
        pts = np.vstack(parts)
        for point in np.unique(pts, axis=0):
            if not (0 < point[1] < 0.4 and point[2] > 0.15):
                continue
            axis = 2 if point[2] > 0.55 else 0
            uv = [(axis + 1) % 3, (axis + 2) % 3]
            mask = ((low[:, uv] <= point[uv]) & (high[:, uv] >= point[uv])).all(1)
            hit = intersections(point, np.eye(3)[axis] * np.sign(point[axis]), outer[mask])
            check(len(hit) and hit.max() >= -0.0001, f"{name} exposed at {point}")
            tested = tested + 1
        check(tested > previous, f"missing trim samples on {name}")
    print(f"{tested} front header and door post samples inside")


def gaps(m):
    def slot(origin, out, name, sheets):
        recess = intersections(origin, out, m[name])
        check(len(recess), f"unbacked joint at {origin}")
        for surface in sheets.split():
            t = intersections(origin, out, m[surface])
            check(not np.any((t > 0) & (t < 1)), f"{surface} bridges joint at {origin}")

    for s in (-1, 1):
        slot([0.3 * s, -0.57884, -0.145], s * X, "DoorRebates", "CabinWhite CabinStripe")
        slot(
            [0.3 * s, 1.49, .022 if s < 0 else .020], s * X, "CowlHardware/DoorSeal", "NoseCowlingWhite NoseCowlingStripe"
        )
        for row, uv, radius in wing_rows.circles(s):
            if row.side != "L":
                point = map_point("wing", [uv[0]+radius-.001, uv[1], .68])
                slot(point, -Z, "WingServices/Seam", "HighWingTrim WingServices/Enamel")
    import skin_baggage
    cut, leaf, _ = skin_baggage.jambs(skin_baggage.flank)
    joint = .5*(cut+leaf)
    for _, y, z in .5*(joint+np.roll(joint,1,axis=0)):
        slot([-0.3, y, z], -X, "DoorRebates", "CabinWhite CabinStripe")
    # 0459 moved the outer arc. Sample the recessed gap and verify both banks.
    slot([.4413, 1.2178, .27], Z, "CowlHardware/DoorSeal", "NoseCowlingWhite Doors/Oil/OilDoor")
    for x, bank in ((.439, "Doors/Oil/OilDoor"), (.444, "NoseCowlingWhite")):
        hit = intersections([x, 1.2178, .27], Z, m[bank])
        check(np.any((hit > 0) & (hit < .1)), f"missing oil opening bank on {bank}")
    print("recessed door, cowl, oil and inspection joints clear")


def clear(fixed, moving, description):
    """Reject intersecting triangles by separating axes on overlapping bounding boxes."""
    a, b = moving.min(1), moving.max(1)
    c, d = fixed.min(1), fixed.max(1)
    candidates = ((c <= b.max(0)) & (d >= a.min(0))).all(1)
    if not candidates.any():
        return
    c, d, fixed = c[candidates], d[candidates], fixed[candidates]
    hits = ((a <= d.max(0)) & (b >= c.min(0))).all(1)
    a, b, moving = a[hits], b[hits], moving[hits]
    for start in range(0, len(c), 64):
        end = start + 64
        i, j = np.nonzero(((a[:, None] <= d[start:end]) & (b[:, None] >= c[start:end])).all(2))
        if not len(i):
            continue
        p, q = moving[i], fixed[j + start]
        e, f = (np.roll(t, 1, axis=1) - t for t in (p, q))
        axes = [np.cross(t[:, 0], t[:, 1]) for t in (e, f)]
        axes.extend(np.cross(u, v) for u in e.transpose(1, 0, 2) for v in f.transpose(1, 0, 2))
        axes = np.stack(axes, 1)
        u, v = (np.einsum("nij,nkj->nik", axes, t) for t in (p, q))
        gap = np.maximum(u.min(2) - v.max(2), v.min(2) - u.max(2))
        collisions = (gap <= 1e-13).all(1)
        if collisions.any():
            raise ValueError(f"{description} contact near {p[collisions][0].mean(0)}")


def check_post(m, pivot, axis):
    """Probe the full swept joint between bearing and balance, including the slots."""
    fixed = np.vstack([m[name] for name in (
        "Fin", "TailCone", "Stabilizer", "TailServices/HingeHem",
        "TailServices/BearingApron", "TailServices/ApronHem")])
    moving = np.vstack([m["Rudder/"+name] for name in (
        "Surface", "SlotBack", "BayReturn", "BearingArm", "ArmBolts",
        "GroundTrimTab", "TabLap", "TabFasteners", "FootStrip")])
    # Work in a sheared orthographic projection. The test is independent
    # of the section generator and samples the *area* either side of the
    # photographed lip. Ignore paint, rivets and the sky above the horn.
    def coverage(faces):
        mask = np.zeros((1280, 161), bool)
        y,z = np.moveaxis(faces[:,:,1:]*1000,2,0)
        p = np.stack((y+4790+.489*(z-510)+80, z-406.5), axis=2)
        hi = np.minimum(np.floor(p.max(1)).astype(int), [160,1279])
        lo = np.maximum(np.ceil(p.min(1)).astype(int), 0)
        for j in np.flatnonzero((hi >= lo).all(1)):
            a,b,c = p[j]
            u,v = b-a,c-a
            det = u[0]*v[1]-u[1]*v[0]
            if abs(det) < 1.e-10:
                continue
            x0,y0 = lo[j]
            x1,y1 = hi[j]+1
            x = np.arange(x0,x1)-a[0]
            y = np.arange(y0,y1)[:,None]-a[1]
            first = (v[1]*x-v[0]*y)/det
            second = (u[0]*y-u[1]*x)/det
            mask[y0:y1,x0:x1] |= (first >= 0) & (second >= 0) & (first+second <= 1)
        return mask

    # The mass balance sweeps sideways past the VOR boots. Include
    # caps and exposed fasteners in this separate upper-joint test.
    upper = np.vstack([f for k,f in m.items() if k.startswith(("Fin","Vor","TailServices/",
                       "AntennaHardware/","Rivets/Tail","Beacon"))])
    horn = np.vstack([f for k,f in m.items() if k.startswith("Rudder/")])
    upper = upper[(upper[:,:,2].max(1)>1.62) & (upper[:,:,1].min(1)<-5.05)]
    horn = horn[(horn[:,:,2].max(1)>1.62) & (horn[:,:,1].min(1)<-5.05)]
    check(len(upper)>0 and len(horn)>0,"missing rudder balance")
    v = horn-pivot
    for angle in np.linspace(-17-44/60,17+44/60,41):
        co,si = np.cos(np.radians(angle)),np.sin(np.radians(angle))
        moved = pivot+co*v+si*np.cross(axis,v)+(1-co)*(v@axis)[:,:,None]*axis
        clear(upper, moved, f"rudder balance {angle:.2f} deg")
    print("Rudder balance and VOR hardware clear, 41 positions")

    base = coverage(fixed)
    v = moving-pivot
    for angle in np.linspace(-17-44/60,17+44/60,7):
        co,si = np.cos(np.radians(angle)),np.sin(np.radians(angle))
        moved = pivot+co*v+si*np.cross(axis,v)+(1-co)*(v@axis)[:,:,None]*axis
        clear(fixed, moved, f"rudder returns {angle:.2f} deg")
        misses = np.count_nonzero(~(base | coverage(moved)))
        check(not misses, f"{misses} clear rays along rudder post at {angle:.2f} deg")
    print("Rudder returns clear, 7 x 206080 broadside rays covered")


def flap_slide(stage,path):
    """Read every carriage stack in application order and return world travel per degree."""
    parent = stage.GetPrimAtPath(path)
    frame = np.asarray(UsdGeom.Xformable(parent).ComputeLocalToWorldTransform(0))[:3,:3]
    slide = None
    for child in parent.GetChildren():
        if not child.IsA(UsdGeom.Mesh) or not child.GetAttribute("sim:partRole").Get():
            continue
        check(child.GetAttribute("sim:partRole").Get()=="cabin_exterior",path+" flap role")
        for i in (0,1):
            def read(key):
                return child.GetAttribute(f"sim:control{i}:"+key).Get()
            channel = "flap_left_angle" if path.endswith("/FlapLeft") else "flap_right_angle"
            check(read("channel")==channel and read("rest")==0,path+" neutral flap")
            check(read("slides")==(i==0),path+" slide before rotation")
            axis = np.asarray(read("axis"))
            delta = axis/np.linalg.norm(axis)*read("perUnit")
            if i==0:
                slide = delta @ frame
                check(np.linalg.norm(30*slide-wd.flap.travel_m)<1e-7,path+" carriage stroke")
            else:
                check(np.linalg.norm(read("origin"))<1e-7,path+" local pivot")
                check(np.linalg.norm(delta-[np.pi/180,0,0])<1e-8,path+" local rotation")
    check(slide is not None,path+" unbound flap")
    return slide


def motion(stage, m):
    nose = np.vstack([m[n] for n in m if n.startswith("NoseBowl/")])
    blades = np.vstack([m[HUB + n] for n in ("PropellerBlades", "PropellerSafetyTips")])
    # The visual shaft is local +Y. Axial clearance is invariant under spin.
    hub = stage.GetPrimAtPath("/C172/Powerplant/PropellerHub")
    axis = np.asarray(UsdGeom.XformCache().GetLocalToWorldTransform(hub))[1,:3]
    separation = (blades @ axis).min() - (nose @ axis).max()
    check(separation > 0, "propeller sweep overlaps nose bowl")
    print(f"blade to bowl axial clearance at least {1000 * separation:.2f} mm")
    # Elevator rotation preserves X. Require every elevator face to lie entirely
    # outside the rudder sweep, including the faces bridging the trim recess.
    elevator = m["Elevator/Surface"][:, :, 0]
    check((np.ptp(np.sign(elevator), axis=1) == 0).all(), "elevator spans rudder slot")
    # Radius about the pin is invariant. On either half, |x| minus a
    # multiple of the radius is concave, so its minimum is at a vertex.
    pin = stage.GetPrimAtPath("/C172/ControlSurfaces/Elevator")
    center = np.array(pin.GetAttribute("xformOp:translate").Get())
    radius = np.linalg.norm(m["Elevator/Surface"][:, :, 1:] - center[1:], axis=2)
    inner = np.min(np.abs(elevator) - 0.21 * radius)
    for hand in ("Left", "Right"):
        flap = m["Flap" + hand + "/Surface"]
        aileron = m["Aileron" + hand + "/Surface"]
        check(np.max(abs(flap[:, :, 0])) < np.min(abs(aileron[:, :, 0])), "flap/aileron slot")

    fixed_wing = np.vstack([m["HighWingTrim"],m["WingServices/CoveReturn"]])
    for part in ("GuideBlade GuideCheek GuideFlange TrackBed Runner Guide GuideStop TrackRails TrackWeb TrackAnchor "
                 "BearingFork BearingShoe BearingStem Pushrod").split():
        clear(fixed_wing, m["WingServices/"+part], part+" to fixed wing")
    for key, fixed, limits in (
        ("FlapLeft", "HighWingTrim WingServices/CoveReturn CabinTrim CabinWhite CabinGlass", (0, 30)),
        ("FlapRight", "HighWingTrim WingServices/CoveReturn CabinTrim CabinWhite CabinGlass", (0, 30)),
        ("AileronLeft", "HighWingTrim", (-20, 15)),
        ("AileronRight", "HighWingTrim", (-20, 15)),
        ("Elevator", "Stabilizer TailCone Fin", (-28, 23)),
        ("Elevator/TrimTab", "Elevator/Surface", (-22, 19)),
        ("Rudder", "Fin TailCone Stabilizer", (-17-44/60, 17+44/60)),
    ):
        path = "/C172/ControlSurfaces/" + key
        axis = np.array(UsdGeom.Xformable(stage.GetPrimAtPath(path)).ComputeLocalToWorldTransform(0))[0,:3]
        pivot = np.array(
            stage.GetPrimAtPath(path.split("/TrimTab")[0]).GetAttribute("xformOp:translate").Get()
        )
        if key == "Rudder":
            axis = np.array(stage.GetPrimAtPath(path).GetAttribute("sim:hingeAxis").Get())
        if key.endswith("/TrimTab"):
            prim = stage.GetPrimAtPath(path + "/Surface")
            pivot = pivot + np.array(prim.GetAttribute("sim:control0:origin").Get())
            axis = np.array(prim.GetAttribute("sim:control0:axis").Get())
        axis = axis / np.linalg.norm(axis)
        if key == "Rudder":
            check_post(m, pivot, axis)
        moving = m[key + "/Surface"]
        if key.startswith(("Flap", "Aileron")):
            anchor, direction = survey.mount(key)
            check(np.linalg.norm(anchor-pivot)<1e-6, key+" pivot")
            check(np.linalg.norm(direction-axis)<1e-6, key+" axis")
            moving = np.vstack([m[n] for n in m if n.startswith(key+"/") and
                                n.split("/")[-1] in ("Surface","WellLids","Hinges","FlapHangers","FlapRollers","BalanceWeight",
                                                     "FlapRod","Pressings")])
            hardware = ("FlapLip FlapJambSeal GuideBlade GuideCheek GuideFlange TrackRails TrackWeb TrackAnchor TrackBed Runner Guide GuideStop"
                        if key.startswith("Flap") else "BearingFork BearingShoe BearingStem Pushrod")
            fixed += "".join(" WingServices/"+name for name in hardware.split())
        if key == "Elevator":
            moving = np.vstack((moving, m[key + "/BalanceHorn"]))
        slide = flap_slide(stage,path) if key.startswith("Flap") else None
        other = np.vstack([m[name] for name in fixed.split()])
        for angle in sorted({0, *np.linspace(*limits, 9)}):
            sine, cosine = np.sin(np.deg2rad(angle)), np.cos(np.deg2rad(angle))
            v = moving - pivot
            moved = (
                pivot
                + cosine * v
                + sine * np.cross(axis, v)
                + (1 - cosine) * (v @ axis)[:, :, None] * axis
            )
            if slide is not None:
                moved += slide*angle
            clear(other, moved, f"{key} {angle} deg")
            if key == "Rudder":
                # Project each face onto the radial direction at its centroid.
                # This lower bound on distance to the elevator axis is affine
                # across the face, including high points near the hinge.
                yz = moved[:, :, 1:] - center[1:]
                ray = yz.mean(axis=1)
                ray /= np.maximum(1e-12, np.linalg.norm(ray, axis=1, keepdims=True))
                room = inner + 0.21 * np.sum(yz * ray[:, None, :], axis=2)
                check(np.all(abs(moved[:, :, 0]) < room), f"rudder in elevator at {angle} deg")
        print(f"{key} clear at sampled angles {limits}")


def lettering(m, tail):
    """Require both sides of every specified stripe as well as the separate rudder paint."""
    import json

    spec = json.loads(tail.read_text())
    for tag, side in (("Starboard", 1), ("Port", -1)):
        for item in spec["stripes"]:
            name = "Livery" + item["name"] + tag
            check(name in m, f"missing {name}")
            if item["name"].startswith("Fin") and item.get("rudder", True):
                check("Rudder/" + name in m, f"missing movable {name}")
        marks = m["LiveryRegistration" + tag]
        check(np.min(marks[:, :, 0] * side) > 0.04, f"registration through fuselage {tag}")
        reg = spec["registration"]
        slope = reg.get(tag.lower()+"_baseline_slope", reg.get("baseline_slope", 0.0))
        # Remove the baseline rise and account for the aft shear in the mark transform.
        height = (marks[:, :, 2] + (.105 - slope) * marks[:, :, 1]) / (1 + slope * reg["slant"])
        check(abs(np.ptp(height) - 0.3048) < 0.001, f"registration height {tag}")
        for word in ("Skyhawk", "SP"):
            check(("Livery" + word + tag in m) == (spec["tail"] == "N642SP"), f"fin title {word} {tag}")


def main(package):
    usd = package / "usd"
    skin = Usd.Stage.Open(str(usd / "c172s_skin.usdc"))
    keys = {str(p.GetPath())[6:] for p in skin.TraverseAll() if p.IsA(UsdGeom.Mesh)}
    for tail in TAILS:
        print(tail)
        stage = Usd.Stage.Open(str(usd / (tail + ".usda")))
        check(all(stage.GetPrimAtPath("/C172/" + key).IsActive() for key in keys), "masked skin mesh")
        meshes = collect(stage, keys)
        lettering(meshes, usd / (tail + "_livery.json"))
        topology(meshes)
        check_tail_seats.verify(stage)
        dimensions(stage, meshes)
        check_suspension(stage, package)
        planform(meshes)
        contacts(meshes, front_survey(stage))
        check_engine_bay.verify(stage,meshes)
        lining(stage, meshes)
        gaps(meshes)
        motion(stage, meshes)
        check_tab_channel.verify(stage, meshes, clear)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    main(parser.parse_args().package.resolve())
