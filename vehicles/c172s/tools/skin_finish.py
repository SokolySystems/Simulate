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
        normals = np.vstack((unit(n-.3*slope*radial),unit(n-slope*radial),np.tile(n,(8,1))))
        part.add([seat+height*n+radius*radial for height,radius in
                  zip((.000035,.000072,.000105),r)],faces,normals)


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


def spring_line(assembly):
    """Seat the leg and the brake line under the boot without moving the axle.

    The broad face in 0435 controls the inboard section. Across the
    narrower face in 0437 the projected step mainly constrains height.
    The boarding step is rigid and the outer cuff is the fixed datum.
    """
    knots = [.44, .55, .65, .79, .86, .98, 1.03]
    for name, mesh in assembly.meshes.items():
        if not ("MainGearLeg" in name or name.endswith(("/BoardingTread", "/InflationLeft"))):
            continue
        center = np.asarray(assembly.origins.get(name, np.zeros(3)))
        for points, normals in zip(mesh.points, mesh.normals):
            x = points[:,0] + center[0]
            for axis, mm in ((1, [0, -11, -15, 2, 2, 4, 0]),
                             (2, [0, 12, 20, 24, 24, 6, 0])):
                def shift(a):
                    return .001*np.interp(abs(a), knots, mm)
                normals[:,0] -= normals[:,axis]*(shift(x+.001)-shift(x-.001))/.002
                points[:,axis] += shift(x)
            normals[:] = unit(normals)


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
