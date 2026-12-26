"""Propeller tables for JSBSim from NACA's full-scale tests of a three-blade propeller with a spinner.

design/vdm_9_11081e.json holds the coefficients of propeller 5868-9 in front of a liquid-cooled nacelle, NACA TR 658
Figs. 15 and 16, for tip speeds too low for compressibility. They are scaled by blade width, the rule of the
appendix of NACA TR 640. Past zero thrust, where the report stops, the curves go on by the differences that
vehicles/tools/propeller_bem.py gives for the drawn blade.

The loss at high tip speed comes from the measured factors of NACA TR 639, Fig. 58: on thrust and on power, by
tip Mach number and by the share of the stalled thrust that the blades carry. JSBSim's own CT_MACH table knows
only the Mach number, so the loss goes in as a force against the thrust.
"""
import importlib.util
import json
import math
import os

BEM = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "tools", "propeller_bem.py")
RATIOS = [round(0.2 * k, 1) for k in range(21)]  # advance ratios of the tables


def span(keys, x):
    """The cell of a rising list that holds `x`, and the place in it, held at the ends."""
    i = min(max(sum(k <= x for k in keys) - 1, 0), len(keys) - 2)
    return i, min(max((x - keys[i]) / (keys[i + 1] - keys[i]), 0.0), 1.0)


def read(rows, columns, values, row, column):
    """A two-way table, linear between its points."""
    (i, u), (k, w) = span(rows, row), span(columns, column)
    near, far = (values[n][k] * (1 - w) + values[n][k + 1] * w for n in (i, i + 1))
    return near * (1 - u) + far * u


def blade(spec):
    """The blade-element module and the drawn blade in it."""
    found = importlib.util.spec_from_file_location("propeller_bem", BEM)
    module = importlib.util.module_from_spec(found)
    found.loader.exec_module(module)
    return module, module.Blade(spec)


class Propeller:
    """Coefficients of the scaled propeller by advance ratio and by blade angle at 0.75 of the radius."""

    def __init__(self, path):
        self.spec = json.load(open(path, encoding="utf-8"))
        curves, width = self.spec["measured"]["curves"], self.spec["blade_width_ratio"]
        module, drawn = blade(self.spec)
        self.angles = [c["blade_angle_deg"] for c in curves]
        columns = {"ct": [], "cp": []}
        for curve in curves:
            last = len(curve["thrust"]) - 1
            beyond = {n: module.coefficients(drawn, RATIOS[n], curve["blade_angle_deg"]) for n in range(last, len(RATIOS))}
            for k, (what, name) in enumerate((("ct", "thrust"), ("cp", "power"))):
                tail = [width * curve[name][last] + beyond[n][k] - beyond[last][k] for n in range(last + 1, len(RATIOS))]
                columns[what].append([width * c for c in curve[name]] + tail)
        self.tables = {what: [list(row) for row in zip(*c)] for what, c in columns.items()}

    def at(self, what, j, angle):
        """One coefficient, as JSBSim will interpolate it."""
        return read(RATIOS, self.angles, self.tables[what], j, angle)

    def factor(self, what, j, angle, mach):
        """TR 639's factor on one coefficient; `mach` None leaves the loss out."""
        if mach is None:
            return 1.0
        loss = self.spec["tip_loss"]
        share = self.at("ct", j, angle) / loss["thrust_coefficient_at_stall"]
        return read(loss["share_of_stalled_thrust"], loss["tip_mach"], loss[{"ct": "thrust_factor", "cp": "power_factor"}[what]], share, mach)

    def angle(self, j, power, mach=None):
        """The blade angle between the stops that absorbs a power coefficient."""
        low, high = self.spec["governing_stops_deg"]
        for _ in range(40):
            middle = (low + high) / 2
            if self.at("cp", j, middle) * self.factor("cp", j, middle, mach) < power:
                low = middle
            else:
                high = middle
        return middle

    def body(self, what):
        """One JSBSim table body: `ct`, `cp`, or `beta`, the governor's blade angle by power coefficient."""
        columns = self.spec["governor_cp_columns"] if what == "beta" else self.angles
        out = [" " * 28 + "".join(f"{c:>9g}" for c in columns)]
        for n, j in enumerate(RATIOS):
            row = [self.angle(j, c) for c in columns] if what == "beta" else self.tables[what][n]
            out.append(" " * 20 + f"{j:>8.1f}" + "".join(f"{x:>9.2f}" if what == "beta" else f"{x:>9.4f}" for x in row))
        return "\n".join(out)

    def loss_table(self, pad):
        """Net over low-speed thrust at the same shaft power: advance ratio down, power across, one block for each tip Mach number.

        Kept to 1: the report's factors also rise above 1, and on the fine stop, where the governor cannot take the
        extra power out again, that would make a gain in thrust out of a loss.
        """
        out, powers = "", [c for c in self.spec["governor_cp_columns"] if c > 0]
        for mach in self.spec["tip_loss"]["tip_mach"]:
            out += f'{pad}<tableData breakPoint="{mach:g}">\n{pad}      ' + "".join(f"{c:>9g}" for c in powers) + "\n"
            for j in RATIOS[:14]:
                line = ""
                for power in powers:
                    plain, angle = self.at("ct", j, self.angle(j, power)), self.angle(j, power, mach)
                    ratio = self.at("ct", j, angle) * self.factor("ct", j, angle, mach) / plain if plain > 0.005 else 1.0
                    line += f"{min(max(ratio, 0.4), 1.0):>9.4f}"
                out += f"{pad}{j:>6.1f}{line}\n"
            out += f"{pad}</tableData>\n"
        return out


def tip_mach_factor(diameter_ft, gear_ratio):
    """Rotational tip Mach number for each engine rev/min and ft/s of the speed of sound."""
    return math.pi * diameter_ft * gear_ratio / 60
