#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5"]
# ///
"""Generates a C172 per-tail USD livery layer (*_livery.usda) as thin meshes projected
proud of the composed airframe skin (generic c172.usdc plus optional detail/airframe layers).

Usage:
    c172_livery.py <spec.json> <base_usd> [extra_usd ...] <out_livery.usda>

When two or more USD layer paths are provided (strongest first, e.g.
`c172s_airframe.usda c172.usdc`), the layers are flattened with `usdcat --flatten` so
stripes project onto rebuilt cowling/skin geometry (including NoseBowl forward of Y=1.754 m).

Supports:
- Centripetal Catmull-Rom smooth spline resampling (`smooth: true` default for >= 3 points)
  and 2D width+length subdivision so curved cowls hug tightly at ~1.2 mm standoff.
- Clean swept rudder-hinge clipping (`hinge_gap_m`, per-stripe `rudder: true/false`) so fin
  and rudder markings split crisply across the hinge gap with zero bridging or jagged drops.
- Per-element `standoff_offset_m` (registration defaults +0.5 mm proud of stripes so letters
  painted over stripes never z-fight).
- Crisp vector glyph sets (`font_style: "us_cessna"` or `"din1451"`) and `slant_direction`
  (`"aft"` swept toward tail on both sides, or `"right"` leaning right left-to-right).
- Optional `underwing_registration` projected onto the lower surface of `HighWingTrim`.
"""
import json
import math
import os
import re
import subprocess
import sys
import tempfile

STANDOFF_M = 0.0012
REG_STANDOFF_OFFSET_M = 0.0008
FIN_FLASH_STANDOFF_OFFSET_M = 0.0002
HINGE_GAP_M = 0.002
# Skin farther out than this is a wing strut crossing the stripes, not the fuselage side.
FUSELAGE_HALF_WIDTH_M = 0.6
MAX_EDGE_M = 0.025
REG_MAX_EDGE_M = 0.015

SKIN_NAMES = {
    "CabinWhite", "TailCone", "Fin", "TailServices/HingeHem",
    "CabinStripe",
    "CabinTrim",
    "CabinDark",
    "NoseCowlingWhite",
    "NoseCowlingStripe",
    "NoseCowlingIntake",
    "GearStruts",
}
NOSE_BOWL_PATHS = ("/C172/Airframe/NoseBowl/WhitePaint",)
RUDDER_PATH = "/C172/ControlSurfaces/Rudder/Surface"
WING_PATH = "/C172/Airframe/HighWingTrim"


def _arc(cx, cy, rx, ry, a0_deg, a1_deg, steps=8):
    """Sample an elliptical arc in glyph-width (0..1) x cap-height (0..1) coordinates."""
    out = []
    for k in range(steps + 1):
        a = math.radians(a0_deg + (a1_deg - a0_deg) * k / steps)
        out.append([round(cx + rx * math.cos(a), 4), round(cy + ry * math.sin(a), 4)])
    return out


def _build_us_cessna_glyphs():
    """14 CFR 45.29 / Cessna 172S aviation block capitals (square-rounded, crisp distinct digits)."""
    return {
        "-": {"radius": 0.0, "strokes": [[[0.14, 0.50], [0.86, 0.50]]]},
        "0": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.28], [0.14, 0.72]]
                + _arc(0.50, 0.72, 0.36, 0.197, 180, 0, 8)
                + [[0.86, 0.28]]
                + _arc(0.50, 0.28, 0.36, 0.197, 0, -180, 8)
            ],
        },
        "1": {
            "radius": 0.0,
            "strokes": [[[0.26, 0.76], [0.54, 0.917], [0.54, 0.083]], [[0.24, 0.083], [0.82, 0.083]]],
        },
        "2": {
            "radius": 0.0,
            "strokes": [
                _arc(0.50, 0.73, 0.35, 0.187, 168, -18, 9) + [[0.82, 0.62], [0.16, 0.10]],
                [[0.12, 0.083], [0.88, 0.083]],
            ],
        },
        "3": {
            "radius": 0.0,
            "strokes": [
                _arc(0.49, 0.73, 0.34, 0.187, 155, -90, 9) + [[0.38, 0.543]],
                [[0.38, 0.543]] + _arc(0.49, 0.313, 0.36, 0.230, 90, -155, 9),
            ],
        },
        "4": {
            "radius": 0.0,
            "strokes": [
                [[0.70, 0.083], [0.70, 0.917]],
                [[0.70, 0.917], [0.15, 0.32]],
                [[0.12, 0.32], [0.90, 0.32]],
            ],
        },
        "5": {
            "radius": 0.0,
            "strokes": [
                [[0.84, 0.917], [0.18, 0.917], [0.16, 0.55], [0.52, 0.55]]
                + _arc(0.52, 0.316, 0.35, 0.233, 90, -150, 9)
            ],
        },
        "6": {
            "radius": 0.0,
            "strokes": [
                _arc(0.52, 0.70, 0.35, 0.217, 32, 180, 7) + [[0.14, 0.30]],
                _arc(0.50, 0.30, 0.36, 0.217, 0, 360, 16),
            ],
        },
        "7": {
            "radius": 0.0,
            "strokes": [[[0.13, 0.917], [0.87, 0.917]], [[0.85, 0.90], [0.36, 0.083]]],
        },
        "8": {
            "radius": 0.0,
            "strokes": [
                _arc(0.50, 0.72, 0.32, 0.197, -90, 270, 14),
                _arc(0.50, 0.30, 0.37, 0.217, 90, -270, 14),
            ],
        },
        "9": {
            "radius": 0.0,
            "strokes": [
                _arc(0.50, 0.70, 0.36, 0.217, 0, 360, 16),
                [[0.86, 0.70]] + _arc(0.49, 0.30, 0.37, 0.217, 0, -148, 8),
            ],
        },
        "A": {
            "radius": 0.0,
            "strokes": [
                [[0.12, 0.083], [0.49, 0.917]],
                [[0.51, 0.917], [0.88, 0.083]],
                [[0.25, 0.34], [0.75, 0.34]],
            ],
        },
        "B": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.083], [0.14, 0.917], [0.54, 0.917]]
                + _arc(0.54, 0.72, 0.28, 0.197, 90, -90, 7)
                + [[0.14, 0.523]],
                [[0.56, 0.523]]
                + _arc(0.56, 0.303, 0.31, 0.220, 90, -90, 7)
                + [[0.14, 0.083]],
            ],
        },
        "C": {
            "radius": 0.0,
            "strokes": [
                _arc(0.52, 0.72, 0.35, 0.197, 25, 180, 6)
                + [[0.14, 0.28]]
                + _arc(0.52, 0.28, 0.35, 0.197, 180, 335, 6)
            ],
        },
        "D": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.083], [0.14, 0.917], [0.46, 0.917]]
                + _arc(0.46, 0.67, 0.41, 0.247, 90, 0, 6)
                + [[0.87, 0.33]]
                + _arc(0.46, 0.33, 0.41, 0.247, 0, -90, 6)
                + [[0.14, 0.083]]
            ],
        },
        "E": {
            "radius": 0.0,
            "strokes": [[[0.86, 0.917], [0.14, 0.917], [0.14, 0.083], [0.86, 0.083]], [[0.14, 0.51], [0.74, 0.51]]],
        },
        "F": {
            "radius": 0.0,
            "strokes": [[[0.14, 0.083], [0.14, 0.917], [0.86, 0.917]], [[0.14, 0.51], [0.74, 0.51]]],
        },
        "G": {
            "radius": 0.0,
            "strokes": [
                _arc(0.52, 0.72, 0.35, 0.197, 25, 180, 6)
                + [[0.14, 0.28]]
                + _arc(0.52, 0.28, 0.35, 0.197, 180, 360, 7)
                + [[0.87, 0.47], [0.54, 0.47]]
            ],
        },
        "H": {
            "radius": 0.0,
            "strokes": [[[0.14, 0.083], [0.14, 0.917]], [[0.86, 0.083], [0.86, 0.917]], [[0.14, 0.51], [0.86, 0.51]]],
        },
        "I": {
            "radius": 0.0,
            "strokes": [[[0.50, 0.083], [0.50, 0.917]], [[0.24, 0.917], [0.76, 0.917]], [[0.24, 0.083], [0.76, 0.083]]],
        },
        "J": {
            "radius": 0.0,
            "strokes": [[[0.80, 0.917], [0.80, 0.30]] + _arc(0.47, 0.30, 0.33, 0.217, 0, -165, 8)],
        },
        "K": {
            "radius": 0.0,
            "strokes": [[[0.14, 0.083], [0.14, 0.917]], [[0.86, 0.917], [0.16, 0.46]], [[0.38, 0.60], [0.88, 0.083]]],
        },
        "L": {"radius": 0.0, "strokes": [[[0.14, 0.917], [0.14, 0.083], [0.86, 0.083]]]},
        "M": {
            "radius": 0.0,
            "strokes": [
                [[0.12, 0.083], [0.12, 0.917]],
                [[0.13, 0.90], [0.50, 0.30], [0.87, 0.90]],
                [[0.88, 0.083], [0.88, 0.917]],
            ],
        },
        "N": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.083], [0.14, 0.917]],
                [[0.16, 0.90], [0.84, 0.10]],
                [[0.86, 0.083], [0.86, 0.917]],
            ],
        },
        "O": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.28], [0.14, 0.72]]
                + _arc(0.50, 0.72, 0.36, 0.197, 180, 0, 8)
                + [[0.86, 0.28]]
                + _arc(0.50, 0.28, 0.36, 0.197, 0, -180, 8)
            ],
        },
        "P": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.083], [0.14, 0.917], [0.56, 0.917]]
                + _arc(0.56, 0.685, 0.31, 0.232, 90, -90, 8)
                + [[0.14, 0.453]]
            ],
        },
        "Q": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.28], [0.14, 0.72]]
                + _arc(0.50, 0.72, 0.36, 0.197, 180, 0, 8)
                + [[0.86, 0.28]]
                + _arc(0.50, 0.28, 0.36, 0.197, 0, -180, 8),
                [[0.58, 0.28], [0.90, 0.06]],
            ],
        },
        "R": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.083], [0.14, 0.917], [0.55, 0.917]]
                + _arc(0.55, 0.695, 0.31, 0.222, 90, -90, 8)
                + [[0.14, 0.473]],
                [[0.54, 0.473], [0.87, 0.083]],
            ],
        },
        "S": {
            "radius": 0.0,
            "strokes": [
                _arc(0.50, 0.725, 0.34, 0.192, 22, 265, 10)
                + [[0.50, 0.525]]
                + _arc(0.50, 0.305, 0.36, 0.222, 95, -158, 10)
            ],
        },
        "T": {
            "radius": 0.0,
            "strokes": [[[0.12, 0.917], [0.88, 0.917]], [[0.50, 0.917], [0.50, 0.083]]],
        },
        "U": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.917], [0.14, 0.32]]
                + _arc(0.50, 0.32, 0.36, 0.237, 180, 360, 8)
                + [[0.86, 0.917]]
            ],
        },
        "V": {
            "radius": 0.0,
            "strokes": [[[0.12, 0.917], [0.49, 0.083]], [[0.51, 0.083], [0.88, 0.917]]],
        },
        "W": {
            "radius": 0.0,
            "strokes": [
                [[0.09, 0.917], [0.28, 0.083]],
                [[0.29, 0.10], [0.50, 0.62], [0.71, 0.10]],
                [[0.72, 0.083], [0.91, 0.917]],
            ],
        },
        "X": {
            "radius": 0.0,
            "strokes": [[[0.14, 0.083], [0.86, 0.917]], [[0.14, 0.917], [0.86, 0.083]]],
        },
        "Y": {
            "radius": 0.0,
            "strokes": [[[0.13, 0.917], [0.50, 0.48], [0.87, 0.917]], [[0.50, 0.48], [0.50, 0.083]]],
        },
        "Z": {
            "radius": 0.0,
            "strokes": [
                [[0.14, 0.917], [0.86, 0.917]],
                [[0.84, 0.90], [0.16, 0.10]],
                [[0.14, 0.083], [0.86, 0.083]],
            ],
        },
    }


def _build_din1451_glyphs():
    """German upright DIN 1451 / LuftVZO Anlage 1 block capitals with crisp geometric arcs."""
    g = _build_us_cessna_glyphs()
    # DIN 1451 specifics: crisp geometric semicircular bowls, clean serifless I/1, sharp B waist.
    g["-"] = {"radius": 0.0, "strokes": [[[0.16, 0.50], [0.84, 0.50]]]}
    g["1"] = {"radius": 0.0, "strokes": [[[0.26, 0.72], [0.58, 0.917], [0.58, 0.083]]]}
    g["I"] = {"radius": 0.0, "strokes": [[[0.50, 0.083], [0.50, 0.917]]]}
    g["B"] = {
        "radius": 0.0,
        "strokes": [
            [[0.14, 0.083], [0.14, 0.917], [0.56, 0.917]]
            + _arc(0.56, 0.725, 0.27, 0.192, 90, -90, 8)
            + [[0.14, 0.533]],
            [[0.56, 0.533]]
            + _arc(0.56, 0.308, 0.31, 0.225, 90, -90, 8)
            + [[0.14, 0.083]],
        ],
    }
    g["C"] = {
        "radius": 0.0,
        "strokes": [
            _arc(0.51, 0.69, 0.36, 0.227, 22, 180, 7)
            + [[0.15, 0.31]]
            + _arc(0.51, 0.31, 0.36, 0.227, 180, 338, 7)
        ],
    }
    g["D"] = {
        "radius": 0.0,
        "strokes": [
            [[0.14, 0.083], [0.14, 0.917], [0.48, 0.917]]
            + _arc(0.48, 0.66, 0.38, 0.257, 90, 0, 7)
            + [[0.86, 0.34]]
            + _arc(0.48, 0.34, 0.38, 0.257, 0, -90, 7)
            + [[0.14, 0.083]]
        ],
    }
    g["E"] = {
        "radius": 0.0,
        "strokes": [[[0.86, 0.917], [0.14, 0.917], [0.14, 0.083], [0.86, 0.083]], [[0.14, 0.52], [0.76, 0.52]]],
    }
    g["J"] = {
        "radius": 0.0,
        "strokes": [[[0.82, 0.917], [0.82, 0.31]] + _arc(0.48, 0.31, 0.34, 0.227, 0, -165, 8)],
    }
    return g


GLYPH_STYLES = {
    "us_cessna": _build_us_cessna_glyphs(),
    "din1451": _build_din1451_glyphs(),
}
DEFAULT_GLYPHS = GLYPH_STYLES["us_cessna"]

DEFAULT_WIDTH_SCALE = {
    "us_cessna": {"-": 0.58, "I": 0.45, "1": 0.68},
    "din1451": {"-": 0.52, "I": 0.35, "1": 0.62},
}


def fit(anchors, photo_side="port"):
    """Least-squares 2D similarity mapping photo (u, v) px to model (y, z) metres."""
    sign_y = 1.0 if photo_side == "starboard" else -1.0
    p = [complex(a["px"][0], -a["px"][1]) for a in anchors]
    q = [complex(sign_y * a["model_yz"][0], a["model_yz"][1]) for a in anchors]
    pm, qm = sum(p) / len(p), sum(q) / len(q)
    a = sum((qq - qm) * (pp - pm).conjugate() for pp, qq in zip(p, q)) / sum(
        abs(pp - pm) ** 2 for pp in p
    )
    b = qm - a * pm
    return lambda u, v: ((lambda r: (sign_y * r.real, r.imag))(a * complex(u, -v) + b)), abs(a)


def load_composed_usda_text(usd_paths):
    """Flatten one or more USD layers (strongest first) via usdcat --flatten."""
    if len(usd_paths) == 1 and usd_paths[0].endswith(".usda"):
        with open(usd_paths[0]) as handle:
            raw = handle.read()
        if "subLayers" not in raw:
            return raw
    with tempfile.TemporaryDirectory() as tmpdir:
        if len(usd_paths) == 1:
            src = os.path.abspath(usd_paths[0])
        else:
            src = os.path.join(tmpdir, "composed.usda")
            layers = ", ".join(f"@{os.path.abspath(p)}@" for p in usd_paths)
            with open(src, "w") as handle:
                handle.write(f'#usda 1.0\n(\n    subLayers = [{layers}]\n)\n')
        flat = os.path.join(tmpdir, "flat.usda")
        subprocess.run(["/usr/bin/usdcat", "--flatten", src, "-o", flat], check=True)
        with open(flat) as handle:
            return handle.read()


def _extract_array_block(body, prefix):
    m = re.search(prefix + r"\s*=\s*\[(.*?)\]", body, re.S)
    return m.group(1) if m else None


def parse_meshes(usd_paths):
    """Parse all active Mesh prims from flattened USD into path -> (pts, nrm, tris, translate)."""
    text = load_composed_usda_text(usd_paths)
    tup_re = re.compile(r"\(([-\de.+]+),\s*([-\de.+]+),\s*([-\de.+]+)\)")
    int_re = re.compile(r"-?\d+")
    tr_re = re.compile(r"double3\s+xformOp:translate\s*=\s*" + tup_re.pattern)
    def_re = re.compile(r'def\s+(?:(\w+)\s+)?"([^"]+)"')

    # Brace-balanced scan tracking prim path and cumulative translation.
    out = {}
    pos, n = 0, len(text)
    stack = []  # (path, translate_tuple, active)

    while pos < n:
        m = def_re.search(text, pos)
        if not m:
            break
        # Close any prims whose closing brace appeared before m.start().
        seg_before = text[pos : m.start()]
        for ch in seg_before:
            if ch == "}":
                if stack:
                    stack.pop()
        kind, name = m.group(1) or "", m.group(2)
        # Find opening brace of this prim body, checking metadata parens for active = false.
        brace = text.find("{", m.end())
        if brace < 0:
            break
        header = text[m.end() : brace]
        is_active = "active = false" not in header and (not stack or stack[-1][2])
        parent_path = stack[-1][0] if stack else ""
        parent_t = stack[-1][1] if stack else (0.0, 0.0, 0.0)
        full_path = f"{parent_path}/{name}"

        # Find matching closing brace for this prim if Mesh, or push onto stack.
        depth, i = 1, brace + 1
        while i < n and depth > 0:
            c = text[i]
            if c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
            i += 1
        body = text[brace + 1 : i - 1]

        # Only look at this prim's own local translate (before first nested `def `).
        first_child = body.find("def ")
        own_body = body if first_child < 0 else body[:first_child]
        tr = tr_re.search(own_body)
        if tr and name not in ("C172", "Airframe", "ControlSurfaces"):
            lt = tuple(map(float, tr.groups()))
            cur_t = tuple(a + b for a, b in zip(parent_t, lt))
        else:
            cur_t = parent_t

        if kind == "Mesh":
            if is_active and not name.startswith("Livery"):
                pts_raw = _extract_array_block(own_body, r"point3f\[\]\s+points")
                cnt_raw = _extract_array_block(own_body, r"int\[\]\s+faceVertexCounts")
                idx_raw = _extract_array_block(own_body, r"int\[\]\s+faceVertexIndices")
                if pts_raw and cnt_raw and idx_raw:
                    pts = [tuple(map(float, x)) for x in tup_re.findall(pts_raw)]
                    nrm_raw = _extract_array_block(own_body, r"normal3f\[\]\s+normals")
                    nrm = [tuple(map(float, x)) for x in tup_re.findall(nrm_raw)] if nrm_raw else []
                    cnt = [int(x) for x in int_re.findall(cnt_raw)]
                    idx = [int(x) for x in int_re.findall(idx_raw)]
                    tris, c = [], 0
                    for nv in cnt:
                        f = idx[c : c + nv]
                        c += nv
                        tris += [(f[0], f[j], f[j + 1]) for j in range(1, nv - 1)]
                    world_pts = [tuple(a + b for a, b in zip(p, cur_t)) for p in pts]
                    out[full_path] = (world_pts, nrm, tris, cur_t)
            pos = i
        else:
            stack.append((full_path, cur_t, is_active))
            pos = brace + 1
    return out


def _is_airframe_skin(path):
    if path in NOSE_BOWL_PATHS:
        return True
    if path.startswith("/C172/Airframe/"):
        tail = path[len("/C172/Airframe/") :]
        if tail in SKIN_NAMES or (tail.startswith("Doors/") and tail.endswith("/CabinStripe")):
            return True
    return False


class RudderHinge:
    """Exact piecewise-linear rudder leading-edge silhouette y_hinge(z) from Rudder triangles."""

    def __init__(self, rudder_mesh, samples=80):
        pts, _, tris, _ = rudder_mesh
        self.z_min = min(p[2] for p in pts)
        self.z_max = max(p[2] for p in pts)
        edges = []
        for a, b, c in tris:
            for u, v in ((a, b), (b, c), (c, a)):
                pu, pv = pts[u], pts[v]
                if pu[2] != pv[2]:
                    edges.append((pu, pv) if pu[2] < pv[2] else (pv, pu))
        self.zs = []
        self.ys = []
        for k in range(samples + 1):
            z = self.z_min + (self.z_max - self.z_min) * k / samples
            best_y = None
            for p0, p1 in edges:
                if p0[2] <= z <= p1[2]:
                    t = (z - p0[2]) / (p1[2] - p0[2])
                    y = p0[1] + t * (p1[1] - p0[1])
                    if best_y is None or y > best_y:
                        best_y = y
            if best_y is not None:
                self.zs.append(z)
                self.ys.append(best_y)

    def y_hinge(self, z):
        if not self.zs:
            return -5.20
        if z <= self.zs[0]:
            return self.ys[0]
        if z >= self.zs[-1]:
            return self.ys[-1]
        # Binary search in sorted self.zs
        lo, hi = 0, len(self.zs) - 1
        while hi - lo > 1:
            mid = (lo + hi) // 2
            if self.zs[mid] <= z:
                lo = mid
            else:
                hi = mid
        t = (z - self.zs[lo]) / (self.zs[hi] - self.zs[lo] or 1.0)
        return self.ys[lo] + t * (self.ys[hi] - self.ys[lo])


class Caster:
    """Rays along +x or -x against airframe and rudder skin, binned on a (y, z) grid."""

    def __init__(self, meshes):
        self.cell = 0.05
        self.airframe_grid = {}
        self.rudder_grid = {}
        for path, (pts, nrm, tris, _) in meshes.items():
            if path == RUDDER_PATH:
                grid = self.rudder_grid
            elif _is_airframe_skin(path):
                grid = self.airframe_grid
            else:
                continue
            for tri in tris:
                ys = [pts[i][1] for i in tri]
                zs = [pts[i][2] for i in tri]
                for gy in range(math.floor(min(ys) / self.cell), math.floor(max(ys) / self.cell) + 1):
                    for gz in range(math.floor(min(zs) / self.cell), math.floor(max(zs) / self.cell) + 1):
                        grid.setdefault((gy, gz), []).append((path, pts, nrm, tri))

    def _cast_grid(self, grid, y, z, side, min_x_signed):
        best = None
        for path, pts, nrm, tri in grid.get((math.floor(y / self.cell), math.floor(z / self.cell)), []):
            (ay, az), (by, bz), (cy, cz) = [(pts[i][1], pts[i][2]) for i in tri]
            det = (by - ay) * (cz - az) - (cy - ay) * (bz - az)
            if abs(det) < 1e-14:
                continue
            l1 = ((y - ay) * (cz - az) - (cy - ay) * (z - az)) / det
            l2 = ((by - ay) * (z - az) - (y - ay) * (bz - az)) / det
            l0 = 1.0 - l1 - l2
            if min(l0, l1, l2) < -1e-7:
                continue
            x = l0 * pts[tri[0]][0] + l1 * pts[tri[1]][0] + l2 * pts[tri[2]][0]
            if x * side < min_x_signed or abs(x) > FUSELAGE_HALF_WIDTH_M:
                continue
            e1 = [pts[tri[1]][k] - pts[tri[0]][k] for k in range(3)]
            e2 = [pts[tri[2]][k] - pts[tri[0]][k] for k in range(3)]
            gn = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ]
            # Prefer outward-facing triangles when double-sided coplanar twins exist.
            outward = gn[0] * side >= -1e-9
            score = (x * side, 1 if outward else 0)
            if best is not None and score <= best[3]:
                continue
            if nrm:
                n = [
                    l0 * nrm[tri[0]][k] + l1 * nrm[tri[1]][k] + l2 * nrm[tri[2]][k]
                    for k in range(3)
                ]
            else:
                n = gn
            ln = math.sqrt(sum(c * c for c in n)) or 1.0
            n = [c / ln for c in n]
            if n[0] * side < 0:
                n = [-c for c in n]
            best = (x, n, path, score)
        return best[:3] if best is not None else None

    def cast(self, y, z, side, target="airframe"):
        """Outermost skin hit at (y, z) on `side` (-1 port, +1 starboard)."""
        # Fin/rudder in c172.usdc sits ~11 mm to port (trailing edge x ~ -0.014 m), so allow
        # x*side >= -0.035 in the empennage while keeping x*side > 0.02 on the wider fuselage.
        min_x = -0.035 if (y < -4.2 and z > 0.0) or target == "rudder" else 0.0
        if target == "rudder":
            return self._cast_grid(self.rudder_grid, y, z, side, min_x)
        return self._cast_grid(self.airframe_grid, y, z, side, min_x)


class WingCaster:
    """Vertical rays (+Z from below) against HighWingTrim for underwing registrations."""

    def __init__(self, meshes):
        self.cell = 0.08
        self.grid = {}
        if WING_PATH not in meshes:
            return
        pts, nrm, tris, _ = meshes[WING_PATH]
        for tri in tris:
            xs = [pts[i][0] for i in tri]
            ys = [pts[i][1] for i in tri]
            for gx in range(math.floor(min(xs) / self.cell), math.floor(max(xs) / self.cell) + 1):
                for gy in range(math.floor(min(ys) / self.cell), math.floor(max(ys) / self.cell) + 1):
                    self.grid.setdefault((gx, gy), []).append((pts, nrm, tri))

    def cast_under(self, x, y):
        """Lowest (outermost underside) hit on HighWingTrim at (x, y), with downward normal."""
        best = None
        for pts, nrm, tri in self.grid.get((math.floor(x / self.cell), math.floor(y / self.cell)), []):
            (ax, ay), (bx, by), (cx, cy) = [(pts[i][0], pts[i][1]) for i in tri]
            det = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
            if abs(det) < 1e-14:
                continue
            l1 = ((x - ax) * (cy - ay) - (cx - ax) * (y - ay)) / det
            l2 = ((bx - ax) * (y - ay) - (x - ax) * (by - ay)) / det
            l0 = 1.0 - l1 - l2
            if min(l0, l1, l2) < -1e-7:
                continue
            z = l0 * pts[tri[0]][2] + l1 * pts[tri[1]][2] + l2 * pts[tri[2]][2]
            e1 = [pts[tri[1]][k] - pts[tri[0]][k] for k in range(3)]
            e2 = [pts[tri[2]][k] - pts[tri[0]][k] for k in range(3)]
            gn = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ]
            downward = gn[2] < -1e-9
            score = (-z, 1 if downward else 0)
            if best is not None and score <= best[2]:
                continue
            if nrm:
                n = [
                    l0 * nrm[tri[0]][k] + l1 * nrm[tri[1]][k] + l2 * nrm[tri[2]][k]
                    for k in range(3)
                ]
            else:
                n = gn
            ln = math.sqrt(sum(c * c for c in n)) or 1.0
            n = [c / ln for c in n]
            if n[2] > 0:
                n = [-c for c in n]
            best = (z, n, score)
        return best[:2] if best is not None else None


def catmull_rom_2d(knots, samples_per_seg=10, alpha=0.5):
    """Centripetal Catmull-Rom spline (alpha=0.5) avoiding overshoot on uneven 2D knots."""
    pts = [tuple(p) for p in knots]
    m = len(pts)
    if m < 3:
        return pts
    p_start = (2.0 * pts[0][0] - pts[1][0], 2.0 * pts[0][1] - pts[1][1])
    p_end = (2.0 * pts[-1][0] - pts[-2][0], 2.0 * pts[-1][1] - pts[-2][1])
    ext = [p_start] + pts + [p_end]
    out = []
    for i in range(m - 1):
        p0, p1, p2, p3 = ext[i], ext[i + 1], ext[i + 2], ext[i + 3]
        t0 = 0.0
        t1 = t0 + max(math.dist(p1, p0), 1e-9) ** alpha
        t2 = t1 + max(math.dist(p2, p1), 1e-9) ** alpha
        t3 = t2 + max(math.dist(p3, p2), 1e-9) ** alpha
        for s in range(samples_per_seg):
            t = t1 + (t2 - t1) * s / samples_per_seg
            a1 = (
                (t1 - t) / (t1 - t0) * p0[0] + (t - t0) / (t1 - t0) * p1[0],
                (t1 - t) / (t1 - t0) * p0[1] + (t - t0) / (t1 - t0) * p1[1],
            )
            a2 = (
                (t2 - t) / (t2 - t1) * p1[0] + (t - t1) / (t2 - t1) * p2[0],
                (t2 - t) / (t2 - t1) * p1[1] + (t - t1) / (t2 - t1) * p2[1],
            )
            a3 = (
                (t3 - t) / (t3 - t2) * p2[0] + (t - t2) / (t3 - t2) * p3[0],
                (t3 - t) / (t3 - t2) * p2[1] + (t - t2) / (t3 - t2) * p3[1],
            )
            b1 = (
                (t2 - t) / (t2 - t0) * a1[0] + (t - t0) / (t2 - t0) * a2[0],
                (t2 - t) / (t2 - t0) * a1[1] + (t - t0) / (t2 - t0) * a2[1],
            )
            b2 = (
                (t3 - t) / (t3 - t1) * a2[0] + (t - t1) / (t3 - t1) * a3[0],
                (t3 - t) / (t3 - t1) * a2[1] + (t - t1) / (t3 - t1) * a3[1],
            )
            out.append(
                (
                    (t2 - t) / (t2 - t1) * b1[0] + (t - t1) / (t2 - t1) * b2[0],
                    (t2 - t) / (t2 - t1) * b1[1] + (t - t1) / (t2 - t1) * b2[1],
                )
            )
    out.append(pts[-1])
    return out


def resample(line, n):
    """`n` points spaced evenly by arc length along a 2D polyline."""
    acc = [0.0]
    for p, q in zip(line, line[1:]):
        acc.append(acc[-1] + math.dist(p, q))
    out, j = [], 0
    for k in range(n):
        target = acc[-1] * k / (n - 1)
        while j < len(acc) - 2 and acc[j + 1] < target:
            j += 1
        span = acc[j + 1] - acc[j] or 1.0
        t = (target - acc[j]) / span
        out.append((line[j][0] + (line[j + 1][0] - line[j][0]) * t, line[j][1] + (line[j + 1][1] - line[j][1]) * t))
    return out


def strip(upper, lower, max_edge=MAX_EDGE_M, smooth=True):
    """2D triangles of the band between two boundaries, smoothed and subdivided along & across."""
    if smooth:
        if len(upper) >= 3:
            upper = catmull_rom_2d(upper)
        if len(lower) >= 3:
            lower = catmull_rom_2d(lower)
    length = max(sum(math.dist(p, q) for p, q in zip(e, e[1:])) for e in (upper, lower))
    n_along = max(2, math.ceil(length / max_edge) + 1)
    up, lo = resample(upper, n_along), resample(lower, n_along)
    max_w = max(math.dist(u, l) for u, l in zip(up, lo))
    n_across = max(1, math.ceil(max_w / max_edge))
    rows = []
    for r in range(n_across + 1):
        v = r / n_across
        rows.append([(u[0] + (l[0] - u[0]) * v, u[1] + (l[1] - u[1]) * v) for u, l in zip(up, lo)])
    tris = []
    for r0, r1 in zip(rows, rows[1:]):
        for a, b, c, d in zip(r0, r0[1:], r1[1:], r1):
            for tri in ((a, b, c), (a, c, d)):
                area = (tri[1][0] - tri[0][0]) * (tri[2][1] - tri[0][1]) - (
                    tri[2][0] - tri[0][0]
                ) * (tri[1][1] - tri[0][1])
                if abs(area) > 1e-10:
                    tris.append(tri)
    return tris


def fillet(points, radius):
    if radius <= 0 or len(points) < 3:
        return points
    out = [points[0]]
    for a, b, c in zip(points, points[1:], points[2:]):
        u = (a[0] - b[0], a[1] - b[1])
        v = (c[0] - b[0], c[1] - b[1])
        lu, lv = math.hypot(*u), math.hypot(*v)
        if lu < 1e-9 or lv < 1e-9:
            continue
        d = min(radius, lu / 2, lv / 2)
        p0 = (b[0] + u[0] / lu * d, b[1] + u[1] / lu * d)
        p2 = (b[0] + v[0] / lv * d, b[1] + v[1] / lv * d)
        for k in range(5):
            t = k / 4
            out.append(
                (
                    (1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * b[0] + t * t * p2[0],
                    (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * b[1] + t * t * p2[1],
                )
            )
    out.append(points[-1])
    return out


def glyph_strokes(glyph):
    if "strokes" in glyph:
        return glyph["strokes"]
    return [glyph["stroke"]]


def _stroke_ribbon(pts, half_w):
    """Continuous mitered ribbon (upper_pts, lower_pts) along a polyline, avoiding corner gaps."""
    clean = [pts[0]]
    for p in pts[1:]:
        if math.dist(p, clean[-1]) > 1e-6:
            clean.append(p)
    if len(clean) < 2:
        return []
    closed = math.dist(clean[0], clean[-1]) < 1e-4 and len(clean) >= 4
    if closed:
        clean = clean[:-1]
    n = len(clean)
    segs = []
    for i in range(n if closed else n - 1):
        a, b = clean[i], clean[(i + 1) % n]
        dx, dy = b[0] - a[0], b[1] - a[1]
        ln = math.hypot(dx, dy)
        if ln > 1e-9:
            segs.append((dx / ln, dy / ln))
    if not segs:
        return []
    left_pts, right_pts = [], []
    count = n + 1 if closed else n
    for idx in range(count):
        i = idx % n
        p = clean[i]
        if not closed and i == 0:
            ux, uy = segs[0]
            nx, ny = -uy * half_w, ux * half_w
            p_ext = (p[0] - ux * half_w * 0.85, p[1] - uy * half_w * 0.85)
            left_pts.append((p_ext[0] + nx, p_ext[1] + ny))
            right_pts.append((p_ext[0] - nx, p_ext[1] - ny))
        elif not closed and i == n - 1:
            ux, uy = segs[-1]
            nx, ny = -uy * half_w, ux * half_w
            p_ext = (p[0] + ux * half_w * 0.85, p[1] + uy * half_w * 0.85)
            left_pts.append((p_ext[0] + nx, p_ext[1] + ny))
            right_pts.append((p_ext[0] - nx, p_ext[1] - ny))
        else:
            u0x, u0y = segs[(i - 1) % len(segs)]
            u1x, u1y = segs[i % len(segs)]
            n0x, n0y = -u0y, u0x
            n1x, n1y = -u1y, u1x
            bx, by = n0x + n1x, n0y + n1y
            bl = math.hypot(bx, by)
            if bl < 1e-4:
                mx, my = n0x * half_w, n0y * half_w
            else:
                bx, by = bx / bl, by / bl
                denom = max(bx * n0x + by * n0y, 0.45)
                scale = min(half_w / denom, half_w * 1.8)
                mx, my = bx * scale, by * scale
            left_pts.append((p[0] + mx, p[1] + my))
            right_pts.append((p[0] - mx, p[1] - my))
    cap = lambda x, y: (x, min(1.0, max(0.0, y)))
    return [([cap(*p) for p in left_pts], [cap(*p) for p in right_pts])]


def glyph_ribbons(ch, width_h, stroke_h, glyphs):
    """Stroke ribbons of one glyph in cap-height units (x right, y up), unslanted."""
    entry = glyphs[ch]
    radius = entry.get("radius", 0.0)
    out = []
    for raw_stroke in glyph_strokes(entry):
        line = [(x * width_h, y) for x, y in raw_stroke]
        pts = fillet(line, radius)
        out.extend(_stroke_ribbon(pts, stroke_h / 2.0))
    return out


def _char_layout(reg, style_name):
    text = reg["text"]
    base_w = reg["glyph_width_h"]
    gap = reg["gap_h"]
    overrides = reg.get("char_width_overrides", {})
    scales = DEFAULT_WIDTH_SCALE.get(style_name, {})
    widths = []
    for ch in text:
        if ch in overrides:
            widths.append(overrides[ch])
        elif ch in scales:
            widths.append(base_w * scales[ch])
        else:
            widths.append(base_w)
    xs, cur = [], 0.0
    for w in widths:
        xs.append(cur)
        cur += w + gap
    total_w = cur - gap if widths else 0.0
    return xs, widths, total_w


def _resolve_glyphs(spec, reg):
    style = reg.get("font_style", "us_cessna")
    glyphs = dict(GLYPH_STYLES.get(style, DEFAULT_GLYPHS))
    # Only apply spec["glyphs"] overrides if they match or font_style wasn't explicitly changed
    # away from custom traces; specs can still override any individual glyph explicitly.
    for key, val in spec.get("glyphs", {}).items():
        if isinstance(val, dict) and ("stroke" in val or "strokes" in val):
            glyphs[key] = val
    return style, glyphs


def block_intervals(contours, width):
    """Scan a 200 by 300 unit block letter into non-overlapping paint strips.

    Horizontal strokes have square ends. Each bend is a quadratic with its
    own control point. Slanting a round outside corner makes its two radii
    unequal in stencil coordinates, reversed on the opposite flank.
    """
    edges = []
    levels = set()
    for loop in contours:
        prev = loop[0]
        for element in loop[1:] + loop[:1]:
            end = element[:2]
            samples = [end]
            if len(element) == 4:
                ctrl = element[2:]
                samples = [
                    tuple((1-t)**2 * a + 2*t*(1-t) * b + t*t * c
                          for a, b, c in zip(prev, ctrl, end))
                    for t in (j / 9 for j in range(1, 10))
                ]
            for pt in samples:
                if abs(pt[1] - prev[1]) > 1e-7:
                    edges.append((prev, pt))
                levels.add(round(pt[1], 6))
                prev = pt

    def crossing(edge, y):
        (x0, y0), (x1, y1) = edge
        x = x0 + (y - y0) / (y1 - y0) * (x1 - x0)
        return x * width / 200, 1 - y / 300

    heights = sorted(levels)
    for top, bottom in zip(heights, heights[1:]):
        mid = (top + bottom) / 2
        active = [e for e in edges if (e[0][1] < mid) != (e[1][1] < mid)]
        active.sort(key=lambda e: crossing(e, mid))
        if len(active) % 2:
            raise ValueError("unclosed stencil")
        for left, right in zip(active[::2], active[1::2]):
            yield tuple([crossing(left, y), crossing(right, y)] for y in (top, bottom))


def measured_letters(reg, spec, side, marks):
    """Map each complete stencil, including counters, into its measured sheet frame."""
    result = []
    for char in reg["text"]:
        glyph = marks[char]
        matrix = glyph["stencil_to_yz"]
        key = char + ("_port" if side < 0 else "_starboard")
        paths = glyph.get("contours", spec["stencils"].get(key, spec["stencils"][char]))
        for pair in block_intervals(paths, 200):
            result.append(tuple([
                tuple(a*x + b*(1-y)*300 + origin for a, b, origin in matrix)
                for x, y in line
            ] for line in pair))
    return result


def registration(to_model, side, reg, spec):
    """Glyph ribbons as (upper, lower) edges in model (y, z), reading left to right as seen."""
    if "center_yz" in reg:
        yc, zc = reg["center_yz"]
    else:
        box = reg["box_px"]
        (y0, z0), (y1, z1) = to_model(box[0], box[1]), to_model(box[2], box[3])
        yc, zc = (y0 + y1) / 2.0, (z0 + z1) / 2.0
    h = reg["cap_height_m"]
    slant = reg.get("slant", 0.0)
    slant_dir = reg.get("slant_direction", "aft")
    # Registration stencils on opposite flanks have independently measured origins.
    if side < 0:
        dy, dz = reg.get("port_offset_yz", (0.0, 0.0))
        yc, zc = yc + dy, zc + dz
        # The two hand-applied rows have the same cap height and glyphs.
        # Measure the pitch and the baseline on each side separately.
        reg = dict(reg, gap_h=reg.get("port_gap_h", reg["gap_h"]),
                   baseline_slope=reg.get("port_baseline_slope", reg.get("baseline_slope", 0.0)))
    style, glyphs = _resolve_glyphs(spec, reg)
    xs, widths, total_w = _char_layout(reg, style)
    polys = []

    def place(gx, gy, x0):
        x_centered = (x0 + gx) - total_w / 2.0
        # "aft": top leans toward -Y (tail) on BOTH sides (standard Cessna factory slant).
        # "right": top leans right when read left-to-right on either side.
        shear_y = -(gy - 0.5) * slant * h if slant_dir == "aft" else side * (gy - 0.5) * slant * h
        station = side * x_centered * h
        return yc + station + shear_y, zc + (gy - 0.5) * h + station * reg.get("baseline_slope", 0.0)

    for ch, x0, w in zip(reg["text"], xs, widths):
        blocks = spec.get("stencils", {})
        stencil = blocks.get(ch + ("_port" if side < 0 else "_starboard"), blocks.get(ch))
        ribbons = (block_intervals(stencil, w) if stencil else
                   glyph_ribbons(ch, w, reg["stroke_h"], glyphs))
        for upper, lower in ribbons:
            polys.append(([place(x, y, x0) for x, y in upper], [place(x, y, x0) for x, y in lower]))
    return polys


def underwing_registration_polys(uwing, wing_side, spec):
    """Glyph ribbons in model (x, y) on the lower wing surface (port=-1 or starboard=+1)."""
    xc, yc = uwing["center_xy"]
    h = uwing["cap_height_m"]
    slant = uwing.get("slant", 0.0)
    top_dir = 1.0 if uwing.get("top_towards", "leading_edge") == "leading_edge" else -1.0
    # Viewing from below (+Z) with leading edge (+Y) at top: left-to-right runs toward -X!
    # On port wing (-X): inboard -> outboard runs toward -X (step_x = -1).
    # On starboard wing (+X): outboard -> inboard runs toward -X (step_x = -1).
    default_dir = "inboard_to_outboard" if wing_side < 0 else "outboard_to_inboard"
    read_dir = uwing.get("reading_direction", default_dir)
    if read_dir == "inboard_to_outboard":
        step_x = float(wing_side)
    else:
        step_x = float(-wing_side)
    style, glyphs = _resolve_glyphs(spec, uwing)
    xs, widths, total_w = _char_layout(uwing, style)
    polys = []

    def place(gx, gy, x0):
        s = (x0 + gx + (gy - 0.5) * slant) - total_w / 2.0
        return (xc + step_x * s * h, yc + top_dir * (gy - 0.5) * h)

    for ch, x0, w in zip(uwing["text"], xs, widths):
        for upper, lower in glyph_ribbons(ch, w, uwing["stroke_h"], glyphs):
            polys.append(([place(x, y, x0) for x, y in upper], [place(x, y, x0) for x, y in lower]))
    return polys


def outline(item, to_model):
    if "upper_yz" in item and "lower_yz" in item:
        return ([tuple(p) for p in item["upper_yz"]], [tuple(p) for p in item["lower_yz"]])
    u0, v0, k = item["crop_px"]
    return tuple([to_model(u0 + x * k, v0 + y * k) for x, y in item[e]] for e in ("upper", "lower"))


def _clip_poly_2d(poly, fn):
    """Sutherland-Hodgman clip of a 2D polygon keeping vertices with fn(p) >= 0."""
    if len(poly) < 3:
        return []
    out = []
    n = len(poly)
    for i in range(n):
        a = poly[i]
        b = poly[(i + 1) % n]
        fa, fb = fn(a), fn(b)
        if fa >= 0.0:
            out.append(a)
            if fb < 0.0:
                t = fa / (fa - fb)
                out.append((a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])))
        elif fb >= 0.0:
            t = fa / (fa - fb)
            out.append((a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])))
    return out


def _fan_2d(poly):
    if len(poly) < 3:
        return []
    clean = [poly[0]]
    for p in poly[1:]:
        if math.dist(p, clean[-1]) > 1e-6:
            clean.append(p)
    if len(clean) > 1 and math.dist(clean[0], clean[-1]) <= 1e-6:
        clean.pop()
    if len(clean) < 3:
        return []
    tris = []
    for i in range(1, len(clean) - 1):
        a, b, c = clean[0], clean[i], clean[i + 1]
        area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
        if abs(area) > 1e-10:
            tris.append((a, b, c))
    return tris


def title_strokes():
    """Separate strokes for a sloping hand with a wide capital and short lowercase."""
    return {
        "S": [[(.87, .77), (.80, .92), (.54, .92), (.38, .81), (.40, .65),
               (.77, .41), (.82, .28), (.72, .14), (.43, .06), (.07, .12), (.02, .27)]],
        "k": [[(.09, .20), (.09, .93)], [(.76, .60), (.32, .46), (.18, .38), (.71, .17), (.99, .24)]],
        "y": [[(.08, .57), (.45, .24)], [(.93, .58), (.37, .04), (.19, .01)]],
        "h": [[(.10, .20), (.10, .94)],
              [(.17, .43), (.39, .55), (.71, .56), (.86, .48), (.86, .20)]],
        "a": [[(.82, .51), (.60, .57), (.30, .56), (.10, .47), (.11, .30),
               (.29, .21), (.61, .23), (.82, .33)], [(.88, .58), (.88, .20)]],
        "w": [[(.05, .58), (.21, .18), (.50, .50), (.76, .18), (.97, .58)]],
    }


def block_title(y, z, h, w, side):
    """Square terminals and concentric bowls, drawn before the common italic shear."""
    def arc(cx, cy, radius, direction):
        return [(cx + direction*radius*math.cos(a), cy + radius*math.sin(a))
                for a in (math.pi*(.5-j/16) for j in range(17))]

    def position(x, v):
        u = x*w
        return y+side*(u+.22*(v-.5)*h), z+v*h+.032*u

    def letter_s(d):
        return [(-.105,.847+d), *arc(-.635,.668,.179+d,-1),
                *arc(-.393,.310,.179-d,1), (-.941,.131+d)]

    def bowl(d):
        reach = .498 if side < 0 else .571
        return [(.258,.849+d), *arc(reach,.636,.213+d,1), (.258,.423-d)]

    def stem(x):
        return [(x,v) for v in (.075,.312,.534,.738,.960)]

    paths = [(letter_s(.111), letter_s(-.111)), (stem(-.054), stem(.258)),
             (bowl(.111), bowl(-.111))]
    return [tuple([position(*pt) for pt in line] for line in pair) for pair in paths]


def title_ribbons(word, y, z, h, w, stroke, side):
    """Offset in the plane of the fin to keep diagonals the same weight as stems."""
    if word == "SP":
        return block_title(y, z, h, w, side)
    glyphs = title_strokes()
    shear, rise = 0.340, 0.110
    advances = (1.76, .89, .76, .79, .78, .94, .85)

    polys = []
    cursor = -sum(advances) / 2
    for ch, advance in zip(word, advances):
        for path in glyphs[ch]:
            if ch == "S" or (ch in "ahk" and len(path) > 3):
                path = catmull_rom_2d(path, 4)
            line = []
            for x, v in path:
                u = (cursor + x * advance) * w
                line.append((y + side * (u + shear * (v - 0.5) * h), z + v * h + rise * u))
            if ch == "w":
                # A sharp return would pinch the middle of the stroke to a hairline.
                line = fillet(line, 0.011)
            nib = 1.25 if ch == "S" else 1.0
            ribbon = _stroke_ribbon(line, nib*stroke / 2)
            if ch == "S":
                # Offset both banks about the centre, tapering the pen lifts.
                for a,b in ribbon:
                    for i,(x1,x2) in enumerate(zip(a,b)):
                        t = i/(len(a)-1)
                        r = .56+.58*math.sin(2*math.pi*t)**2
                        a[i],b[i] = [tuple((p+q+s*r*(p-q))/2 for p,q in zip(x1,x2))
                                     for s in (1,-1)]
            polys.extend(ribbon)
        cursor += advance
    return polys


def fin_title(side, charts=None):
    """Place original lettering within the separate bounding boxes in 0448 and 0452."""
    lines = (
        ("Skyhawk", -4.9060, 0.5377, 0.1201, 0.0452, 0.0046),
        ("SP", -5.008, 0.464, 0.136, 0.153, 0.029),
    ) if side < 0 else (
        ("Skyhawk", -5.0198, 0.5553, 0.1101, 0.0436, 0.0046),
        ("SP", -4.887, 0.465, 0.136, 0.146, 0.029),
    )
    result = []
    for word, y, z, h, w, stroke in lines:
        polys = title_ribbons(word, y, z, h, w, stroke, side)
        result.append(
            (
                word,
                "MatLiveryNavy" if word == "Skyhawk" else "MatLiveryPewter",
                polys,
                0.00090 if word == "Skyhawk" else 0.00055,
                0.06,
                False,
                False,
            )
        )
    # Narrow negative space separates the script from the block capitals.
    word, y, z, height, advance, _ = lines[0]
    surround = title_ribbons(word, y, z, height, advance, .011, side)
    result.append(("ScriptMargin", "MatLiveryWhite", surround, .00083, .06, False, False))
    # Narrow two-colour sweep across the block letters, under the script.
    _, y, z, _, width, _ = lines[1]
    path = [(y + side * dx * width, z + dz) for dx, dz in (
        (-.904, .064), (-.793, .046), (-.52, .043), (-.23, .053),
        (.23, .092), (.51, .107), (.64, .110), (.77 if side < 0 else .846, .111),
    )]
    for label, mat, radius, lift in (
        ("FlashEdge", "MatLiveryWhite", .008, .00067),
        ("FlashLine", "MatLiveryMaroon", .004, .00079),
    ):
        trace = _stroke_ribbon(catmull_rom_2d(path, 3), radius)
        for a,b in trace:
            for i,(left,right) in enumerate(zip(a,b)):
                t = i/(len(a)-1)
                r = .08+.92*min(1., t*5., (1-t)*3.7)
                a[i],b[i] = [tuple((p+q+s*r*(p-q))/2 for p,q in zip(left,right))
                             for s in (1,-1)]
        result.append((label, mat, trace, lift, .06, False, False))
    if charts:
        flank = "port" if side < 0 else "starboard"
        for name, _, polys, *_ in result:
            # The narrow two-colour stroke is printed on the SP stencil.
            key = "SP" if name.startswith("Flash") else name
            if key == "ScriptMargin":
                key = "Skyhawk"
            matrix = charts[key][flank]["template_to_yz"]
            for i, pair in enumerate(polys):
                polys[i] = tuple([
                    tuple(a*y + b*z + origin for a, b, origin in matrix)
                    for y, z in line
                ] for line in pair)
    return result


def station_ribbons(upper, lower, registration):
    """Lift the legacy C172S paint survey before clipping to the new support faces."""
    import numpy as np
    from pathlib import Path

    tools = str(Path(__file__).resolve().parents[1] / "c172s" / "tools")
    if tools not in sys.path:
        sys.path.insert(0, tools)
    from airframe_map import map_point

    yz = np.array([upper, lower], float)
    points = np.zeros((*yz.shape[:2], 3))
    points[:, :, 1:] = yz
    return map_point("registration" if registration else "paint", points)[:, :, 1:].tolist()


def smooth_edges(upper, lower):
    """Form smooth paired edges before clipping the swept stripes to the skin."""
    edges = [catmull_rom_2d(line, 14) for line in (upper, lower)]
    count = max(map(len, edges))
    return tuple(resample(line, count) for line in edges)


def head_finish(meshes, spec):
    """Rebind domes to the host colour and restrict worn paint to the surveyed ship."""
    surveyed = spec["tail"].lower() == "n642sp"
    lines = ['        over "Rivets"\n        {\n']
    for path in sorted(meshes):
        if not path.startswith("/C172/Airframe/Rivets/Coat_"):
            continue
        name = path.split("/")[-1]
        _, left, right = name.split("_")
        index = int(left if surveyed else right)
        if index:
            material = spec["stripes"][index-1]["material"]
            lines.append(f'            over "{name}" {{\n'
                         f'                rel material:binding = </C172/Materials/{material}>\n'
                         '            }\n')
    lines.append('        }\n')
    if surveyed:
        lines.append(chipped_lands(meshes))
    return "".join(lines)


def chipped_lands(meshes):
    """The two pale rings in the maroon band aft of the baggage door in 0466."""
    import numpy as np

    triangles = []
    for path, (points, normals, _, _) in meshes.items():
        if not path.startswith("/C172/Airframe/Rivets/Coat_2_"):
            continue
        for tip, n in zip(np.array(points)[24::25],np.array(normals)[24::25]):
            if abs(tip[1]+1.623) > .002 or not .099 < tip[2] < .143:
                continue
            u = np.cross(n,[0,0,1])
            u /= np.linalg.norm(u)
            v = np.cross(n,u)
            t = np.arange(28)*math.pi/14
            radial = np.outer(np.cos(t),u)+np.outer(np.sin(t),v)
            radius = (.0048+.00032*np.sin(t*5+tip[2]*80)+.00029*np.sin(t*9)
                      +.0017*np.maximum(0,np.cos(t-1.2))**29)
            p = tip-.00033*n
            outer = p+radius[:,None]*radial
            inner = p+(.00165+.0003*np.sin(3*t))[:,None]*radial
            for a,b,c,d in zip(outer,np.roll(outer,-1,0),np.roll(inner,-1,0),inner):
                for tri in ((a,b,c),(a,c,d)):
                    triangles.append([(point,n) for point in tri])
    return mesh_text("LiveryChippedLands",triangles,"MatEnamel","cabin_exterior",
                     (0,0,0)," "*8,True) if triangles else ""


def paint_sheets(polys, caster, side, standoff, smooth, rudder, registration, station_frame=False, measured=False):
    """Clip paint against each supporting facet so it cannot span a door or a hinge gap."""
    groups = {}
    for upper, lower in polys:
        if smooth:
            upper, lower = smooth_edges(upper,lower)
        if station_frame and not measured:
            upper, lower = station_ribbons(upper, lower, registration)
        if len(upper) != len(lower):
            raise ValueError("unpaired paint samples")
        for a, b, c, d in zip(upper, upper[1:], lower[1:], lower):
            for tri in ((a, b, c), (a, c, d)):
                cells = []
                for axis in (0, 1):
                    bins = [math.floor(p[axis] / caster.cell) for p in tri]
                    cells.append(range(min(bins), max(bins) + 1))
                for owner, grid in (("Airframe", caster.airframe_grid), ("Rudder", caster.rudder_grid)):
                    if owner == "Rudder" and not rudder:
                        continue
                    seen = set()
                    for y in cells[0]:
                        for z in cells[1]:
                            for name, pts, nrm, face in grid.get((y, z), ()):
                                # The dorsal fairing runs inside the tail cone at the registration.
                                if registration and name.endswith("/Fin"):
                                    continue
                                if (name, face) in seen:
                                    continue
                                seen.add((name, face))
                                for patch in facet_paint(tri, pts, nrm, face, side, standoff, owner == "Rudder"):
                                    group = name.split("/")[-2] if name.endswith("/CabinStripe") and "/Doors/" in name else owner
                                    groups.setdefault(group, []).append(patch)
    # A diagonal flip may expose a second short edge at a stripe tip.
    for owner, tris in groups.items():
        groups[owner] = weld_paint(weld_paint(tris, side), side)
        if station_frame and registration:
            # Recheck clipped letter ends after the first diagonal flips.
            groups[owner] = weld_paint(groups[owner], side, letter_limit=.0072 if measured else .0056)
    return groups


def weld_paint(tris, side, letter_limit=None):
    """Contract short cut edges across all their incident faces, never across an open seam."""
    points = []
    by_pos = {}
    faces = []
    for tri in tris:
        face = []
        for v in tri:
            key = tuple(round(t, 8) for t in v[0])
            if key not in by_pos:
                by_pos[key] = len(points)
                points.append(v)
            face.append(by_pos[key])
        faces.append(face)

    def area(face):
        a, b, c = [points[i][0] for i in face]
        return side * ((b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]))

    incident = [set() for _ in points]
    short = set()
    for j, face in enumerate(faces):
        pairs = list(zip(face, face[1:] + face[:1]))
        # At the feathered end of a stripe two clip lines may just graze
        # a sheet edge. Coalesce the short side of that needle as well.
        longest_sq = max(math.dist(points[a][0], points[b][0]) ** 2 for a, b in pairs)
        threshold = 0.002 if longest_sq > 240 * area(face) else 0.00042
        if letter_limit and longest_sq > 210 * area(face):
            threshold = letter_limit
        for a, b in pairs:
            incident[a].add(j)
            d = math.dist(points[a][0], points[b][0])
            if d < threshold:
                short.add((d, min(a, b), max(a, b)))
    for _, a, b in sorted(short):
        if not (incident[a] & incident[b]):
            continue
        # Prefer the endpoint shared by more faces. Reject any folded neighbour.
        if len(incident[a]) > len(incident[b]):
            a, b = b, a
        for src, dst in ((a, b), (b, a)):
            new = {i: [dst if k == src else k for k in faces[i]] for i in incident[src]}
            if any(len(set(f)) == 3 and area(f) < 1e-9 for f in new.values()):
                continue
            for i, f in new.items():
                if len(set(f)) == 3:
                    incident[dst].add(i)
                    faces[i] = f
                else:
                    for k in faces[i]:
                        incident[k].discard(i)
                    faces[i] = []
            incident[src].clear()
            break
    # Reconnect narrow fans across a shared edge. Keep both windings, and
    # limit the change in depth at the crossing to a tenth of a millimetre.
    def length2(a, b):
        return math.dist(points[a][0], points[b][0]) ** 2

    def longest(f):
        return max(zip(f, f[1:] + f[:1]), key=lambda pair: length2(*pair))

    def quality(f):
        return area(f) / length2(*longest(f))

    for _ in range(5):
        edges = {(a, b): i for i, f in enumerate(faces) for a, b in zip(f, f[1:] + f[:1])}
        used = set()
        for i, f in enumerate(faces):
            if not f or i in used or quality(f) > 0.015:
                continue
            a, b = longest(f)
            j = edges.get((b, a))
            if j is None or j in used:
                continue
            c = f[f.index(a) - 1]
            d = faces[j][faces[j].index(b) - 1]
            u, v = [a, d, c], [b, c, d]
            if min(quality(u), quality(v)) <= min(quality(f), quality(faces[j])):
                continue
            x = [points[k][0][0] for k in (a, b, c, d)]
            diff = x[0] * area(v) + x[1] * area(u) - x[2] * area(faces[j]) - x[3] * area(f)
            if abs(diff) > 0.0001 * (area(f) + area(faces[j])):
                continue
            used.update((i, j))
            faces[i], faces[j] = u, v
        if not used:
            break
    return [[points[k] for k in f] for f in faces if f]


def facet_paint(tri, pts, normals, face, side, height, rudder):
    """On the swept rudder both skins can lie to port. Winding identifies the side."""
    xyz = [pts[i] for i in face]
    if not rudder and any(p[0] * side < -1e-7 for p in xyz):
        return

    def edge(a, b, p):
        return (b[1] - a[1]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[1])

    area = edge(xyz[0], xyz[1], xyz[2][1:])
    if side * area <= 1e-10:
        return
    poly = tri
    for a, b in zip(xyz, xyz[1:] + xyz[:1]):
        poly = _clip_poly_2d(poly, lambda p: side * edge(a, b, p))
        if not poly:
            return
    for clipped in _fan_2d(poly):
        a, b, c = clipped
        det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
        if abs(det) < 1e-9:
            continue
        result = []
        for p in clipped[:: 1 if side * det > 0 else -1]:
            weights = [edge(xyz[j - 2], xyz[j - 1], p) / area for j in range(3)]
            x = sum(k * q[0] for k, q in zip(weights, xyz))
            normal = [sum(k * normals[i][j] for k, i in zip(weights, face)) for j in range(3)]
            length = math.hypot(*normal)
            result.append(((x + side * height, *p), [v / length for v in normal]))
        yield result


def project(polys, caster, hinge, side, standoff, hinge_gap, max_edge, smooth, allow_rudder):
    """Project 2D (y, z) ribbons onto airframe and rudder skin with exact hinge-line clipping."""
    groups = {}

    def emit_tri(tri, target):
        hits = [caster.cast(y, z, side, target=target) for y, z in tri]
        if any(h is None for h in hits):
            return
        verts = []
        for (y, z), (x, n, _) in zip(tri, hits):
            verts.append(
                ((x + n[0] * standoff, y + n[1] * standoff, z + n[2] * standoff), n)
            )
        (p0, _), (p1, _), (p2, _) = verts
        cross_x = (p1[1] - p0[1]) * (p2[2] - p0[2]) - (p1[2] - p0[2]) * (p2[1] - p0[1])
        if cross_x * side < 0:
            verts = [verts[0], verts[2], verts[1]]
        owner = "Rudder" if target == "rudder" else "Airframe"
        groups.setdefault(owner, []).append(verts)

    for upper, lower in polys:
        for tri in strip(upper, lower, max_edge=max_edge, smooth=smooth):
            near_hinge = any(y < -4.2 and z > 0.05 for y, z in tri)
            if not near_hinge or hinge is None:
                emit_tri(tri, "airframe")
                continue
            # Split cleanly across the swept rudder hinge line with +/- hinge_gap clearance.
            fin_poly = _clip_poly_2d(tri, lambda p: p[0] - (hinge.y_hinge(p[1]) + hinge_gap))
            for ft in _fan_2d(fin_poly):
                emit_tri(ft, "airframe")
            if allow_rudder:
                rud_poly = _clip_poly_2d(tri, lambda p: (hinge.y_hinge(p[1]) - hinge_gap) - p[0])
                for rt in _fan_2d(rud_poly):
                    emit_tri(rt, "rudder")
    return groups


def project_underwing(polys, wing_caster, standoff, max_edge):
    """Project 2D (x, y) ribbons onto the underside of HighWingTrim."""
    tris_out = []
    for upper, lower in polys:
        for tri in strip(upper, lower, max_edge=max_edge, smooth=False):
            hits = [wing_caster.cast_under(x, y) for x, y in tri]
            if any(h is None for h in hits):
                continue
            verts = []
            for (x, y), (z, n) in zip(tri, hits):
                verts.append(((x + n[0] * standoff, y + n[1] * standoff, z + n[2] * standoff), n))
            (p0, _), (p1, _), (p2, _) = verts
            cross_z = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0])
            if cross_z > 0:
                verts = [verts[0], verts[2], verts[1]]
            tris_out.append(verts)
    return tris_out


def mesh_text(name, tris, material, role, offset, indent, precise=False):
    fmt = "%.8g" if precise else "%.5g"
    f = lambda v: "(" + ", ".join(fmt % c for c in v) + ")"
    pts, nrm, index, faces = [], [], {}, []
    for tri in tris:
        for p, n in tri:
            rel = tuple(p[k] - offset[k] for k in range(3))
            key = f(rel)
            if key not in index:
                index[key] = len(pts)
                pts.append(rel)
                nrm.append(n)
            faces.append(index[key])
    i = indent
    finish = ""
    if precise:
        finish = (f'{i}    custom token sim:relief = "handled"\n'
                  f'{i}    custom float sim:grainPitchM = 0.164\n')
        if name.startswith(("LiveryRegistration", "LiverySkyhawk", "LiverySP")):
            finish += f"{i}    custom bool sim:omitOcclusion = 1\n"
    return (
        f'{i}def Mesh "{name}" (\n{i}    prepend apiSchemas = ["MaterialBindingAPI"]\n{i})\n{i}{{\n'
        f"{i}    uniform bool doubleSided = 0\n"
        f"{i}    int[] faceVertexCounts = [{', '.join('3' for _ in tris)}]\n"
        f"{i}    int[] faceVertexIndices = [{', '.join(str(k) for k in faces)}]\n"
        f"{i}    rel material:binding = </C172/Materials/{material}>\n"
        f"{i}    normal3f[] normals = [{', '.join(f(n) for n in nrm)}] (\n{i}        interpolation = \"vertex\"\n{i}    )\n"
        f"{i}    point3f[] points = [{', '.join(f(p) for p in pts)}]\n"
        f'{finish}{i}    custom token sim:partRole = "{role}"\n{i}}}\n\n'
    )


def material_text(name, mat, indent):
    rgb = mat["diffuse"]
    metallic = mat.get("metallic", 0.0)
    roughness = mat.get("roughness", 0.22)
    i = indent
    return (
        f'{i}def Material "{name}"\n{i}{{\n'
        f"{i}    token outputs:surface.connect = </C172/Materials/{name}/PreviewSurface.outputs:surface>\n\n"
        f'{i}    def Shader "PreviewSurface"\n{i}    {{\n'
        f'{i}        uniform token info:id = "UsdPreviewSurface"\n'
        f"{i}        color3f inputs:diffuseColor = ({rgb[0]:.5g}, {rgb[1]:.5g}, {rgb[2]:.5g})\n"
        f"{i}        float inputs:metallic = {metallic:.5g}\n"
        f"{i}        float inputs:roughness = {roughness:.5g}\n"
        f"{i}        token outputs:surface\n"
        f"{i}    }}\n{i}}}\n\n"
    )


def station_stripes(spec_path, suffix="_stripes.json"):
    """Read optional paired sheet edges next to the vehicle's design sources."""
    directory, spec = os.path.split(os.path.realpath(spec_path))
    if not spec.endswith("_livery.json"):
        return {}
    filename = spec.removesuffix("_livery.json") + suffix
    path = os.path.join(directory, "..", "design", filename)
    if not os.path.isfile(path):
        return {}
    with open(path) as handle:
        return json.load(handle)


def main():
    if len(sys.argv) < 4:
        sys.exit("Usage: c172_livery.py <spec.json> <base_usd> [extra_usd ...] <out_livery.usda>")
    spec_path = sys.argv[1]
    usd_paths = sys.argv[2:-1]
    out_path = sys.argv[-1]

    with open(spec_path) as handle:
        spec = json.load(handle)
    meshes = parse_meshes(usd_paths)
    caster = Caster(meshes)
    sheets = "/C172/Airframe/TailCone" in meshes and "/C172/Airframe/Fin" in meshes
    station_frame = sheets and "/C172/Airframe/Rivets/Bulkheads" in meshes
    surveyed = station_stripes(spec_path) if station_frame else {}
    charts = station_stripes(spec_path, "_marks.json") if station_frame else {}
    hinge = RudderHinge(meshes[RUDDER_PATH]) if RUDDER_PATH in meshes else None
    rudder_t = meshes[RUDDER_PATH][3] if RUDDER_PATH in meshes else (0.0, 0.0, 0.0)

    photo = spec.get("photo", {})
    to_model = (
        fit(photo["anchors_px_to_model_m"], photo.get("side", "port"))[0]
        if "anchors_px_to_model_m" in photo
        else None
    )
    base_standoff = spec.get("standoff_m", STANDOFF_M)
    hinge_gap = spec.get("hinge_gap_m", HINGE_GAP_M)
    reg = spec["registration"]

    airframe, rudder = [], []
    if station_frame and spec.get("tail","").lower() in ("n172sp","n642sp"):
        airframe.append(head_finish(meshes,spec))
    doors = {}
    for prim_name, mat_name in spec.get("skin_overrides", {}).items():
        airframe.append(
            f'        over "{prim_name}"\n        {{\n'
            f"            rel material:binding = </C172/Materials/{mat_name}>\n"
            f"        }}\n\n"
        )

    for side, tag, side_name in ((-1, "Port", "port"), (1, "Starboard", "starboard")):
        items = []
        for s in spec.get("stripes", []):
            if side_name not in s.get("sides", ["port", "starboard"]):
                continue
            # The paired edges are already sampled in final sheet coordinates.
            measured = surveyed.get(s["name"])
            geometry = measured[side_name] if measured else s.get(side_name, s)
            items.append(
                (
                    s["name"],
                    s["material"],
                    [outline(geometry, to_model)],
                    base_standoff + s.get("standoff_offset_m", 0.0),
                    s.get("max_edge_m", MAX_EDGE_M),
                    not measured and s.get("smooth", True),
                    s.get("rudder", True),
                )
            )
        for band in spec.get("fin_flash", []):
            if side_name not in band.get("sides", ["port", "starboard"]):
                continue
            items.append(
                (
                    band["name"],
                    band["material"],
                    [outline(band, to_model)],
                    base_standoff + band.get("standoff_offset_m", FIN_FLASH_STANDOFF_OFFSET_M),
                    band.get("max_edge_m", MAX_EDGE_M),
                    band.get("smooth", False),
                    band.get("rudder", False),
                )
            )
        items.append(
            (
                "Registration",
                reg["material"],
                (measured_letters(reg, spec, side, charts["Registration"][side_name])
                 if "Registration" in charts else registration(to_model, side, reg, spec)),
                base_standoff + reg.get("standoff_offset_m", REG_STANDOFF_OFFSET_M),
                reg.get("max_edge_m", REG_MAX_EDGE_M),
                False,
                False,
            )
        )
        if sheets and spec.get("fin_title") == "Skyhawk SP":
            items.extend(fin_title(side, charts if "SP" in charts else None))
        for name, material, polys, standoff, max_edge, smooth, allow_rudder in items:
            if sheets:
                projection = paint_sheets(
                    polys, caster, side, standoff, smooth, allow_rudder, name == "Registration",
                    station_frame, name in surveyed or name in charts or (name.startswith("Flash") and "SP" in charts),
                )
            else:
                projection = project(
                    polys, caster, hinge, side, standoff, hinge_gap, max_edge, smooth, allow_rudder
                )
            for owner, tris in projection.items():
                if owner == "Rudder":
                    rudder.append(
                        mesh_text(f"Livery{name}{tag}", tris, material, "rudder", rudder_t, " " * 12, sheets)
                    )
                elif owner in ("Left", "Right", "Baggage"):
                    leaf = doors.setdefault(owner, [])
                    leaf.append(mesh_text(f"Livery{name}{tag}", tris, material, "cabin_exterior",
                                          (0, 0, 0), " " * 16, sheets))
                else:
                    airframe.append(
                        mesh_text(
                            f"Livery{name}{tag}",
                            tris,
                            material,
                            "cabin_exterior",
                            (0, 0, 0),
                            " " * 8, sheets,
                        )
                    )

    uwing = spec.get("underwing_registration")
    if uwing:
        wing_caster = WingCaster(meshes)
        wing_sel = uwing.get("wing", "port")
        wings = [(-1, "Port")] if wing_sel == "port" else [(1, "Starboard")] if wing_sel == "starboard" else [(-1, "Port"), (1, "Starboard")]
        u_standoff = base_standoff + uwing.get("standoff_offset_m", 0.0)
        u_edge = uwing.get("max_edge_m", MAX_EDGE_M)
        for w_side, w_tag in wings:
            u_polys = underwing_registration_polys(uwing, w_side, spec)
            u_tris = project_underwing(u_polys, wing_caster, u_standoff, u_edge)
            if u_tris:
                airframe.append(
                    mesh_text(
                        f"LiveryUnderwingRegistration{w_tag}",
                        u_tris,
                        uwing["material"],
                        "wing_hardware",
                        (0, 0, 0),
                        " " * 8,
                    )
                )

    out = [
        '#usda 1.0\n(\n    defaultPrim = "C172"\n'
        '    doc = "Generated by vehicles/tools/c172_livery.py; do not edit."\n'
        '    metersPerUnit = 1\n    upAxis = "Z"\n)\n\nover "C172"\n{\n'
    ]
    materials = spec.get("materials", {})
    if materials:
        mat_blocks = "".join(material_text(k, v, " " * 8) for k, v in materials.items()).rstrip()
        out.append('    over "Materials"\n    {\n' + mat_blocks + "\n    }\n\n")
    if doors:
        airframe.append('        over "Doors"\n        {\n')
        for name, meshes in doors.items():
            airframe.append(f'            over "{name}"\n            {{\n')
            airframe.extend(meshes)
            airframe.append("            }\n")
        airframe.append("        }\n")
    out.append('    over "Airframe"\n    {\n' + "".join(airframe).rstrip() + "\n    }\n")
    if rudder:
        out.append(
            '\n    over "ControlSurfaces"\n    {\n        over "Rudder"\n        {\n'
            + "".join(rudder).rstrip()
            + "\n        }\n    }\n"
        )
    out.append("}\n")
    with open(out_path, "w") as handle:
        handle.write("".join(out))


if __name__ == "__main__":
    main()
