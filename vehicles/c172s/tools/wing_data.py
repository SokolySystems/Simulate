"""Shared right half-wing definition. Mirror after evaluating the section.

design/wing.json gives the reference loft in metres and the registration
angles in degrees and arcminutes. WS distances are inches from centreline.
The survey root and WS 208 knots give normalized face heights at signed
square roots of the chord fraction. wing_survey evaluates these directly
in the aircraft frame. station_profiles is the legacy jig table only.
"""
import json
from pathlib import Path
from types import SimpleNamespace

import numpy as np

_path = Path(__file__).resolve().parents[1] / "design" / "wing.json"
_data = json.loads(_path.read_text(), object_hook=lambda obj: SimpleNamespace(**obj))
fixtures = json.loads(_path.with_name("fixture_features.json").read_text())
plan, rig, section = _data.plan, _data.rigging, _data.section
loft, sockets = _data.loft, _data.sockets
root, flap, aileron = _data.root, _data.flap, _data.aileron
tip, lights, spars = _data.tip, _data.lights, _data.spars

INCH = .0254
SPAN = plan.span_in * INCH
BREAK = plan.break_ws * INCH
TIP_STATION = plan.end_ws * INCH
OUTER = plan.outer_x
ROOT = plan.root_chord_in * INCH
TIP = plan.end_chord_in * INCH
CAP_EDGE = root.cap_edge
RIBS = tuple(plan.rib_ws)
HINGES = {"Flap": tuple(x*INCH for x in flap.hinge_ws), "Aileron": tuple(aileron.hinge_x)}
CONTROLS = {
    "Flap": (flap.start_ws*INCH, flap.end_ws*INCH, flap.pressings),
    "Aileron": (BREAK+aileron.start_gap, OUTER-aileron.end_gap, aileron.pressings),
}


def _sections():
    """Validate measured sections once before any geometry is authored."""
    tables = {}
    for row in _data.station_profiles:
        if row.panel not in (*CONTROLS, "Tip"):
            raise ValueError(f"Unknown wing panel {row.panel}")
        x = row.ws * INCH
        yz = np.asarray(row.yz, float)
        if yz.shape != (33, 2) or not np.isfinite(yz).all() or yz[:, 0].argmax() != 16:
            raise ValueError(f"Expected 33 finite yz pairs with nose at 16, WS {row.ws}")
        table = tables.setdefault(row.panel, [])
        if table and table[-1][0] >= x:
            raise ValueError(f"Stations on {row.panel} must increase")
        table.append((x, yz))
    return tables


_profiles = _sections()


def profile(x, panel):
    """Optional explicit panel section, constant beyond the first and last rib."""
    table = _profiles.get(panel)
    if not table:
        return None
    xs, rows = zip(*table)
    i = np.searchsorted(xs, x)
    if i < len(xs) and x == xs[i]:
        yz = rows[i]
    elif i == 0 or i == len(xs):
        yz = rows[0 if i == 0 else -1]
    else:
        f = (x-xs[i-1]) / (xs[i]-xs[i-1])
        yz = rows[i-1] + f*(rows[i]-rows[i-1])
    return np.column_stack((np.full(len(yz), x), yz))


def panels():
    """Fixed loft rings, including the boundaries of the landing light cut."""
    inner, outer = lights.landing_x
    yield "Flap", np.r_[np.sort(np.r_[np.linspace(plan.panel_start, loft.flap_inner_end, 10), HINGES["Flap"][0]]),
                        np.linspace(*loft.flap_mid, 15), np.linspace(loft.flap_outer_start, BREAK, 8)]
    yield "Aileron", np.r_[np.linspace(BREAK + aileron.panel_gap, inner, 3),
                           np.linspace(loft.light_mid_start, outer, 7), np.linspace(loft.aileron_outer_start, OUTER, 22)]
    yield "Tip", np.r_[OUTER + tip.panel_gap, tip.transition_x, rig.twist_end_ws*INCH,
                       TIP_STATION + (SPAN/2-TIP_STATION)*np.sin(np.linspace(0, np.pi/2, 10))]


def raw_height(x):
    """Construction height of the leading tangent, before incidence is applied."""
    return rig.raw_height + rig.raw_slope * (x - rig.raw_x)

# Aircraft-frame survey, separate from the pre-registration fitting jig.
survey = _data.survey
