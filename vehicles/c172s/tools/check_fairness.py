"""Check roof and dorsal continuity and the composed exterior profiles.

Run with a composed US(D)A path. Local tests use a 25 mm grid.
Longitudinal second differences are mm per five-inch step squared.
Fairings and cutouts remain in the printed ranking, including excluded spans.
"""

import argparse
from pathlib import Path

import numpy as np
from pxr import Usd, UsdGeom

from airframe_map import fs, ws


def triangles(stage, names):
    """Unpack authored triangles in world space, including the closed door leaves."""
    batches = []
    for name in names.split():
        g = UsdGeom.Mesh.Get(stage, '/C172/Airframe/'+name)
        faces = np.array(g.GetFaceVertexIndicesAttr().Get()).reshape(-1,3)
        xyz = np.array(g.GetPointsAttr().Get(),float)
        m = np.array(g.ComputeLocalToWorldTransform(0))
        batches.append((xyz@m[:3,:3]+m[3,:3])[faces])
    return np.vstack(batches)


def cut(mesh, axis, position):
    """Intersect triangles or segments, pairing points in original face order."""
    v = mesh[:,:,axis] > position
    ii,jj = np.where(v != np.roll(v,1,axis=1))
    a,b = mesh[ii,jj],mesh[ii,jj-1]
    d = b-a
    return a+d*((position-a[:,axis])/d[:,axis])[:,None]


def check_crown_blank(mesh):
    """Test the full level crown before the fin removes the central strip."""
    stations = np.arange(115, 230, 5)
    crown = np.array([cut(mesh, 1, fs(s))[:, 2].max() for s in stations])
    change = abs(np.diff(crown * 1000, 2))
    worst = change.argmax()
    print(f"Untrimmed crown at FS {stations[worst+1]} max {change[worst]:.4f} mm")
    if not np.isfinite(change).all() or change[worst] >= 1.5:
        raise ValueError("uneven tailcone crown before cutting the dorsal")


def upper_grid(mesh,x,y):
    """Intersect the finished sheet, including both sides of each join."""
    out = []
    for row in y:
        edges = cut(mesh,1,row-1.e-7).reshape(-1,2,3)
        a,b = edges.transpose(1,0,2)
        dx = b[:,0]-a[:,0]
        ok = abs(dx)>1.e-10
        t = (x[:,None]-a[ok,0])/dx[ok]
        z = a[ok,2]+(b[ok,2]-a[ok,2])*t
        out.append(np.max(np.where((t>=-1.e-5)&(t<=1.00001),z,-np.inf),axis=1))
    return np.array(out)


def check_strip(label, values):
    """Test every complete triple, omitting only cells across a drawn fold."""
    sag = 1000*(np.minimum(values[:,2:],values[:,:-2])-values[:,1:-1])
    turns = abs(np.diff(np.degrees(np.arctan(np.diff(values)/.025))))
    peak = np.nanmax(turns)
    depth = np.nanmax(sag)
    print(f"{label} 25 mm, trough {max(0., depth):.4f} mm, turn {peak:.4f} degrees")
    if not np.isfinite(peak+depth) or peak>3 or depth>.5:
        raise ValueError(f"unfair {label} on the 25 mm grid")


def check_root(stage):
    """Test both fixed skins to the flap jamb and backlight return."""
    mesh = triangles(stage,'CabinTrim HighWingTrim WingServices/RootNose')
    x = np.arange(-32,33)*.025
    y = np.arange(-46,11)*.025
    z = upper_grid(mesh,x,y)
    # Beyond the upper lip only the cabin fairing is fixed. Its last
    # generator is at 1150 mm, before the roll onto the glass retainer.
    inside = (y[:,None]>=-.840)|(abs(x)<=.575001)
    if not np.isfinite(z[inside]).all() or np.any(z[inside]<.62):
        raise ValueError("missing upper sheet between cabin and wing")
    z[~inside] = np.nan
    mirror = np.nanmax(abs(z-z[:,::-1]))*1000
    print(f"roof mirror {mirror:.4f} mm")
    if mirror>.1:
        raise ValueError("roof halves disagree")
    check_strip("roof span",z)
    check_strip("roof chord",z.T)
    # Repeat with a row on the actual header. The main grid stops
    # 17 mm short of the bond and cannot catch a crease in that strip.
    nose = upper_grid(mesh,x,.267-np.arange(13)*.025)
    if not np.isfinite(nose).all() or np.any(nose<.8):
        raise ValueError("missing header shoulder")
    check_strip("header span",nose)
    check_strip("header chord",nose.T)
    # Follow the longitudinal crest across the sewn dorsal nose.
    # The tight transverse bend of the fin is a formed leading edge.
    tail = triangles(stage,'TailCone Fin')
    crest = upper_grid(tail,np.array([0.]),-np.arange(73,117)*.025)
    if not np.isfinite(crest).all():
        raise ValueError("open dorsal joint")
    check_strip("dorsal entry",crest.T)
    # Test the cone on either side of the front fold from its start
    # through the blade station. The first 50 mm includes the folded seam.
    for side in (-1,1):
        cheek = upper_grid(tail,side*np.arange(2,6)*.025,-np.arange(73,90)*.025)
        if not np.isfinite(cheek).all():
            raise ValueError("open dorsal cheek")
        check_strip(f"dorsal cheek {side} across",cheek)
        check_strip(f"dorsal cheek {side} along",cheek.T)


def traces(stage):
    """Sample keel, crown, six flank generators, wing, bonnet and sill."""
    shell = triangles(stage, 'CabinWhite CabinGlass CabinTrim GearStruts TailCone TailServices/Seam TailServices/Enamel DoorRebates NoseCowlingWhite '
                      'Doors/Right/CabinGlass Doors/Right/CabinStripe')
    stations = np.arange(75,229,5)
    sections = [cut(shell,1,fs(s)).reshape(-1,2,3) for s in stations]
    low = np.array([q[:,:,2].min() for q in sections])
    high = np.array([q[:,:,2].max() for q in sections])
    yield 'keel',stations,low,0,230
    # The regular series ends at 225. Also cut the last full bay right
    # through the rudder post so the keel cannot disappear under the shoe.
    post = np.array([218.687, 223.687, 228.687])
    heel = [cut(shell,1,fs(s))[:,2].min() for s in post]
    yield 'keel at post',post,heel,218,229
    # The wrap ends at the deck. Its changing roof slope is reported separately.
    # Behind FS 115 the visible crown follows the dorsal cut. Its final
    # return at the rudder post is part of the fairing.
    yield 'crown',stations,high,115,220
    yield 'fin return',stations[-3:],high[-3:],0,0
    for fraction in (.15,.22,.29,.36,.43,.50):
        xs = []
        for station,q,z in zip(stations,sections,low+fraction*(.504-low)):
            run = cut(q,2,z)
            if len(run)==0 and 200<=station<=225 and fraction==.50:
                # Mid-height crosses the stabilizer opening. Test the vertical
                # generator immediately below the root instead of the void.
                run = cut(q,2,.245)
            xs.append(run[:,0].max())
        yield 'side %g%%'%(100*fraction),stations,xs,75,205.812
    wing = triangles(stage,'HighWingTrim')
    span = np.arange(25,209,5)
    sections = [cut(wing,0,ws(s)).reshape(-1,2,3) for s in span]
    yield 'LE y',span,[q[:,:,1].max() for q in sections],0,0
    yield 'LE z',span,[q.reshape(-1,3)[q[:,:,1].argmax(),2] for q in sections],0,0
    yield 'underside',span,[cut(q,1,.12)[:,2].min() for q in sections],0,0
    cowl = triangles(stage,'NoseCowlingWhite NoseBowl/WhitePaint NoseCowlingStripe')
    front = np.arange(-35,4,5)
    yield 'bonnet',front,[cut(cowl,1,fs(s))[:,2].max() for s in front],0,0
    sill = np.arange(10,111,5)
    yield 'sill',sill,[cut(cut(shell,1,fs(s)).reshape(-1,2,3),2,.279)[:,0].max()
                       for s in sill],0,0


def check_fairness(stage):
    """Rank all bends and enforce the tolerance on the straight shell runs."""
    check_root(stage)
    worst = 0.
    for label, stations, values, start, end in traces(stage):
        bend = np.diff(np.array(values)*1000,2)
        indices = np.argsort(-abs(bend))[:5]
        on_sheet = (stations[:-2]>=start)&(stations[2:]<=end)
        peak = np.max(abs(bend[on_sheet]),initial=0.)
        worst = max(peak, worst)
        ranking = ' '.join(f'{stations[j+1]}:{bend[j]:+.3f}' for j in indices)
        print(f'{label:12} {ranking}',f' straight max {peak:.3f}' if end else '')
    if not np.isfinite(worst) or worst >= 1.5:
        raise ValueError(f'longitudinal second difference {worst:.3f} mm')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('stage',type=Path)
    check_fairness(Usd.Stage.Open(str(parser.parse_args().stage.resolve())))
