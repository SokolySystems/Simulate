"""Swept envelopes in the installed 172S pedestal, dimensions in millimetres."""

import numpy as np

from cabin_stations import PANEL_FRAME, to_survey

PANEL = "/C172/Cabin/InstrumentPanel/Surround/"
MOVING = "/C172/Cabin/Controls/"


def cut(polygon, axis, value, sense):
    """Clip a convex triangle or polygon, keeping the limiting edge."""
    a = polygon[-1]
    result = []
    for b in polygon:
        outside = sense*(b[axis]-value) > 0.
        if outside != (sense*(a[axis]-value) > 0.):
            result.append(a + (b-a)*((value-a[axis])/(b[axis]-a[axis])))
        if not outside:
            result.append(b)
        a = b
    return result


def clipped(mesh, bounds):
    """Yield the portions of triangles inside a box, including cuts across their interiors."""
    subset = mesh
    for i, (lo, hi) in enumerate(bounds):
        u = subset[:, :, i]
        subset = subset[(u.min(axis=1) <= hi) & (u.max(axis=1) >= lo)]
    for tri in subset:
        p = tri
        for i, (lo, hi) in enumerate(bounds):
            p = cut(p, i, lo, -1)
            if not p:
                break
            p = cut(p, i, hi, 1)
            if not p:
                break
        if len(p):
            yield np.array(p)


def minimum_radius(faces):
    """Distance from the rotation axis to the projected boundary or face."""
    left, right = [], []
    for face in faces:
        a = face[:, 1:]
        b = np.roll(a, -1, axis=0)
        cross = a[:, 0]*b[:, 1] - b[:, 0]*a[:, 1]
        if abs(cross.sum()) > 1e-8 and (cross.min() >= 0. or cross.max() <= 0.):
            return 0.
        left.extend(a)
        right.extend(b)
    if not left:
        return np.inf
    a = np.array(left)
    e = np.array(right) - a
    t = np.clip(-np.sum(e*a, axis=1)/np.maximum(np.sum(e*e, axis=1), 1e-12), 0., 1.)
    return np.linalg.norm(a + t[:, None]*e, axis=1).min()


def wheel_clearance(wheel, fixed):
    """Conservative lower bound over a full revolution, in narrow axial strips."""
    # On every strip the largest wheel radius is at a clipped vertex.
    # Bound the fixed side independently, including the groove returns.
    radius = np.linalg.norm
    clearance = np.inf
    limits = np.linspace(wheel[:, :, 0].min(), wheel[:, :, 0].max(), 17)
    for a, b in zip(limits[:-1], limits[1:], strict=True):
        bounds = [(a, b)]
        reach = radius(np.vstack(list(clipped(wheel, bounds)))[:, 1:], axis=1).max()
        inner = minimum_radius(clipped(fixed, bounds))
        clearance = min(clearance, inner - reach)
    return clearance


def verify_trim(meshes):
    """Reopen the two channels in survey coordinates and test the complete travel."""
    def triangles(root, names):
        return 1000*(to_survey(np.vstack([meshes[root+n] for n in names])) - PANEL_FRAME)

    parts = ("Pedestal", "TrimSlot", "GuideEdge", "SlotWear", "IndicatorGroove", "IndicatorRecess")
    panel = triangles(PANEL, parts)
    wheel = triangles(MOVING+"Trim/", ("Yoke", "HardRubber", "Grooves"))
    center = [-45.16, 612.72, -234.79]
    clearance = wheel_clearance(wheel-center, panel-center)
    if not .25 < clearance < 2.5:
        raise ValueError(f"wheel minimum radial relief {clearance:.3f} mm")
    slide = np.array([0., .182, 1.]) / np.hypot(.182, 1.)
    right = [1., 0., 0.]
    frame = np.array([right, np.cross(slide, right), slide]).T
    guide = (panel - [-61.85, 564., -235.]) @ frame
    for item in ("Carriage", "Selector", "Tab"):
        moving = triangles(MOVING+"TrimPointer/", [item])
        points = (moving.reshape(-1, 3) - [-61.85, 564., -235.]) @ frame
        lo = points.min(axis=0) - [.02, .02, 27.52]
        hi = points.max(axis=0) + [.02, .02, 27.52]
        hit = next(clipped(guide, list(zip(lo, hi, strict=True))), None)
        if hit is not None:
            raise ValueError(f"trim {item} fouls slot in [X, depth, slide] mm at {hit[0]}")
    print(f"trim full sweep ≥ {clearance:.3f} mm radial clearance, pointer travel clear")


def rotary_gate(stage, name):
    """Read both actual rotational joints. Coincident pivots give a single sweep."""
    prim = stage.GetPrimAtPath(MOVING+name)
    def field(i, k):
        return prim.GetAttribute(f"sim:control{i}:{k}").Get()
    pivot = np.array(field(0, "origin"))
    command = name.startswith("Flap/")
    for i in range(3 if command else 2):
        if (field(i,"slides") or not np.array_equal(pivot,field(i,"origin"))
                or not np.allclose(field(i,"axis"), [1,0,0], atol=1e-8)):
            raise ValueError(f"{name} lost the floating arm axis")
    n = 1. if command else 30.
    k, extra = [n*field(i,"perUnit") for i in (0,1)]
    sweep = np.array([j*k/3+min(j,1)*extra/3 for j in range(4)])
    if command:
        sweep[-1] += field(2,"perUnit")/3
    return 1000*pivot, sweep


def sweep_gate(assembly, base, pivot, limit):
    """Triangle pairs at adaptive intervals with a bound for motion in between."""
    from check_mic import nearest
    q = assembly-pivot
    radius = np.linalg.norm(q[:,:,1:],axis=2).max()
    x = base[:,:,0]
    fixed = base[(x.max(axis=1)>=assembly[:,:,0].min()-1.) &
                 (x.min(axis=1)<=assembly[:,:,0].max()+1.)]
    assert radius > 75. and len(fixed)
    angle, gap = 0., 1.
    while angle < limit:
        c,s = np.cos(angle),np.sin(angle)
        moving = pivot+q@np.array([[1,0,0],[0,c,s],[0,-s,c]])
        dist = min(1., nearest(moving, fixed))
        if dist < .075:
            raise ValueError(f"flap interference at {np.degrees(angle):.3f}°, {dist:.4f} mm")
        # At most radius * delta radians movement of any point of the
        # arm between checks. Guarantee .06 mm continuously.
        angle += .999*(dist-.06)/radius
        gap = min(gap,dist)
    return gap


def verify_flap_gate(meshes, stage):
    """Check the full UP gap and both complete sweeps against the installed bank."""
    length = np.hypot(51.,7.5)
    frame = np.array([[0,51,-7.5],[length,0,0],[0,7.5,51]])/length
    def read(path):
        return 1000*to_survey(meshes[path])@frame.T
    stem = read(MOVING+"FlapIndicator/Stem").reshape(-1,3)
    centre = .5*(stem.max(axis=0)+stem.min(axis=0))
    aperture = read(PANEL+"FlapCover").reshape(-1,3)-centre
    top = aperture[np.abs(aperture[:,1]) < 2.5,2].max()
    gap = top-(read(MOVING+"FlapIndicator/Pointer")-centre)[:,:,2].max()
    if not 0. < gap <= .03*25.4:
        raise ValueError(f"MM 27-51-00 full UP pointer gap {gap:.3f} mm")
    static = 1000*np.vstack([meshes[PANEL+n] for n in
        ("Crackle","FlapCover","Detent","GateScale","GateWell","GateGuide","GateStops",
         "GateReturn","GateWear","ArcUpper","BandNumerals")])
    origin,angles = rotary_gate(stage, "FlapIndicator/Pointer")
    stroke = 92*np.sin(angles)+14.5*(1.-np.cos(angles))
    assert np.allclose(stroke,[0.,15.6,22.3,29.],atol=.04,rtol=0.),stroke
    distances = []
    for group in ("FlapIndicator/", "Flap/"):
        target = angles.copy()
        if group == "Flap/":
            target[-1] += .040
        parts = []
        for path,tri in meshes.items():
            if path.startswith(MOVING+group):
                pivot, sweep = rotary_gate(stage,path[len(MOVING):])
                assert np.allclose(pivot,origin) and np.allclose(target,sweep)
                parts.append(tri)
        distances.append(sweep_gate(1000*np.vstack(parts),static,origin,target[-1]))
    print(f"flap UP {gap:.3f} mm, swept gap > .060 mm, sampled {np.round(distances,3)} mm")
