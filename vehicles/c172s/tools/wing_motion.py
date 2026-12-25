"""Wing bearing relief, track hardware and flap-angle channel in the surveyed jig."""
import numpy as np

from surfaces import X,Y,Z,unit
import wing_data as wd
import wing_survey as foil


def sections(name,samples,side):
    """Fold the nose into the clevis bays, keeping a closed, mirrored control."""
    flap = name=='Flap'
    depth, width = (.060,.020) if flap else (.029,.014)
    centers = list(wd.HINGES[name])
    if not flap:
        centers.append(wd.sockets.rod_mm[0][0]*.001)
    entries = [(x,h,False) for x,h in samples
               if all(abs(x-u)>width+.015 for u in centers)]
    for u in centers:
        for s in (-1,1):
            entries.extend([(u+s*width,0,True),(u+s*(width+.012),0,False)])
    for x,h,cut in sorted(entries):
        row = foil.moving(side*x,flap,h)
        if cut:
            # Return the centre section behind the slot. Preserve the
            # thickness of the hem and do not leave zero length edges.
            stop = foil.jig(foil.pin(side*x,flap))[1]-depth
            start = row[9,1]
            row[:,1] -= (start-stop)*np.clip((row[:,1]-start+.185)/.185,0,1)
        yield row


def linkage(hw,x,flap):
    """Forked track rail or fixed barrel support, centred on the neutral pivot."""
    p = foil.pin(x,flap)
    a = foil.mount(('Flap' if flap else 'Aileron')+('Right' if x>0 else 'Left'))[1]
    def tube(name,start,end,r):
        hw("Forging",name).bar(*foil.jig([start,end]),r,10)
    if flap:
        u = unit(Y+.25*Z)
        n = unit(np.cross(a,u))
        for s in (-1,1):
            for h in (-1,1):
                center = p+s*.013*a+h*.0115*n
                tube("TrackRails",center-.040*u,center+.035*u,.0023)
            center = p+s*.013*a+.034*u
            tube("TrackWeb",center-.012*n,center+.012*n,.0023)
            tube("TrackAnchor",center,center+.003*u,.0023)
    else:
        tube("BearingFork",p+.027*Y-.006*Z,p+.0125*Y,.0032)


def schedule(assembly):
    """Compose translation followed by rotation in the inclined local bearing frame.

    FlapLeft/Right roles implement rotation alone. Use the exterior joint
    stack so the carriage moves with the flap. The estimated straight
    32 mm run follows the modelled guides, not a measured track schedule.
    """
    for path,(mat,role,_,label) in assembly.metadata.items():
        if not path.startswith('ControlSurfaces/Flap'):
            continue
        mount = path.split('/')[1]
        from pxr import Gf
        a = foil.mount(mount)[1]
        rotation = np.array(Gf.Matrix3d(Gf.Rotation(Gf.Vec3d.XAxis(),Gf.Vec3d(*a))))
        stroke = np.array(wd.flap.travel_m) @ rotation.T
        joints = (('flap_angle',np.zeros(3),unit(stroke),np.linalg.norm(stroke)/30,True),
                  ('flap_angle',np.zeros(3),X,np.pi/180,False))
        assembly.metadata[path] = mat,'cabin_exterior',joints,label
