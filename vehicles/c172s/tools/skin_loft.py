"""Developed rear skins. FS in inches, section coordinates in metres.

Use the survey rings solely as material coordinates. Heights and half sections
are specified on the two end frames. The centre of the underside at FS 119.54
is -301 mm in the free photo network. Both drawings constrain the slope.
"""
from functools import lru_cache

import numpy as np


def keel(station):
    """Centreline from the flat pan, through the gear box, to the towing eye."""
    line = -.301 + .0038185*(station - 119.54)
    # Match slope and height at each tangent of the gear bay.
    t = np.clip((station-27)/38.33, 0., 1.)
    return -.606 + (line+.606)*t*t*(3-2*t) - .0038185*38.33*t*t*(1-t)**2


@lru_cache(maxsize=1)
def _jig():
    """Material coordinates of generator ends, including the corner rolls."""
    from skin_body import AFT, FLOOR_Y, bottom, width, cone_sections, reshape
    rows = [r[:33] for r in cone_sections()[::-1]]
    cone_y = len(rows)
    for y in np.unique(np.r_[FLOOR_Y, np.linspace(AFT, .66, 81)]):
        if not AFT < y <= .66:
            continue
        base = bottom(y)
        flank = [(width(y,z), y,z) for z in np.linspace(base[-1,2],.05,13)[1:]]
        roof = [(v,y,h) for v,_,h in rows[cone_y-1][24:]]
        rows.append(np.vstack((base, flank, roof)))
    rings = np.array(rows)
    grid = reshape(rings.reshape(-1,3)).reshape(rings.shape)
    return rings[:,0,1], grid[:,:,[0,2]]


def _section(station):
    """One half-section with tangent lower corners and an elliptical crown."""
    s = station[:,None]
    f = (s-108)/(205.812-108)
    w = .440 + (.158-.440)*f
    r = .044 + (.022-.044)*f
    z0 = keel(s)
    # The bottom straight and its corner share the last tangent.
    runs = np.array([0,.18,.36,.54,.72,.86,1.])
    rise = .114 + (.083-.114)*f
    side = z0+r+(.504-rise-z0-r)*np.array([.062,.136,.22,.307,.394,.481,
                                           .568,.655,.742,.829,.916,1.])
    angle = np.linspace(0,np.pi/2,10)[1:]
    x = np.c_[np.zeros((len(s),12)),w+np.zeros_like(side),w*np.cos(angle)]
    z = np.c_[np.zeros((len(s),12)),side,.504-rise*(1-np.sin(angle))]
    # Same section as the hatch and pan. Space the material samples in
    # finished height, undoing the keel lift that _develop applies below.
    from skin_baggage import roll, inset
    run, height, power = roll(s)
    lift = .024*_smooth((s-47)/45)*np.clip((205.812-s)/98,0.,1.)
    level = z-z0-lift
    level[:,:7] = 0
    level[:,7:15] = np.minimum(1.,level[:,15:16]/.155)*np.array(
        [.0016,.006,.013,.023,.035,.058,.089,.122])
    z = z0+np.minimum(level/(1-lift/.041),level+lift)
    x[:,:16] = w - .001*inset(level[:,:16]/(.001*height),run,power)
    x[:,:7] = (w-.001*run)*runs
    # The saddle returns around the tube only behind the stabilizer spar.
    k = np.clip((s-205.812)/24.4,0,1)
    x *= 1-.89*k**5
    return np.stack((x,z),axis=-1)


def _smooth(t):
    v = np.clip(t,0.,1.)
    return v*v*(3-2*v)


def _develop(points, mapped):
    x,y,z = points.T
    bx,by,bz = mapped.T
    ys,grid = _jig()
    i = np.clip(ys.searchsorted(y),1,len(ys)-1)
    t = np.clip((y-ys[i-1])/(ys[i]-ys[i-1]),0,1)
    form = grid[i-1]+t[:,None,None]*(grid[i]-grid[i-1])
    # Project onto the local material edge, retaining the signed offset of
    # seals, trim, stamped fasteners and the inspection port on that edge.
    u = np.c_[abs(x),z]
    diff = u[:,None]-form[:,:-1]
    edge = np.diff(form,axis=1)
    w = np.clip((diff*edge).sum(2)/(edge*edge).sum(2),0,1)
    j = ((diff-edge*w[:,:,None])**2).sum(2).argmin(1)
    row = np.arange(len(i))
    blend = w[row,j,None]
    def at(v):
        return v[row,j]*(1-blend)+v[row,j+1]*blend
    source = at(form)
    # The side wall rolls forward for rudder clearance. The lower flange
    # continues beneath the pivot to FS 228.69. Turn it back on the radius
    # before reaching the swept envelope of the rudder shoe.
    run = .079*_smooth((-by-4.34)/.287)*(1-_smooth((j+blend[:,0]-9)/3))
    by -= run
    s = (1.10728-by)/.0254
    target = at(_section(s))
    dx,dz = (u-source).T
    # Continue the vertical flanks through the luggage bay. The heights of
    # both door jambs remain independent of the roll below the opening.
    a = _smooth((s-66)/9)
    b = _smooth((-y-1.75)/.11)
    side = _smooth((j+blend[:,0]-10)/1.35)
    base = _smooth((s-46)/20)
    lower = _smooth((s-19)/12)*_smooth((.56-abs(x))/.27)
    deck = _smooth((j+blend[:,0]-22)/2)
    fx = a*(1-deck*(1-b))
    # Limit the forward change to the pan. The lower edge of the cabin
    # door and the luggage bay are above the bend of the sheet.
    side = np.maximum(side, _smooth((z-form[:,11,1]+.008)/.008))
    fz = np.maximum(lower,base)*(1-side)+side*b
    # Preserve the floor ledge. A wider turn would clip the lower hinge.
    fz = np.where(y<=-1.86,1.,fz)
    # Inboard of the longerons carry the crown, avoiding translation of
    # the central portion of the rear glass into the outer wall.
    bx += fx*(np.sign(x)*(target[:,0]+dx)-bx)
    bz += fz*(target[:,1]+dz-bz)
    # The keel clears the gear box before the rise seen in 0446/0453.
    # Squeeze only the bottom turn under the unchanged baggage sill.
    # The cone continues the resulting straight generators to the spar.
    lift = .024*_smooth((s-47)/45)*np.clip((205.812-s)/98,0.,1.)
    bz += lift*np.clip(1-(bz-keel(s))/.041,0.,1.)
    # Opposed views of the starboard letters (0451/0453/0475) put
    # the flank 9-10 mm outboard near FS 166. Preserve both frames
    # and the centreline. Carry the fasteners with the sheet.
    fraction = np.clip((s-120)/(205.812-120), 0., 1.)
    bx += .009*np.sin(np.pi*fraction)**2*_smooth((bx-.018)/.110)
    return mapped


def develop(part, raw, mapped):
    """Return fitted wall, keel and cone points, leaving tail controls alone."""
    x,y,z = raw.T
    if part in ('fin','paint','registration','floor','rearWall','tail','leg') or not np.any(y<.64):
        return mapped
    if part.startswith(('ControlSurfaces/', 'Airframe/Fin','Airframe/Stabilizer',
                        'Airframe/Vor','Airframe/Rivets/Tail','Airframe/MainGear',
                        'Airframe/LiftStrut')):
        return mapped
    mask = (y < .64) & (y >= -1.8601) & (z < .40) & (abs(x)<.61)
    if part in ('cone','Airframe/TailCone','Airframe/Rivets/Cone','body'):
        mask |= y < -1.86
    elif part.startswith("Airframe/TailServices/"):
        mask |= (y < -1.86)&(y > -4.22)&(z < 0)&(z>-.31)&(abs(x)<.23)
    elif 'ExteriorHardware' in part:
        mask |= (y < -1.86)&((y > -2.1)|((z<-.27)&(abs(x)<.05)))
    elif 'DorsalReceiver' in part or 'Antenna' in part or 'Elt' in part:
        mask |= (y < -1.86)&(y > -3.25)&(abs(x)<.22)
    if mask.any():
        mapped[mask] = _develop(raw[mask],mapped[mask])
    return mapped
