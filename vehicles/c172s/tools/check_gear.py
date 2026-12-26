"""Static contact checks for the two 172S stages, independent of simulator settling."""

import xml.etree.ElementTree as ET

import numpy as np
from pxr import UsdGeom

from check_detail import check
from stations import FIREWALL_Y, INCH, THRUST_Z


def world(stage, path):
    """Return vertices in aircraft metres, including inherited wheel mounts."""
    mesh = UsdGeom.Mesh.Get(stage, "/C172/" + path)
    transform = np.asarray(UsdGeom.XformCache().GetLocalToWorldTransform(mesh.GetPrim()))
    return np.asarray(mesh.GetPointsAttr().Get()) @ transform[:3, :3] + transform[3, :3]


def contact(model, key):
    """Convert JSBSim structural inches to the POH firewall and thrust axes."""
    gear = model.find(f'.//contact[@name="{key}"]')
    location = gear.find("location")
    check(location.get("unit") == "IN", f"{key} station units")
    x, y, z = [float(location.findtext(axis)) for axis in "xyz"]
    return gear, np.array([y*INCH, FIREWALL_Y-(x-78.8787)*INCH, THRUST_Z+z*INCH])


def check_suspension(stage, package):
    """Compare free treads, static reactions, clearances and structure contacts."""
    model = ET.parse(package / "fdm/c172s.xml")
    # Loaded wheel bottoms relative to thrust, from the 67 mm chrome pose.
    pitch = np.arctan2(.0855, 1.651)
    sine, cosine = np.sin(pitch), np.cos(pitch)
    vertical = np.array([0., sine, cosine])
    loads, patches = [], []
    for key, wheel, stroke in (("NOSE", "NoseWheel", .075), ("LEFT_MAIN", "WheelLeft", .055),
                               ("RIGHT_MAIN", "WheelRight", .055)):
        gear, target = contact(model, key)
        tyre = world(stage, f"LandingGear/{wheel}/Tire")
        patch = (tyre.max(0) + tyre.min(0))*.5
        patch[2] = tyre[:, 2].min()
        check(np.linalg.norm(target-patch) < .000127, f"{wheel} free BOGEY {target} vs {patch}")
        patches.append(patch + [0., 0., stroke])
        rate = gear.find("spring_coeff")
        check(rate.get("unit") == "LBS/FT", f"{key} spring units")
        loads.append(float(rate.text)*stroke/(.3048*cosine))
        check(abs(target[2]+stroke-(-1.1385 if key == "NOSE" else -1.053)) < 1e-6, key)
        if key == "NOSE":
            check(float(gear.findtext("max_steer")) == 10., "pedal steering")
    # Default load, incl. usable fuel. Independent JSBSim initial conditions
    # and settling remain a separate integration test.
    # Stock CG, FS aft and WL above shaft in inches, see design/visual.md.
    cg = np.array([0., FIREWALL_Y - 42.7023 * INCH, THRUST_Z + 3.102 * INCH])
    arms = np.array(patches) - cg
    check(abs(sum(loads) - 2430.7468) < .02, "static load in lbf")
    check(abs(np.dot(loads, arms @ [0., cosine, -sine])) < .05, "pitch moment in lbf m")
    check(abs(np.dot(loads, arms[:, 0])) < .05, "roll moment in lbf m")
    check(np.max(abs(arms @ vertical + 1.20556)) < .00001, "parked CG height")
    check(np.ptp(arms @ vertical) < .000001, "three tread patches on one plane")
    _, ring = contact(model, "TAIL_TIEDOWN")
    _, belly = contact(model, "BELLY")
    metal = world(stage, "Airframe/ExteriorHardware/Brushed")
    aft = metal[metal[:, 1] < -4]
    check(np.linalg.norm(aft[aft[:, 2].argmin()] - ring) < .001, "tie ring station")
    skin = world(stage, "Airframe/GearStruts")
    centre = skin[(abs(skin[:, 0]) < .12) & (abs(skin[:, 1]-belly[1]) < .10)]
    check(len(centre) and abs(centre[:, 2].min()-belly[2]) < .01, "belly contact")
    pivot = np.mean(patches[1:], axis=0)
    for deg in (10, 12):
        angle = np.deg2rad(deg)
        check((ring-pivot) @ [0., np.sin(angle), np.cos(angle)] > .19, "premature tail strike")
    beacon = world(stage, "Airframe/BeaconLight")
    height = ((beacon - pivot) @ vertical).max()
    check(height <= 107*INCH, "parked beacon above POH maximum")
    # Lowest point on the installed 76 in disc, in the tilted visual frame.
    mount = stage.GetPrimAtPath("/C172/Powerplant/PropellerDiscMount")
    xf = np.asarray(UsdGeom.XformCache().GetLocalToWorldTransform(mount))
    disc = xf[3,:3] - 38*INCH*xf[2,:3]
    # Fig 1-1 note 6 shows approximately 2 in exposed strut. Isolate
    # this change by holding both mains and all three tyre loads fixed.
    reference = np.arctan2(.0855 - (.067 - 2*INCH), 1.651)
    up = np.array([0., np.sin(reference), np.cos(reference)])
    print(f"At 2 in exposed, disc {(disc-pivot) @ up/INCH:.3f} in, "
          f"beacon {((beacon-pivot) @ up).max():.5f} m with mains held")
    print(f"BOGEYs at full extension, parked reactions {np.round(loads, 3)} lbf, height {height:.5f} m, "
          f"disc clearance {(disc-pivot) @ vertical/INCH:.3f} in (POH Fig 1-1 gives 11.25)")
