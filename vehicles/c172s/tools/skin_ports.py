"""Control run passages at the neutral sheet intersections, dimensions in mm."""

import numpy as np
from wing_data import sockets


def root(group):
    """Cabin and inner wing webs. The former WS 22.64 closure no longer exists."""
    body = group == 'cab'
    for s in (-1,1):
        yield (514*s,-294,719),(30,9,10)
        yield (519*s,-136,729),(38,14,44)
        for y,z in [(-426,695 if s<0 else 705),(-486,705 if s<0 else 695)]:
            yield (516*s,y,z),(32,9,9)
    yield (514,-224 if body else -254,737 if body else 767),(32,14,15)


def ports(group):
    """A tool spans one skin only. Mirror the drive stations, preserve handed runs."""
    if group in ('wing','cab'):
        yield from root(group)
    if group == 'wing':
        for s in (-1,1):
            # Flap carriage wells fold across the lower corner of the rear spar.
            for (x,y,z), size in (*sockets.carriage_mm, sockets.rod_mm):
                yield (x*s,y,z), size
    if group == 'fixed':
        # Trim cables meet the stabilizer underside after union with the cone.
        yield (114,-4570,307),(16,12,27)
        yield (474,-4656,328),(13,23,22)
        for s in (-1,1):
            yield (59*s,-4635,221),(12,52,12)
        for y,z in ((-4682,263),(-4696,342)):
            yield (0,y,z),(11,29,15)
    if group == 'Rudder':
        for s in (-1,1):
            yield (26*s,-4834,275),(30,39,52)
            yield (24*s,-4833,208),(24,31,27)
    if group == 'Elevator':
        yield (474,-4930,352),(18,104,30)


def returns(assembly, group, faces, origin):
    """Short open returns on exposed apertures. Preserve the carriage sweep."""
    from skin_mesh import grid

    if group not in ('wing','fixed','Rudder','Elevator'):
        return
    if group == 'wing':
        part = assembly.group('Airframe/WingServices','wing_structure')
    elif group == 'fixed':
        part = assembly.group('Airframe/TailServices','cabin_exterior')
    else:
        part = assembly.group('ControlSurfaces/'+group,group.lower())
    surface = part("Seam","ControlReveals")
    edges = np.stack([faces, np.roll(faces,-1,axis=1)],axis=2).reshape(-1,2,3)
    for centre,size in ports(group):
        x,y,z = centre
        if group == 'wing' and abs(x)<600:
            continue
        lo,hi = (np.array(centre) + np.array([[-.5],[.5]])*size)*.001
        local = edges[((edges>lo-.0002)&(edges<hi+.0002)).all((1,2))]
        pairs = {(tuple(a),tuple(b)) for a,b in local}
        # Remove shared edges. Retain every segment at the folded spar.
        rim = [(a,b) for a,b in pairs if (b,a) not in pairs]
        if group == 'wing':
            direction = [0, int(abs(x)<3000), 1]
        elif group == 'Rudder':
            direction = [-np.sign(x),0,0]
        elif group == 'Elevator' or y>-4600:
            direction = [0,0,1]
        else:
            direction = [0,1,0]
        for segment in sorted(rim):
            a = np.asarray(segment)-origin
            if np.linalg.norm(a[1]-a[0]) > .00008:
                grid(surface,[a,a+.0035*np.array(direction)])


def split_returns(assembly):
    """Interrupt the old dark strip where each flap lug enters the web."""
    from surfaces import Mesh

    key = "Airframe/WingServices/SlotReturn"
    mesh = assembly.meshes[key]
    split = Mesh()
    base = 0
    for p,f,n in zip(mesh.points, mesh.faces, mesh.normals):
        axis = abs(p[:,0])
        centre = min((p[0] / 1000 for p, _ in sockets.carriage_mm),
                     key=lambda x: abs(x-axis.mean()))
        for left,right in [(axis.min(),centre-.006),(centre+.006,axis.max())]:
            q = p.copy()
            q[:,0] = np.sign(p[:,0])*np.interp(axis,[axis.min(),axis.max()],[left,right])
            q[:,2] += .0314*(abs(q[:,0])-axis)
            split.add(q,f-base,n)
        base += len(p)
    assembly.meshes[key] = split
