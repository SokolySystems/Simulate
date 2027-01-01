# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Check both composed 172S tails. Optionally stage neutral clay for the GPU audit."""

import argparse
import hashlib
import json
import shutil
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np
from check_panel_motion import verify_panel_motion
import check_pedestal
import check_mic
import check_trim_index
import check_yoke
import check_arm_rest
from cabin_probes import receivers as light_counts
from cabin_stations import PANEL_FRAME, PITCH_DEG, to_model, direction
from panel_print import GLYPHS
from pxr import Gf, Usd, UsdGeom, UsdShade

# Survey eye from sim-scenario, installed with the seats for cabin probes.
EYE = to_model([-0.26, 0.10, 0.53])
TAILS = ("n642sp", "n172sp")
PANEL = "/C172/Cabin/InstrumentPanel/"
AVIONICS = PANEL + "Avionics/"


def check(ok, description):
    if not ok:
        raise ValueError(description)


def first_hit(triangles, labels, direction, eye=EYE):
    """Two-sided Möller–Trumbore test against the assembled, neutral USD meshes."""
    index, _ = first_surface(triangles, direction, eye)
    return labels[index]


def first_surface(triangles, direction, eye):
    """Triangle index and distance to the nearest positive hit in the mesh units."""
    direction = direction / np.linalg.norm(direction)
    a, b, c = triangles.transpose(1, 0, 2)
    e1, e2 = b - a, c - a
    p = np.cross(direction, e2)
    det = np.sum(p * e1, axis=1)
    valid = abs(det) > 1e-11
    inv = 1 / np.where(valid, det, 1.0)
    t = eye - a
    q = np.cross(t, e1)
    u = np.sum(t * p, axis=1) * inv
    v = (q @ direction) * inv
    depth = np.sum(e2 * q, axis=1) * inv
    # A plate centre sits exactly on its two triangles' common diagonal.
    eps = 1e-10
    hit = valid & (u >= -eps) & (v >= -eps) & (u + v <= 1 + eps) & (depth > 0)
    check(hit.any(), f"empty ray from pilot eye along {direction}")
    index = np.argmin(np.where(hit, depth, np.inf))
    return index, depth[index]


def verify_stations(package, tires, wing, disc):
    """Independent check against the packed POH stations and JSBSim contacts."""
    geometry = json.loads((package / "geometry/landmarks.json").read_text())
    stations = {item["name"]: item["station_in"] for item in geometry["landmarks"]}
    model = ET.parse(package / "fdm/c172s.xml")
    # Same 100 mm wing bins as the renderer. Exclude fittings and the moving skins.
    x = np.abs(wing[:, 0])
    edges = []
    for n in range(6, 25):
        band = wing[(x >= n * 0.1) & (x < (n + 1) * 0.1), 1]
        if len(band):
            edges.append(float(band.max()))
    # Keep the aerodynamic landmark check independent. A change to the
    # leading-edge radius must not move the firewall, wheels and propeller.
    from stations import FIREWALL_Y as datum, THRUST_Z
    leading = sorted(edges)[len(edges) // 2]
    # FS 25.90 locates LEMAC. check_skin.planform integrates the setback.
    from wing_survey import spec, surface
    nominal = stations["wing leading edge"]
    check(abs(nominal + spec.mean_chord_setback_in - 25.90) < 1e-9, "wing landmark off LEMAC")
    check(abs((datum - leading)/.0254 - nominal) < .001, "wing edge off its station")
    check(abs(leading - surface(.9906, 0.)[1]) < 1e-5, "wing edge off surveyed section")
    print(f"Inner leading edge FS {(datum-leading)/.0254:.3f}, planform FS {nominal:.2f}")
    centre = (disc.max(axis=0) + disc.min(axis=0)) * 0.5
    check(
        abs(centre[1] - datum + stations["propeller disc"] * 0.0254) < 1e-5, "disc off POH station"
    )
    check(
        abs(np.linalg.norm(disc - centre, axis=1).max() - 38 * 0.0254) < 1e-5, "wrong disc radius"
    )
    # The stopped hub and running disc share the photographed axis.
    # The XML BOGEY heights remain relative to the structural datum.
    yaw, down = np.deg2rad([1.18, 1.31])
    shaft = np.array([np.sin(yaw), np.cos(yaw)*np.cos(down), -np.cos(yaw)*np.sin(down)])
    target = np.array([-.007, 2.03264, .047]) + .050*shaft/shaft[1]
    check(np.linalg.norm(centre-target) < 1e-5, "disc off visual shaft")
    check(np.max(np.abs((disc-centre) @ shaft)) < 1e-5, "disc plane tilted off shaft")
    for wheel, contact in (
        ("NoseWheel", "NOSE"),
        ("WheelLeft", "LEFT_MAIN"),
        ("WheelRight", "RIGHT_MAIN"),
    ):
        points = tires[wheel]
        axle = (points.max(axis=0) + points.min(axis=0)) * 0.5
        arm = stations["nose axle" if contact == "NOSE" else "main axles"]
        check(abs(axle[1] - datum + arm * 0.0254) < 1e-5, f"{wheel} off POH station")
        node = model.find(f'.//contact[@name="{contact}"]/location')
        check(node is not None and node.get("unit") == "IN", f"invalid FDM contact {contact}")
        aft, lateral, up = [float(node.findtext(axis)) * 0.0254 for axis in "xyz"]
        y = datum + geometry["source_station_offset_in"] * 0.0254 - aft
        actual = (axle[0], axle[1], points[:, 2].min())
        target = (lateral, y, THRUST_Z + up)
        # Contact X is rounded to the nearest 0.01 inch in fdm/c172s.xml.
        check(
            np.linalg.norm(np.subtract(actual, target)) < 0.000127, f"{wheel} contact off {target}"
        )


def verify_solid(world, faces, path):
    """Weld hard edges for this check only. Each edge must have one opposite mate."""
    _, nodes = np.unique(world, axis=0, return_inverse=True)
    welded = nodes[faces]
    pairs = np.stack((welded, np.roll(welded, -1, axis=1)), axis=-1).reshape(-1, 2)
    edges, counts = np.unique(pairs, axis=0, return_counts=True)
    check(
        (counts == 1).all() and np.array_equal(edges, np.unique(pairs[:, ::-1], axis=0)),
        f"{path} open, duplicated or reversed edge",
    )
    a, b, c = (world - world.mean(axis=0))[faces].transpose(1, 0, 2)
    check(np.sum(a * np.cross(b, c)) > 0, f"{path} inward winding")


def verify_mesh(prim, *, fabrication=True):
    """Read world triangles. The detail audit additionally checks cabin fabrication."""
    mesh = UsdGeom.Mesh(prim)
    path = prim.GetPath()
    points = np.asarray(mesh.GetPointsAttr().Get())
    normals = np.asarray(mesh.GetNormalsAttr().Get())
    check(np.isfinite(points).all(), f"{path} non-finite point")
    check(
        points.shape == normals.shape
        and np.allclose(np.linalg.norm(normals, axis=1), 1, atol=0.01),
        f"{path} invalid vertex normal",
    )
    counts = np.asarray(mesh.GetFaceVertexCountsAttr().Get())
    faces = np.asarray(mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
    check(len(faces) == len(counts) and (counts == 3).all(), f"{path} non-triangular")
    check(faces.min() >= 0 and faces.max() < len(points), f"{path} invalid index")
    check(UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial()[0], f"{path} missing material")
    transform = np.asarray(mesh.ComputeLocalToWorldTransform(0))
    world = points @ transform[:3, :3] + transform[3, :3]
    a, b, c = world[faces].transpose(1, 0, 2)
    check((np.linalg.norm(np.cross(b - a, c - a), axis=1) > 1e-10).all(), f"{path} degenerate face")
    if not fabrication:
        return world, faces
    cabin = str(path).startswith("/C172/Cabin/") and not str(path).startswith(
        (PANEL, "/C172/Cabin/WindowReveals/")
    )
    if cabin or str(path).startswith((AVIONICS, PANEL + "Fascia/", PANEL + "GlareShield/", PANEL + "Surround/")):
        sheet = prim.GetAttribute("sim:partRole").Get() in ("display_surface", "cabin_glass")
        if not sheet and prim.GetName() not in ("CardSlotFloor", "Arrow"):
            verify_solid(world, faces, path)
    if str(path) in (PANEL + "Fascia/Panel", PANEL + "Fascia/Rack"):
        # Baked light interpolates at the vertices. Limit both slivers and
        # long diagonals between holes, including on the curved shoulders.
        tri = world[faces]
        edges = np.linalg.norm(tri - np.roll(tri, 1, axis=1), axis=2)
        short, mid, long = np.sort(edges, axis=1).T
        cosine = (mid**2 + long**2 - short**2) / (2 * mid * long)
        check(long.max() < .031 and cosine.max() < np.cos(np.radians(15)), f"{path} uneven cells")
    if cabin or str(path).startswith(PANEL):
        # Check every corner against its face, including hard edges on the knurl.
        cross = np.cross(b - a, c - a)
        transformed = normals @ transform[:3, :3]
        check((np.einsum("ik,ijk->ij", cross, transformed[faces]) > 0).all(), f"{path} folded face")
    return world, faces


def verify_screen(prim, unit):
    """Check the actual ordered corners and UVs in the bezel frame."""
    path = prim.GetPath()
    mesh = UsdGeom.Mesh(prim)
    points = np.asarray(mesh.GetPointsAttr().Get())
    w, h = np.array(unit["lit_mm"]) * 0.001
    top = (unit["size_mm"][1] / 2 - unit["lit_top_mm"]) * 0.001
    corners = [(-w / 2, top - h), (w / 2, top - h), (w / 2, top), (-w / 2, top)]
    check(points.shape == (4, 3) and not prim.GetChildren(), f"{path} needs only four corners")
    expected = np.add(corners, [unit.get("lit_x_mm", 0) * .001, 0])
    check(np.allclose(points[:, [0, 2]], expected, rtol=0, atol=1e-7), f"{path} wrong active area")
    check(np.ptp(points[:, 1]) == 0, f"{path} screen not flat")
    check(np.allclose(mesh.GetNormalsAttr().Get(), [0, -1, 0]), f"{path} faces forward")
    check(list(mesh.GetFaceVertexIndicesAttr().Get()) == [0, 1, 2, 0, 2, 3], f"{path} topology")
    st = UsdGeom.PrimvarsAPI(prim).GetPrimvar("st")
    check(
        st.GetInterpolation() == "vertex"
        and np.array_equal(st.Get(), [(0, 1), (1, 1), (1, 0), (0, 0)]),
        f"{path} must map the upper left to (0,0)",
    )
    cover = UsdGeom.Mesh(prim.GetParent().GetChild("CoverGlass"))
    glass_y = np.asarray(cover.GetPointsAttr().Get())[:, 1]
    bezel = UsdGeom.Mesh(prim.GetParent().GetChild("Bezel"))
    lip_y = np.asarray(bezel.GetPointsAttr().Get())[:, 1].min()
    check(lip_y < glass_y.min() <= glass_y.max() < points[0, 1], f"{path} glass recess")
    material = UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial()[0]
    shader = material.GetPrim().GetChild("PreviewSurface")
    glow = shader.GetAttribute("inputs:emissiveColor").Get()
    check(not glow or max(glow) == 0, f"{path} glowing while off")
    check(max(shader.GetAttribute("inputs:diffuseColor").Get()) < .01, f"{path} raised black")
    check(shader.GetAttribute("inputs:roughness").Get() < .2, f"{path} dull display")


def verify_controls(root, controls):
    """Every actuator has a real local origin. Static seats stay on the housing."""
    expected = {
        "MainDisplay": (
            "KnobLeft/Outer", "KnobLeft/Inner", "KnobRight/Outer", "KnobRight/Inner",
            "Keys/Nearest", "Keys/DirectTo", "Keys/Menu", "Keys/Back",
        ),
        "StandbyDisplay": ("SettingKnob", "Keys/Power"),
        "Navigator": (
            "TuningKnob/Outer", "TuningKnob/Inner", "VolumeKnob", "Keys/Home", "Keys/DirectTo",
        ),
        "ModeController": (
            "HeadingKnob", "AltitudeKnob", "PitchWheel", "Keys/Autopilot", "Keys/FlightDirector",
            "Keys/Heading", "Keys/Navigation", "Keys/Approach", "Keys/Altitude",
            "Keys/VerticalSpeed", "Keys/Level", "Keys/Track", "Keys/YawDamper",
            "Keys/Airspeed", "Keys/VerticalNavigation",
        ),
        "AudioPanel": (
            "VolumeKnob/Outer", "VolumeKnob/Inner", "Keys/MarkerMute",
            *(f"Keys/{key}" for key in "Com1 Com2 Nav1 Nav2 Music Music1 Music2 Squelch".split()),
            *(f"Keys/{key}" for key in "Mic1 Mic2 Play Aux Pilot Copilot Passengers Speaker".split()),
        ),
        "SecondRadio": (
            "TuningKnob/Outer", "TuningKnob/Inner", "VolumeKnob", "Keys/Com", "Keys/Nav",
            "Keys/Monitor", "Keys/Swap", "Keys/Menu",
        ),
        "Transponder": (
            *(f"Keys/{key}" for key in "On Standby Altitude Ident Off Vfr Function Cursor Clear Enter".split()),
            *(f"Keys/Digit{i}" for i in range(10)),
        ),
    }
    name = root.GetName()
    check(set(controls) == set(expected[name]), f"{name} unexpected controls {controls.keys()}")
    if name == "MainDisplay":
        for side, names, sign in (
            ("Left", ("Nearest", "DirectTo"), -1),
            ("Right", ("Back", "Menu"), 1),
        ):
            for path, inset in (
                (f"Knob{side}/Outer", 22), (f"Knob{side}/Inner", 22),
                ("Keys/" + names[0], 53), ("Keys/" + names[1], 79),
            ):
                actual = controls[path][[0, 2]] * 1000
                target = [sign * (275.5 / 2 - inset), 17 - 198.6 / 2]
                check(np.allclose(actual, target), f"{path} location {actual}")


def verify_unit(stage, name, spec):
    root = stage.GetPrimAtPath(AVIONICS + name)
    check(root and root.IsA(UsdGeom.Xform), f"missing {name} mount")
    pose = np.asarray(UsdGeom.Xformable(root).ComputeLocalToWorldTransform(0))
    check(np.allclose(pose[3, :3], to_model(PANEL_FRAME + spec["centre_m"])), f"{name} position")
    angle = np.degrees(np.arctan2(pose[1, 2], pose[1, 1]))
    check(abs(angle - PITCH_DEG - spec["tilt_deg"]) < 1e-5, f"{name} tilt")
    solids, controls = [], {}
    for prim in Usd.PrimRange(root):
        if not prim.IsA(UsdGeom.Mesh):
            continue
        mesh = UsdGeom.Mesh(prim)
        points = np.asarray(mesh.GetPointsAttr().Get())
        local = np.asarray(mesh.GetLocalTransformation())
        solids.append(points @ local[:3, :3] + local[3, :3])
        if prim.GetName() == "Bezel":
            size = np.ptp(points, axis=0)[[0, 2]] * 1000
            expected = np.array(spec["size_mm"], float)
            if name == "MainDisplay":
                # Only the lower left cheek projects past the nominal rack width.
                upper = points[points[:, 2] >= 0, 0]
                check(np.allclose([upper.min(), upper.max()], .0005*expected[0]*np.array([-1, 1])),
                      "main display upper edge")
                expected[0] += 1.4
            check(np.allclose(size, expected), f"{name} bezel dimensions {size}")
        if prim.GetName() == "Screen":
            verify_screen(prim, spec)
        if prim.GetAttribute("xformOp:translate"):
            controls[str(prim.GetPath().MakeRelativePath(root.GetPath()))] = local[3, :3]
            axes = [1, 2] if prim.GetName() == "PitchWheel" else [0, 2]
            centre = (points.min(0) + points.max(0)) / 2
            check(np.allclose(centre[axes], 0, atol=1e-7), f"off-axis {prim.GetPath()}")
    verify_controls(root, controls)
    depth = np.vstack(solids)[:, 1] * 1000
    if name == "MainDisplay":
        check(abs(np.ptp(depth) - 90.7) < 1e-4, "main display overall depth")
    else:
        check(abs(depth.max() - spec["behind_panel_mm"]) < 1e-4, f"{name} mounting depth")


def panel_targets(stage, tail, surfaces):
    """Placards also have the display role, but carry no instrument or radio input."""
    dials = {p: c for p, c in surfaces.items() if "/Instruments/" in p}
    radios = {p for p in surfaces if "/Radios/" in p}
    screens = {p: c for p, c in surfaces.items() if p.startswith(AVIONICS) and p.endswith("/Screen")}
    # Plain slot of us-ms33558.idtf. One absent glyph drops the entire plate.
    alphabet = set(" ()+,-./0123456789=ABCDEFGHIJKLMNOPQRSTUVWXYZ°×\n")
    for path in surfaces:
        label = stage.GetPrimAtPath(path).GetAttribute("sim:placard").Get()
        if label:
            # A legend cut from the panel's own outlines needs no letter of that font.
            ink = stage.GetPrimAtPath(path).GetAttribute("sim:inkEdges").Get()
            drawn = bool(ink)
            if drawn:
                xy = np.asarray(ink)
                check(len(xy) % 2 == 0 and len(xy) <= 2*8192 and
                      ((xy >= 0) & (xy <= 1)).all(), f"atlas fallback at {path}")
            missing = sorted(set(label) - alphabet - (set(GLYPHS) if drawn else set()))
            check(not missing, f"unsupported placard characters {missing} at {path}")
    if tail == "n172sp":
        check(len(dials) == 11 and not stage.GetPrimAtPath(AVIONICS[:-1]), "analog panel")
        # A physical two-field LCD replaces the pack's rotary clock.
        for path in ("Environment", "Time", "DualBack", "SmallCases", "HourCounter"):
            check(bool(stage.GetPrimAtPath(PANEL + path)), f"missing auxiliary equipment {path}")
        check(not any("/Instruments/aux_" in path for path in dials), "obsolete auxiliary dial")
        for side in ("Left", "Right"):
            for i, mark in enumerate(("0", "13.25", "26.5")):
                face = stage.GetPrimAtPath(f"{PANEL}Placards/Fuel{side}{i}")
                check(face and face.GetAttribute("sim:placard").Get() == mark, "usable gallons")
        receivers = set()
        for path in radios:
            prim = stage.GetPrimAtPath(path)
            if prim.GetAttribute("sim:instrumentProfile").Get() == "nav-radio":
                receivers.add(prim.GetAttribute("sim:receiver").Get())
        check(receivers == {"NAV1", "NAV2", "ADF", "DME", "XPDR"}, "radio receivers")
        check(len(radios) == 6 and PANEL + "Radios/MarkerLamps" in radios, "radio windows")
        return dials, "11 live dials, 9 auxiliary hands, clock/OAT housing and 5 radio readouts"
    check(set(dials) == {PANEL + "Instruments/glareshield/compass"}, "only the wet compass is shared")
    for group in ("Radios", "InstrumentInsert"):
        check(not stage.GetPrimAtPath(PANEL + group), f"{tail} still has {group}")
    expected = {"MainDisplay", "StandbyDisplay", "Navigator", "SecondRadio", "Transponder"}
    check(set(screens) == {AVIONICS + unit + "/Screen" for unit in expected}, "glass screens")
    for path in surfaces:
        prim = stage.GetPrimAtPath(path)
        check(
            not prim.GetAttribute("sim:instrumentProfile") and not prim.GetAttribute("sim:receiver"),
            f"analog input on {path}",
        )
        check(path in dials or path in screens or prim.GetAttribute("sim:placard").Get(), f"extra face {path}")
    design = Path(__file__).resolve().parents[1] / "design/glass_panel.json"
    units = json.loads(design.read_text())["units"]
    main = units["MainDisplay"]
    check(main["pixels"] == [1280, 768] and main["lit_mm"] == [230.9, 138.5], "main raster")
    check(main["size_mm"] == [275.5, 198.6] and main["lit_top_mm"] == 22, "main bezel")
    mode = units["ModeController"]
    check(mode["size_mm"] == [158.8, 53.3] and mode["behind_panel_mm"] == 66.3, "controller")
    for name in sorted(expected | {"ModeController", "AudioPanel"}):
        verify_unit(stage, name, units[name])
    return screens | dials, "5 dark screens, 77 control axes, shared compass, no analog stack"


def verify_control_frames(stage):
    """Check installed command axes independently of the neutral silhouettes."""
    def joint(group, i, axis, origin=None):
        prim = stage.GetPrimAtPath("/C172/Cabin/Controls/" + group)
        key = f"sim:control{i}:"
        v = prim.GetAttribute(key+"axis").Get()
        check(np.allclose(v, axis, rtol=0, atol=1e-6), f"{group} axis {i}")
        if origin is not None:
            p = prim.GetAttribute(key+"origin").Get()
            check(np.allclose(p, origin, rtol=0, atol=1e-6), f"{group} pivot {i}")

    forward = direction([0., 1., 0.])
    for name, x in (("Pilot", -.229), ("Copilot", .234)):
        hub = to_model(PANEL_FRAME + [x, .410, .049])
        joint(name+"/ControlWheel", 0, -forward, hub)
        joint(name+"/ControlWheel", 1, forward, hub)
    for name, shaft in (("Left", .92818), ("Right", .96818)):
        joint(name+"Pedals/Charcoal", 0, [1., 0., 0.], [0., shaft, -.438])
    push = direction([0., 51., -7.5])
    for group in ("throttle_left/Yoke", "mixture_left/Red"):
        joint(group, 0, push/np.linalg.norm(push))
    joint("Trim/Yoke", 0, [-1., 0., 0.])
    slide = direction([0., .182, 1.])/np.hypot(.182, 1.)
    for item in ("Selector", "Carriage", "Tab"):
        joint("TrimPointer/"+item, 0, slide)
        leaf = stage.GetPrimAtPath("/C172/Cabin/Controls/TrimPointer/"+item)
        stroke = leaf.GetAttribute("sim:control0:perUnit").Get()
        check(abs(stroke - .0275) < 1e-8, f"{item} lost trim stroke")


def verify_cabin(stage, triangles, labels, left=False):
    """Check the exported upholstery, moving groups and exposed selector from the pilot seat."""
    cabin = "/C172/Cabin/"
    for path, finish in (
        ("FrontSeats/Sheepskin", "shearling"), ("RearBench/Leather", "leather"),
        ("RearBench/Headrests", "leather"), ("FrontSeats/Strap", "webbing"),
        ("RearBench/Webbing", "webbing"), ("Lining/QuarterInsert", "tweed"),
        ("Lining/Firewall", "wrinkled"), ("Lining/HeelMats", "handled"),
        ("InstrumentPanel/Surround/Crackle", "crackle"),
    ):
        prim = stage.GetPrimAtPath(cabin + path)
        check(prim and prim.GetAttribute("sim:relief").Get() == finish, f"{path} missing {finish}")
    for seat in ("Pilot", "Copilot"):
        shaft = stage.GetPrimAtPath(cabin + f"Controls/{seat}/Chrome")
        material = UsdShade.MaterialBindingAPI(shaft).ComputeBoundMaterial()[0]
        check(material.GetPath().name == "MatBrownSteel", f"{seat} shaft shares switch metal")
    for group, channels in (
        ("Pilot/ControlWheel", ("pitch", "roll")), ("Copilot/ControlWheel", ("pitch", "roll")),
        ("LeftPedals/Charcoal", ("yaw",)), ("RightPedals/Charcoal", ("yaw",)),
        ("Trim/Yoke", ("trim_elevator_turns",)),
        ("TrimPointer/Selector", ("trim_elevator_pointer",)),
        ("Flap/Selector", ("flap_handle", "flap_handle_first_third", "flap_handle_last_third")),
        ("FlapIndicator/Pointer", ("flap_angle_30", "flap_angle_10")),
        ("throttle_left/Yoke", ("throttle_left",)),
        ("mixture_left/Red", ("mixture_left",)),
    ):
        prim = stage.GetPrimAtPath(cabin + "Controls/" + group)
        for i, channel in enumerate(channels):
            key = f"sim:control{i}:channel"
            check(prim and prim.GetAttribute(key).Get() == channel, f"{group} lost {channel}")
    verify_control_frames(stage)
    # Both ends must be visible. A plate extruded along Z can hide the
    # pointer while leaving its tip, or even its boss, in the clear.
    surround = PANEL + "Surround/"
    # Probe the lever centreline near each end on the 8.5 degree pedestal.
    axis = PANEL_FRAME + [-.0037, .509, -.4602]
    slope = np.radians(8.5)
    along = np.array([0., np.cos(slope), np.sin(slope)])
    normal = np.array([0., -along[2], along[1]])
    pivot = axis + .00243 * along - [.00096, 0., 0.]
    direction = np.array([-1., 0., 0.]) if left else along
    for reach in (-.018, .034):
        point = to_model(pivot + reach * direction + .015 * normal)
        hit = first_hit(triangles, labels, point - EYE)
        check(hit == surround + "FuelPointer", f"{hit} masks the fuel pointer at {point}")
    plate = UsdGeom.Mesh(stage.GetPrimAtPath(surround + "SelectorPlate"))
    span = np.ptp(np.asarray(plate.GetPointsAttr().Get()), axis=0)
    check(abs(span[1] - .105) < .002 and span[2] < .025, f"selector plate dimensions {span}")


def verify_center(tail, target, center, dial_triangles, dial_labels):
    """Check a dial or screen centre from the nominal seat and its allowed head movement."""
    hit = first_hit(dial_triangles, dial_labels, center - EYE)
    visible = (
        hit.startswith(target + "/Well/") if target.endswith("/attitude") else hit == target
    )
    # The pilot cap clips this one low dial at the nominal seat
    # height. Only accept that occluder, and require a clear sight
    # line to the installed face with a 20 mm rise of the eye.
    if (tail == "n172sp" and target == PANEL + "Instruments/adf/indicator"
            and hit == "/C172/Cabin/Controls/Pilot/CapPlates"):
        raised = EYE + direction([0., 0., .020])
        hit = first_hit(dial_triangles, dial_labels, center - raised, raised)
        visible = hit == target
        print("N172SP ADF centre behind pilot cap at nominal eye, +20 mm sees", hit)
    check(visible, f"{hit} masks {target}")


def check_light_receiver(prim):
    """Audit sampling flags independently of shadow casting and panel topology."""
    name = str(prim.GetPath())
    omitted = bool(prim.GetAttribute("sim:omitCabinLight").Get())
    if prim.GetAttribute("sim:partRole").Get() in ("cabin_interior", "cockpit_control"):
        if omitted:
            detail = ("Fasteners", "Washer", "Knurls", "Weave", "TrackHoles", "Band", "SeatKnurls")
            roller = name.endswith("/ModeController/PitchWheel")
            pile = prim.GetName() in ("BackNap", "ApronNap")
            check(prim.GetName() in detail or pile or roller, f"missing light on {name}")
            check(
                bool(prim.GetAttribute("sim:omitOcclusion").Get()) == pile,
                f"unexpected shadow exclusion on {name}",
            )
    else:
        check(not omitted, f"unexpected light exclusion on {name}")


def verify_stage(path, left=False):
    stage = Usd.Stage.Open(str(path))
    verify_panel_motion(stage, path.stem)
    check(stage.GetDefaultPrim().GetAttribute("sim:enclosedCabin").Get(), "missing cabin")
    registration = stage.GetPrimAtPath("/C172/Cabin/InstrumentPanel/Placards/Registration")
    check(registration.GetAttribute("sim:placard").Get() == path.stem.upper(), "wrong registration")
    triangles, labels, dial_triangles, dial_labels, panels, tires, wing = [], [], [], [], {}, {}, []
    disc = None
    pedestal = {}
    trim = {}
    loom = {}
    cord = None
    shared = stage.GetDefaultPrim().GetAttribute("sim:shareLightProbes").Get()
    receivers = leaders = 0
    for prim in stage.Traverse():
        if not prim.IsA(UsdGeom.Mesh):
            continue
        points, faces = verify_mesh(prim)
        name = str(prim.GetPath())
        check_light_receiver(prim)
        check_arm_rest.collect(trim, prim, points, faces)
        check_yoke.collect(loom, prim, points, faces)
        raw, stored = light_counts(prim, shared)
        receivers += raw
        leaders += stored
        tri = points[faces]
        if name.startswith((check_pedestal.PANEL, check_pedestal.MOVING+"Trim", check_pedestal.MOVING+"Flap")):
            pedestal[name] = tri
        if name == check_pedestal.PANEL+"MicCable":
            cord = points
        triangles.append(tri)
        labels.extend([name] * len(faces))
        if prim.GetName() == "CoverGlass":
            mat = UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial()[0]
            shader = mat.GetPrim().GetChild("PreviewSurface")
            opacity = shader.GetAttribute("inputs:opacity").Get() if shader else None
            check(opacity is not None and 0 < opacity < 0.25, f"{name} must be transparent glass")
        else:
            dial_triangles.append(tri)
            dial_labels.extend([name] * len(faces))
        if prim.GetAttribute("sim:partRole").Get() == "display_surface":
            panels[name] = points.mean(axis=0)
        if prim.GetName() == "Tire":
            tires[prim.GetParent().GetName()] = points
        if prim.GetAttribute("sim:partRole").Get() == "wing_structure":
            wing.append(points)
        if prim.GetName() == "PropellerDisc":
            disc = points
    check(disc is not None, "missing propeller disc")
    # Leaders bound tracing and table bytes. Every receiving vertex still needs a light attribute.
    print(f"{path.name} {leaders:,} cabin leaders, {receivers:,} authored receiving vertices")
    check(leaders <= 250_000, f"{path.name} {leaders:,} cabin leaders")
    check(receivers <= 292_000, f"{path.name} {receivers:,} raw receivers")
    check(cord is not None, "missing mic cable")
    check_arm_rest.verify(trim, stage)
    check_mic.verify(pedestal, cord)
    check_yoke.verify(stage, loom, first_surface)
    check_pedestal.verify_trim(pedestal)
    if path.stem == "n642sp":
        check_trim_index.verify(stage)
    check_pedestal.verify_flap_gate(pedestal, stage)
    verify_stations(path.parents[1], tires, np.vstack(wing), disc)
    targets, description = panel_targets(stage, path.stem, panels)
    triangles = np.vstack(triangles)
    dial_triangles = np.vstack(dial_triangles)
    check(len(triangles) <= 1_500_000, f"{path.name} triangle budget")
    check(
        first_hit(triangles, labels, direction([0, 1, 0])) == "/C172/Airframe/CabinGlass",
        "pilot horizon obstructed",
    )
    verify_cabin(stage, triangles, labels, left)
    for target, center in targets.items():
        verify_center(path.stem, target, center, dial_triangles, dial_labels)
        if target == AVIONICS + "MainDisplay/Screen":
            points, _ = verify_mesh(stage.GetPrimAtPath(target))
            for corner in points:
                hit = first_hit(dial_triangles, dial_labels, corner - EYE)
                check(hit == target, f"{hit} masks {target} corner {corner}")
    print(
        f"{path.name}: {len(triangles):,} mesh triangles, 3 axle and contact checks, "
        f"{description}, centre and forward rays clear"
    )


def stage_clay(source, dest, manifest):
    """Write neutral material overrides to a fresh, disposable package only."""
    dest.mkdir(parents=True)
    for asset in manifest["assets"]:
        target = dest / asset
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source / asset, target)
    for tail in TAILS:
        stage = Usd.Stage.Open(str(dest / f"usd/{tail}.usda"))
        for prim in stage.Traverse():
            # Stipple is a geometry attribute, independent of the USD material.
            grain = prim.GetAttribute("sim:grainPitchM")
            if grain:
                grain.Set(0.0)
            relief = prim.GetAttribute("sim:relief")
            if relief:
                relief.Set("plain")
            if not prim.IsA(UsdShade.Shader):
                continue
            opacity = prim.GetAttribute("inputs:opacity").Get()
            if opacity is not None and opacity < 1:
                continue
            for key, value in (
                ("diffuseColor", Gf.Vec3f(0.42)),
                ("roughness", 0.67),
                ("metallic", 0.0),
                ("emissiveColor", Gf.Vec3f(0)),
            ):
                attr = prim.GetAttribute("inputs:" + key)
                if attr:
                    attr.Set(value)
        stage.GetRootLayer().Save()
    for asset, record in manifest["assets"].items():
        data = (dest / asset).read_bytes()
        record.update(sha256=hashlib.sha256(data).hexdigest(), size_bytes=len(data))
    (dest / "syspack.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"staged clay at {dest}")


def compare_meshes(reference, current):
    """Report every changed mesh and its fields after composing both tail roots."""
    def attributes(prim):
        return {a.GetName(): a.Get() for a in prim.GetAttributes()}

    def values(prim):
        mesh = UsdGeom.Mesh(prim)
        mat = UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial()[0]
        check(mat, f"missing material on {prim.GetPath()}")
        props = attributes(prim)
        return {
            "active": prim.IsActive(),
            "points": props.pop("points"),
            "faces": (props.pop("faceVertexCounts"), props.pop("faceVertexIndices")),
            "normals": props.pop("normals"),
            "material": [(p.GetPath(), attributes(p)) for p in Usd.PrimRange(mat.GetPrim())],
            "transform": mesh.ComputeLocalToWorldTransform(0),
            "properties": props,
        }

    def meshes(stage):
        return {p.GetPath(): p for p in stage.TraverseAll() if p.IsA(UsdGeom.Mesh)}

    old, new = (Usd.Stage.Open(str(file)) for file in (reference, current))
    before, after = meshes(old), meshes(new)
    common = before.keys() & after.keys()
    changed = 0
    for path in sorted(before.keys() | after.keys()):
        if path in common:
            first, second = values(before[path]), values(after[path])
            fields = [key for key in first if first[key] != second[key]]
            if fields:
                print(path, ", ".join(fields))
                changed += 1
        else:
            print(path, "removed" if path in before else "added")
    print(
        f"{current.name} meshes vs {reference}: {len(common) - changed} identical, "
        f"{changed} changed, {len(after) - len(common)} added, {len(before) - len(common)} removed"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("--clay", type=Path, help="new disposable package directory")
    parser.add_argument("--selector-left", action="store_true", help="check a LEFT photo pose")
    parser.add_argument("--compare", type=Path, help="reference directory of prior USD layers")
    args = parser.parse_args()
    source = args.package.resolve()
    manifest = json.loads((source / "syspack.json").read_text())
    check(manifest["id"] == "c172s", "select the S model")
    for name, record in manifest["assets"].items():
        asset = (source / name).resolve()
        check(asset.is_relative_to(source), f"{name} escapes the package")
        data = asset.read_bytes()
        check(
            record["sha256"] == hashlib.sha256(data).hexdigest()
            and record["size_bytes"] == len(data),
            f"{name} package mismatch",
        )
    if args.compare:
        check(any((args.compare / f"{t}.usda").is_file() for t in TAILS), "missing reference roots")
    for tail in TAILS:
        root = source / f"usd/{tail}.usda"
        verify_stage(root, args.selector_left)
        if args.compare and (args.compare / root.name).is_file():
            compare_meshes(args.compare / root.name, root)
    if args.clay:
        stage_clay(source, args.clay.resolve(), manifest)


if __name__ == "__main__":
    main()
