"""Import a matched section, interface and row survey into design/wing.json.

Only this offline conversion needs SciPy. The authoring tools consume the
converted aircraft coordinates without camera fits or parked deflections.
"""
import argparse
import csv
import json
from pathlib import Path
import re

import numpy as np
from scipy.interpolate import CubicSpline, PchipInterpolator


DESIGN = Path(__file__).resolve().parents[1] / "design" / "wing.json"


def _rows(path):
    skip = {"action", "note", "allowance_mm", "source", "confidence", "z0_m", "z1_m"}

    def value(k, v):
        numeric = k.endswith(("_m", "_mm", "_in")) or (k == "screws" and v.isdigit())
        return float(v) if numeric else v

    with path.open(newline="") as stream:
        return [{k: value(k, v) for k, v in row.items() if v and k not in skip}
                for row in csv.DictReader(stream) if row["action"] == "place"]


def _rim(cap):
    # Sample the end plate at the same signed chord stations as the end rib.
    rim = np.array(cap["outer_rim_xyz_m"])
    u = (rim[0, 1] - rim[:, 1]) / (rim[0, 1] - rim[-1, 1])
    q = np.sqrt([0, .0012, .005, .013, .026, .047, .080845, .122, .19,
                 .265, .35, .45, .56, .67, .79, .90, 1])
    q = np.r_[-q[:0:-1], q]
    height = CubicSpline(*np.array(cap["rim_z_knots_q_mm"]).T)(q) * .001
    return np.c_[PchipInterpolator(u, rim[:, :2])(q*q), height].round(10).tolist()


def _survey(wing, section, interface, rows):
    data = dict(section["loft"]["constants"])
    data.update(section["loft"]["offsets_m"])
    data["root_chord"] = section["root"]["chord_m"]
    for station in ("root", "tip_208"):
        face = section[station]
        samples = face["lower"][::-1] + face["upper"][1:]
        data[station] = [point[:3:2] for point in samples]
        if np.any(np.diff(np.array(data[station])[:, 0]) <= 0):
            raise ValueError(f"Nonmonotonic signed chord at {station}")
    data["pitot_xy"] = section["consequences"]["services"]["pitot_seat"]["new_m"][:2]
    data["rows"] = _rows(rows)
    if "root_fairing" not in interface:
        raise ValueError("The inner end face needs its own measured root fairing")
    keys = ("upper_bond_m", "lower_post_m", "nose_m", "knots_q_z_mm")
    data["fairing"] = {k: interface["root_fairing"][k] for k in keys}
    data["vent"] = interface["round_port_stereo"]["abs_x_y_z"]
    for name in ("flap", "aileron"):
        plan = interface["control_plan"][name]
        if not np.isclose(wing[name]["pair_area_m2"], plan["pair_area_m2"]):
            raise ValueError(f"Check the published paired area of the {name}")
        # Projected depths of the upper lip and lower return ahead of the hem.
        table = np.array(plan["table"])
        cuts = np.c_[table[:, 0]*.0254, table[:, 4] - table[:, 8], table[:, 6] - table[:, 8]]
        data[name + "_edge"] = cuts.round(9).tolist()
    data["rim"] = _rim(interface["tip_cap"])
    data["lamp"] = interface["tip_cap"]["outer_rim_xyz_m"][1][1:]
    return data


def main():
    """Replace the survey as a unit and optionally export comparison poses."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("section", type=Path)
    parser.add_argument("--output", type=Path, default=DESIGN)
    parser.add_argument("--poses", type=Path)
    args = parser.parse_args()
    path = args.section
    suffix = path.stem.removeprefix("section")
    if not path.stem.startswith("section") or not suffix.isdigit():
        parser.error("Expected section<number>.json and its matching interfaces and rows")
    section = json.loads(path.read_text())
    interface = json.loads(path.with_name(f"interfaces{suffix}.json").read_text())
    wing = json.loads(DESIGN.read_text())
    wing["source"] = (path.name + " in aircraft coordinates. Reims F172N 1.3 moving plan areas. "
                      "Roller paths reconstructed from the carriage schedule.")
    wing["survey"] = _survey(wing, section, interface, path.with_name(f"rows{suffix}.csv"))
    text = json.dumps(wing, indent=2, allow_nan=False)
    text = re.sub(r"\[\s*([-\d.e+,\s]+)\]", lambda m: "[" + " ".join(m[1].split()) + "]", text)
    args.output.write_text(text + "\n")
    if args.poses:
        parked = {}
        for key, pose in interface["parked"].items():
            name = "Flap" if key.startswith("Flap") else "Aileron"
            for view in pose["views"]:
                parked.setdefault(view, {})[name] = pose["parked_deg"]
        args.poses.write_text(json.dumps(parked, indent=1) + "\n")


if __name__ == "__main__":
    main()
