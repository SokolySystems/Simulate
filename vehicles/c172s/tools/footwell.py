"""Floor coverings, pockets and extinguisher common to both 172S cabins."""

import numpy as np
from trim_section import section
from cabin_stations import FLOOR, FLOOR_FRAME, INCH, TRACK_Y, carpet, installed_carpet, station, to_survey, tread_centre
from surfaces import X, Y, Z, retaining_screw, rounded, smooth_curve, unit


# The heel board and pedals share the same rigid tooling datum.
PEDAL = FLOOR_FRAME
FIRE = (station(3.375)-.982)*Y + FLOOR_FRAME[2]*Z


def sill(y, z):
    """Interior half-width where the body turns under the instrument panel."""
    # Inner envelope at the step, in metres. Hold the full width at
    # elbow height and let the radius tighten below the pedal hinges.
    section = np.interp(z, [-.578, -.565, -.54, -.5, -.46, -.42, -.36, -.30, -.16],
                        [.31, .355, .386, .418, .438, .454, .473, .488, .506])
    behind = np.interp(y, [.60, .75, .85, .98], [.078, .046, .020, 0])
    return np.minimum(.506, section + behind)


def document_sleeves(part):
    """Pilot-side slip pockets in 0406 with a raised welt and a pale insert behind each window."""
    # Four corners in order from the near end of the opening, clockwise
    # as seen from the seat. The returns taper into the kick plate below.
    outlines = [
        [(-434, 329, -324.5), (-430, 613, -281.5), (-425, 674, -528), (-438, 355, -534)],
        [(-439, 550, -282), (-432, 864, -227), (-421, 922, -480), (-433, 653, -538)],
    ]
    for corners in outlines:
        a, b, c, d = PEDAL + np.array(corners)*.001
        rings = []
        for t in np.linspace(0., 1., 17):
            curve = np.sin(np.pi * t)
            bow = .012 * curve * X
            upper = (1-t)*a + t*b + bow - .0035 * curve * Z
            bottom = (1-t)*d + t*c + bow
            fold = np.exp(-((t-.13)/.103)**2)
            shoulder = .83*upper + .17*bottom + X*(.003+.005*fold)
            hip = .36*upper + .64*bottom + X*(.0025-.005*fold)
            rings.append([upper, shoulder, hip, bottom, bottom-.015*X, upper-.015*X])
        part("Pocket", "SlipPockets").loft(rings)
        edge = np.array([ring[0] for ring in rings])
        part("Retainer", "PocketWelts").sweep(edge, .00185, Z, 8)
        # The stitch follows the draw of the folded pocket, including
        # the raised gusset. A vertical offset alone buries it in the fold.
        draw = np.interp(np.linspace(0., 1., len(edge)), [0, .19, .61, .75, 1], [.87,.76,.70,.71,.80])
        stitched = edge + draw[:,None]*(np.array([ring[1] for ring in rings])-edge)
        part("Thread", "WeltSeam").sweep(stitched + .00026*X, .00032, X, 4)
        part("Pocket").sweep([b, c], .0023, X, 8)
    for i, rim in enumerate((
            [(-422,399,-364), (-420,561,-347), (-420,599,-471), (-423,419,-479)],
            [(-418,660,-336), (-418,889,-344), (-418,900,-487), (-418,691,-496)])):
        window(part, np.array(rim), i == 0)


def window(part, corners, near):
    """One slip of paper under the arched, stitched cover. No identifying text."""
    a, b, c, d = corners
    def at(u, v, h):
        p = (1-v)*((1-u)*a + u*b) + v*((1-u)*d + u*c)
        p[0] += h + 7.2*np.sin(u*np.pi)
        return PEDAL + .001*p

    edge = np.linspace(0., 1., 9)
    # The film is in contact with the slip. Isolate the thin returns
    # from the face so the light cannot curl the print at a cut edge.
    def sheet(mesh, left, right, top, foot, h, thickness, torn=False):
        strip = []
        thin = foot-top < .01
        for j, u in enumerate(np.linspace(left, right, 9)):
            chip = (0., .003, -.004, .012, -.001, .006, .008, -.006, 0.)[j] if torn else 0.
            strip.append([at(u, v, height) for v, height in (
                (top, h), (foot+chip, h), (foot+chip, h-thickness), (top, h-thickness))])
        if thin:
            section(mesh, strip)
        else:
            mesh.brow(np.array(strip), hard_sides=True)

    sheet(part("WindowVinyl", "PouchFilm"), 0., 1., 0., 1., 0., .8)
    part("WindowFilm", "Binding").sweep([at(u, .015, .69) for u in edge], .00058, Z, 5)
    sheet(part("CoveredSheet", "Certificates"), .028, .922, .181, .732, .54, .35)
    sheet(part("AgedSheet", "Patina"), .028, .922, .731, .966, .51, .35, torn=True)
    ruled = part("Thread", "FormRules")
    for v in (.26, .37, .525, .58, .71, .82, .89):
        sheet(ruled, .072, .89, v, v+.0023, .76, .24)
    for u in (.24, .56, .74):
        ruled.bar(at(u,.26,.73),at(u,.37,.73),.00019,4)
    border = part("Thread", "Stitching")
    for i in range(4):
        n = (20 if i%2 else 31) if near else 8
        for j in range(n):
            points = []
            for along, inset in ((.1,.005), (.1,.011), (.68,.011), (.68,.005)):
                u = (j+along)/n
                uv = [(u,inset),(1-inset,u),(1-u,1-inset),(inset,1-u)][i]
                points.append(at(*uv, 1.26))
            # Short, tapered thread passing into the seam at each end.
            a0, b0, c0, d0 = points
            start, end = (a0+b0)/2, (c0+d0)/2
            along, width = unit(end-start), unit(b0-a0)
            normal = unit(np.cross(along, width))
            centre = (start+end)/2 - .00052*X
            ring = [centre+.00039*v for v in (width, normal, -width, -normal)]
            faces = [(j, (j+1)%4, 4) for j in range(4)] + [((j+1)%4, j, 5) for j in range(4)]
            border.add(ring+[end-.0012*X, start-.0012*X], faces)


def pocket(part, side):
    """The pouch opens away from a flat kick plate. Both ends are turned in."""
    axes = (Y, -X, Z)
    if side < 0:
        document_sleeves(part)
        # A folded gusset carries the hem down to the two corner studs.
        gusset = PEDAL + np.array([[-.434,.331,-.325], [-.427,.336,-.357],
                                   [-.426,.351,-.436], [-.431,.363,-.514]])
        part("Pocket", "SlipSeams").sweep(gusset, 1., X,
                    section=rounded(.005, .005, .002, 2))
        stitch = PEDAL + .001*np.array([[-431,316,-335], [-427,321,-353],
                                          [-426,341,-428], [-429,360,-506]])
        part("Thread", "WeltSeam").sweep(stitch+.0007*X, .00035, X, 4)
        # Broad return between the bead and the pleat. Soften the
        # change of normal to the end face of the document holder.
        folds = []
        # Carry the broad side of the fold up to the jamb bead, then
        # turn its bottom corner under the carpet lip beside the cup.
        back = PEDAL + .001*np.array([[-445,301,-344], [-442,309,-403],
                                       [-431,322,-491], [-421,351,-552]])
        for pt, seam, end in zip(gusset, stitch, back):
            folds.append([pt+.001*X, seam+.002*Y, seam, seam-.003*Y-.0005*X,
                          end, end-.005*X, seam-.010*X, pt-.012*X])
        part("Pocket", "SlipSeams").loft(folds)
        # The pale bead is visible between the gusset and the threshold.
        part("DoorTrim", "PocketReturn").sweep(PEDAL + np.array([
            [-.452, .311, -.355], [-.446, .311, -.412], [-.436, .322, -.492],
            [-.428, .341, -.555], [-.424, .356, -.570]]), .0095, X, 12)
        for y in (.344, .62):
            part("Pocket").box(PEDAL + (-.452, y, -.418), (.025, .016, .199), .009, 4, axes, .004)
            # The near fasteners flank the angled end of the document
            # flap. Both heads sit outside the stitched sleeve (0406).
            ends = ((y, -.324), (y, -.533)) if y > .5 else ((.328, -.325), (.357, -.524))
            for at, z in ends:
                p = PEDAL + [-.428 if y > .5 else -.427, at, z]
                part("Pocket").bar(PEDAL + [-.448, y, z], p, .008, 10)
                part("Alloy").revolve(p, X, [(0, .007), (.002, .007), (.003, .005)], 16)
                part("Brass").bar(p + .003 * X, p + .0035 * X, .003, 16)
    floor_outlet(part, side)


def floor_outlet(part, side):
    """Carpet turns up around a five-slot grille on each side of the footwell."""
    # Centre at mid aperture height, half spans, skew of the plane and
    # rise of the upper band and screw centres, from the two floor views.
    if side > 0:
        x, y, z, w, h, dx, lean, rake, lip, stud = (
            380.1, 668.9, -550.8, 61.7, 21.2, -5.8, 3.1, 1.3, 6.1, 7.5)
    else:
        x, y, z, w, h, dx, lean, rake, lip, stud = (
            374.6, 663.4, -549.5, 56.2, 22.4, 3., 2.5, 2.2, 1.8, 1.5)

    def front(u, v):
        return PEDAL + .001 * np.array([side * (x + u * dx + v * lean), y + u * w + v * rake, z + v * h])

    # Keep a recessed felt backing visible between the four dividers.
    across = (front(1, 0) - front(0, 0)) / (.001 * w)
    up = (front(0, 1) - front(0, 0)) / (.001 * h)
    axes = (across, -X, up)
    for a, b in ((-1, -.66), (.66, 1 + lip / h)):
        part("HardRubber").box(front(0, .5 * (a + b)) + .002 * side * X,
                               (.002 * w, .004, .001 * h * (b - a)), .002, 2, axes)
    for u in (-.945, -.58, -.18, .18, .58, .945):
        p = front(u, 0)
        part("HardRubber").box(p + .002 * side * X, (.006, .004, .00134 * h), .001, 1, axes)
        if abs(u) > .9:
            retaining_screw(part, p + .001 * stud * Z, -side * X, .003, seated=True)
    folds = []
    # Turn up inside the door card and finish behind the pocket.
    # The fold lies below the grille, clear of the fasteners at its ends.
    for station in (308, 497, 554, 595, 660, 724, 744, 773, 799, 864, 964):
        u = (station - y) / w
        blend = np.interp(station, [497, 595, 724, 799], [0, 1, 1, 0])
        root = np.interp(station, [308, 497, 595, 724, 799, 864, 964],
                         [370, 368, 357, 350, 381, 381, 357])
        top = np.interp(station, [497, 595, 724, 799], [-541, -509, -505, -518])
        base = np.interp(station, [660, 724, 780], [-582, -577, -566])
        profile = [(root, base), (root + 3, base + 6)]
        for level in (-571, -548, -518):
            width = x + u * dx + lean * (level - z) / h + 5
            t = (level + 583) / 74
            run = root + 4 + 24 * t
            profile.append((run + (width - run) * blend,
                            blend * level + (1 - blend) * (base + 8 + t * (top - base - 8))))
        edge = max(root + 27, min(457, 1000 * sill(station * .001, top * .001) - 30))
        profile.append((edge, top))
        loop = np.array([(side * a, station, b) for a, b in profile])
        # Carry the backing down under the ledge as well as outboard
        # behind the vertical run to keep a gap over the full turn.
        backing = loop[::-1] + side * 3 * X - 1.5 * Z
        folds.append(PEDAL + .001 * np.vstack([loop, backing])[::side])
    part("Carpet").brow(folds, hard_sides=True, parallel_back=True)
    if side < 0:
        # The end wraps behind the pocket instead of stopping in a
        # square cut through the visible pile. Bind the foot as well.
        edge = .001*np.array([[-443, 405, -347], [-426, 419, -329], [-414, 431, -324],
                              [-410, 446, -323], [-410, 503, -321], [-411, 622, -334],
                              [-411, 670, -344], [-407, 717, -336], [-402, 822, -327]])
        rolls = []
        for p in edge:
            heel = p + .007*X - .392*Z - p[2]*Z
            rolls.append([p-.008*X, heel-.010*X-.010*Z, heel+.012*X-.009*Z,
                          heel+.007*X+.002*Z, heel, p-.026*Z+.004*X, p])
        part("Carpet", "CarpetReturn").loft([row[::-1] for row in rolls])
        welt = part("Binding", "CarpetWelt")
        welt.sweep(edge, .0023, X, 7)
        welt.sweep(np.array(rolls)[:5, 4], .0038, X, 7)
        welt.bar(edge[2]+.002*X, rolls[2][4], .0038, 8)
        # Loose fibres above the exposed lip in 0406. The return
        # behind the card is fully buried once the two hems meet.
        rng = np.random.default_rng(4018)
        for k in (3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5):
            p = edge[k] + rng.random()*(edge[k+1]-edge[k])
            along = rng.uniform(.016, .044) * (Y if k == 3 else rng.choice((-Y, Y)))
            lift = rng.uniform(.006, .015)*Z
            strand = [p, p+.34*along+.003*X+.65*lift,
                      p+.74*along+.004*X+lift, p+along+.004*X+.48*lift]
            part("Slub", "Fray").sweep(smooth_curve(strand, 7), .00017, X, 3)
        for p in (np.array([-.414, .427, -.3235]), np.array([-.404, .452, -.3555])):
            n = unit(X-.36*Y+.15*Z)
            part("SatinNickel", "HemCups").bar(p-.003*n, p, .00535, 12)
            retaining_screw(part, p, n, .0035, seated=True)


def extinguisher(assembly):
    """Longitudinal bottle clamped between the inboard seat rails (0418–0419)."""
    part = assembly.group("Cabin/Extinguisher")
    # Locate the pressure gauge and two bands together. Longitudinal
    # position is weak in 0418/0419, height follows the carpet cradle.
    tray = -.134 * Y + FLOOR_FRAME[2] * Z
    c = tray + [-.00445, -.00306, -.54137]
    # Joint fit to foot bail, fastener, dial, nozzle and lever in
    # 0418 and 0419. The tray stays flat under the 69.4 mm shell.
    along = unit(Y + .00214*X - .00786*Z)
    radial = unit(np.cross(X, along))
    part("FuelCapRed", "Bottle").revolve(c, along, [
        (-.071, .028), (-.070, .031), (-.065, .0337), (-.062, .0347), (.094, .0347),
        (.102, .0337), (.109, .031), (.115, .027), (.12, .024), (.128, .014), (.141, .014)
    ], 40)
    part("Ivory").revolve(c, along, [(-.0205, .0350), (.0535, .0350), (.0535, .0337),
                                  (-.0205, .0337)], 32, True)
    cradle(part, c, along, radial)
    bottle_print(assembly, c, along, radial)
    register = "Cabin/Extinguisher/Inspection"
    assembly.metadata[register] = "Ivory", "display_surface", (), (
        "INSPECTION RECORD     DATE     INITIALS     LOCATION\n"
        "CONTAINER     SEAL     RETAINER     INDICATOR\n"
        "SERVICE RECORD    DATE     TECHNICIAN    STATION\n"
        "CARTRIDGE     VALVE     HANDLE     DISCHARGE TUBE\n"
        "INSPECTED BY      SERVICE DATE      NEXT REVIEW")
    # Continue the printed panel around the inboard quadrant. Long
    # baselines follow the cylinder axis, across the join in the wrap.
    rule = []
    for a in np.linspace(.954, 1.65, 11):
        n = np.cos(a)*radial - np.sin(a)*X
        rule.extend([c+.0357*n+k*along for k in (-.0168,.049)])
    # Size the atlas from the full width and height of the label.
    order = [20,21,1,0,*range(2,20)]
    faces = []
    for j in range(0,20,2):
        a,b,d,e = (order.index(j+t) for t in range(4))
        faces.extend([(a,b,d), (b,e,d)])
    assembly.meshes[register].add(np.array(rule)[order], faces)
    assembly.uvs[register] = [(j % 2, (j//2)/10) for j in order]
    gauge_print(assembly, tray + [-.00503, .14725, -.51319])
    bottle_symbols(part, c, along, radial)
    discharge_head(part, tray + [-.00473, .14655, -.54339], c, along, radial)


def cradle(part, c, along, radial):
    """Hold-down strap, pressed cheeks and spring at the foot of the shell."""
    # A red pressed cradle with upturned cheeks. On the port side
    # the flange is visible in 0418 below the strap and valve.
    part("FuelCapRed", "Cradle").box(c + .016 * Y - .0367 * Z, (.051, .172, .004), .003, 3)
    for side in (-1, 1):
        loops = []
        for y, x, z, h in ((-.065, .022, -.030, .014), (.022, .030, -.024, .027),
                           (.068, .033, -.016, .043), (.079, .032, -.016, .042),
                           (.088, .028, -.019, .033), (.103, .021, -.024, .023)):
            u, v = rounded(.003, h, .001, 2).T
            loops.append(c + side * x * X + y * Y + z * Z + np.outer(u, X) + np.outer(v, Z))
        part("FuelCapRed", "Cradle").loft(loops[::-1])
    p = c + .067 * along
    part("AnodizedBlack").revolve(p, along, [(-.009, .0367), (.009, .0367), (.009, .0337), (-.009, .0337)], 32, True)
    latch = p - .026 * X + .030 * radial + .004 * Y
    part("Brushed").box(latch, (.020, .024, .006), .005, 3, bevel=.001)
    part("Retainer").bar(latch, latch + .005 * Z, .003, 8)
    part("Brushed").bar(latch - .009 * along, latch + .009 * along, .004, 16)
    for edge in (-.007, .007):
        part("Alloy").bar(p + edge * Y + .0367 * radial - .012 * X,
                          p + edge * Y + .0367 * radial + .012 * X, .002, 10)
    # The toggle stands away from the band. Two rolled bars run over
    # its ears and turn in at the ends (0419).
    for edge in (-.008, .007):
        crown = p + edge * along
        curve = [crown + .0397 * (np.sin(t) * X + np.cos(t) * radial)
                 for t in np.linspace(-.58, .44, 12)]
        part("Brushed").sweep(curve, .0018, Y, 8)
    for offset in (-.018, -.003, .012):
        pin = p + offset * X + (.0387 - 12 * offset**2) * radial
        part("Alloy").bar(pin - .008 * along, pin + .008 * along, .0023, 8)
    part("AnodizedBlack").revolve(c, along, [(.0536, .0352), (.0618, .0352),
        (.0618, .0337), (.0536, .0337)], 24, True)
    # Narrow wire bail and rolled foot, visible between the rails in 0419.
    p = c - .066 * along
    part("Alloy").revolve(p, along, [(-.004, .0357), (.004, .0357), (.004, .0327),
                                (-.004, .0327)], 32, True)
    bail = [p + .0367 * (np.cos(a) * X + np.sin(a) * radial) for a in np.linspace(0, np.pi, 23)]
    part("Brushed").sweep(bail, .0016, Y, 8)
    # The keeper and its bent spring cross the crown of the foot
    # with a hooked end on the port side.
    keeper = [(31, 25), (27, 30), (24, 29), (18, 32),
              (11, 35), (0, 37), (-12, 35), (-23, 30)]
    curve = [p + .001*(x*X + z*radial) for x,z in keeper]
    part("Chrome").sweep(smooth_curve(curve, 20), .00135, Y, 8)
    wire = [(-.016, .033), (-.024, .027), (-.034, .026), (-.039, .030)]
    part("Alloy").sweep(smooth_curve([p + x*X + z*radial for x,z in wire], 14), .0011, Y, 8)


def bottle_symbols(part, c, along, radial):
    """Pictograms and rules on the curved instruction label."""
    # Registration bands, red instruction numerals and the two boxed
    # pictograms on the tail of the wrap in 0419.
    for height in (-.018, .003, .035, .051):
        part("Charcoal", "LabelRules").revolve(c, along, [
            (height, .0353), (height+.0006, .0353),
            (height+.0006, .0348), (height, .0348)], 24, True)
    for sign in (-1, 1):
        t = .36*sign
        normal = np.cos(t)*radial + np.sin(t)*X
        across = unit(np.cross(along, normal))
        point = c + .043*along + .0354*normal
        axes = (across, along, normal)
        part("Charcoal", "Symbols").box(point, (.017,.012,.0012), axes=axes)
        part("Ivory").box(point+.00071*normal, (.014,.009,.0004), axes=axes)
        part("Charcoal", "Symbols").bar(point+.001*normal-.004*across,
            point+.001*normal+.003*across+.002*along, .00115, 6)
    for i in range(2):
        p = c + (.020-.023*i)*along + .0356*(.40*radial-.9165*X)
        part("Red", "SymbolsRed").bar(p-.0037*along, p+.0037*along, .0015, 7)
        if i:
            part("Red", "SymbolsRed").bar(p-.004*along, p-.004*along+.004*(.40*X+.9165*radial), .0011, 6)


def discharge_head(part, valve, c, along, radial):
    """Gauge, cast lever, nozzle and retaining wire in the tray frame."""
    part("Alloy").bar(valve - .016 * Y, valve + .019 * Y, .014, 20)
    nozzle = part("SatinNickel", "Discharge")
    nozzle.bar(valve, valve - .027 * X + .009 * Y + .003 * Z, .009, 6, tip=.007)
    nozzle.bar(valve - .026 * X + .009 * Y + .003 * Z,
               valve - .0388 * X + .010 * Y + .004 * Z,
               .007, 16, tip=.0065)
    part("Alloy").bar(valve, valve + .028 * Z, .009, 16)
    gauge = valve + .0302 * Z + .0007 * Y - .0003 * X
    part("Brushed").revolve(gauge, Z, [(0, .019), (.009, .019), (.011, .017),
                                      (.011, .015), (0, .015)], 32, True)
    part("RedJewel").bar(gauge, gauge + .008 * Z, .015, 32)
    part("Red").bar(gauge + .008 * Z, gauge + .009 * Z, .014, 32)
    # Raised rim of the gauge and black sleeve at the discharge opening.
    part("Alloy").revolve(gauge, Z, [(.010, .018), (.012, .017), (.012, .015),
                                     (.010, .015)], 28, True)
    end = valve - .0388 * X + .010 * Y + .004 * Z
    part("Retainer").bar(end + .002 * X, end - .001 * X, .0069, 16)
    for t in (-.2, 1.07, 2.78):
        r = np.cos(t) * X + np.sin(t) * Y
        part("Ivory").bar(gauge + .0091 * Z + .011 * r, gauge + .0091 * Z + .013 * r, .00036, 5)
    part("ScaleGreen").sweep([gauge + .0092 * Z + .0114 * (np.cos(t)*X + np.sin(t)*Y)
                              for t in np.linspace(.89, 1.24, 5)], .00066, Z, 6)
    part("Brass").revolve(gauge, Z, [(.009, .014), (.010, .014), (.010, .013),
                                     (.009, .013)], 24, True)
    part("Brass").bar(gauge + .009 * Z, gauge + .010 * Z, .006)
    part("Selector").bar(gauge + .010 * Z, gauge + .010 * Z + .006 * X + .011 * Y, .0007, 7)
    # Safety wire loops back into the lever eye. Keep the crimp at
    # the first bend and the red witness strip beside the nozzle.
    wire = smooth_curve([valve + .0249*X + .0316*Z + .0006*Y,
        valve + .035*X + .029*Z + .008*Y, valve + .033*X + .022*Y + .020*Z,
        valve + .022*X + .024*Y + .009*Z], 16)
    part("Retainer").sweep(wire, .001, Z, 7)
    part("Retainer").sweep(wire-.0017*X+.001*Y, .00069, Z, 5)
    part("Alloy").bar(wire[0]-.003*Z, wire[0]+.002*Z, .0028, 10)
    part("Red", "SealTab").box(end-.004*X-.007*Y, (.010,.002,.003), .0004, 1)
    part("Ivory").bar(end-.006*X-.008*Y-.0015*Z, end-.002*X-.008*Y+.0015*Z, .0006, 5)
    # The cast handle flares around the pivot and bends away from the shell.
    grip = (
        (-.0117, .027, .0025, .013, .010), (-.010, .027, .005, .016, .012),
        (.017, .024, .005, .027, .013), (.031, .025, .003, .024, .012),
        (.058, .037, .000, .019, .011), (.0654, .039, -.0022, .021, .011),
        (.077, .041, -.009, .018, .009))
    nozzle.loft([valve + x * X + np.outer(y + a, Y) + np.outer(z + b, Z)
                 for x, y, z, w, h in grip for a, b in [rounded(w, h, .003, 2).T]])
    for x in (-.006, .012):
        pin = valve + x * X + .024 * Y + .010 * Z
        part("Alloy").bar(pin - .007 * Z, pin + .002 * Z, .003, 12)
    # Split retaining clip over the two flush pivots of the lever.
    for x in (-.006, .012):
        head = valve + x * X + .024 * Y + .012 * Z
        part("Chrome", "PivotHeads").revolve(head, Z, [(-.001, .0031), (.0003, .0031),
                                                         (.0006, .0026)], 12, seated=True)
        part("Oxide", "PivotSlots").bar(head - .002 * X + .00056 * Z,
                                        head + .002 * X + .00056 * Z, .00023, 5)
    # Lugs on the collar wrap around the underside of the discharge head.
    for side in (-1, 1):
        lug = c + .103 * along + .021 * side * X - .018 * radial
        part("FuelCapRed", "Bottle").bar(lug - .014 * side * X, lug + .006 * side * X, .009, 14)
        part("Brushed").bar(lug + .006 * side * X, lug + .008 * side * X, .004, 12)
    part("Alloy").sweep(smooth_curve([valve + .015 * X + .015 * Y + .009 * Z,
        valve + .021 * X + .014 * Z, valve + .046 * X - .033 * Y + .010 * Z,
        valve + .046 * X - .056 * Y + .005 * Z,
        c + .039 * X + .067 * Y], 14), .005, Z, 8)


def bottle_print(assembly, c, along, up):
    """Wrap the legible parts of the two operating lines in 0419 around the neck."""
    for i, words in enumerate(("START BACK 8 FEET\nAIM AT BASE OF FIRE",
                               "SQUEEZE LEVER\nSWEEP SIDE TO SIDE")):
        path = f"Cabin/Extinguisher/Instructions{i}"
        assembly.metadata[path] = "Ivory", "display_surface", (), words
        points, uv, faces = [], [], []
        # Both rim endpoints lead each strip for the atlas aspect ratio.
        order = [(0, 0), (16, 0), (16, 1), (0, 1)]
        order.extend((col, end) for col in range(1, 16) for end in (0, 1))
        for col, edge in order:
            angle = (col - 8) * .127 - .07
            radial = np.cos(angle) * up - np.sin(angle) * X
            points.append(c + .0356 * radial + (.032 - .023 * i - .018 * edge) * along)
            uv.append((1 - col / 16, edge))
        for col in range(16):
            a, b, d, e = (order.index(pair) for pair in
                          ((col, 0), (col + 1, 0), (col + 1, 1), (col, 1)))
            faces.extend([(a, b, d), (a, d, e)])
        assembly.meshes[path].add(points, faces)
        assembly.uvs[path] = uv


def gauge_print(assembly, center):
    """Three curved scales on the pressure gauge, printed between the boss and ticks."""
    for j, (text, start, span, radius) in enumerate((
            ("DRY CHEMICAL ONLY", -1.67, 2.35, .0116),
            ("RECHARGE", 2.04, 1.39, .0089), ("OVERCHARGE", .12, 1.48, .0089))):
        path = f"Cabin/Extinguisher/GaugeMark{j}"
        assembly.metadata[path] = "GaugeInk", "display_surface", (), text
        order = [(0,0),(12,0),(12,1),(0,1)] + [(i,k) for i in range(1,12) for k in range(2)]
        points = []
        for i, k in order:
            t = start - span*(i/12.-.5)
            r = radius + (.5-k)*.00195
            points.append(center + .00958*Z + r*(np.cos(t)*X + np.sin(t)*Y))
        faces = []
        for i in range(12):
            a,b,d,e = (order.index(q) for q in ((i,0),(i+1,0),(i+1,1),(i,1)))
            faces.extend([(a,d,b),(a,e,d)])
        assembly.meshes[path].add(points, faces)
        assembly.uvs[path] = [(i/12., k) for i,k in order]


def bead(part, p, q, radius):
    """Only the crown of the thin wire wrap stands proud of the black hose."""
    axis = unit(q - p)
    across = unit(np.cross(axis, X))
    angle = np.arange(8) * (np.pi / 4)
    rim = radius * (np.outer(np.cos(angle), across) + np.outer(np.sin(angle), np.cross(axis, across)))
    part("HelixWire", "DuctRibs").loft([p + rim, p + rim + .0012*axis])


def firewall_looms(part):
    """0406, paired insulated runs tucked behind the down hose at the side return."""
    # Brown harness below the white lacing. Clamps enclose the
    # conductors, with a separate band near each side of the link.
    route = .001*np.array([[-451, 868, 28], [-428, 914, 47], [-399, 945, 72],
                           [-380, 956, 79], [-336, 962, 94], [-307, 962, 99],
                           [-282, 966, 106], [-245, 970, 118]])
    for lift, material in ((-4, "BrownSteel"), (0, "Oxide"), (4, "BrownSteel")):
        part(material, "FirewallLoom").sweep(route + .001*lift*Z, .00225, Z, 6)
    for a in (3, 4, 6):
        p = route[a]
        part("HardRubber", "LoomTie").bar(p, p+.004*unit(route[a+1]-p), .0067, 8)
    feed = .001*np.array([[-445, 790, 15], [-447, 799, 30], [-445, 811, 47],
                          [-439, 818, 64], [-413, 822, 82], [-392, 841, 114]])
    for n in range(-4, 5):
        fan = (.0025*X-.0021*Z+.0006*Y)*n
        wires = feed + np.outer([.36, .73, 1., 1., 1., 1.], fan)
        part("Ivory", "PanelFeed").sweep(wires, .00178, Y, 5)
    sleeve = part("Cadmium", "FeedSleeve")
    sleeve.bar(feed[0]-.017*Z, feed[0]+.006*Z, .0065, 12)
    sleeve.bar(feed[0]-.016*Z, feed[0]-.016*Z-.023*X+.009*Y, .006, 10)
    for a in (2, 4):
        p = feed[a]
        part("HardRubber", "TieWrap").bar(p, p+.004*unit(feed[a+1]-p), .015, 9)
    # The lighter pair sits above the loom before passing under the
    # large hose. A cinch wraps the outboard bend of the smaller hose.
    pair = .001*np.array([[-446, 854, 29], [-432, 877, 44], [-414, 900, 61],
                           [-401, 919, 73], [-389, 946, 82], [-380, 956, 79]])
    for z in (0., .003):
        part("Sleeve", "LoomPair").sweep(pair + z*Z, .00165, Z, 6)
    sleeve.revolve((-.430, .911, .009), unit(X+1.65*Y-.44*Z), [
        (-.003,.022), (-.003,.024), (.003,.024), (.003,.022)], 18, True)
    # Faint inspection ruling on the foil, with a break at the seam.
    for x in (-.352, -.208):
        for z, width in ((.11,.012),(.105,.009),(.102,.011),(.063,.015),(.059,.009)):
            p = np.array([x, .9964, z])
            part("LinkGrey", "FoilMarks").bar(p, p+width*X-.0009*Z, .00032, 4)


def scissor(part, hub):
    """Fork, slotted lug, sliding rod and two sheathed control runs behind the sheave."""
    # Inverse projection at the sheave station in 0406. The slot between
    # the two curved arms of the lug is open against the black blanket.
    base = hub - .083 * X - .011 * Y - .045 * Z
    fork = part("Cadmium", "Bellcrank")
    for d in (-1, 1):
        path = [(0, 0), (11*d, 7), (-8+9*d, 45), (-14+5*d, 94), (-32+5*d, 145)]
        fork.sweep(np.array([base + .001*(x*X + z*Z + d*1.6*Y) for x, z in path]), .003, Y, 7)
    top = base - .042*X + .156*Z
    neck = base - .018*X + .063*Z
    part("LinkGrey", "LinkSleeve").bar(top, neck, .0105, 16, .008)
    part("PolishedRod", "LinkRod").bar(base, neck, .0043)
    for t in (.30, .77):
        a = neck + t*(top-neck)
        part("SatinNickel", "LinkBands").bar(a, a + .003*unit(top-neck), .011)
    # Continuous eye and a single stem. The oblong opening is cut
    # through the lug, with one cylindrical land at each rounded end.
    rim = rounded(.047, .014, .006, 5)
    bore = rounded(.023, .005, .002, 5)
    eye = base + .004*Y + .0243*Z - .050*X
    fork.loft([eye + x[:, None]*X + y[:, None]*Z + offset*Y
               for ring, offset in ((rim, -.0015), (rim, .0015),
                                    (bore, .0015), (bore, -.0015))
               for x, y in [ring[::-1].T]], closed=True)
    fork.sweep([base, base - .016*X + .011*Z, eye + .017*X,
                base - .023*X + .047*Z, neck], .003, Y, 7)
    part("SatinNickel", "Pivot").bar(base - .01*Y, base + .014*Y, .0055, 14)
    for d in (-.053, -.044):
        p = hub + d*X + .013*Y
        q = p + .139*Z - .009*X
        part("HardRubber", "Sheathing").bar(p-.012*Z, q, .0044, 9)
        core = p - .0045*Y
        part("Brushed", "Wire").bar(core, q - .0045*Y, .00115, 7)
        if d == -.053:
            low = core+.043*Z-.00275*X
            part("CoveredSheet", "Ferrule").bar(low, low+.022*Z-.0014*X, .0035, 9)


def linkage(part):
    """Visible above the pilot's pedals in 0406, forward of the switch bank."""
    # 0406 shows the fabric stopping at a torn edge below the upper
    # mounting channels. Place the foil behind the pulley and air ducts.
    part("DoorTrim", "FireLiner").box(FIRE + (-.218, .963, -.103), (.448, .012, .109), .005, 3)
    rng = np.random.default_rng(406)
    rim = []
    for x in np.linspace(-.440, -.006, 65):
        z = -.152 + .0025 * np.sin(82 * x) + rng.uniform(-.0048, .0048)
        rim.append([(x, .956, z + .011), (x, .943, z + .008), (x, .947, z - .009), (x, .959, z - .005)])
    part("Insulation", "FoamEdge").loft(FIRE + rim)
    for x in (-.412, -.148):
        part("Alloy", "Channels").box(FIRE + (x, .948, -.082), (.024, .009, .106), .003, 2)
        retaining_screw(part, FIRE + (x, .943, -.128), -Y, .003, seated=True)
    for x in (-.368, -.228, -.074):
        base = FIRE + [x, .950, -.147]
        part("LinkGrey").box(base+.004*Z, (.088, .012, .006), .002, 2)
    part("LinkGrey").bar(FIRE + (-.426, .941, -.143), FIRE + (-.013, .941, -.143), .003)
    for path in ([(-.381, .904, -.22), (-.390, .874, -.183), (-.401, .834, -.122),
                  (-.407, .795, -.051)], [(-.415, .898, -.222), (-.422, .861, -.184),
                                        (-.436, .822, -.170), (-.476, .784, -.183)]):
        path = smooth_curve(PEDAL + path, 41)
        part("HardRubber", "Ducts").sweep(path, .0213, X, 14)
        for p, q in zip(path[::2], path[1::2]):
            bead(part, p, q, .023)
    firewall_looms(part)
    # The SCAT hose turns inboard below the glove box in 0396.
    route = smooth_curve([(.391, .964, -.011), (.383, .856, .019),
                          (.357, .752, .026), (.285, .740, .0186),
                          (.194, .755, .0366)], 62)
    # 0396 resolves the fabric between the ribs. Sample along the
    # hose by length so the tight elbow has the same pitch as the tail.
    distance = np.r_[0., np.cumsum(np.linalg.norm(np.diff(route, axis=0), axis=1))]
    ribs = round(distance[-1]/.0082)
    centres = np.linspace(0., distance[-1], 2*ribs+1)
    points = np.column_stack([np.interp(centres, distance, dim) for dim in route.T])
    radius = np.where(np.arange(len(points)) % 2, .0254, .0233)
    part("HoseCloth", "CorrugatedDuct").sweep(points, radius, Z, 16)
    # Wrap follows the outer crown around the visible elbow only.
    for k in range(1, len(points)-1, 2):
        if .200 < points[k,0] < .383 and points[k,1] < .80:
            direction = unit(points[k+1]-points[k-1])
            u = unit(np.cross(direction, Z))
            angle = np.arange(16) * np.pi/8
            ring = points[k]+.02555*(np.outer(np.cos(angle),u)
                                     + np.outer(np.sin(angle),np.cross(direction,u)))
            part("HoseSpiral", "HoseWrap").loft([ring-.00083*direction,
                                                ring+.00083*direction,
                                                points[k]+.952*(ring-points[k])], closed=True)
    hub = PEDAL + [-.1712, .883, -.1805]
    part("Retainer", "FireSheave").revolve(hub, -Y, [(-.008, .051), (.004, .051), (.006, .049),
                                      (.006, .033), (.009, .029), (.0091, .006)], 36)
    for radius in (.023, .032, .045):
        ring = [hub + radius * (np.cos(t) * X + np.sin(t) * Z) - (.009 if radius < .030 else .006) * Y
                for t in np.linspace(0, 2 * np.pi, 36, endpoint=False)]
        part("HardRubber").sweep(ring, .0012, Y, 6, closed=True)
    part("SatinNickel", "PulleyPin").bar(hub, hub - .016 * Y, .0045)
    part("BluedSteel").bar(hub - .011 * Y, hub - .047 * X - .011 * Y - .042 * Z, .012)
    scissor(part, hub)
    pulley_drive(part, hub)
    part("SatinNickel").bar(hub - .051 * Z, hub - .051 * Z + .134 * X, .002, 8)
    part("Alloy").bar(hub + .032 * X - .041 * Z, hub + .153 * X + .056 * Z, .001, 8)
    part("LinkGrey").bar(PEDAL + (-.2542, .872, -.2255), PEDAL + (-.213, .812, -.535), .0021, 10)


def pulley_drive(part, hub):
    """Short exposed chain run, bent cheek plate and cable guides visible in 0406."""
    pulley = part("BluedSteel", "SheaveCheek")
    pulley.box(hub - .021 * Y - .029 * X - .030 * Z,
               (.043, .004, .053), .007, 4, bevel=.001)
    part("Brushed", "HubWasher").bar(hub - .016*Y, hub - .023*Y, .0056, 14)
    part("SwitchChrome", "AxleNut").revolve(hub - .023*Y, -Y, [
        (0., .0044), (.0032, .0044), (.0038, .0036)], 6)
    for dx in (-.046, -.013):
        p = hub + dx * X - .023 * Y - .050 * Z
        part("Oxide").bar(p, p - .002 * Y, .0034, 8)
    start = hub - .078 * X - .006 * Y - .036 * Z
    strand = unit(-.27 * X + Z)
    cross = np.cross(Y, strand)
    chain = part("Oxide", "Chain")
    chain.bar(start, start + .147 * strand, .0035, 6)
    for j in range(15):
        pin = start + .009 * j * strand
        lap = (.0036 if j % 2 else .0045) * Y
        chain.box(pin + .0045 * strand - lap, (.007, .0013, .013),
                  .0025, 1, (cross, Y, strand))
        part("Brushed", "RollerPins").bar(pin - lap, pin - lap - .0014 * Y, .0016, 6)
    # The flexible controls disappear behind the overhang of the panel.
    for x in (-.399, -.390):
        start = PEDAL + (x, .896, -.151)
        path = smooth_curve([start, start + .038 * Z - .008 * Y,
                             start + .065 * Z + .043 * X - .012 * Y,
                             start + .10 * Z + .171 * X - .025 * Y], 12)
        part("BrownSteel", "CableRuns").sweep(path, .0034, Y, 7)
        part("Alloy").bar(path[2], path[3], .0045, 8)


def quilting(part):
    """Padded horizontal courses sweep from the toe board up the firewall."""
    loops = []
    # Follow the inner section at Y 980 mm. Width tapers sharply over
    # the last 40 mm of the rounded lower corner by the step.
    for u in np.linspace(-1., 1., 19):
        face, backing = [], []
        # Vary only the last courses under the ducts. The lower pad
        # follows the same quilt lines across the centre tunnel.
        top = np.interp(u, [-.23, .12], [-.181, -.096])
        for z in np.r_[np.linspace(-.567, -.251, 42), np.linspace(-.251, top, 13)[1:]]:
            radius = np.interp(z, [-.548, -.538, -.52, -.50, -.45, -.38, -.32],
                               [.337, .351, .374, .391, .421, .449, .466])
            x = u * radius
            fold = .005 * np.sin(34*x + 8*z) + .003 * np.sin(53*x - 24*z)
            rib = np.sin(np.pi * (z + .585 + fold) / .083)**2
            pad = rib**.45 * (.014 + .005 * np.cos(67 * x + z * 36))
            # Keep the full rudder sweep clear of the padded face.
            y = np.interp(z, [-.525, -.367, -.245, -.235],
                          [station(0)-.003, 1.065, 1.055, station(3.375)-.002])
            backing.append((x, y, z+FLOOR_FRAME[2]))
            face.append((x, y-.013-pad*np.interp(z, [-.358, -.31], [.44, 1.]), z+FLOOR_FRAME[2]))
        loops.append(backing + face[::-1])
    part("Quilt", "Firewall").brow(loops, hard_sides=True)
    # The visible quilt ends below the cable runs. Behind the pad the
    # plain fire bulkhead continues to the folded underside of the deck.
    cover = part("Charcoal", "FirewallTop")
    # End above the step to FS 0. Extending the upper sheet down
    # across the bend exposes a straight bar through the quilt in 0406.
    cover.box((0., station(3.375)-.007, .155), (.844, .010, .394))
    front, back = station(3.375)-.004, station(16.66)+.0366
    cover.box((0., .5*(front+back), .343), (.848, front-back, .013))
    for seat in (-.243, .243):
        heel_board(part, seat)


def heel_board(part, seat):
    """Ribbed heel apron, twin stem slots and the stitched leather gaiters."""
    plate = part("Scuffed", "ToeBoard")
    # Shorter ribbed landing on the pilot side. Its inboard end
    # stays registered to the slots on the two brake stems.
    rear = .822 if seat < 0 else .800
    plate.box((seat, (.890+rear)/2, FLOOR+.0155), (.270, .890-rear, .006), .006, 3, bevel=.001)
    for dy in np.linspace(rear+.007, .885, 15 if seat < 0 else 21):
        part("Tread", "ToeRibs").bar((seat-.13, dy, FLOOR+.018), (seat+.13, dy, FLOOR+.018), .0008, 6)
    for dx in (-.124, 0, .124):
        retaining_screw(part, np.array([seat+dx, rear+.004, FLOOR+.018]), Z, .0025, seated=True)
    for side, shaft in ((-1, .92818), (1, .96818)):
        x, cy, cz = tread_centre(int(seat > 0), side)
        _, base, pin = to_survey([0., shaft, FLOOR-.038])
        y = base + (cy+.01565-base)*(FLOOR+.018-pin)/(cz-.00387-pin)
        for lo, hi in ((.890, y-.030), (y+.030, 1.018)):
            plate.box((x, (lo+hi)/2, FLOOR+.0155), (.030, hi-lo, .006))
        rim = np.array([x, y, FLOOR+.018])
        boot = []
        for w, h, z in ((44, 78, -1), (44, 78, 1), (36, 67, 3), (31, 64, 8),
                        (27, 61, 8), (25, 58, 2), (25, 58, -1)):
            boot.append(rim+.001*np.column_stack((rounded(w, h, 9, 3), np.full(16,z))))
        part("Tread", "Boots").loft(boot, closed=True)
        part("Retainer", "BootSeams").sweep(boot[1], .00075, Z, 6, closed=True)
    for dx, width in ((-.117, .036), (0, .138), (.117, .036)):
        plate.box((seat+dx, .954, FLOOR+.0155), (width, .128, .006))


def thresholds(part, fixings, side, rim):
    """Fold the leaf rebate down to the carpet over the measured sill."""
    z = rim[:, 2].min()
    a, b = rim[:, 1].min(), rim[:, 1].max()
    mid = (a+b)/2
    part("DoorTrim", "Sills").box((side*.494, mid, z), (.037, b-a, .014), .003, 2)
    part("SillAlloy", "Threshold").box((side*.4924, mid, z+.006), (.0412, b-a, .0024))
    # A single drilled flange, beyond the bound edge of the carpet.
    for y in np.arange(-.1074, b-.009, .0364):
        bore = np.array([side*.4972, y, z+.007])
        fixings("Alloy", "Bevels").revolve(bore, Z,
            [(.00023,.00325),(.00062,.00265),(.00045,.00225)], 9, seated=True)
        fixings("AnodizedBlack", "Bores").bar(bore, bore+.00050*Z, .00232, 9)
    edge = np.array([(side*x,y,z+.005) for y,x in
                     ((a,.475),(-.115,.476),(-.025,.4737),(.097,.4726), (b,.471))])
    part("Binding", "Welt").sweep(edge, .0038, Z, 10)
    # The inboard flange has its own aluminium turn and a narrow
    # dark join 9 mm from the hole centres (0418). The welt follows
    # the carpet while this folded edge stays straight.
    part("DoorTrim", "WeltStitch").sweep(edge+.003*side*X+.0026*Z, .00085, Z, 6)
    fixings("LinkGrey", "ThresholdFold").box((side*.48255, mid, z+.00725), (.011, b-a, .00058))
    fixings("Retainer", "ThresholdJoin").box((side*.488, mid, z+.0073), (.0007, b-a, .00045))
    section(part("Carpet", "SillRiser"), [[(side*x,y,h) for x,h in (
        (.482,z-.005),(.477,z+.006),(.467,z-.001),(.438,installed_carpet(y)+.005),
        (.423,installed_carpet(y)-.002),(.44,installed_carpet(y)-.009))] for y in (a,b)])


def carpet_edges(part):
    """Bound hems at the map pocket and the exposed sides of the floor tracks."""
    rows = []
    for y, w, z in ((.332, .433, -.538), (.355, .431, -.527), (.456, .428, -.523),
                    (.585, .422, -.515), (.66, .418, -.498), (.72, .414, -.491)):
        rows.append([(-w, y, z), (-w+.007, y, z-.003), (-w+.014, y, -.575),
                     (-w+.009, y, -.58), (-w-.006, y, -.577), (-w-.007, y, z-.005)])
    edge = PEDAL + rows
    section(part("Carpet", "PortEdging"), edge)
    line = edge[:, 0] + .003 * X
    part("Binding", "PortCord").sweep(line, .003, X, 8)
    # Hold the carpet against the rail foot with a thin folded tuck.
    for side in (-1, 1):
        for offset in (.1195 if side < 0 else .126, .409):
            rise = (.001 if side < 0 else .0015) if offset < .2 else .0084
            centre = PEDAL + (side * offset, -.040, -.577 + rise)
            for sign in (-1, 1):
                p = centre + sign * (.016 if offset < .2 else .01765) * X
                part("Runner", "TrackLip").bar(p - .376*Y, p + .376*Y, .0011, 7)
                part("Carpet", "CarpetTuck").box(p + sign * .004 * X - .005 * Z,
                                                 (.009, .751, .009 + rise), .002, 2)
                # The rounded running surfaces overhang the inboard
                # flange. Their worn edges hide part of the drilled row.
                crown = centre + sign*(.008 if offset < .2 else .0056)*X + .0111*Z
                part("Runner", "TrackLip").bar(crown-.374*Y, crown+.374*Y, .00215, 12)


def yarn_ends(part):
    """Scatter short light slubs among the dark woven yarns between the tracks."""
    rng = np.random.default_rng(6418)
    count = 1650
    x = rng.uniform(-.402, .402, count)
    y = rng.uniform(-.505, .788 + TRACK_Y, count)
    direction = rng.uniform(0, np.pi * 2, count)
    strand = np.column_stack([np.cos(direction), np.sin(direction), np.zeros(count)])
    u = rng.uniform(.00019, .00058, (count, 1)) * strand
    v = rng.uniform(.00012, .00032, (count, 1)) * np.cross(Z, strand)
    centre = np.column_stack([x, y, np.full(count, FLOOR+.00035)])
    # A fleck of twisted yarn has a small crest, and a flat underside
    # sunk into the backing. Split at the creases for flat face normals.
    base = centre - .00039 * Z
    flecks = np.stack([base - u - v, base + u, base - u + v, centre], axis=1)
    # The loose loops belong to the upturned hem. Leave the floor
    # beside that pocket to the woven carpet finish.
    flecks = flecks[(x > -.355) | (y < .359)]
    facets = flecks[:, [(0, 2, 1), (0, 1, 3), (1, 2, 3), (2, 0, 3)]]
    part("Slub", "YarnEnds/Weave").add(facets, np.arange(facets.size//3).reshape(-1, 3))


def heel_pad(part, x, width, rear, front):
    """Carry the rounded edge and the transverse ribs over the toe-board rise."""
    def surface(y):
        return -.57675 + .007 * np.clip((y - .652) / .072, 0., 1.)

    # The carpet rises through the front of a flat pad. Use a row at
    # the bend and round the four corners in plan as well as in section.
    radius = .012
    loops = []
    for y in np.r_[rear + np.array([0., .001, .003, .006, .012]),
                   .648, .652, .656, front - np.array([.012, .006, .003, .001, 0.])]:
        inset = max(radius - min(y - rear, front - y), 0.)
        span = width - 2 * (radius - np.sqrt(max(radius**2 - inset**2, 0.)))
        u, v = rounded(span, .005, .0018, 3).T
        loops.append(np.column_stack((x + u, np.full_like(u, y), surface(y) - .0025 - v)))
    part("Scuffed", "HeelMats").loft(PEDAL + loops)
    # Worn rubber at the rear corners, inside the raised rim.
    for sign, dy, run in ((-1, .009, .028), (1, .011, .019), (-1, .021, .012)):
        p = PEDAL + (x + sign * (width/2 - .013), rear + dy, surface(rear + dy))
        part("Scuffed", "MatRibs").bar(p, p - sign * run * X + .0015 * Y,
                                      .00055, 5, tip=.00012)
    for y in np.linspace(rear + .015, front - .015, 10):
        part("Scuffed", "MatRibs").box(PEDAL + (x, y, surface(y)), (width - .031, .003, .0016),
                                        .0007, 2, bevel=.00055)
    rim = rounded(width - .009, front - rear - .009, .009, 6)
    path = []
    for (u, v), (u1, v1) in zip(rim, np.roll(rim, -1, axis=0)):
        y = v + (rear + front) * .5
        path.append((x + u, y, surface(y)))
        if abs(v1 - v) > .1:
            path.append((x + u1, .652, surface(.652)))
    part("Scuffed", "MatLip").sweep(PEDAL + path, .00155, Z, 8, closed=True)


def build(assembly, part, rims):
    """Lay the carpet to the factory sections, then install the rigid fittings."""
    for side in (-1, 1):
        thresholds(part, assembly.group("Cabin/Lining/SillFixings"), side, rims["flangeLeft" if side<0 else "flangeRight"])
        pocket(part, side)
    # Rise onto the metal toe boards ahead of the heel pads.
    runs = []
    # Fig 6-4 stars span the flat carpet between the rising turns. The
    # narrow section at the doorpost is aft of the moving seat trucks.
    for y, width, height, shoulder, turn in (
            (-1.218, .323, -.468, .413, .017),
            (station(90), 12.5 * INCH, -.478, .431, .021),
            (-.992, .421, -.529, .459, .021),
            (station(76), .451, -.5662, .474, .028),
            (station(73), 18 * INCH, -.570, .466, .027),
            (station(65.33), 14.75 * INCH, -.581, .462, .004),
            (-.335, .425, -.581, .460, .004),
            (.070, .427, -.581, .456, .004),
            (station(35), 17 * INCH, -.581, .453, .004),
            (.400 + TRACK_Y, .370, -.581, .462, .010),
            (station(16.66), .366, -.581, .451, .009),
            (.652 + TRACK_Y, .366, -.581, .449, .009),
            (.724 + TRACK_Y, .339, -.574, .444, .009),
            (.784 + TRACK_Y, .380, -.568, .441, .004),
            (.852 + TRACK_Y, .377, -.568, .431, .008),
            (.902 + TRACK_Y, .357, -.568, .417, .004),
            (.966 + TRACK_Y, .334, -.565, .407, .004),
            (station(0), .330, -.565, .344, .012)):
        height = carpet(y) + max(0., height+.581) if y>0. else carpet(y)
        edge = shoulder - width
        line = np.array([(-width - edge, y, height + turn), (-width, y, height),
                         (width, y, height), (width + edge, y, height + turn)])
        runs.append(np.vstack([line, line[::-1] - .004 * Z]))
    part("Carpet").brow(runs, hard_sides=True)
    carpet_edges(part)
    yarn_ends(part)
    # The passenger floor rises to the forward face of the baggage liner.
    # FS90 has a small riser at the mouth of the baggage compartment.
    part("Carpet").box((0, station(90)-.002, carpet(station(90))+.010), (.711, .017, .030), .005)
    structure(assembly)
    quilting(part)
    linkage(part)
    # Pilot corners in 0395 and 0406, passenger outline from 0395.
    heel_pad(part, -.2474, .2108, .575, .714)
    heel_pad(part, .2491, .211, .573, .720)
    extinguisher(assembly)


def structure(assembly):
    """Stationed structure behind the upholstery and quilt, in cabin metres."""
    part = assembly.group("Cabin/Structure")
    lower = station(0.)
    upper = station(3.375)
    # MM 6-15-00 specifies the two faces, the ramp height is approximate.
    plate = part("Charcoal", "FirewallStep")
    section = [(lower, FLOOR-.012), (lower, -.135), (upper, -.008), (upper, .383)]
    # Loft transverse sections, keeping the two bends continuous.
    plate.loft([[(-.33,y,z),(.33,y,z),(.33,y-.002,z),(-.33,y-.002,z)][::-1]
                for y,z in section])
    # The inspection covers in MM 6-20-02 belong below the carpet.
    # Use the numbered frames, with estimated spans, pitches and gauges.
    boards = part("Runner", "Floorboards")
    frames = part("Oxide", "FloorFrames")
    screws = part("Brushed", "Fasteners")
    stations = (8.125, 16.66, 27.03, 44., 56.70, 65.33, 80., 90.)
    sections = []
    # Keep each web at its published station. Its cap meets the underside
    # of the finished floor at that station, including the toe-board rise.
    for fs, half in zip(stations, (.306, .348, .383, .392, .383, .361, .365, .301),
                        strict=True):
        y = station(fs)
        top = installed_carpet(y) + (.008 if fs < 10 else -.005)
        sections.append((y, half, top))
        frames.box((0., y, top - .010), (2 * half, .016, .016))
        for x in np.linspace(-half + .03, half - .03, 9):
            screws.bar((x, y, top - .002), (x, y, top + .0006), .0032, 6)
    # MM 119, paired outboard and occasional centre access covers.
    # Fractional stations and diameters are inferred from the layout.
    covers = (((.5, .49),), ((.5, .34), (.5, .76)),
              ((.18, .61), (.37, 0.), (.54, .61), (.82, .61), (.82, 0.)),
              ((.48, .61), (.48, 0.)), ((.55, .28),), ((.75, .26),),
              ((.50, .67), (.78, 0.)))
    for j, (a, b) in enumerate(zip(sections, sections[1:])):
        for side in (-1, 1):
            boards.loft([[(side * u, y + dy, z + dz)
                          for u, dz in ((.001, -.002), (w, -.002), (w, 0.), (.001, 0.))][::side]
                         for (y, w, z), dy in ((a, -.00045), (b, .00045))])
        up = unit((b[2] - a[2]) * Y + (a[0] - b[0]) * Z)
        for t, offset in covers[j]:
            y, w, z = np.array(a) + t * (np.array(b) - a)
            for side in ((-1, 1) if offset else (0,)):
                center = np.array([side * w * offset, y, z])
                boards.bar(center, center + .00065 * up, .044, 8)
