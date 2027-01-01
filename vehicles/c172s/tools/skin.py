# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Build the high-resolution Skyhawk exterior from section data and shared hinge stations."""

import argparse
from pathlib import Path

from pxr import Gf, Sdf, Usd, UsdGeom
from skin_mesh import compact
from skin_sections import fair_sections, write_sections
from skin_transport import crease_normals, transport
import skin_body
import skin_bowl
import skin_post
from skin_baggage import PIN, PIN_AXIS
import skin_rear
import skin_doors
import skin_windows
import skin_nose
import skin_nose_gear
import skin_foils
import skin_fittings
import skin_rivets
import skin_access
import skin_features
import skin_join
import skin_finish
import wing_lamps
import stations
from surfaces import Assembly, FINISHES, LAMP_GLOW

# The lens is clear with the beacon off. Power affects the emitter only.
LAMP_GLOW["BeaconEmitter"] = (1., .019, .005)

FINISHES.update(
    {
        "BeaconEmitter": ((.125,.134,.148), .46, .23),
        "SmokeGlass": ((.15,.18,.23), .04, .14, .32),
        "LensRing": ((.115,.129,.15), .49, .27),
        "Enamel": ((0.873, 0.883, 0.895), 0.018, 0.245),
        "MouldRubber": ((.024,.025,.027),.01,.74),
        "BladeInk": ((.005,.006,.008),.025,.32),
        "WheelDust": ((.053,.049,.045),.0,.91),
        "JointOil": ((.049,.037,.028),.23,.54),
        "WornCoat": ((.304,.283,.247),.09,.78),
        "WornEdge": ((.134,.133,.138),.38,.57),
        "LipAlloy": ((.523, .487, .423), .27, .32),
        "ZincPrimer": ((.204,.161,.102),.09,.78),
        "WellPrimer": ((.246,.226,.197),.055,.82),
        "DullAlloy": ((.288,.252,.203),.31,.63),
        "InletCast": ((.084,.095,.116),.30,.59),
        "InletIron": ((.022,.026,.034),.18,.69),
        "InletRubber": ((.0045,.0054,.0072),.04,.88),
        "InletCadmium": ((.202,.169,.122),.39,.57),
        "WellShadow": ((.0038,.0031,.0028),.015,.94),
        "RecessSteel": ((.14,.13,.116),.16,.68),
        "ReturnPrimer": ((.032,.027,.021),.04,.87),
        "HeelSheet": ((.526,.538,.553),.09,.61),
        "OldZinc": ((.144,.123,.102),.36,.62),
        "StrawOxide": ((.108, .077, .064), .33, .52),
        "BlueOxide": ((.086, .086, .096), .39, .47),
        "Tailpipe": ((.099, .086, .089), .38, .48),
        "RolledSteel": ((.229, .208, .191), .59, .43),
        "Carbon": ((.009, .008, .008), .02, .91),
        "RootBedding": ((.485,.415,.310),.010,.72),
        "QuarterSeal": ((.215, .224, .236), .0, .64),
        "BayPaint": ((.175, .162, .15), .04, .71),
        "Phosphor": ((.84,.68,.08), .02, .5),
        "ChippedRed": ((.178,.012,.025), .01, .46),
        "Rivet": ((0.618, 0.629, 0.650), 0.155, 0.315),
        "Baffle": ((0.065, 0.066, 0.068), 0.34, 0.51),
        "HeaderBond": ((.009, .012, .016), 0., .24),
        "ValveAlloy": ((.408, .318, .214), .49, .52),
        "PitotAlloy": ((.317, .306, .294), .45, .5),
        "WhipSteel": ((.51, .536, .55), .75, .32),
        "TurnedAluminium": ((.51, .532, .566), .68, .29),
        "ProbeSteel": ((.31, .304, .289), .14, .71),
        "FinAlloy": ((.314, .326, .351), .21, .47),
        "BareAlloy": ((.154, .162, .17), .51, .36),
        "PinSteel": ((.156,.062,.022),.54,.5),
        "GripPrimer": ((.094,.089,.074), .02, .93),
        "GripBlack": ((.016,.019,.022), .01, .91),
        "Shield": ((0.36, 0.352, 0.331), 0.39, 0.48),
        "BrakeSteel": ((0.211, 0.132, 0.093), 0.48, 0.59),
        "RunwayDust": ((.037, .036, .036), .0, .94),
        "DryRubber": ((.031, .032, .034), .0, .87),
        "OxidisedClamp": ((.189, .108, .064), .06, .78),
        "RotorRust": ((.365, .179, .107), .06, .78),
        "BrakeCasting": ((.281, .219, .18), .09, .72),
        "AxleSteel": ((.434, .354, .273), .06, .74),
        "Patina": ((.57, .554, .523), .045, .58),
        "PaintLap": ((.737, .746, .756), .02, .34),
        "LapEdge": ((.295, .274, .244), .04, .65),
        "Heat": ((0.114, 0.099, 0.093), 0.79, 0.41),
    }
)


GRAIN = {"WheelDust": .0019, "WornCoat": .002, "GripBlack": .0011, "GripPrimer": .0042, "RunwayDust": .0025, "DryRubber": .0014, "RotorRust": .002,
         "BrakeCasting": .0017, "AxleSteel": .0011, "LapEdge": .003, "OxidisedClamp": .0018}

FINE = ("BeamGlass", "BeaconLight", "TailLight",
        "PortLining", "ControlReveals", "TipLensLeft", "TipLensRight", "LandingLightCover",
        "ForkDust", "ForkChips", "EdgeRub", "AxleStain", "KnuckleStain",
        "CableFairlead", "CableWire", "CableSleeve", "Shank",
        "HoseBand", "RustRidge", "TailFerrule", "LensFlutes",
        "FoldSeam", "FoldLip", "WebReturn", "InnerWebReturn", "InnerHeel", "BracketRivets", "HingeNut", "HingeRace", "BronzeRace", "SocketHem", "SocketHeel", "SocketFloor",
        "RivetDishes", "SumpTrace", "PinTrace", "FillerWear", "FilletWashers",
        "StaticPlate", "ExposedHeads", "HingeLeaf", "StepTread", "StepWorn",
        "PressingsRib", "StaticLegend", "StaticPlacard", "Fasteners", "Pressings",
        "Bushing", "FixedKnuckles", "Hinge", "HingeHeads", "OilRings",
        "OilButtons", "LapJoints", "DoorSeal", "DoorRebates", "CuffBoltsLeft",
        "CuffBoltsRight", "WireScreen", "BladeDiamonds", "Knuckles", "HingePins",
        "AxleCollar", "WearBands", "InflationLeft", "CuffLapLeft", "CuffLapRight", "SparLaps",
        "ChinButtons", "SplitHead", "Connectors", "PlateFields", "Phosphor",
        "QuarterLap", "BoardingTread", "RootSleeve", "RootBead", "InboardSeam",
        "SaddleScrews", "CuffRivetsLeft", "CuffRivetsRight", "SaddleScrewsDark",
        "GroundTrimRivets", "HingeWeb", "HingeHem", "RootRing", "RootCollar",
        "CoolingFins", "CoolingFinsInner", "ShieldHeads", "ShieldButtons", "Fold", "ScoopLip",
        "HarnessWrap", "CapSeam", "CuffScrews", "StabilizerLap", "BalanceBolts",
        "RootPivot", "RootBush", "StabilizerLip", "FlapLip", "UpperSkinJoints", "TankPanelReveal", "PitotCollar")


def exterior_mounts(stage, base):
    """Locate the S-model axles, propeller hub and spinning disc without a cabin layer."""
    stations.place(stage)
    # Keep the generic topology, UVs and motion binding. The parked
    # blades and the running disc have the same 76 inch diameter.
    path = "/C172/Powerplant/PropellerDiscMount/PropellerDisc"
    source = UsdGeom.Mesh.Get(base, path).GetPointsAttr().Get()
    points = source * (38 * stations.INCH / 0.95)
    disc = UsdGeom.Mesh(stage.OverridePrim(path))
    disc.CreatePointsAttr(points)
    disc.CreateExtentAttr(UsdGeom.PointBased.ComputeExtent(points))
    stage.DefinePrim("/C172/Airframe/EmpennageHardware")


def spinner_axis(stage):
    """Fit the visual shaft and blurred disc together, before local Y spin."""
    from skin_cooling import YAW, TILT, HUB
    # Rotate about Z, then incline the complete shaft in the X plane.
    # These are display stations. They do not set the FDM thrust vector.
    tilt = Gf.Rotation(Gf.Vec3d.ZAxis(), -YAW) * Gf.Rotation(Gf.Vec3d.XAxis(), TILT)
    origin = Gf.Vec3d(*HUB)
    # The POH gives longitudinal distance, not distance along the shaft.
    shaft = tilt.TransformDir(Gf.Vec3d.YAxis())
    for name, distance in (("PropellerHub", 0.), ("PropellerDiscMount", .050)):
        prim = stage.GetPrimAtPath("/C172/Powerplant/" + name)
        mount = UsdGeom.Xformable(prim)
        center = origin + shaft * (distance / shaft[1])
        prim.GetAttribute("xformOp:translate").Set(center)
        mount.AddOrientOp(UsdGeom.XformOp.PrecisionDouble).Set(tilt.GetQuat())
        ops = ["xformOp:translate", "xformOp:orient"]
        if not distance:
            ops.append("xformOp:rotateY")
        mount.GetXformOpOrderAttr().Set(ops)


def supersede(stage):
    """Mask only superseded exterior batches in the weaker generic and S layers."""
    legacy = {
        "Airframe": "HighWingWhite WingStruts CabinDark CabinInterior CabinStripe NoseCowlingIntake",
        "Airframe/Doors": "DoorSeal Brushed Fasteners Oxide HardRubber WhitePaint Chrome",
        "Airframe/CowlHardware": "Seam Brushed Chrome",
        "Airframe/NoseBowl": "DisplayOff DoorSeal Forging Brushed Charcoal ExhaustSteel",
        "Airframe/WingServices": "DoorSeal Chrome HardRubber FuelCapRed AnodizedBlack",
        "Airframe/ExteriorHardware": "Charcoal DoorSeal Chrome",
        "Airframe/WingHardware": "WhitePaint Chrome",
        "Airframe/Rivets": "Doors",
        "Airframe/EmpennageHardware": "Fasteners WhitePaint Seam Forging Chrome",
        "ControlSurfaces/Elevator": "TrimPushrodSlot TrimClevis TrimJamNut",
        "ControlSurfaces/Rudder": "BalanceWeights",
        "LandingGear/NoseWheel": "Forging",
        "LandingGear/WheelLeft/Carrier": "Brass Chrome HardRubber",
        "LandingGear/WheelRight/Carrier": "Brass Chrome HardRubber",
    }
    # The entire steering assembly rides on the new unspun carriage.
    stage.OverridePrim("/C172/Airframe/NoseStrut").SetActive(False)
    for group, names in legacy.items():
        for name in names.split():
            stage.OverridePrim(f"/C172/{group}/{name}").SetActive(False)


def build(output, inside=None):
    usd = output.parent
    base = Usd.Stage.Open(str(usd / "c172.usdc"))
    stage = Usd.Stage.CreateInMemory()
    stage.SetDefaultPrim(stage.OverridePrim("/C172"))
    UsdGeom.SetStageUpAxis(stage, UsdGeom.Tokens.z)
    UsdGeom.SetStageMetersPerUnit(stage, 1.0)
    stage.GetRootLayer().documentation = "C172S sheet metal. Generated by vehicles/c172s/tools/skin.py."
    assembly = Assembly(stage)
    glass = skin_windows.glazing(assembly)
    skin_body.cabin(assembly, glass)
    skin_body.cone(assembly)
    skin_nose.build(assembly)
    skin_body.fair_belly(assembly)
    skin_foils.build(assembly, base)
    skin_fittings.build(assembly)
    skin_nose.accessories(assembly)
    skin_rivets.build(assembly, base)
    fair_sections(assembly, glass)
    exterior_mounts(stage, base)
    transport(assembly, glass, base)
    spinner_axis(stage)
    skin_nose.apron_normals(assembly)
    skin_fittings.lamps(assembly)
    wing_lamps.install(assembly)
    skin_foils.dorsal_turn(assembly)
    skin_doors.prepare(assembly)
    skin_rear.build(assembly, glass)
    skin_windows.fair_screen(assembly, glass)
    skin_rivets.factory_rows(assembly)
    skin_access.install(assembly)
    skin_access.upper_joints(assembly)
    skin_features.install(assembly)
    from skin_baggage import fair_lower_corner
    fair_lower_corner(assembly)
    skin_nose.bowl_normals(assembly)
    skin_bowl.install(assembly)
    import skin_roll
    skin_roll.ceiling(assembly.meshes)
    import skin_bonnet
    skin_bonnet.install(assembly)
    skin_nose.chin_heads(assembly)
    skin_rivets.tail_ports(assembly)
    skin_rivets.cap_rows(assembly)
    skin_fittings.lift_struts(assembly)
    if inside is not None:
        write_sections(inside, assembly.meshes, glass)
    from wing_joint import carry_tangent
    carry_tangent(assembly.meshes)
    skin_join.sew(assembly)
    skin_finish.spring_line(assembly)
    skin_nose_gear.install(assembly)
    import skin_fin_cap
    skin_fin_cap.form(assembly.meshes)
    skin_rivets.surveyed_tail(assembly)
    skin_fittings.install_receiver(assembly)
    skin_fittings.rudder_drive(assembly)
    skin_features.dorsal_nose(assembly.meshes)
    skin_post.install(assembly)
    skin_finish.sheet(assembly)
    skin_access.overlap_tabs(assembly)
    skin_finish.post_lap(assembly)
    skin_finish.trailing_bow(assembly)
    import skin_saddle
    skin_saddle.install(assembly)
    import tab_channel
    tab_channel.install(assembly)
    from skin_heads import restore, rivets
    restore(assembly.meshes)
    from skin_cooling import install
    install(assembly)
    for mesh in assembly.meshes.values():
        compact(mesh)
        crease_normals(mesh)
    rivets(assembly.meshes)
    skin_finish.domes(assembly)
    assembly.write()
    skin_doors.pivots(stage)
    mount = UsdGeom.Xform.Define(stage, "/C172/Airframe/Doors/Baggage")
    pin = Gf.Vec3d(*PIN)
    # Name both halves. A bare translate denotes a net offset to the
    # livery projector even when the door is closed.
    mount.AddTranslateOp(UsdGeom.XformOp.PrecisionDouble, "pivot").Set(pin)
    # Preserve the hatch angle channel, with local Z along both bearings.
    tilt = Gf.Rotation(Gf.Vec3d.ZAxis(), Gf.Vec3d(*PIN_AXIS)).GetQuat()
    mount.AddOrientOp(UsdGeom.XformOp.PrecisionDouble, "bearing").Set(tilt)
    mount.AddRotateZOp(UsdGeom.XformOp.PrecisionDouble).Set(0.)
    mount.AddOrientOp(UsdGeom.XformOp.PrecisionDouble, "bearing", True)
    mount.AddTranslateOp(UsdGeom.XformOp.PrecisionDouble, "back").Set(-pin)
    bolt = UsdGeom.Xformable(stage.GetPrimAtPath(mount.GetPath().AppendChild("LatchTongue")))
    bolt.AddTranslateOp().Set(Gf.Vec3d(0.))
    supersede(stage)
    stage.GetPrimAtPath("/C172/Airframe/Rivets/Frames").CreateAttribute(
        "sim:frontSurvey", Sdf.ValueTypeNames.Token
    ).Set("front_features.csv")
    count = sum(m.count for m in assembly.meshes.values())
    faces = sum(len(f) for m in assembly.meshes.values() for f in m.faces)
    print(f"{output}: {count} vertices, {faces} triangles")
    for name in assembly.meshes:
        mesh = UsdGeom.Mesh.Get(stage, "/C172/" + name)
        mesh.CreateDoubleSidedAttr(True)
        material, role, _, _ = assembly.metadata[name]
        if role in ("spring_left", "spring_right"):
            # All children flex about the travelling axle. Use the same
            # lever arm for the complete leg, including small attached parts.
            hand = role.split("_")[1].title()
            leg = assembly.meshes["Airframe/MainGearLeg" + hand]
            span = max((float(x) for points in leg.points for x in points[:, 0]), key=abs)
            mesh.GetPrim().CreateAttribute("sim:hingeAxis", Sdf.ValueTypeNames.Double3).Set(
                Gf.Vec3d(0, span, 0)
            )
        if material in GRAIN:
            mesh.GetPrim().CreateAttribute("sim:grainPitchM", Sdf.ValueTypeNames.Float).Set(
                GRAIN[material]
            )
        if material == "GripPrimer":
            mesh.GetPrim().CreateAttribute("sim:relief", Sdf.ValueTypeNames.Token).Set("handled")
        if material in ("WhitePaint", "Enamel"):
            prim = mesh.GetPrim()
            prim.CreateAttribute("sim:relief", Sdf.ValueTypeNames.Token).Set("handled")
            prim.CreateAttribute("sim:grainPitchM", Sdf.ValueTypeNames.Float).Set(0.164)
        # Small hardware and shadow lines still cast shadows. They do not
        # need separate ambient probes across every bevel or recessed return.
        leaf = name.rsplit("/", 1)[-1]
        # The Fresnel glass shader does not sample baked occlusion. Keep
        # every glass vertex, including the reflected highlights on the roll.
        # Recessed return strips and miniature hardware still cast shadows.
        luggage_detail = name.startswith("Airframe/Doors/Baggage/") and leaf not in (
            "CabinStripe", "InnerPanel"
        )
        if (leaf in ("CabinGlass", "GuideRivets", "BalanceWeight") or luggage_detail
                or leaf in ("EntryReturn", "EntryFold", "EntryFlange", "EntryBead", "HingePads")
                or name in ("Airframe/Jambs/LuggageReturn", "Airframe/Jambs/BaggageBay")
                or "/Rivets/" in name or "/WindowSurrounds/" in name
                or leaf.startswith(("Inlet", "StarterRing"))
                or (leaf in FINE and leaf not in ("SocketFloor","SocketHem"))
                or name in ("Airframe/WingServices/Brushed", "Airframe/TailServices/Forging",
                            "Airframe/ExteriorHardware/Brushed", "Airframe/WingLights/Chrome")
                or leaf.endswith(("Bolts", "Screws", "Seam"))):
            mesh.GetPrim().CreateAttribute("sim:omitOcclusion", Sdf.ValueTypeNames.Bool).Set(True)
    if not stage.GetRootLayer().Export(str(output)):
        raise ValueError(f"could not export {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--inside", type=Path, help="export the clearance grid and opening loops")
    args = parser.parse_args()
    build(args.output.resolve(), args.inside)
