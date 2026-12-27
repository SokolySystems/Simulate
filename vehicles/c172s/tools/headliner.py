"""Pressed one-piece roof shell in station space, with independent overhead fittings."""

import numpy as np

from cabin_stations import CEILING, HEADER, carpet, station
from canopy import section
from surfaces import FINISHES, RELIEF, X, Y, Z, rounded, triangles, unit
from windscreen_trim import screw

# Carpet to the actual liner sheet, beneath the roof and above the removable console.
FRONT = station(42)
BACK = station(76)
FORWARD_HEIGHT = CEILING
AFT_HEIGHT = carpet(BACK) + 43*.0254
NOSE = HEADER[1] - .020
TAIL = -1.225


def bell(d, width):
    """Round the crest of a drawn bead."""
    return np.exp(-(d/width)**2)


def inside(distance, width):
    """A rolled transition centred on a forming line."""
    return .5 - .5*np.tanh(distance/width)


def rectangle(x, y, w, h, radius):
    """Distance to a rounded rectangular die, negative in the field."""
    a = abs(x) - w/2 + radius
    b = abs(y) - h/2 + radius
    return np.hypot(np.maximum(a, 0), np.maximum(b, 0)) + np.minimum(np.maximum(a,b), 0) - radius


def rail(y):
    """Continuous land for the fixed door trim and rear apron, from the rail screw rays."""
    aft = np.logaddexp(0, (-y-.744)/.051)*.051
    front = inside(-.17-y, .24)
    x = .438 + .036*front + .004*bell(y+.135,.22) + .038*inside(y+.684,.127) - .212*aft**2
    z = .631 + .025*front + .027*inside(-.561-y,.135)
    z += .004*bell(y+.17,.21) - .005*bell(y-.21,.08)
    # Roll the shelf below the wing fairing at the quarter window.
    # Tangency to the B post and to the rear header is continuous.
    z -= (.012 + .007*inside(y+.80,.11))*inside(y+.595,.061)*inside(-1.108-y,.082)
    # At the aft dogleg the quarter garnish turns inboard before
    # reaching the raked jamb. The return stops short of the glass.
    end = np.logaddexp(0., (-y-1.012)/.066)/3.266
    return x-.043*end, z-.021*end


def emboss(x, y):
    """Single die line on the starboard side of the reading lamps."""
    return rectangle(x-0.205974, y+0.152618, 0.152947, 0.346046, 0.036222)


def field(x, y):
    """One ramp between the recessed field and the rounded windscreen roll."""
    a = abs(x)
    # The 0403 ramp turns around the port corner without a bead
    # between the two tangencies. The two radii also appear in 0404.
    pan = rectangle(a-.2713, y+.16695, .2834, .6161, .0695)
    # Rotate the entire die, including both pairs of tangencies.
    # The 0403 shoulder and 0405 return share the forward radius.
    u, v = a-0.263462, y+0.172459
    angle = 0.019225
    c, s = np.cos(angle), np.sin(angle)
    step = rectangle(c*u+s*v, c*v-s*u, 0.16205, 0.355464, 0.046136)
    # Retain the wider aft channel. Let both transverse runs use
    # the full radius until they turn aft alongside the console.
    forward = inside(-y-.079,.053)
    shoulder = inside(a-.188,.021)
    channel = .020*inside(pan,.0163-.0085*shoulder)
    channel -= .0121*(1-shoulder)*bell(pan-.006,.0272-.008*shoulder)
    channel += .01155*inside(step,.00865)-(.0081-.0041*shoulder)*bell(step-.003,.012)
    # Short inner radius, then a long fall into the front roll.
    # Its longitudinal tangent sits further outboard by the grille.
    roll = rectangle(a-0.280412, y+0.176384, 0.260899, 0.615626, 0.054401)
    # A full return just outside the land catches light from the
    # opposite seat without introducing a second ledge in front.
    # Tighten the inner return, leaving the shoulder with one tangent.
    ramp = 0.007839*inside(step,0.002784)
    # Draw down outside the tangent. Preserve the true depth at the
    # spar, then release it gradually across the shoulder to the roll.
    ramp -= 0.011963*inside(0.004304-step,0.003286)*inside(step-.065,.033)
    ramp += .013*inside(roll+.040,.013) + 0.019056*inside(roll-0.008338,0.012159)
    ramp -= .008*bell(roll-.022,.024)

    draw = channel + forward*(ramp-channel)
    # Do not continue either tool return across the outlet shoulder.
    # Fade the side draws before the plinth and retain a smooth crown.
    draw *= 1 - inside(y+.268,.052)*inside(.318-a,.033)
    draw -= (.0137+.0044*(a-.252))*inside(.110-a,.035)
    # The starboard emboss is on a continuous slope. Let that field
    # run right through to the vent instead of uncovering the port
    # tooling again at the front and rear of the shallow draw.
    tray = .002 + .010*y
    # Fold the shelf across the back of the frame with a short
    # return. Keep it tangent to the long sides of the emboss.
    tray -= .007*inside(y+.365,.012)*inside(x-.294,.020)
    blend = inside(.091-x,.010)
    # Ease the long slope into the front rail with a single roll.
    tray -= 0.017833*inside(0.121145-y,0.013397)
    return draw+(tray-draw)*blend


def forming_height(x, y):
    """Cabin face of the liner, metres. Press depths are estimated from flash contours."""
    a = abs(x)
    # Centre heights are independent of the console. Use a cubic shoulder
    # across the cabin, with its two edges held under the retainer.
    crown = CEILING-.002 - .0035*bell(y-.067,.071)*inside(a-.106,.015) + field(x,y)
    # Slight cloth sag between the mounting lands, dying away before
    # the perimeter roll and the centreline height measurements.
    crown -= .0021*inside(.12-a,.016)*bell(a-.256,.082)*(bell(y+.185,.149)+bell(y+.879,.148))

    crown += .002*bell(y-.164,.042)
    crown += .007*bell(y+.140,.10)*inside(a-.077,.012)
    limit = CEILING + .017 - .037*inside(y+.302,.093)
    fade = .002 + .010*inside(.132-a,.027)*inside(y+.307,.082)
    crown = limit - fade*np.logaddexp(0, (limit-crown)/fade)
    # Press the narrow return into the formed shelf. Its far radius
    # would otherwise flatten against the height limit at the spar.
    line = emboss(x,y)
    crown += 0.005613*inside(line,0.003975) - .0019*bell(line-.0035,.0042)
    # Two straight grades meet above the rear land. The dome sits
    # beneath the sheet, without pushing a separate boss into it.
    aft = y-BACK
    radius = .033
    rear = AFT_HEIGHT + .183*aft + .064*(np.hypot(aft, radius)-radius)
    # The dome rim returns under the end of the console.
    land = .738 + .015*(y+.688)
    front = inside(-.810-y,.010)*inside(y+.590,.042)
    rear += front*.006*np.logaddexp(0.,(land-rear)/.006)*inside(abs(x-.025)-.080,.025)
    blend = np.clip((-y-.388)/.20, 0., 1.)
    return crown+(rear-crown)*blend**2*(3.-2.*blend)


def bay_arc(a, y):
    """Signed distance fore and aft of the curved shoulder in 0400 and 0405."""
    u, v = 0.376163-a+0.140877*(y+0.800007), y+0.701951
    return np.hypot(np.maximum(0.,u), np.maximum(0.,v)) + np.minimum(0.,np.maximum(u,v)) - 0.085965


def sheet(x, y):
    """Press to the two headroom datums before drawing the rolled shoulders."""
    a = abs(x)
    half, bottom = rail(y)
    crown = forming_height(x, y)
    spine = inside(a-.077,.012)/inside(-.077,.012)
    # The centreline is dimensioned at FS42 and 76. Cut the die from
    # those two datums, with zero slope at the centre of each land.
    crown += spine*((FORWARD_HEIGHT-forming_height(0.,FRONT))*bell(y-FRONT,.032)
                    + (AFT_HEIGHT-forming_height(0.,BACK))*bell(y-BACK,.045))
    # Each shoulder rolls progressively downwards. End the press at
    # the straight strip before turning the lip onto the A trim.
    top = HEADER[2]+.004 + .002*bell(x,.240)
    crown += inside(NOSE-.050-y,.027)*(top-crown)
    # Tighten the roll above the pivot so the side-facing visor clears
    # the full shoulder, including its padded tip.
    width = 0.1734 - .084*inside(-.035-y,.048) + .020*inside(y+.602,.083)
    u = np.maximum(0, 1-(half-a)/width)
    # One radiused moulding above the quarter window. Its forward leg
    # rises from the B post and joins the long run on a common arc.
    # Keep the window flange and the headroom lands fixed.
    cross = np.clip((a-.222)/(half-.222), 0., 1.)
    flank = np.clip((a-.280)/.120,0.,1.)
    turn = .91*flank**2*(3.-2.*flank) + .09*cross**2
    arc = bay_arc(a, y)
    bay = crown + (bottom-crown)*turn
    inset = inside(arc,.016)*inside(-1.065-y,.121)
    bay += 0.01606*inset*(1.-cross**3)
    shoulder = crown + (bottom-crown)*u**2.45
    blend = np.clip((-y-.442)/.147, 0., 1.)
    z = shoulder + (bay-shoulder)*blend**2*(3.-2.*blend)
    # Continue the pressed shelf behind the outlet to a common
    # quarter round on both sides, just ahead of the rear bay.
    reach = rectangle(x, y+0.423368, 0.689048, 0.247588, 0.057329)
    ledge = inside(reach,0.01087)*inside(y+.330,.038)
    z -= 0.010785*ledge*inside(.103-a,.021)
    # Recess the outlet and turn a narrow annular lip down around it.
    cup = np.hypot((a-.397)*2.12, y+.4124)
    seat = .74115 - 2.18*(a-.3968) - .33*(y+.4124)
    cup_draw = (seat-z)*inside(cup-.038,.016)
    # Compress the cloth under the edge of the console. The two lands
    # meet just above the rolled corner, with no visible vertical wall.
    axis = console_axis(y)
    span = abs(x-axis)
    land = inside(span-.111,.032)*inside(.047-span,.023)
    land *= inside(y-.154,.033)*inside(-.590-y,.060)
    reveal = .0022 + .006*bell(y+.431,.130)
    # Finish the console land before the inboard return of the emboss.
    land *= inside(x-.100,.009)
    z -= land*.003*np.logaddexp(0, (z-fascia(y)-reveal)/.003)
    # The backlight cap is shallow at the centre and changes radius
    # at the dogleg. Both rear shoulders end on this same transverse die.
    z += cup_draw - .0075*bell(cup-.054,.018)
    crown_end = .640 + .019*bell(a,.153)
    cap = crown_end + (bottom-crown_end)*(a/half)**3
    end = np.clip((TAIL+.215-y)/.215, 0., 1.)
    return z + (cap-z)*end**2*(3.-2.*end)


def courses():
    """Concentrate samples at the drawing tools and across the pocket rim."""
    return np.unique(np.round(np.r_[np.linspace(TAIL,-.82,16), BACK,
        -.795, -.782, np.linspace(-.77,-.58,9), np.linspace(-.55,-.37,10),
        np.linspace(-.36,-.32,5), -.326, -.322, -.317, np.linspace(-.30,-.04,14),
        -.029, -.016, -.010, -.005, -.002, .002, .005, .008, .011, .014, .017, .021, .024, .038, FRONT, .061, .079, .092,
        np.linspace(.098,.133,7), np.linspace(.137,.162,7), np.linspace(.162,NOSE,6)[1:]],7))


def boundary(x):
    """Round the two short draw corners under the front rail with extra transverse chords."""
    u = x[-1]
    n = len(u)
    indices = [0]
    extra = []
    faces = []
    for j, (a,b) in enumerate(zip(u[:-1],u[1:],strict=True)):
        count = 7 if max(abs(a),abs(b)) > .355 else 1
        extra.extend(np.linspace(a,b,count,endpoint=False))
        indices.append(len(extra))
    extra.append(u[-1])
    points = np.column_stack((extra,np.full(len(extra),NOSE),sheet(np.array(extra),NOSE)))
    base = x.size - n
    for j,(a,b) in enumerate(zip(indices[:-1],indices[1:],strict=True)):
        left = base-n+j
        centre = (a+b)//2
        faces.extend((left,base+k,base+k+1) for k in range(a,centre))
        faces.append((left,base+centre,left+1))
        faces.extend((left+1,base+k,base+k+1) for k in range(centre,b))
    return points, np.asarray(faces)


def refine_bends(p, f):
    """Bisect shared chords where the normal changes fastest round a front radius."""
    edges = np.vstack([f[:,[k,(k+1)%3]] for k in range(3)])
    edges = np.unique(np.sort(edges,axis=1),axis=0)
    a,b = p[edges].transpose(1,0,2)
    x,y = ((a+b)*.5)[:,:2].T
    # Protect the perimeter. Neither the die nor the boundary vertices
    # depend on this tessellation pass.
    turn = ((abs(x)>.114) & (abs(x)<.435) & (y>-.074) & (y<.176))
    turn |= (abs(bay_arc(abs(x), y)) < .028) & (abs(x) > .215)
    turn |= abs(emboss(x,y)) < .017
    # Keep the short radial chords between the nozzle and its drawn lip.
    turn |= np.hypot(2.12*(abs(x)-.397), y+.4124) < .080
    ids = edges[turn]
    x,y = x[turn],y[turn]
    z = sheet(x,y)
    normals = tangents(p)
    chord = np.linalg.norm(normals[ids[:,0]]-normals[ids[:,1]],axis=1)
    sag = np.abs(z-(a[turn,2]+b[turn,2])*.5)
    priority = chord + 250*sag
    chosen = np.argsort(-priority,kind="stable")[:1380]
    split = {tuple(ids[i]):len(p)+j for j,i in enumerate(chosen)}
    vertices = np.vstack((p,np.column_stack((x,y,z))[chosen]))
    faces = []
    for tri in f:
        parts = [tuple(tri)]
        while parts:
            u,v,w = parts.pop()
            for a,b,c in ((u,v,w),(v,w,u),(w,u,v)):
                mid = split.get((min(a,b),max(a,b)))
                if mid is not None:
                    parts.extend(((a,mid,c),(mid,b,c)))
                    break
            else:
                faces.append((u,v,w))
    return vertices,np.asarray(faces)


def tangents(p):
    """Inward normals of the pressing, with a narrow stencil across the front return."""
    x,y = p[:,:2].T
    h = .004 - .002*bell(y,.030)*bell(abs(x)-.246,.124)
    dx = sheet(x+h,y)-sheet(x-h,y)
    dy = sheet(x,y+h)-sheet(x,y-h)
    return unit(np.column_stack((dx,dy,-2*h)))


def turn_normals(points, normals):
    """Average the vinyl tangents over the tight inner turns of both pans."""
    # Average the two ends of the rolled tool across a small disk.
    # A discrete radial sample on the shoulder can otherwise tip one
    # triangle towards the flash independently of both its neighbours.
    x, y = points[:, :2].T
    bend = np.hypot(abs(x)-.228, y+.040)
    inner = bell(bend-.046, .026)*inside(abs(x)-.222,.005)*inside(-.031-y,.006)
    outer = bell(abs(x)-.154,.047)*bell(y-.085,.063)
    weight = 1.-(1.-inner)*(1.-outer)
    selected = weight > .001
    arc = points[selected]
    angles = np.arange(24) * (np.pi/12)
    disk = np.column_stack((np.cos(angles), np.sin(angles), np.zeros(24)))
    disk[::2] *= .55
    radius = .012 - .006*outer[selected]
    samples = tangents((arc[:,None]+disk*radius[:,None,None]).reshape(-1,3))
    normals[selected] += weight[selected,None]*(samples.reshape(-1,24,3).mean(axis=1)-normals[selected])
    normals[selected] = unit(normals[selected])


def simplify(p, f, normals, loop, sag, slope):
    """Collapse short chords while retaining the boundary and the curved tool profile."""
    pinned = np.zeros(len(p),bool)
    pinned[loop] = True
    # Retain the two centreline knots that define the installed headroom.
    pinned |= (p[:,0] == 0.) & ((abs(p[:,1]-FRONT)<1e-6) | (abs(p[:,1]-BACK)<1e-6))
    for _ in range(16):
        # Evaluate moving each end of an edge to the other. Every incident
        # face must stay upright and its plane must still pass close to the
        # removed knot. Cost includes the corresponding change in shading.
        fan = np.vstack([np.roll(f,i,axis=1) for i in range(3)])
        fan = fan[~pinned[fan[:,0]]]
        order = np.argsort(fan[:,0], kind="stable")
        start = np.bincount(fan[:,0],minlength=len(p))
        a,b = fan[:,:2].T
        candidates = np.linalg.norm(p[a]-p[b],axis=1)<.036
        a,b = a[candidates],b[candidates]
        counts = start[a]
        group = np.repeat(np.arange(len(a)),counts)
        offsets = np.cumsum(counts)-counts
        index = np.arange(len(group)) + (np.cumsum(start)[a]-counts-offsets)[group]
        i,j,k = fan[order[index]].T
        v = b[group]
        keep = (v!=j)&(v!=k)
        i,j,k,v = (l[keep] for l in (i,j,k,v))
        # Extrapolate in XY onto the replacement triangles.
        q,r = p[j,:2]-p[v,:2], p[k,:2]-p[v,:2]
        d = p[i,:2]-p[v,:2]
        def area(u,w):
            return u[:,0]*w[:,1]-u[:,1]*w[:,0]
        det = area(q,r)
        u = area(d,r)/np.minimum(det,-1e-10)
        w = area(q,d)/np.minimum(det,-1e-10)
        height = p[v,2]*(1-u-w)+u*p[j,2]+w*p[k,2]
        n = (1-u-w)[:,None]*normals[v]+u[:,None]*normals[j]+w[:,None]*normals[k]
        cost = np.maximum(abs(height-p[i,2])/sag,np.linalg.norm(n-normals[i],axis=1)/slope)
        cost[det>=-1e-7] = np.inf
        errors = np.zeros(len(a))
        np.maximum.at(errors,group[keep],cost)
        # Retire disjoint fans together. A local minimum wins each neighbourhood.
        errors += np.arange(len(a))*1e-15
        best = np.full(len(p),np.inf)
        np.minimum.at(best,a,errors)
        nearest = best.copy()
        np.minimum.at(nearest,fan[:,0],best[fan[:,1]])
        pick = (errors<1)&(errors==nearest[a])&(errors==best[a])
        if not pick.any():
            break
        remap = np.arange(len(p))
        remap[a[pick]] = b[pick]
        f = remap[f]
        f = f[(f!=np.roll(f,1,axis=1)).all(axis=1)]
    used,indices = np.unique(f,return_inverse=True)
    return used,indices.reshape(-1,3)


def shell(part):
    """One closed 2 mm pressing. Keep the folded edge hard at both tangent breaks."""
    y = courses()[:,None]
    # Divide each tool radius into several chords without wasting
    # courses under the centre cover or in the flat floor of the well.
    half = rail(y)[0]
    a = np.r_[0., .034, .068, .088, np.linspace(.099,.18,12),
              np.linspace(.194,.269,5), np.linspace(.274,.305,6),
              np.linspace(.322,.405,6), np.linspace(.414,.456,6), .472, .487]
    x = np.r_[-a[:0:-1],a] * (half/.487)
    # Keep the courses parallel to the long edges of the small frame.
    guide = np.r_[.099,.108,.116,.120,.123,.126,.129,.133,.14,.15,.16,.18,
                  .194,.211,.228,.248,.266,.274,.279,.282,.285,.289,.296]
    x[:, len(a)+3:len(a)+3+len(guide)] += inside(abs(y+.15)-.207,.026) * (
        guide - x[:,len(a)+3:len(a)+3+len(guide)])
    x,y = np.broadcast_arrays(x,y)
    z = sheet(x,y)
    ids = np.arange(x.size-x.shape[1]).reshape(x[:-1].shape)
    # Choose the diagonal that runs along the highlight.
    a,b,c,d = ids[:-1,:-1],ids[1:,:-1],ids[1:,1:],ids[:-1,1:]
    h = z.ravel()
    along = abs(h[a]-h[c]) <= abs(h[b]-h[d])
    f = np.vstack((triangles(a[along],b[along],c[along],d[along]),
                   triangles(b[~along],c[~along],d[~along],a[~along])))
    end,fan = boundary(x)
    p = np.vstack((np.stack((x,y,z),axis=2)[:-1].reshape(-1,3),end))
    edge_count = len(p)
    p,f = refine_bends(p,np.vstack((f,fan)))
    outer = p+.002*Z
    liner = part("LinerCloth","Headliner")
    # Use the tangent planes of the die on the broad faces. The
    # narrow cut edge has its own normals at the sheet boundary.
    normals = tangents(p)
    loop = np.r_[ids[0,:-1],ids[:,-1],np.arange(edge_count-1,ids.size-1,-1),ids[:0:-1,0]]
    # Keep matching triangulations on both sides so every vertical
    # section remains 2 mm thick, even in the outlet pressings.
    used, faces = simplify(p, f, normals, loop, .00091, .116)
    turn_normals(p, normals)
    # A long chord across a steep return can turn past the die
    # tangent. Ease only those normals towards the sheet normal
    # until they face every triangle of the retained fan.
    a, b, c = p[used[faces]].transpose(1, 0, 2)
    direction = unit(np.cross(b-a, c-a))
    cosine = np.einsum("ik,ijk->ij", direction, normals[used[faces]])
    ease = np.zeros(len(p))
    np.maximum.at(ease, used[faces], (.025-cosine)/(-direction[:,2:3]-.012))
    normals = unit(normals - ease[:,None]*Z)
    liner.add(p[used], faces, normals[used])
    liner.add(outer[used], faces[:,::-1], -normals[used])
    rim = np.vstack((p[loop],outer[loop]))
    a = np.arange(len(loop))
    b = np.roll(a,-1)
    liner.add(rim,triangles(a,b,b+len(a),a+len(a)))


def console_axis(y):
    """Return the skirt to the centreline behind the rear dome (0400)."""
    shoulder = .0346 * inside(y+.636,.086)
    shoulder -= .012 * inside(y+.731,.043) + .021 * inside(y+.812,.018)
    return shoulder - .009 * bell(y+.16,.177)


def fascia(y):
    """Dished face on the central raised console, including the rear dome seat."""
    # Shallow draw across the speaker partition. The screw and both
    # lamp lands share the same uninterrupted surface.
    front = .802 - .002*bell(y+.08,.076) - .003*inside(.004-y,.026)
    # Dish the front bay around the grille. Its flange nests in
    # the pressing, leaving only the narrow rolled bead in profile.
    front -= .00275*bell(y-.080,.084)
    front -= .0027*bell(y-.003,.008) + .0105*inside(y+.16,.055)
    # The crease that separates the speaker bay from the reading
    # lamps has a narrow bottom inside the broader draw (0403/0405).
    front += .0011*bell(y-.003,.0024)
    # Recess the aft end of the moulding around the dome and draw
    # the shoulder harness seat into the declining face.
    rear = .711 + .026*np.tanh((y+.721)/.094)
    # The underside continues over the dome, without the abrupt
    # step that hid the switch from the door. Ease into the skirt.
    rear += (.718-rear)*inside(abs(y+.756)-.059,.029)
    rear += .007*bell(y+.805,.042)
    z = front + (rear-front)*inside(y+.397,.091) + .006*bell(y+.421,.065)
    return z


def console(part):
    """Rolled rim swept around a tapered tray, with plan radii at both ends."""
    # Independent courses for the rolled central spine. Extra stations
    # belong at the dome shoulder, shallow partition and the end radii.
    run = np.r_[np.linspace(-.850,-.818,6), -.81, -.803, -.798, -.792, -.785, -.758, -.738, -.718, -.705, -.697, -.684,
                -.665, -.657, -.649, np.linspace(-.634,-.343,14),
                np.linspace(-.32,-.04,13), -.023,-.011,-.005,.001,.003,.005,.011,.021,
                np.linspace(.034,.141,7), np.linspace(.147,.171,6), .174, .1755, .176, .17645]
    loops = []
    for y in run:
        radius = .0355
        t = max(0.,y-.141, -.815-y)
        width = .0815 - .0055*inside(y+.434,.138) - radius + np.sqrt(radius**2-t*t)
        # The aft-facing view sees a fuller starboard corner over
        # the speaker. Keep the screw land and port tangent fixed.
        flare = .0016*bell(y-.071,.087) + .00255*bell(y+.063,.099)
        width += flare - .004*bell(y+.792,.065)
        h = fascia(y)
        # Keep the narrow reveal independent of the buried side of
        # the tray. A single tall quad here interpolated baked light
        # from behind the sheet across each diagonal of the skirt.
        # The port edge narrows past the grille towards the reading
        # lights. Hold the opposite lip on its original tangent.
        taper = .0032*bell(y-.053,.082) + .0018*bell(y+.061,.058) - .0016*bell(y+.142,.086)
        # Widen the port rail over the reading lights. Both edges
        # stay tangent at the forward screw and the belt pedestal.
        taper += .0041*bell(y+.207,.158)
        width += taper
        axis = flare + console_axis(y) - taper
        left, right = sheet(axis + width*np.array([-1., 1.]), y)
        # Let the narrow flange continue the tangent of the long lip
        # across the local step beneath the forward spar.
        left, right = max(h+.0033,left), max(h+.0033,right)
        # Only the exposed lower corners need the rolled section.
        radius = .0015 + .0018*bell(y-.035,.146)
        u,v = rounded(2*width, .020, radius, 4)[:10].T
        z = np.r_[h+.010-v, left-.0006, left+.003, right+.003, right-.0006]
        u = np.r_[u, -width, -width-.006, width+.006, width]
        # Round the end toward the screw and return the skirt behind
        # the cloth. A flat end cap leaves two corners at the tangent.
        end = np.clip((y-.160)/.0165,0.,1.)**2
        tip = y + end * (.0034 - .005*(u/.082)**2)
        z += end * (.0026 + .0010*np.cos(41*u))
        # The starboard flange rolls down over the edge of the
        # reading light tray before it turns up to the headlining.
        z[:4] -= .0018*bell(y+.036,.155)*np.array([1., 1., .88, .54])
        loops.append(np.column_stack((u+axis, tip, z)))
    section(part("ConsoleIvory","Console"),loops)
    screw(part, np.array([.00055,.1642,fascia(.1642)+.0006]), -Z, .00465)
    screw(part, np.array([-.01295,-.1516,fascia(-.1516)-.0012]), -Z, .00355)
    screw(part, np.array([-.0096,-.8259,fascia(-.8259)]), -Z, .0035)
    # The grille is slightly raked relative to the screw land. Both
    # ellipse axes in 0403 and 0405 constrain the same circular rim.
    speaker = np.array([-.0017,.0797,fascia(.0797)-.00155])
    normal = unit(-.016*X+.034*Y-Z)
    across = unit(X-.016*Z)
    along = np.cross(across,normal)
    part("ConsoleIvory","SpeakerFlange").revolve(speaker,normal,[
        (-.007,.0543),(-.0013,.0540),(.0004,.0534),(.0006,.0525),(-.002,.0522)],48,True)
    part("GrilleBacking","Speaker").bar(speaker-.0064*normal,speaker+.0005*normal,.05255,48)
    # Interlaced wires run at 45 degrees in 0405, over a dark backing.
    for sign in (-1,1):
        u = unit(across+sign*along)
        for d in np.arange(-.0515,.052,.0015):
            half = np.sqrt(.0525**2-d*d)
            p = speaker + d*np.cross(-normal,u) + (.00083+sign*.00006)*normal
            part("GrilleBraid","Weave").bar(p-half*u,p+half*u,.00024,5)


def light(assembly, name, pos, switch, tilt):
    """Individual black socket, swivel, reflector, clear lens and push switch."""
    lamp = assembly.group("Cabin/Lining/"+name)
    dome = name=="Dome"
    axis = unit(tilt-Z)
    c = np.array(pos)
    n = unit(.10*X-.035*Y-Z) if dome else (unit(.037*X+.13*Y-Z) if name=="FloodRight" else -Z)
    rim = .0395 if dome else (.03265 if name=="FloodRight" else .03175)
    lamp("BlackBezel","Ring").revolve(c,n,[
        (-.004,rim),(-.001,rim),(.0003,rim-.001),(.0006,rim-.003),
        (.0006,.025),(0,.023),(-.004,.022)],32,True)
    # The swivel runs within the bore, with the lens recessed
    # from the near edge of the bezel. Keep its local axis independent.
    if dome:
        c += .0026*axis
    else:
        c += (.0014*X-.001*Y if name=="FloodLeft" else .0012*X-.0024*Y)
        c -= .0009*axis
    lamp("BlackGloss","Socket" if dome else "Swivel").revolve(c,axis,[
        (-.007,.0235),(.001,.0235),(.003,.022),(.0035,.019),(-.007,.019)],28,True)
    lamp("Brushed","Reflector").revolve(c,axis,[
        (-.004,.019),(.0035,.019),(.0041,.0175),(-.002,.014),(-.004,.014)],28,True)
    lamp("ReflectorGlass","Lens").revolve(c,axis,[
        (-.010,.017),(.001,.0175),(.003,.014),(.0041,.007),(.0044,.001)],28)
    x,y = switch
    p = np.array([x,y,fascia(y)+(.0 if dome else .0002)])
    lamp("AnodizedBlack","Switch").revolve(p,n,[
        (-.002,.009),(.0007,.009),(.0015,.008),(.0016,.0045),
        (.005,.0045),(.006,.0039),(.0063,.001)],20)


def outlets(part):
    """Recessed ball nozzles on a pressed seat normal to each shoulder."""
    for side in (-1,1):
        p = np.array([.3968*side,-.4124,.73485])
        n = unit(-side*X-.170*Y-.426*Z)
        p -= .0024*n
        part("LinerCloth","OutletCup").revolve(p,n,[
            (-.031,.036),(-.010,.036),(-.003,.032),(.001,.030),
            (.001,.026),(-.003,.024),(-.020,.024)],28,True)
        part("OutletAnodize","OutletRing").revolve(p,n,[
            (-.012,.030),(.001,.03145),(.0025,.0309),(.0025,.0228),(-.012,.020)],28,True)
        part("Yoke","AirBall").revolve(p,n,[
            (-.016,.021),(.001,.021),(.006,.018),(.007,.015),(.003,.012)],24)


def build(assembly):
    """Install the station-space headlining and preserve the light signal paths."""
    part = assembly.group("Cabin/Lining")
    shell(part)
    console(part)
    light(assembly,"FloodLeft",(-.0128,-.090,.79185),(-.0442,-.15105),.083*X-.056*Y)
    light(assembly,"FloodRight",(-.01655,-.2124,.78455),(.0187,-.1512),.095*X+.113*Y)
    light(assembly,"Dome",(.030,-.753,.7176),(.023,-.647),.075*X+.05*Y)
    outlets(part)


# The liner is cloth over the pressing. The trim, lights and air
# outlets have independent finishes and retain their signal paths.
FINISHES.update({
    # Broad flash return on the drawn vinyl at the strip (0403 and 0405).
    # Keep the die and the diffuse colour independent of the sheen.
    "ConsoleIvory": ((.342,.335,.344),0.,.37),
    "LinerCloth": ((.338,.334,.357),0.,.34),
    "GrilleBacking": ((.124,.113,.116),.04,.78),
    "GrilleBraid": ((.065,.062,.063),.09,.72),
    "ReflectorGlass": ((.92,.94,.98),.28,.225),
    "OutletAnodize": ((.115,.117,.129),.22,.35),
    "BlackBezel": ((.050,.052,.058),.31,.26),
})
RELIEF["LinerCloth"] = ("tweed",.000235)
