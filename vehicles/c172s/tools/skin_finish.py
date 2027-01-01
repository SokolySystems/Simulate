"""Local witness marks in painted sheet. Dimensions here are in metres."""

import numpy as np
from surfaces import triangles, unit
import wing_data as wd


def bay(t, lands):
    """Height and slope of a shallow pillow clamped along each stiffener."""
    i = np.clip(np.searchsorted(lands, t), 1, len(lands)-1)
    pitch = lands[i] - lands[i-1]
    phase = 2*np.pi*np.clip((t-lands[i-1])/pitch, 0, 1)
    return .5-.5*np.cos(phase), np.pi*np.sin(phase)/pitch


def pressing(mesh):
    """Tilt the shading normals only. Preserve every contact and control clearance."""
    ribs = wd.INCH*np.array(wd.RIBS)
    for points, normals in zip(mesh.points, mesh.normals):
        x, y, _ = points.T
        z = normals[:,2]
        pick = (abs(z)>.95) & (abs(x)>.63) & (abs(x)<5.27) & (y>-.61) & (y<.302)
        if not np.any(pick):
            continue
        # In the tapered panel follow the same fraction of the local chord.
        taper = np.clip((abs(x)-wd.BREAK)/(wd.TIP_STATION-wd.BREAK),0.,1.)
        scale = 1-taper*(1-wd.TIP/wd.ROOT)
        chord = (y+wd.plan.sweep*taper-wd.plan.leading_y)/scale+wd.plan.leading_y
        h, dx = bay(abs(x), ribs)
        g, dy = bay(chord, np.array([-.562,-.265,.020,.296]))
        # The upper spar lap has a 0.16 mm shoulder, spread over 18 mm.
        step = .00016/.018*np.exp(-((chord+.562)/.018)**2)/np.sqrt(np.pi)
        tilt = np.c_[np.sign(x)*dx*g, h*dy/scale]*.00019
        tilt[:,1] += np.where(z>0,step,0.)
        normals[pick,:2] -= tilt[pick]
        normals[pick] = unit(normals[pick])


def dimples(part, heads):
    """A 0.07 mm dish around a seated head, blending back to the local tangent."""
    # One annulus per actual fastener. The inner edge tucks under its rolled
    # rim. Fade the slope to zero in the same paint at 5 mm radius.
    i = np.arange(8)
    j = np.roll(i, -1)
    band = triangles(i, i+8, j+8, j)
    faces = np.vstack((band,band+8))
    for ring in np.vstack(heads.points).reshape(-1,25,3):
        centre = ring[:8].mean(0)
        if not (.77 < abs(centre[0]) < 5.25 and -.575 < centre[1] < .29):
            continue
        radial = unit(ring[:8]-centre)
        n = unit(np.cross(radial[0],radial[2]))
        if abs(n[2]) < .97:
            continue
        flush = np.linalg.norm(ring[8:16].mean(0)-centre) < .0005
        seat = centre+(.00009 if flush else .00016)*n
        r = (.00212,.00336,.0051)
        slope = .030 if flush else .047
        rim = np.tile(n,(8,1))
        rings = [seat+h*n+radius*radial for h,radius in zip((.000035,.000072,.000105),r)]
        if abs(centre[0])>2.85:
            # Outboard the middle witness ring is 8 microns above a
            # straight return. Preserve both boundaries and the mean
            # slope, leaving room for the analog dials at load time.
            normals = np.vstack((unit(n-1.12*slope*radial),rim))
            part.add([rings[0],rings[2]],band,normals)
        else:
            normals = np.vstack((unit(n-.3*slope*radial),unit(n-slope*radial),rim))
            part.add(rings,faces,normals)


def sheet(assembly):
    """Resolve in aircraft space after the attachments have been seated."""
    pressing(assembly.meshes["Airframe/HighWingTrim"])
    hw = assembly.group("Airframe/WingServices","wing_hardware")
    for side in ("Left","Right"):
        for row in ("Wing","Spar"):
            dimples(hw("Enamel","RivetDishes"),assembly.meshes["Airframe/Rivets/"+row+side])


def domes(assembly):
    """Roll the visible edge on sixteen rays after every indexed seat has been set.

    The eight buried points are the old shank. Split each shoulder into
    three triangles and spend the remaining sixteen on the head. The
    numbered service rows retain 25 points and 40 faces per fastener.
    """
    i = np.arange(8)
    j = (i+1)%8
    a, b, c = 8+2*i, 9+2*i, 8+2*j
    rim = np.arange(8,24)
    faces = np.vstack([np.c_[i,j,b],np.c_[i,b,a],np.c_[j,c,b],
                       np.c_[rim,np.roll(rim,-1),np.full(16,24)]])
    theta = np.arange(16) * (np.pi/8)
    for name, mesh in assembly.meshes.items():
        if not ("/Rivets/" in name or "/CuffRivets" in name
                or name.endswith(("/Pressings", "/GuideRivets"))):
            continue
        points = mesh.points[0].reshape(-1,25,3)
        normals = mesh.normals[0].reshape(points.shape)
        up = normals[:,24:25]
        base = points[:,:8].mean(1,keepdims=True)
        x = points[:,:1]-base
        radius = np.linalg.norm(x,axis=2,keepdims=True)
        x /= radius
        y = np.cross(up,x)
        radial = x*np.cos(theta[:,None])+y*np.sin(theta[:,None])
        flush = np.linalg.norm(points[:,8:16].mean(1,keepdims=True)-base,
                               axis=2,keepdims=True) < .00055
        # Most paint is intact, including the cover surround. No
        # separate punched centre, shank or contrasting rim is exposed.
        luggage = name.endswith(("/BaggageHeads", "/CheekAndQuarter"))
        points[:,:8] = base+radius*1.04*radial[:,::2]
        rise = np.where(flush,.00033,.00067 if luggage else .00079)
        points[:,8:24] = base+rise*up+radius*.96*radial
        height = .00118 if luggage else .00174
        points[:,24:] = base+np.where(flush,.00038,height)*up
        slope = np.where(flush,.27,.242 if luggage else 1.21)
        normals[:,:8] = unit(up+1.75*radial[:,::2])
        normals[:,8:24] = unit(up+slope*radial)
        mesh.faces = [(faces+np.arange(len(points))[:,None,None]*25).reshape(-1,3)]
    painted_heads(assembly)


def post_lap(assembly):
    """0453 and 0448. Set the common roll of post, cone and fin after sewing.

    The cone turns through the lower post. Lowering just the top of the
    fairing would leave the forward lap on the first unsupported section.
    Translate the shared vertices and fade smoothly before the root rib.
    """
    def drop(x, y, z):
        v = np.clip(np.minimum((-y-3.08)/1.10, (y+4.755)/.18), 0, 1)
        w = np.clip((.091-abs(z-.498))/.075, 0, 1)
        u = np.clip((.207-abs(x))/.097, 0, 1)
        return .017*v*v*(3-2*v)*w*w*(3-2*w)*u*u*(3-2*u)

    for name, mesh in assembly.meshes.items():
        if not name.startswith("Airframe/"):
            continue
        for points, normals in zip(mesh.points, mesh.normals):
            x, y, z = points.T
            if y.min() > -3.08 or y.max() < -4.755:
                continue
            active = drop(x, y, z) > 0
            if not active.any():
                continue
            a, b, c = x[active], y[active], z[active]
            dx = (drop(a+.0005,b,c)-drop(a-.0005,b,c))*1000
            dy = (drop(a,b+.0005,c)-drop(a,b-.0005,c))*1000
            dz = (drop(a,b,c+.0005)-drop(a,b,c-.0005))*1000
            n = normals[active]
            n[:,2] /= 1-dz
            n[:,0] += dx*n[:,2]
            n[:,1] += dy*n[:,2]
            normals[active] = unit(n)
            z[active] -= drop(a,b,c)

    saddle(assembly.meshes)
    stabilizer_lap(assembly.meshes)
    dorsal_return(assembly.meshes)
    upright(assembly.meshes)


def dorsal_return(meshes):
    """Turn the dorsal flange onto the crown, ending under the shoe.

    In 0448 and 0473 the lip is only a few millimetres outside the
    upright. It spreads toward the nose in 0453, then runs out before
    the forward cone panel in 0447. Project onto the finished crown.
    """
    from skin_mesh import Cast, grid
    from skin_shoulder import ease

    crown = Cast(meshes["Airframe/TailCone"], 2)
    y = np.linspace(-4.138, -3.035, 78)
    fade = ease((-y-3.035)/.32)
    width = .061 + (.001 + .044*(y+4.138))*fade
    profile = [(0., -.00010), (.00023, .00042), (.00068, .00047), (.00133, -.00009)]
    for hand in (-1, 1):
        strips = [[crown.point((hand*(x+d), v), 1, h*f-.00010*(1-f))
                   for x, v, f in zip(width, y, fade)] for d, h in profile]
        grid(meshes["Airframe/LapJoints"], strips, hand > 0)


def upright(meshes):
    """Loft the upright into both cheeks of the post and the cone.

    The 0448, 0449, 0451, 0452 and 0473 cuts yield a nearly plumb lap at
    Y -4150, narrowing from 80 to 65 mm half-width over the exposed run.
    Share the displacement with the sewn cone and screw lands. Blend it
    out across the saddle before the stabilizer root.
    """
    from skin_features import fair_section
    from skin_shoulder import ease

    def form(p):
        x,y,z = p.T
        if y.min()>-3.52 or y.max()<-4.65 or z.min()>.775 or z.max()<.351:
            return p
        run = ease((y+4.65)/.428)*ease((-y-3.52)/.548)
        # Offset the waist of the old section. The measured half-width
        # falls almost linearly by 14 mm between z .535 and .745.
        height = (.0313+.00375*np.exp(-((z-.574)/.047)**2))*ease((.7725-z)/.183)
        roll = ease((z-.351)/.117)*ease((.168-abs(x))/.11)
        dx = np.sign(x)*ease(abs(x)/.043)*height*run*roll
        return np.column_stack((x+dx,y,z))

    fair_section(meshes, [k[9:] for k in meshes if k.startswith("Airframe/")], form)
    # The loft has coarser stations than the fold. Seat both turned
    # edges on the final facets so the fold never vanishes between ribs.
    from skin_mesh import Cast
    host = Cast(meshes["Airframe/Fin"])
    for joint in ("DorsalJoint", "DorsalSeam"):
        for patch in meshes["Airframe/TailServices/"+joint].points:
            # Isolate the folded diagonal from the rounded flange
            # beads which share its material and mesh.
            if joint == "DorsalSeam" and not (patch[:,2].min()<.510 and patch[:,2].max()>.890):
                continue
            side = np.sign(patch[0,0])
            for line, lift in zip(patch.reshape(4,-1,3),(-.00010,.00045,.00052,.00016)):
                for p in line:
                    if .480 < p[2] < .785:
                        p[0] = host.point(p[1:],side,lift)[0]


def saddle(meshes):
    """Carry the port shoulder, its shoe and the joint along the 0473 sight lines.

    The 0469 intersections require 26–29 mm of additional breadth. Fade
    back to the original section at the stabilizer and above the fold.
    """
    from skin_features import fair_section
    from skin_shoulder import ease

    def form(p):
        x, y, z = p.T
        if y.min() > -3.43 or y.max() < -4.76 or z.max() < .307 or x.min() > -.035:
            return p
        width = ease((-x-.035)/.123)*ease((x+.39)/.18)
        height = ease((z-.307)/.091)*ease((.522-z)/.107)
        run = np.exp(-((y+4.14)/.255)**2)*ease((.60-abs(y+4.14))/.18)
        weight = width*height*run
        return p + weight[:,None]*np.array([-.0277,.0098,.0122])

    fair_section(meshes, [k[9:] for k in meshes if k.startswith("Airframe/")], form)
    import skin_saddle
    skin_saddle.form(meshes)
    # Short lap runs and fasteners interpolate a curved shoulder differently
    # from the coarser cone tessellation. Seat each one on the final triangles.
    from skin_mesh import Cast
    cone = Cast(meshes["Airframe/TailCone"])
    def station(y):
        # 0469 and 0473 resolve a straight lap along the rising cone
        # below the bolt row. It finishes under the shoe, not on the fold.
        # Follow the root cut as it rises over the stabilizer. Below
        # that point a ray through the cut would hit the opposite side.
        return .3635-.062*(y+3.88)+.0055*ease((-y-3.815)/.119)

    for q in meshes["Airframe/LapJoints"].points:
        if np.max(q[:,0]) > -.09 or q[:,1].min() > -3.67 or q[:,2].min() < .30:
            continue
        for line,h,rise in zip(q.reshape(4,-1,3),(-.00010,.00068,.00075,.00023),(0.,.00016,.00075,.00108)):
            for p in line:
                weight = ease((-p[1]-3.78)/.12)
                p[2] += weight*(station(p[1])+rise-p[2])
                p[0] = cone.point(p[1:],-1,h)[0]
                if p[0] >= 0:
                    raise ValueError("Port lap missed the near wall")
    for group in meshes["Airframe/Rivets/Cone"].points:
        if len(group) % 25:
            continue
        for head in group.reshape(-1,25,3):
            c = head[:8].mean(0)
            if c[0] < -.09 and c[1] < -3.67 and c[2] > .30:
                weight = ease((-c[1]-3.78)/.12)
                target = c[1:].copy()
                target[1] += weight*(station(c[1])+.009-c[2])
                head += cone.point(target,-1,-.00020)-c


def stabilizer_lap(meshes):
    """Project the lap back onto the welded stabilizer after forming the saddle.

    The plate and lap have different span stations. Applying the same bend
    to both lets the port lap fall below the sheet near X = -370 mm.
    """
    from skin_mesh import Cast
    from surfaces import Mesh, Y

    host = Cast(meshes["Airframe/Stabilizer"], 2)
    lap = meshes["Airframe/TailServices/StabilizerLap"]
    # Each sweep has eight points per station and two separate end fans.
    for i in range(0, len(lap.points), 3):
        path = lap.points[i].reshape(-1, 8, 3).mean(axis=1)
        seated = [host.point(p[:2], 1, .00049) for p in path]
        strip = Mesh()
        strip.sweep(seated, .00042, Y, 8)
        lap.points[i:i+3] = strip.points
        lap.normals[i:i+3] = strip.normals


def spring_line(assembly):
    """Seat the leg and the brake line under the boot without moving the axle.

    The broad face in 0435 controls the inboard section. Across the
    narrower face in 0437 the projected step mainly constrains height.
    The boarding step stays rigid. The axle stays at its surveyed seat.
    """
    # Work in the loaded frame, before unload_springs applies the
    # inverse of the simulator's constant-length suspension chord.
    # Each column describes one measured YZ section, in millimetres.
    ref = np.array([
        [462,-471,-502,226,130], [505,-471,-519,175,84],
        [574,-472,-544,159,69], [686,-456,-589,147,64],
        [811,-425,-645,134,61], [939,-413,-709,113,58],
        [1022,-400,-763,108,58], [1080,-388,-804,87,52],
    ], dtype=float)
    stations = [460,580,690,810,940,1025,1080]
    section = np.array([
        [0,1.7,5.8,5.7,5.3,-.8,0], [0,20.4,19,18.3,2.7,1.8,0],
        [0,.3,.1,-9,3,3.5,0], [0,3.3,8.3,13.2,14.4,8.8,0],
    ])

    def loaded(q, shell):
        x = abs(q[:,0])*1000
        p = q.copy()
        for axis,mm in enumerate(([0,-11,-15,2,2,4,0],[0,12,20,24,24,6,0]),1):
            p[:,axis] += .001*np.interp(x,[440,550,650,790,860,980,1030],mm)
            center = np.interp(x,ref[:,0],ref[:,axis])
            size = np.interp(x,ref[:,0],ref[:,axis+2])
            delta = np.interp(x,stations,section[axis-1])
            if shell:
                delta += (p[:,axis]*1000-center)/size*np.interp(x,stations,section[axis+1])
            p[:,axis] += .001*delta
        return p

    # Keep both sides of the overlap, the fasteners and the marking
    # on the same section as the spring. Otherwise the thickened
    # upper face swallows the pressure stencil and the inboard heads.
    attached = ("AxleCuff", "CuffLap", "CuffBolts", "CuffRivets", "Inflation")
    seats = {"Airframe/" + part + hand for part in attached for hand in ("Left", "Right")}
    for name, mesh in assembly.meshes.items():
        if "MainGearLeg" not in name and name not in seats and not name.endswith("/BoardingTread"):
            continue
        center = np.asarray(assembly.origins.get(name, np.zeros(3)))
        shell = name in seats or name.endswith(("MainGearLegLeft", "MainGearLegRight"))
        for points,normals in zip(mesh.points,mesh.normals):
            q = points+center
            p = loaded(q,shell)
            jac = np.stack([(loaded(q+d,shell)-p)*1e6 for d in np.eye(3)*1e-6],1)
            normals[:] = unit(np.linalg.solve(jac,normals[...,None])[...,0])
            points[:] = p-center


def stripe_colours(points):
    """Pair the two paint recipes at the head centres in sheet coordinates."""
    import json
    import sys
    from pathlib import Path
    from skin_mesh import inside

    root = Path(__file__).resolve().parents[1]
    tools = str(root.parent / "tools")
    if tools not in sys.path:
        sys.path.insert(0, tools)
    import c172_livery as paint

    coats = np.zeros((len(points),2),int)
    for j,tail in enumerate(("n642sp","n172sp")):
        path = root/"usd"/(tail+"_livery.json")
        spec = json.loads(path.read_text())
        survey = paint.station_stripes(str(path))
        photo = spec['photo']
        transform = paint.fit(photo["anchors_px_to_model_m"],photo.get("side","port"))[0]
        for index, band in enumerate(spec["stripes"],1):
            for side,key in ((-1,"port"),(1,"starboard")):
                if key not in band.get("sides",["port","starboard"]):
                    continue
                measured = survey.get(band["name"])
                shape = measured[key] if measured else band.get(key,band)
                a,b = paint.outline(shape,transform)
                if not measured:
                    if band.get("smooth",True):
                        a,b = paint.smooth_edges(a,b)
                    a,b = paint.station_ribbons(a,b,False)
                mask = (points[:,0]*side > .12) & inside(points[:,1:],np.vstack((a,b[::-1])))
                coats[mask,j] = index
    return coats


def painted_heads(assembly):
    """Use the same fasteners on both aircraft. Group by the pair of paints."""
    from surfaces import Mesh
    keys = ["Frames","BaggageHeads","CheekAndQuarter","Bulkheads","Cone","QuarterLight"]
    root = "Airframe/Rivets/"
    parent = assembly.group(root[:-1],"cabin_exterior")
    meshes = [assembly.meshes[root+key] for key in keys]
    centers = [m.points[0].reshape(-1,25,3)[:,24] for m in meshes]
    colours = stripe_colours(np.vstack(centers))
    for key,mesh,codes in zip(keys,meshes,np.split(colours,np.cumsum(list(map(len,centers)))[:-1])):
        points = mesh.points[0].reshape(-1,25,3)
        normals = mesh.normals[0].reshape(-1,25,3)
        face = mesh.faces[0][:40]
        plain = Mesh()
        for i,j in np.unique(codes,axis=0):
            pick = (codes==[i,j]).all(1)
            part = plain if i==j==0 else parent("Rivet",f"Coat_{i}_{j}")
            triangles = face+np.arange(pick.sum())[:,None,None]*25
            part.add(points[pick],triangles,normals[pick])
        assembly.meshes[root+key] = plain
    # 0446. Exposed undercoat in the maroon and blue stripes just
    # ahead of the baggage jamb. Carry N172SP's undamaged paint.
    for src, lands, z0, z1 in (
        (parent("Rivet","Coat_3_1"),parent("Rivet","Coat_0_1"),.013,.061),
        (parent("Rivet","Coat_2_0"),assembly.meshes[root+"BaggageHeads"],.092,.140),
    ):
        for group, field in zip(src.points, src.normals):
            for p,n in zip(group.reshape(-1,25,3),field.reshape(-1,25,3)):
                x,y,z = p[24]
                if not (x < 0 and -1.186 < y < -1.10 and z0 < z < z1):
                    continue
                # The stripe lies 0.55 mm under the crown. Dip the
                # centre behind it, leaving a narrow ring around the dome.
                u = n[24]
                o = p[24] - .00039*u
                v = unit(p[8:24] - p[8:24].mean(0))
                t = np.arange(16)
                r = .00575 + .00048*np.cos(5*t*np.pi/8 + 100*y)
                q = np.vstack((o+.00735*v[::2]-.00055*u,
                               o+v*r[:,None],o-.00031*u))
                lands.add(q[None],face,np.broadcast_to(u,(1,25,3)).copy())


def trailing_bow(assembly):
    """Roll the aft fold back to the two sight lines in 0448 and 0452."""
    from skin_shoulder import ease
    from skin_post import POST

    def bow(points):
        _, y, z = (points+POST).T
        # Blend to zero along the flexible wick to hold its surveyed tip.
        aft = ease((-y-5.18)/.206)*ease((y+5.716)/.129)
        return .0118*ease((z-.556)/.36)*ease((1.713-z)/.51)*aft

    for key,mesh in assembly.meshes.items():
        if not key.startswith("ControlSurfaces/Rudder/"):
            continue
        for points,normals in zip(mesh.points,mesh.normals):
            shift = bow(points)
            if not np.any(shift):
                continue
            grad = np.column_stack([(bow(points+d)-shift)*1e6 for d in np.eye(3)*1e-6])
            if len(points) == len(normals):
                normals[:] = unit(normals + grad*(normals[:,1]/(1-grad[:,1]))[:,None])
            points[:,1] -= shift
