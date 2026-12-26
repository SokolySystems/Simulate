"""Check five-inch longitudinal second differences on the composed exterior.

Run with a composed US(D)A path. Values are mm per five-inch step squared.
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
