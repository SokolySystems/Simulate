"""Control run passages at the neutral sheet intersections, dimensions in mm."""

import numpy as np


def root(group):
    """Cabin and inner wing webs. The former WS 22.64 closure no longer exists."""
    from wing_survey import web
    body = group == 'cab'
    for s in (-1,1):
        yield (514*s,-294,web(-294)+59),(30,9,10)
        yield (519*s,-136,web(-136)+72),(38,14,44)
        for y,z in [(-426,31 if s<0 else 41),(-486,38 if s<0 else 28)]:
            yield (516*s,y,web(y)+z),(32,9,9)
    yield (514,-224 if body else -254,web(-224)+78 if body else web(-254)+108),(32,14,15)


def ports(group):
    """A tool spans one skin only. Mirror the drive stations, preserve handed runs."""
    if group in ('wing','cab'):
        yield from root(group)
    if group == 'wing':
        from wing_motion import passages
        yield from passages()
    if group == 'fixed':
        # Trim cables meet the stabilizer underside after union with the cone.
        yield (114,-4641,325),(16,12,27)
        yield (512,-4727,346),(13,23,22)
        for s in (-1,1):
            yield (59*s,-4635,221),(12,52,12)
        for y,z in ((-4682,263),(-4696,342)):
            yield (0,y,z),(11,29,15)
    if group == 'Rudder':
        for s in (-1,1):
            yield (26*s,-4834,275),(30,39,52)
            yield (24*s,-4833,208),(24,31,27)
    if group == 'Elevator':
        yield (491,-4986,369),(18,104,30)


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
            direction = [0, 1, .34]
        elif group == 'Rudder':
            direction = [-np.sign(x),0,0]
        elif group == 'Elevator' or x==114:
            direction = [0,0,1]
        else:
            direction = [0,1,0]
        for segment in sorted(rim):
            a = np.asarray(segment)-origin
            if np.linalg.norm(a[1]-a[0]) > .00008:
                grid(surface,[a,a+.0035*np.array(direction)])
