"""Periodic cubic forming tool for the rolled perimeter of the cooling duct."""

import numpy as np

COURSES = 8
STATIONS = 110


def form(rings):
    """Smooth on the closed ring, including the through-join second derivative.

    Share a parameter through the thickness. Weight the three screw seats
    more heavily than the wide upper tangent of 0438 and 0439. The eighth
    course splits the tightest part of the section at the leading tangent.
    """
    p = np.stack(rings, axis=1)
    n = len(p)
    d = np.roll(np.eye(n),-1,axis=0)-np.eye(n)
    lap = d.T@d
    w = np.eye(n)
    w[60,60] = 50
    smooth = np.linalg.solve(w+.66*lap@lap,w)
    # Periodic interpolating cubic B-splines. Each node lies at the
    # weighted mean of its three neighbouring de Boor points.
    c = np.linalg.solve(np.eye(n)-lap/6,smooth)@p.reshape(n,-1)
    j = np.arange(STATIONS)*n/STATIONS
    k = j.astype(int)
    f = j-k
    g = 1-f
    b = np.column_stack((g**3,4-6*f*f+3*f**3,4-6*g*g+3*g**3,f**3))/6
    points = c[(k[:,None]+np.arange(-1,3))%n]
    q = np.einsum('ijk,ij->ik',points,b).reshape(STATIONS,7,3).transpose(1,0,2)
    # 0438. Approximate 17 mm roll over the front, opening out into
    # the return. Hermite mid-section with chord-normalized tangents.
    length = np.linalg.norm(np.diff(q,axis=0),axis=2)[...,None]
    start = length[2]*(q[3]-q[1])/(length[1]+length[2])
    end = length[2]*(q[4]-q[2])/(length[2]+length[3])
    mid = .5*(q[2]+q[3])+.125*(start-end)
    return np.insert(q,3,mid,axis=0)


def split(row, height, inner):
    """Bracket the actual split for each course, independent of sampling density."""
    z = row[:,2]
    a = np.flatnonzero((z[:-1]-height)*(z[1:]-height)<=0)
    i = a[-1 if inner else 0]
    v = row[i+1]-row[i]
    return row[i]+v*((height-z[i])/v[2])


def ceiling(meshes):
    """Apply the 0437–39 joint reach and crown fit through the port return.

    Both views see a different depth along this arc. Keep the forward
    tangent and the stud cheek fixed, carry the baffle with the lip.
    """
    from skin_features import fair_section
    from skin_shoulder import ease

    def move(p):
        x, y, z = p.T
        window = ease((y-1.90)/.038)*ease((2.010-y)/.042)*ease((z-.104)/.028)
        t = (x[:,None]+np.arange(245,334,11)*.001)/.014
        delta = np.exp(-t*t) @ np.array([
            [-1.56,-.24],[.13,-.48],[2.14,-.25],[3.82,-.21],[4.,-.22],
            [4.,-.27],[4.,-.81],[1.58,.17],[-1.17,1.34]])
        return p + np.column_stack((0*x,.001*window[:,None]*delta))

    fair_section(meshes, ("NoseBowl/WhitePaint","NoseBowl/Baffle"), move)
