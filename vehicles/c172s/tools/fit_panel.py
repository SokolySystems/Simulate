# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5"]
# ///
"""Fit the two panel views from hand picks. Original pixels, clockwise from top left."""

import json
from pathlib import Path

import numpy as np

# Model basis relative to main bezel centre: right, down, forward in mm.
# Corners are intersections of extended bezel edges through any corner radii.
POWER = {
    "MainDisplay": [[150, 610], [1028, 548], [1058, 1123], [289, 1256]],
    "StandbyDisplay": [[1063, 554], [1288, 539], [1292, 807], [1075, 835]],
    "ModeController": [[1312, 541], [1674, 516], [1669, 662], [1313, 698]],
    "AudioPanel": [[1313, 701], [1669, 665], [1665, 754], [1313, 798]],
    "Navigator": [[1313, 801], [1664, 757], [1656, 923], [1313, 982]],
    "SecondRadio": [[1313, 985], [1655, 926], [1651, 1011], [1313, 1073]],
    "Transponder": [[1313, 1075], [1651, 1014], [1646, 1117], [1313, 1180]],
}
DARK = {
    "MainDisplay": [[467, 495], [1224, 563], [1155, 1006], [463, 1023]],
    "StandbyDisplay": [[1250, 579], [1434, 593], [1397, 800], [1214, 790]],
    "ModeController": [[1451, 599], [1744, 618], [1716, 730], [1425, 718]],
    "AudioPanel": [[1424, 720], [1715, 732], [1696, 805], [1408, 797]],
    "Navigator": [[1407, 799], [1695, 807], [1662, 931], [1381, 932]],
    "SecondRadio": [[1380, 934], [1661, 933], [1644, 998], [1366, 1001]],
    "Transponder": [[1365, 1002], [1643, 1000], [1626, 1071], [1349, 1081]],
}
# Independent wide cabin check. Two bottom corners of the main bezel
# are out of frame or behind the yoke. Coordinates in the full 2600×1950 image.
CABIN = {
    "MainDisplay": [[833, 1618], [1219, 1498]],
    "StandbyDisplay": [[1234, 1497], [1333, 1470], [1356, 1595], [1251, 1631]],
    "ModeController": [[1334, 1466], [1497, 1418], [1516, 1486], [1350, 1540]],
    "AudioPanel": [[1351, 1541], [1516, 1488], [1528, 1528], [1360, 1585]],
    "Navigator": [[1361, 1586], [1528, 1530], [1549, 1619], [1381, 1682]],
    "SecondRadio": [[1382, 1683], [1550, 1620], [1562, 1661], [1392, 1730]],
    "Transponder": [[1393, 1731], [1563, 1662], [1579, 1722], [1408, 1797]],
}
# Corresponding outline fasteners along the carrier and bottom sheet edge,
# shaft flange screw pair and screws immediately to the left of the stack.
LANDMARKS = np.array([
    [[315, 525], [708, 477], [1053, 455], [1368, 438], [1636, 419],
     [671, 1218], [754, 1204], [1269, 833], [1269, 1081], [1029, 1381]],
    [[637, 487], [974, 502], [1256, 534], [1507, 559], [1722, 574],
     [805, 1032], [878, 1030], [1372, 809], [1334, 997], [1084, 1205]],
])
ORIGIN = np.array([[975, 1300], [1300, 975]])
DEPTHS = np.array([-42] * 5 + [10] * 5)


def rectangle(w, h, x=0, y=0):
    return np.array([[-w, -h], [w, -h], [w, h], [-w, h]]) / 2 + (x, y)


def rotation(vector):
    a, b, c = vector
    skew = np.array([[0, -c, b], [c, 0, -a], [-b, a, 0]])
    angle = np.linalg.norm(vector)
    return np.eye(3) + np.sinc(angle / np.pi) * skew + 0.5 * np.sinc(angle / (2 * np.pi))**2 * skew @ skew


def project(camera, points, view, depth=0):
    xyz = np.column_stack((points, np.broadcast_to(depth, len(points))))
    p = xyz @ rotation(camera[:3]).T + camera[3:6]
    uv = p[:, :2] / p[:, 2:]
    return ORIGIN[view] + camera[6] * uv * (1 + camera[7] * (uv**2).sum(1, keepdims=True))


def unproject(camera, pixels, view, depth=0):
    xy = (np.asarray(pixels) - ORIGIN[view]) / camera[6]
    uv = xy
    for _ in range(10):
        uv = xy / (1 + camera[7] * (uv**2).sum(1, keepdims=True))
    rot = rotation(camera[:3])
    ray = np.column_stack((uv, np.ones(len(uv)))) @ rot
    origin = -camera[3:6] @ rot
    return (origin + ray * ((depth - origin[2]) / ray[:, 2])[:, None])[:, :2]


def residuals(params):
    first, second = params[:8], params[8:16]
    mode = rectangle(158.8, 53.3, *params[16:])
    errors = []
    # Anchor the layout in 0420. Only the carrier and sheet landmarks tie
    # 0393 to that plane. No 0393 bezel observation enters this solve.
    for expected, name in ((rectangle(275.5, 198.6), "MainDisplay"), (mode, "ModeController")):
        errors.extend(((project(first, expected, 0) - POWER[name]) / 4).flatten())
    for camera in (first, second):
        errors.extend(((camera[6] - 1800) / 550, camera[7] / 0.08))
    panel = unproject(first, LANDMARKS[0], 0, DEPTHS)
    errors.extend(((project(second, panel, 1, DEPTHS) - LANDMARKS[1]) / 8).flatten())
    return np.array(errors)


def solve():
    p = np.array([.30, -.40, -.1, -120, -135, 610, 1800, 0,
                  .32, -.32, .04, -205, -80, 740, 1800, 0, 317, -72.])
    for _ in range(60):
        r = residuals(p)
        jac = np.stack([(residuals(p + step) - r) / 1e-6 for step in np.eye(len(p)) * 1e-6], 1)
        step = np.linalg.lstsq(jac, r, rcond=None)[0]
        for scale in (1, .5, .25, .125, .0625):
            if np.linalg.norm(residuals(p - scale * step)) < np.linalg.norm(r):
                p -= scale * step
                break
        else:
            break
    return p


def independent_view(units):
    """Predict each unit in 0403 using only the other visible rectangles as references."""
    planes = {}
    for name, corners in CABIN.items():
        unit = units[name]
        x, _, z = np.array(unit["centre_m"]) * 1000
        planes[name] = rectangle(*unit["size_mm"], x, -z)[:len(corners)]
    for target in planes:
        # Planar homography only. No distortion correction or change to the layout.
        refs = [key for key in planes if key != target]
        a = []
        for key in refs:
            for (x, y), (u, v) in zip(planes[key], CABIN[key], strict=True):
                a.extend([[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]])
        b = np.vstack([CABIN[key] for key in refs]).ravel()
        h = np.append(np.linalg.lstsq(a, b, rcond=None)[0], 1).reshape(3, 3)
        xy = planes[target]
        uv = np.column_stack((xy, np.ones(len(xy)))) @ h.T
        delta = uv[:, :2] / uv[:, 2:] - CABIN[target]
        rms = np.sqrt(np.mean(np.sum(delta**2, axis=1)))
        print("0403", target, len(xy), "corners, RMS px", round(rms, 1))


def report():
    design = Path(__file__).resolve().parents[1] / "design/glass_panel.json"
    units = json.loads(design.read_text())["units"]
    p = solve()
    anchor = np.array(units["MainDisplay"]["centre_m"]) * 1000
    landmarks = unproject(p[:8], LANDMARKS[0], 0, DEPTHS)
    print("0420 carrier screws XZ mm", (anchor[[0, 2]] + landmarks[:5] * [1, -1]).round(1))
    print("0420 flange screws XZ mm", (anchor[[0, 2]] + landmarks[5:7] * [1, -1]).round(1))
    for i, data in enumerate((POWER, DARK)):
        camera = p[8 * i:8 * i + 8]
        eye = -camera[3:6] @ rotation(camera[:3])
        location = (anchor + [eye[0], eye[2] - 10, -eye[1]]) / 1000
        print("0420" if i == 0 else "0393", "eye m", location.round(4),
              "rotation vector", camera[:3].round(5), "f, k1", camera[6:].round(5))
        for name, corners in data.items():
            unit = units[name]
            x, y, z = np.array(unit["centre_m"]) * 1000 - anchor
            shape = rectangle(*unit["size_mm"], x, -z)
            angle = np.deg2rad(unit["tilt_deg"])
            depth = y + (shape[:, 1] + z) * np.sin(angle) + 10 * (1 - np.cos(angle))
            shape[:, 1] = (shape[:, 1] + z) * np.cos(angle) - z + 10 * np.sin(angle)
            residual = project(camera, shape, i, depth) - corners
            errors = np.linalg.norm(residual, axis=1)
            print(name, "corner errors px", errors.round(1), "RMS", round(np.mean(errors**2)**0.5, 1))
    independent_view(units)
    print("landmark errors px", np.linalg.norm(residuals(p)[-20:].reshape(-1, 2) * 8, axis=1).round(2))


if __name__ == "__main__":
    report()
