"""Measured exterior hardware shared by the two station-frame airframes.

The survey uses millimetres in the side (Y,Z) or top (X,Y) chart. Resolve
the third coordinate and the seat normal only after the final cuts and fairing.
"""

import csv
from pathlib import Path

import numpy as np

from exterior import grab_handle
from skin_fittings import door_latch, refuelling_plate
from skin_baggage import luggage_latch
import skin_doors
from skin_mesh import Cast, Fasteners, stud
from skin_nose import bowl_seat
from skin_rivets import lap
from surfaces import Mesh, X, Y, Z, rounded, unit


def survey():
    """Read the fixed sheet locations, preserving feature IDs in fabrication order."""
    with (Path(__file__).resolve().parents[1] / "design/front_features.csv").open() as stream:
        marks = {}
        for row in csv.DictReader(stream):
            key = row["id"]
            if key in marks or key[0] not in ("P", "S"):
                raise ValueError(f"Invalid survey ID {key}")
            xy = row["sheet"] == "fixed_deck" or row["sheet"] == "deck"
            chart = "dy_dz" if row["sheet"] == "hinge" else "xy" if xy else "yz"
            if row["chart"] != chart:
                raise ValueError(f"Wrong chart for {key}")
            uv = .001 * np.array([float(row["a_mm"]), float(row["b_mm"])])
            # Final chart coordinates include the fixed jamb lands and hatch shift.
            marks[key] = (uv, row["kind"], .001 * float(row["radius_mm"] or 0), xy)
    return marks


def cheek(meshes):
    """A single outer envelope at the joins between the cowl, cabin and belly."""
    body = Mesh()
    for name in ("CabinWhite", "NoseCowlingWhite", "NoseCowlingStripe",
                 "GearStruts", "CowlHardware/ServiceDoor", "TailCone", "CabinTrim"):
        m = meshes["Airframe/" + name]
        body.add(np.vstack(m.points), np.vstack(m.faces), np.vstack(m.normals))
    return Cast(body)


def apron_form(meshes, shape=True):
    """Carry a single tangent field across the two chart edges below the screen."""
    from skin_shoulder import ease
    for label in ("CabinWhite","NoseCowlingWhite"):
        sheet = meshes["Airframe/"+label]
        for p,n in zip(sheet.points,sheet.normals):
            x,y,z = p.T
            # The lower edge of the retainer crosses the deck/side boundary.
            # Blend the two copies identically on the almost vertical web.
            weight = ease((y-.597)/.076)*ease((.985-y)/.086)*ease((abs(x)-.479)/.045)
            # Carry the turn forward with the rising bottom of the strip.
            crest = .267 + .045*ease((y-.72)/.14)
            weight *= ease((z-.093)/.049)*ease((crest-z)/.031)
            width = .556 - .038*(y-.618) - .206*(y-.64)**2 - .024*(z-.207)
            start = .221 + .048*ease((y-.62)/.23)
            d = np.maximum(z-start,0.)
            sign = np.sign(x)
            if shape:
                x += weight*(sign*(width-4*d*d)-x)
            ds = np.clip((y-.62)/.23,0,1)
            slope = .038+.412*(y-.64) - 8*d*(.048/.23)*6*ds*(1-ds)
            field = unit(np.column_stack((sign,slope,.024+8*d)))
            n[:] = unit(n + weight[:,None]*(field-n))


def apron_ends(assembly, wall):
    """Form the cheek extensions on diagonal sections, retaining a rolled free rim."""
    from skin_mesh import grid
    group = assembly.group("Airframe/WindowSurrounds","cabin_exterior")
    for side in (-1,1):
        pan = assembly.meshes["Airframe/NoseCowlingWhite"]
        g = next(p.reshape(8,33,3) for p in pan.points[:2] if p[32,0]*side>0)
        # Project toward the corner bisector. Neither vertical nor horizontal
        # rays alone can follow this bend all the way to the pane.
        axis = unit(side*X+Z)
        chart = np.stack((axis,Y,unit(side*X-Z)))
        sheet = Mesh()
        points = wall.tri.reshape(-1,3) @ chart.T
        sheet.add(points,np.arange(len(points)).reshape(-1,3),wall.normals.reshape(-1,3) @ chart.T)
        former = Cast(sheet)
        edge = np.array([[.616,.244],[.638,.245],[.671,.247],[.705,.252],
                         [.741,.263],[.776,.276],[.809,.294],[.838,.310],[.861,.324]])
        # The sill has the final glass edge, prior to the bedding overlap.
        upper = g[0,21:12:-1].copy()
        upper[0] = .57*upper[0]+.43*g[0,22]
        lower = np.array([wall.point(q,side) for q in edge])
        # End the outer strip at the central retainer.
        join = g[0,12] + .016*unit(g[1,12]-g[0,12])
        lower = np.vstack((lower,join))
        upper = np.vstack((upper,g[0,12]))
        # Round the two rear corners without rounding off the square end.
        sections = []
        for a,b in zip(upper,lower):
            section = []
            for u in (0.,.045,.13,.25,.375,.50,.625,.75,.87,.955,1.):
                q = ((1-u)*a+u*b) @ chart.T
                q[1] += max(0,.623-a[1])*max(0,1-min(u,1-u)*8)**2
                if u == 0.:
                    p = a
                else:
                    p = former.point(q[1:],1) @ chart
                section.append(p)
            sections.append(section)
        skin = np.array(sections)
        # The face and its returns have different normals at the lip.
        slope = unit(np.cross(*np.gradient(skin,axis=(0,1))))
        slope *= np.sign(slope @ axis)[...,None]
        top = skin + .00175*slope
        metal = group("WhitePaint","ApronStrip")
        grid(metal,top,side<0)
        rim = np.vstack((top[0,:-1],top[:-1,-1],top[-1,:0:-1],top[:0:-1,0]))
        grid(metal,[rim,rim-.0035*axis],side<0,True)
        path = np.vstack((top[0,:-1],top[:,-1]))-.00118*axis
        group("LapEdge","ApronSeam").sweep(path,.00056,axis,7)
    return Cast(group("WhitePaint","ApronStrip"))


def splices(seams, wall, side, marks):
    """Follow the lower stringer from the jamb and turn up at the doubler."""
    from skin_mesh import grid
    # 0435 and 0458. The first lap sits below the fastener row,
    # running out into the existing return ahead of the jamb.
    uv = np.linspace(marks["lap.10"], marks["lap.0"], 19) - [0, .007]
    fade = np.clip((uv[-1, 0] - uv[:, 0]) / .111, 0., 1.)
    weight = fade * fade * (3 - 2 * fade)
    uv[:, 1] -= .0058 * weight
    across = unit(np.gradient(uv, axis=0))[:, ::-1] * [-1, 1]
    # The enamel lip must still project above the stripe at the aft end.
    band = ((0, -.00012, 0.), (.00012, .00062, .00040),
            (.00078, .00070, .00044), (.00194, .00017, 0.))
    rows = [[wall.point(q, side, .55*h + extra*w)
             for q, w in zip(uv + .55*d*across, weight, strict=True)]
            for d, h, extra in band]
    grid(seams, rows, side < 0)
    for a, b in (("lap.0", "lapF.0"), ("lapF.0", "lap0.0")):
        lap(seams, wall, side, marks[a] - [0, .007], marks[b] - [0, .007], scale=.55, step=.028)
    lap(seams,wall,side,[.677,.0588],[.671,.248],scale=.55,step=.021)
    if side > 0:
        # 0458. The rear web clears the row beside the access cover.
        # Run a single recessed shoulder around four tangent radii.
        corners = np.array([[798,42.6],[890,43.5],[893,-62],[800,-62]])
        rim = skin_doors.loop(corners, [22, 24, 22, 22])
        # Keep the rolled lip proud of the stripe crossing the lower
        # part of the panel. The two outer legs tuck into the sheet.
        profile = ((-.54, -.00017), (-.35, .00076), (.26, .00083), (.58, -.00012))
        rows = [[wall.point(uv*.001, side, h) for uv in skin_doors.inset(rim, d)]
                for d, h in profile]
        grid(seams, rows, wrap=True)


def oil_button(cowl, deck, uv, radius):
    """A flush ring and centre on the fixed deck, outside the oil door rebate."""
    p, n = deck.seat(uv, 1)
    cowl("Heat", "OilRings").revolve(p, n, [
        (-.001, radius), (.00025, radius), (.00038, .0024),
        (.00038, .0021), (-.001, .0021)], 16, True)
    cowl("Brushed", "OilButtons").bar(p - .0007 * n, p + .0003 * n, .0022, 16)


def hinge_leaf(part, door, side, pin, marks, name):
    """Swage the door leaf down to its panel and roll up the spine of the pressing."""
    n = side * X
    seats = [uv for key, uv in marks.items() if key.startswith(name + ".")]
    length = -min(y for y, _ in seats) + .013
    lower = name == "hingeLower"
    # The upper strap bridges the raked cut. Reference the sheet beyond it.
    taper = .024 if lower else .021
    def surface(d):
        q = pin[1:] - [max(.079,d),0]
        host = door.point(q,side)
        f = np.clip((d-.007)/(.027 if lower else .081),0,1)
        return pin-d*Y + n*((1-f)*(-.0025) + f*(side*(host[0]-pin[0])+.0022))

    leaf, rib = [], []
    for t,k in ((.035,1),(.12,1),(.23,1),(.4,1),(.56,.99),(.73,.89),
                (.85,.74),(.94,.53),(.983,.35),(1,.17)):
        ring = rounded(.0027, 2*taper*k, .0011, 2)
        center = surface(t*length) - .00095*n
        leaf.append(center+np.outer(ring[:,0],X)+np.outer(ring[:,1],Z))
        if t <= .85:
            phi = np.linspace(-np.pi/2,np.pi/2,9)
            bulge = max(.08,1-(t/.86)**3)
            rib.append(center + np.outer(.0055*bulge*np.cos(phi),n)
                       + np.outer(.0068*np.sqrt(bulge)*np.sin(phi),Z))
    # The hinge pin leaves a short oxide trace on the moving leaf.
    from skin_mesh import grid
    trace = [[surface(d)+.00055*n+(.0015-.083*d+sign*w)*Z
              for d,w in ((.008,.0015),(.014,.0011),(.022,.00065),(.031,.00025))]
             for sign in (-1,1)]
    grid(part("OxidisedClamp","PinTrace"),trace,side>0)
    part("WhitePaint","HingeLeaf").loft(leaf)
    part("Enamel","PressingsRib").loft(np.asarray(rib)[:,::side])
    for y,z in seats:
        offset = z - ((.012 if lower else -.005) if side < 0 else 0.)
        head = surface(max(.011,-y)) + offset*Z
        part("Enamel","HingeHeads").revolve(head,n,[
            (-.0004,.00335),(.0008,.00335),(.0017,.0026),(.0021,.0013)],10)


def static_placard(hw, wall, center):
    """Small service label above the port static tap in 0435, 0436 and 0462."""
    def lift(q, depth):
        return wall.point(center + q * [-.001, .001], -1, depth)

    rim = rounded(29., 16., 3., 3)
    hw("PaintLap", "StaticPlacard").cap(np.array([lift(q, .0005) for q in rim]))
    ink = hw("Oxide", "StaticLegend")
    # Local millimetres. Both the stock and the ink follow the curved cheek.
    strokes = {
        "S": [[(1, 1.45), (-1, 1.45), (-1, 0), (1, 0), (1, -1.45), (-1, -1.45)]],
        "T": [[(-1, 1.45), (1, 1.45)], [(0, 1.45), (0, -1.45)]],
        "A": [[(-1, -1.45), (0, 1.45), (1, -1.45)], [(-.65, -.45), (.65, -.45)]],
        "I": [[(0, 1.45), (0, -1.45)]],
        "C": [[(1, 1.45), (-1, 1.45), (-1, -1.45), (1, -1.45)]],
    }
    for letter, x in zip("STATIC", (-7.1, -4.1, -1.1, 1.9, 4.2, 6.5), strict=True):
        for line in strokes[letter]:
            path = 1.13*(np.asarray(line) + [x, 0])
            for a, b in zip(path, path[1:]):
                d = b - a
                v = .280 * d[::-1] * [-1, 1] / np.linalg.norm(d)
                ink.cap(np.array([lift(q, .00068) for q in (a - v, b - v, b + v, a + v)]))


def baggage(assembly, wall, frames):
    """Keep the surround fixed and the release and four lock screws on the leaf."""
    path = "Airframe/Doors/Baggage"
    door = Cast(assembly.meshes[path + "/CabinStripe"])
    heads = Fasteners(frames("Rivet", "BaggageHeads"))
    fixed = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    marks = {}
    with (Path(__file__).resolve().parents[1] / "design/baggage_features.csv").open() as stream:
        for row in csv.DictReader(stream):
            key = row["id"]
            uv = .001 * np.array([float(row["y_mm"]), float(row["z_mm"])])
            if row["host"] == "bag":
                marks[key] = uv
            elif key in ("bagBolt", "bagTop"):
                stud(fixed("Fasteners", "BaggageStuds"), *wall.seat(uv, -1),
                     .005 if key == 'bagTop' else .004, recessed=True)
            else:
                p, n = wall.seat(uv, -1)
                # Paint loss along the aft edge in 0466. Leave a small
                # island of colour inside the chipped white land.
                if key in ("bag1", "bag2", "bag3"):
                    from surfaces import frame
                    u,v,w = frame(n)
                    t = np.arange(24)*(np.pi/12)
                    r = .0048+.00032*np.sin(t*5+uv[1]*80)+.00029*np.sin(t*9)
                    radius = r+.0017*np.maximum(0,np.cos(t-1.2))**29
                    ring = p+.00064*n+np.outer(radius*np.cos(t),u)+np.outer(radius*np.sin(t),v)
                    fixed("Enamel","ScuffedLand").cap(ring)
                    fixed("ChippedRed","PaintIsland").revolve(p,w,[
                        (.0005,.002),(.0012,.00172),(.00143,.00091)],16)
                else:
                    heads.head(p, n, .00255)
    luggage_latch(assembly.group(path, "cabin_exterior"), fixed, door, marks)


# White lands and exposed button centres in the forward belt, 0435/36 and 0457.
# Keep the survey IDs as the keys so paint wear never moves a fastener.
WORN = {
    "post": (7,8,9,11,12,13), "jamb": (0,1,3,4,5,6,7,8),
    "double": (1,2), "mid": range(6), "belt": range(6), "belt0": range(4),
    "FireLow": range(3,8), "fireLow": range(1,8), "hatch": range(3),
    "cheekForward": (1,2), "cowlBelt": (1,3), "fireDoubler": range(4),
}


def button(heads, alloy, key, p, n, radius):
    """Keep one seat per head. The chipped enamel surrounds a shallow alloy dome."""
    fields = key.split(".")
    if len(fields) != 3 or fields[1] not in WORN or int(fields[2]) not in WORN[fields[1]]:
        heads.head(p,n,radius)
        return
    from surfaces import frame
    u,v,w = frame(n)
    radial = np.outer(heads.c,u) + np.outer(heads.s,v)
    r = np.clip(radius*1.58,.0051,.00625)
    rings = [p + w*h + a*radial for h,a in
             ((-.00016,r),(.00094,r*.92),(.00118,r*.52))]
    normals = [unit(w+k*radial) for k in (2.6,.33,-.18)]
    heads.mesh.add(np.vstack((*rings,p+.00012*w)),heads.faces,np.vstack((*normals,w)))
    # The bare metal at the centre has a circular rolled edge of its own.
    theta = np.arange(20)*np.pi/10
    radial = np.outer(np.cos(theta),u)+np.outer(np.sin(theta),v)
    rim = p + .00112*w + .55*r*radial
    i = np.arange(len(rim))
    faces = np.column_stack((i,np.roll(i,-1),np.full_like(i,len(i))))
    alloy.add(np.vstack((rim,p+.00245*w)),faces,np.vstack((unit(w+.97*radial),w)))


def supplemental_rows(frames, wall, alloy):
    """Resolve the lower cowl and quarter rows separately from the fixed jamb survey."""
    heads = Fasteners(frames("Rivet", "CheekAndQuarter"))
    path = Path(__file__).resolve().parents[1] / "design/supplemental_features.csv"
    with path.open() as stream:
        for row in csv.DictReader(stream):
            side = -1 if row["id"].startswith("P.") else 1
            uv = .001 * np.array([float(row["y_mm"]), float(row["z_mm"])])
            button(heads,alloy,row["id"],*wall.seat(uv,side),.001*float(row["radius_mm"]))


def pitot_flange(assembly):
    """Resolve 0432–0434 drive locations on the finished lower wing."""
    wing = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    group = assembly.group("Airframe/WingHardware", "cabin_exterior")
    import wing_rows
    for r in wing_rows.records(-1,-1,('fastener',)):
        stud(group("Fasteners", "PitotBolts"), *wing.seat(wing_rows.xy(r,-1), -1), .0055)


def bowl_split(points):
    """Fit the split section through the two front screws and the lip drive.

    0436 and 0437 meet at half breadth 435 mm on the joint and 433 mm
    at the upper screw. The return turns in to 415 mm at the lip drive.
    """
    x, y, z = points.T
    def ramp(a):
        u = np.clip(a, 0, 1)
        return u*u*(3-2*u)

    # Start the 20.5 mm correction far enough aft for a continuous
    # tangent through the 0457 highlight. Preserve both lip stations.
    weight = ramp((abs(x)-.365)/.042) * ramp((y-1.49)/.39)
    weight *= np.exp(-((z-.032)/.101)**2)
    reach = ramp((1.966-y)/.080)
    scale = ramp((1.926-y)/.031)
    return np.column_stack((x + np.sign(x)*.0205*weight*reach,
                            y - np.where(x < 0, .0056, .0096)*weight*scale,
                            z - .0043*weight*scale))


def oil_crown(points):
    """Fair the oil hinge into the deck at its 0457 and 0459 corners."""
    x, y, z = points.T
    # A flat run under the knuckles keeps their common pin straight.
    normal = x - .267 + .301*(y-1.146)
    outside = np.maximum(abs(normal)-.012, 0)/.068
    beyond = np.maximum(abs(y-1.212)-.077, 0)/.072
    w = np.clip(1 - outside**2 - beyond**2, 0, 1)**2 * (z > .2)
    return points + np.outer(w, [.008, .0017, .0053])


def bonnet(meshes):
    """Loft the exterior-only crown from the upper firewall to the bowl roll.

    Use actual loft stations to carry both faces of the removable panels.
    The x² term sets the crossfall, fading with zero slope at the cheeks.
    No projection from a cabin eye enters these coefficients.
    """
    points = np.vstack([p for name in ("NoseCowlingWhite", "NoseBowl/WhitePaint")
                        for p in meshes["Airframe/"+name].points])
    x, y, z = points.T
    centre = points[(abs(x)<1e-5) & (z>.2) & (y>.97)]
    rows = np.unique(centre[:,1])
    datum = [centre[centre[:,1]==r,2].max() for r in rows]

    def smooth(t):
        t = np.clip(t,0,1)
        return t*t*(3-2*t)

    def lift(x,y):
        t = np.clip((y-1.021555)/.96265, -.06, 1)
        crown = .40726 - .112*t - .05227*t**2 - .01625*t**4 - .0055*t**9
        u = x/(.440-.135*smooth((y-1.55)/.31))
        rise = crown-np.interp(y,rows,datum)+u*u*(.012-.00386*(2*t-1))
        return np.maximum(1-u*u,0)**2 * rise

    # Keep the full straight hinge line on a single tangent plane.
    a,b = .255,1.214
    h = lift(a,b)
    dx = (lift(a+.001,b)-lift(a-.001,b))*500
    dy = (lift(a,b+.001)-lift(a,b-.001))*500

    def form(p):
        x,y,z = p.T
        plane = h + dx*(x-a) + dy*(y-b)
        w = smooth((.075-abs(x-.275+.301*(y-1.148)))/.060)
        w *= smooth((.136-abs(y-b))/.06)
        dz = (w*plane+(1-w)*lift(x,y))*smooth((y-.968)/.048)*smooth((z-.162)/.063)
        # Roll the last station over the spinner, leaving the inlet ledges still.
        dy_roll = .009*smooth((y-1.895)/.089)*smooth((z-.138)/.067)
        dy_roll *= np.maximum(1-(x/.207)**2,0)**2
        return np.column_stack((x,y+dy_roll,z+dz))

    paths = [name[9:] for name in meshes if name.startswith((
        "Airframe/NoseCowling", "Airframe/NoseBowl/", "Airframe/Doors/Oil/",
        "Airframe/CowlHardware/", "Airframe/ExteriorHardware/Bowl"))]
    fair_section(meshes, paths, form)
    apron = meshes["Airframe/NoseCowlingWhite"]
    original = Cast(apron,2)
    for p,n in zip(apron.points[:2],apron.normals[:2]):
        # The shoe sits on the first course. Run from there to the upper
        # firewall seam with a horizontal start and the new exit slope.
        grid = p.reshape(8,33,3)
        a,b = grid[1],grid[-1]
        dy = b[:,1]-a[:,1]
        t = (grid[2:-1,:,1]-a[:,1])/dy
        fair = a[:,2]+(b[:,2]-a[:,2])*t*t*(3-2*t)+.116*dy*t*t*(1-t)
        grid[2:-1,:,2] += (fair-grid[2:-1,:,2])*smooth((.423-abs(b[:,0]))/.17)
        tangents = np.gradient(grid,axis=(0,1))
        normal = unit(np.cross(*tangents).reshape(-1,3))
        n[:] = np.where((normal*n).sum(1,keepdims=True)>0,normal,-normal)
    apron_form(meshes, False)
    final = Cast(apron,2)
    for p in meshes["Airframe/CowlHardware/Fasteners"].points:
        uv = p.mean(0)[:2]
        if .98 < uv[1] < 1.021 and p[:,2].min()>.30:
            p += final.point(uv,1)-original.point(uv,1)


def fair_section(meshes, paths, section):
    """Apply the same displacement and inverse transpose on both sides of each cut."""
    for path in paths:
        mesh = meshes["Airframe/" + path]
        for points, normals in zip(mesh.points, mesh.normals):
            new = section(points)
            if np.array_equal(points, new):
                continue
            jac = np.stack([(section(points + d) - new)*1e6 for d in np.eye(3)*1e-6], 1)
            normals[:] = unit(np.linalg.solve(jac, normals[..., None])[..., 0])
            points[:] = new


def inlet_shoulders(meshes):
    """Blend the deck and its seal through the two measured outer shoulder seats.

    At y 1899 mm the two views of each screw agree on z 181–182 mm.
    Both sides of the detachable joint share the same fall toward the split.
    """
    paths = ("NoseBowl/WhitePaint", "NoseBowl/Fasteners", "NoseBowl/Seam",
             "NoseCowlingWhite", "NoseCowlingStripe", "CowlHardware/DoorSeal")
    fair_section(meshes, paths, bowl_split)
    for path in ("NoseBowl/WhitePaint", "NoseBowl/Baffle", "NoseBowl/HardRubber",
                 "NoseCowlingWhite", "CowlHardware/DoorSeal"):
        mesh = meshes["Airframe/" + path]
        for points, normals in zip(mesh.points, mesh.normals):
            x, y, z = points.T
            width = np.array([.069, .093, .074])
            delta = np.column_stack((abs(x)-.360, y-1.899, z-.203))
            t = np.maximum(0, 1 - np.sum((delta/width)**2, axis=1)*.36)
            delta[:, 0] *= np.sign(x)
            gradient = (.0217 * 1.44 * t[:, None]) * delta / width**2
            normals[:] = unit(normals - normals[:, 2:] * gradient / (1+gradient[:, 2:]))
            points[:, 2] -= .0217*t*t


def install(assembly):
    """Seat the measured runs and fittings on their fixed or moving hosts."""
    from skin_shoulder import ease
    meshes = assembly.meshes
    inlet_shoulders(meshes)
    # Continue the line of the last two screws through the three-way
    # seam. Move the common corner, including both recessed returns.
    def split(p):
        x,y,z = p.T
        weight = np.clip((1.070-y)/.043,0,1)*np.clip((y-.947)/.074,0,1)
        weight *= np.clip((.061-abs(z-.032))/.054,0,1)
        turn = ease((-.028-z)/.066) * ease((z+.445)/.135)
        turn *= ease((y-.938)/.101) * ease((1.28-y)/.131)
        # Offset of the lower lap from the firewall, fading out at the keel.
        return (p - np.outer(weight*np.where(x < 0,.0085,.011),Z)
                - np.outer(turn*np.where(x < 0,.0064,.004),Y))

    fair_section(meshes, ("NoseCowlingWhite","NoseCowlingStripe",
                          "CowlHardware/DoorSeal","CabinWhite"), split)
    apron_form(meshes)
    wall = cheek(meshes)
    apron = apron_ends(assembly,wall)
    deck = Cast(meshes["Airframe/NoseCowlingWhite"], 2)
    frames = assembly.group("Airframe/Rivets", "cabin_exterior")
    heads = Fasteners(frames("Rivet", "Frames"))
    cowl = assembly.group("Airframe/CowlHardware", "nose_cowling")
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    # Upper shoulder washers and crosses seen edge-on in 0437 and 0440.
    bowl = Cast(meshes["Airframe/NoseBowl/WhitePaint"], 1)
    crown = Cast(meshes["Airframe/NoseBowl/WhitePaint"], 2)
    for side in (-1, 1):
        for key in ("upperScrew", "shoulder"):
            x, y = bowl_seat(side, key, "shoulder")
            p, n = crown.seat((x, y), 1)
            hw("Brushed", "BowlWashers").bar(p - .0007*n, p + .0004*n, .0098, 20)
            stud(hw("Fasteners", "BowlDrives"), p, n, .0052)
    for index in range(1, 5):
        z, x = bowl_seat(0, f"lower.fastener{index}", "lower")
        p, n = bowl.seat((z, x), 1)
        stud(hw("Fasteners", "ChinScrews"), p, n, .0039)
    pitot_flange(assembly)
    baggage(assembly, wall, frames)
    # Dark retaining screw between P.seal.1 and the lower head (0435).
    stud(hw("BrakeSteel","PostScrew"), *wall.seat((.342,.259),-1), .0059)
    alloy = hw("BareAlloy","ExposedHeads")
    supplemental_rows(frames, wall, alloy)
    features = survey()
    static_placard(hw, wall, features["P.placard.0"][0])
    for key, (uv, kind, radius, xy) in features.items():
        if kind == "button":
            oil_button(cowl, deck, uv, radius)
        if kind not in ("rivet", "screw", "tap"):
            continue
        side = -1 if key.startswith("P.") else 1
        host, sign = (deck, 1) if xy else (wall, side)
        if ".trim." in key:
            host = apron
        p, n = host.seat(uv, sign)
        if sign * n[host.axis] <= 0:
            raise ValueError(f"Wrong face for {key}")
        if kind == "rivet":
            button(heads, alloy, key, p, n, radius)
        elif kind == "screw":
            stud(cowl("Fasteners"), p, n, radius)
        else:
            if side < 0:
                hw("Brushed","StaticPlate").revolve(p,n,[
                    (-.001,radius),(.0011,radius),(.0018,radius-.001),
                    (.0018,.002),(.001,.0014),(-.001,.0014)],32,True)
                hw("Oxide").bar(p-.0006*n,p+.0006*n,.0016,12)
            else:
                hw("Brushed").bar(p-.002*n,p+.002*n,radius,24)
                hw("Oxide").bar(p,p+.021*n,.0025,10)
    for prefix, side, hand in (("P.", -1, "Left"), ("S.", 1, "Right")):
        marks = {k[2:]: v[0] for k, v in features.items() if k.startswith(prefix)}
        path = "Airframe/Doors/" + hand
        part = assembly.group(path, "cabin_exterior")
        door = Cast(meshes[path + "/CabinStripe"])
        door_latch(part, door, side, marks)
        skin_doors.hinges(part, hw, side)
        for z, name in zip(skin_doors.PIN_HEIGHTS, ("hingeUpper", "hingeLower"), strict=True):
            pin = skin_doors.PIN*[side,1,1]+z*Z
            hinge_leaf(part, door, side, pin, marks, name)
        grab_handle(cowl, side, *(wall.point(marks[f"grip.{i}"], side) for i in (1, 0)))
        refuelling_plate(hw, wall, side, marks)
        splices(seams, wall, side, marks)
    paths = [name[9:] for name in meshes if name == "Airframe/NoseCowlingWhite"
             or name.startswith(("Airframe/Doors/Oil/", "Airframe/CowlHardware/"))]
    fair_section(meshes, paths, oil_crown)
    bonnet(meshes)
