"""Removable top sheet in the installed frame. All former ordinates in mm."""

import json
from pathlib import Path

import numpy as np
from skin_bowl import basis
from skin_doors import oil_flange
from skin_mesh import Cast, joint, patch
from skin_shoulder import ease
from surfaces import Z, unit

DESIGN = json.loads((Path(__file__).parents[1]/"design/bonnet.json").read_text())


def loft(u, y):
    """Quartic longitudinal rails on a symmetric cubic section, u = |X| − Z."""
    net = np.asarray(DESIGN["sections_mm"])
    i, b, d = basis((u+480)/50, net.shape[1])
    t = (y-1022)/870
    s = 1-t
    w = np.stack([s**4, 4*t*s**3, 6*t*t*s*s, 4*t**3*s, t**4], 1)
    m = np.stack([s**3, 3*t*s*s, 3*t*t*s, t**3], 1)
    a = net[:, i].transpose(1, 0, 2)
    z = np.einsum("ijk,ik->ij", a, b)
    return ((w*z).sum(1), np.einsum("ijk,ij,ik->i", a, w, d)/50,
            (m*np.diff(z, axis=1)).sum(1)*4/870)


def surface(xy):
    """Invert the transverse chart only on the flat part carrying the cut."""
    x, y = (np.asarray(xy)*1000).T
    z = np.zeros_like(x)+340
    for _ in range(6):
        h, slope, _ = loft(x-z, y)
        z += (h-z)/(1+slope)
    return .001*np.column_stack((x, y, z))


def normal(p):
    x, y, z = (1000*p).T
    _, du, dy = loft(abs(x)-z, y)
    return unit(np.column_stack((-np.sign(x)*du, -dy, 1+du)))


def dress(p, n):
    """Hold both end joints. Use one loft through the inspection cover."""
    x, y, z = (1000*p).T
    u = abs(x)-z
    side = ease((350-u)/100)
    w = side*ease((y-1029)/36)*ease((1885-y)/105)
    if not w.any():
        return
    # Retain the centre butt line. Elsewhere form along the diagonal
    # so the chart stays regular across the near-vertical cheek.
    h = loft(u,y)[0]
    c = ease(abs(x)/170)
    dz = h-z
    for _ in range(3):
        a, du, _ = loft(u+(c-1)*dz,y)
        dz += (a-z-dz)/(1+(1-c)*du)
    p += .001*(w*dz)[:,None]*np.column_stack((np.sign(x)*c,0*x,1+0*x))
    n[:] = unit(n+w[:,None]*(normal(p)-n))


class Deck:
    """Analytic host for the backing sheet before the opening is cut."""
    @staticmethod
    def point(uv, side):
        return surface([uv])[0]


def install(assembly):
    """Cut the formed sheet once, with a common rolled return on the fixed side."""
    from skin_features import oil_button, survey
    from skin_mesh import stud
    from skin_nose import latch

    shell = assembly.meshes["Airframe/NoseCowlingWhite"]
    for p, n in zip(shell.points, shell.normals):
        dress(p, n)
    cover = assembly.meshes["Airframe/CowlHardware/ServiceDoor"]
    for p, n in zip(cover.points, cover.normals):
        dress(p, n)
    seal = assembly.meshes["Airframe/CowlHardware/DoorSeal"]
    index = assembly.cover_return
    p, n = seal.points[index], seal.normals[index]
    dress(p, n)
    outer, valley, inner = p.reshape(3, -1, 3)
    # 0436 and 0462 show a 1.2 mm clearance measured along the
    # formed skin. Project the inset along the local co-normal. The
    # return sinks only a fraction of the gap, even on the steep side.
    # The bottom arc lies outside the upper loft. Use the transverse
    # chord of the actual two dressed edges there, not a continuation
    # of the crown spline down the side of the aeroplane.
    tangent = unit(np.roll(outer,-1,axis=0)-np.roll(outer,1,axis=0))
    normal_out = unit(np.cross(inner-outer, tangent))
    inset = outer + .00120*unit(np.cross(tangent,normal_out))
    for sheet in cover.points:
        rows, cols = np.nonzero(np.linalg.norm(sheet[:,None]-inner, axis=2)<1e-7)
        sheet[rows] = inset[cols]
    inner[:] = inset
    valley[:] = .5*(inner+outer)-.00022*normal_out
    n[:] = np.tile(normal_out, (3,1))
    # The screw heads are rigid. Translate each stack by its
    # seating displacement, keeping the countersink and drive concentric.
    screws = assembly.meshes["Airframe/CowlHardware/Fasteners"]
    pieces = np.vstack(screws.points)
    for stack in pieces.reshape(-1, 146, 3):
        centre = stack.mean(0, keepdims=True)
        x, y, z = centre[0]
        if x < -.465 and 1.024 < y < 1.20 and z > .116:
            q = centre.copy()
            dress(q, normal(q))
            stack += q-centre
    screws.points = list(np.split(pieces,np.cumsum(list(map(len,screws.points)))[:-1]))
    # The survey locates the rim in plan. Only the crown supplies heights.
    xy = np.array(DESIGN["rim_mm"])*.001
    forward = unit(np.roll(xy,-1,axis=0)-xy)
    inward = forward @ np.array([[0, 1], [-1, 0]])
    outer = surface(xy)
    inner = surface(xy+.00142*unit(inward+np.roll(inward,1,axis=0)))
    part = assembly.group("Airframe/CowlHardware", "nose_cowling")
    joint(part("DoorSeal"), outer, inner, Z, .00225)
    leaf = assembly.group("Airframe/Doors/Oil", "nose_cowling")
    lid = leaf("Enamel", "OilDoor")
    patch(lid, inner, fill=lambda x,y: Deck.point((x,y),1), pitch=.014)
    lid.normals[-1] = normal(lid.points[-1])
    oil_flange(assembly, outer, Deck())
    # Use the diagonal chart for triangulation across the shoulder.
    index, shape = assembly.bonnet_panel
    rows = shell.points[index].reshape(shape)
    r = rows[1:9,3:21]
    edge = np.vstack((r[0,:-1], r[:-1,-1], r[-1,:0:-1], r[:0:-1,0]))
    faces = shell.faces[index].reshape(2,shape[0]-1,shape[1]-1,3)
    keep = np.ones(faces.shape[1:3], bool)
    keep[1:8,3:20] = False
    shell.faces[index] = faces[:,keep].reshape(-1,3)

    def fill(u,y):
        h = loft(np.array([1000*u]),np.array([1000*y]))[0][0]*.001
        return u+h, y, h

    patch(shell, edge, [outer], np.array([[1,0],[0,1],[-1,0]]), fill=fill, pitch=.021)
    shell.normals[-1] = normal(shell.points[-1])
    field = shell.normals[index].reshape(shape)[1:9,3:21]
    shell.normals[-1][:len(edge)] = np.vstack((field[0,:-1],field[:-1,-1],
                                               field[-1,:0:-1],field[:0:-1,0]))
    radii = [r for _, kind, r, _ in survey().values() if kind == "button"]
    host = Cast(shell, 2)
    # Only the final triangulated deck gives a flush seat in 0459.
    for uv, kind, radius, xy in survey().values():
        if xy and kind == "screw":
            stud(screws, *host.seat(uv, 1), radius)
    for uv, radius in zip(DESIGN["seats_mm"], radii, strict=True):
        oil_button(part, host, np.array(uv)*.001, radius)
    latch(leaf, Cast(lid, 2), np.asarray(DESIGN["centre_mm"])*.001)
