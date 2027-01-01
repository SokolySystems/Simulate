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
        yield (114,-4641,308),(16,12,27)
        # 27-31-00 Fig 202. Exit of the threaded rod at the hinge gap.
        yield (511,-4719,366),(20,37,23)
        for s in (-1,1):
            yield (59*s,-4635,221),(12,52,12)
        for y,z in ((-4682,263),(-4696,342)):
            yield (0,y,z),(11,29,15)
    if group == 'Rudder':
        for s in (-1,1):
            # 55-40. Twin horn cheeks at the foot, no second square above.
            yield (24*s,-4828,208),(26,26,15)
            yield (48*s,-4767,366),(69,94,68)
    if group == 'Elevator':
        # Front connection and swept slot for the actuator channel (RH).
        yield (512,-4745,360),(26,31,54)
        yield (511,-4987,335),(22,214,58)
        for s in (-1,1):
            yield (79*s,-4762,361),(16,38,36)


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
    from skin_join import window_specs
    extra = {'fixed':'fin','Rudder':'Rudder'}.get(group)
    for centre,size in [*ports(group),*window_specs().get(extra,[])]:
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
        elif group == 'Rudder' and x==0:
            direction = [0,-1,0]
        elif group == 'Elevator' and z==360:
            direction = [0,-1,0]
        elif group == 'Elevator' and z==361:
            direction = [np.sign(x),0,0]
        elif group == 'Rudder':
            direction = [-np.sign(x),0,0]
        elif group == 'Elevator' or x==114:
            direction = [0,0,1]
        else:
            direction = [0,1,0]
        if group == 'Rudder' and z == 366:
            # One unbroken backing at the spindle. The clipped skin can
            # have sub-0.08 mm edges too short for individual returns.
            angle = np.arange(32) * np.sign(x) * (np.pi / 16)
            ring = np.column_stack((np.full_like(angle, np.sign(x) * 15),
                                    y + 47.4 * np.cos(angle),
                                    z + 34.4 * np.sin(angle)))
            part("WellShadow", "PortLining").cap(.001 * ring - origin)
        for segment in sorted(rim):
            a = np.asarray(segment)-origin
            if np.linalg.norm(a[1]-a[0]) > .00008:
                inner = a+.0035*np.array(direction)
                grid(surface,[a,inner])
                if group == 'Rudder' and z in (208,366):
                    # Recessed boot. The lever emerges through its centre.
                    q = inner.copy()
                    q[:,0] = np.sign(x)*(.014 if z==208 else .015)-origin[0]
                    boot = part("WellShadow","PortLining")
                    grid(boot,[inner,q])
                    if z == 208:
                        boot.add([*q,[q[0,0],.001*y-origin[1],.001*z-origin[2]]],[(0,1,2)])
