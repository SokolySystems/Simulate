"""Glare shield, lamp channel and demister shelf. Section dimensions in millimetres."""

import numpy as np
from cabin_stations import DECK, to_survey
from trim_section import section
from surfaces import X, Y, Z, catmull_rom, retaining_screw, rounded, unit


def curve(knots, density=4):
    """Fair a measured contour in station space."""
    return catmull_rom(knots, samples_per_seg=density, alpha=.5)


# Aft tangent of the padding, from one sidewall to the other. The pilot
# brow projects farther aft over the display. At the two ends the local
# normal turns through ninety degrees, with no splice on the shoulder.
BROW = [
    (-502, 634, 263), (-495, 613, 308), (-486, 592, 360), (-459, 580, 395),
    (-412, 578, 417), (-345, 582, 432.3), (-264, 588, 438.5), (-135, 582, 440.4),
    # In 0416 the grazing silhouette turns forward just beyond the rack,
    # then maintains a nearly constant station up to the corner vane.
    (0, 578, 441.2), (125, 605.5, 442), (215, 605.6, 442.4),
    (335, 601.7, 437.6), (402, 602, 422.4),
    (450, 605, 402.6), (484, 613, 379.5), (498, 621, 353.6), (497, 634, 316.6),
    (493, 646, 280), (492, 649, 270),
]
# Curve of the deck seam. The first station is under the port return.
SCREWS = [
    (-474., 692., 404.8), (-381.8, 712.0, 420), (-251.65, 713.8, 434.3),
    (-90.0, 725, 430.7), (-18.3, 715.7, 437.8), (131.4, 715.5, 436.5),
    (206.1, 715.5, 436.0), (279.4, 720.4, 431.9), (385.60, 725.60, 413.16),
]


def profile(x, rows):
    """Cubic Hermite height with common slopes at the transverse sections."""
    u, h = np.transpose(rows)
    m = np.gradient(h, u)
    i = np.clip(np.searchsorted(u, x)-1, 0, len(u)-2)
    w = u[i+1]-u[i]
    t = np.clip((x-u[i])/w, 0., 1.)
    return (h[i]+t*t*(3-2*t)*(h[i+1]-h[i])
            + t*(1-t)*w*((1-t)*m[i]-t*m[i+1]))


def height(x, y):
    """Shelf height above waterline, with the shallow port demister depression."""
    rows = [(-515, 227), (-445, 411), (-330, 428), (0, 439), (448, 385), (515, 232)]
    section = sorted(rows + [(u, z) for u, _, z in SCREWS])
    # Forward of the instrument rack the demister plenum falls to
    # the lower retainer. These are slot lands in the pressing frame.
    recess = profile(x, [(-455, 48), (-360, 52), (-285, 50), (-204, 43),
                         (-95, 19), (0, 15), (135, 23), (212, 37), (288, 33), (395, 53), (460, 54)])
    t = np.clip((y-764)/102, 0., 1.)
    # The cable cover and the grille sit on a shallow land in front of
    # the washer row. Begin the demister recess well forward of the screws.
    land = profile(x, [(-180, 0), (-95, 0), (-33, 3), (72, 3), (151, 2), (260, 0)])
    return profile(x, section) + land*np.clip((y-723)/16, 0., 1.) - recess*t*t*(3-2*t)


def port_shoulder(rings):
    """Carry the pad and its underside to the port glass binding."""
    # At the left end each course carries on up to the glass binding.
    # Keep a short land below the shoulder, then open the radius as
    # the seam turns across the shelf. Positions in the deck frame.
    hem = [(-520, 637, 267), (-522, 632, 278), (-524, 627, 290),
           (-525, 623, 303), (-525, 621, 317), (-524, 627, 330),
           (-522, 634, 345), (-522, 644, 360), (-522, 654, 372),
           (-519, 661, 384), (-513, 666, 393), (-504, 676, 399),
           (-495, 681, 403)]
    end_shift = np.interp(np.arange(10), [0, 3, 7, 9], [1., .8, .26, 0.])
    rings[:10,:12,:] -= end_shift[:,None,None]*np.array([5.,6.,0.])
    for j, end in enumerate(hem):
        # Continue from opposite tangents on the nose. Use the same
        # stations on the underside so the return has uniform thickness.
        depth = np.interp(j, [0, 6, 12], [12, 18, 24])
        for start, stop, step in [(0, 17, 1), (11, 16, -1)]:
            arc = rings[j, start]
            target = np.array(end) + (.5 - .5*step)*depth*unit(rings[j,11] - rings[j,0])
            for k, u in enumerate((1., .90, .70, .46, .22)):
                rings[j, stop+step*k] = arc + (target-arc)*u
    # The seam goes over the turned shoulder, all the way down to the
    # binding. Carry the outer surface out to it without disturbing the
    # aft tangent above the instrument sheet. Stations run along BROW.
    shoulder = [(12, -495, 681, 403),
                (14, -477, 696, 405), (16, -458, 704, 408), (18, -437, 710, 412),
                (20, -416, 716, 414), (22, -390, 721, 418)]
    edge = np.column_stack([profile(np.arange(13, 23), [(r[0], r[j]) for r in shoulder])
                            for j in (1, 2, 3)])
    weight = np.array([.08, .32, .67, .93, 1., 1., .97, .69, .34, .09])
    rings[13:23, 12:] += weight[None, :, None]*(edge-rings[13:23, 17])[:, None, :]


def roll_ends(path, sections):
    """Taper the nose into the sill binding with a broad inboard return."""
    rings = np.array(sections)
    for row, (x, y, z) in zip(rings, path):
        if abs(x) < 460 or z > 340:
            continue
        side = np.sign(x)
        t = np.clip((340-z)/70, 0., 1.)
        t = t*t*(3.-2.*t)
        # A continuous leather wrap from the outside of the bulb back to
        # the panel flange. The last section rolls up at its exposed toe.
        phi = np.linspace(0., np.pi, 12)
        r = 8.8 if side > 0 else 6.
        u = np.r_[x + side*r*np.cos(phi),
                  side*np.array([483, 481, 479, 478, 478] if side > 0 else
                                [496, 495, 494, 493, 493]),
                  side*np.array([499, 500, 501, 501, 501] if side > 0 else
                                [503, 504, 505, 505, 505])]
        end = 676 if side > 0 else 659
        v = np.r_[y - 12*np.sin(phi), np.linspace(y+6, end, 5),
                  np.linspace(end, y+6, 5)]
        w = z + np.maximum(y-v, 0.)**2 / 36. + .10*(end-v)
        # Tuck the hidden edge of the last rib under the gusset. Without
        # this land a projecting fold covers the panel flange in 0397.
        if side > 0:
            row[:, 1] = np.minimum(row[:, 1], 682. + .30 * (z-300.))
        row += t*(np.column_stack((u,v,w))-row)
    # Only the crown is proud in the frontal views. Fair it into the
    # forward seam without moving the underside tangent seen in 0416.
    for row, (x, _, _) in zip(rings, path):
        dz = profile(x, [(-485, 0), (-412, -6.5), (-344, -4.8), (-264, -4.0),
                         (-135, -4.1), (0, -3.8), (48, -2.3), (78, 0.),
                         (135, 2.25), (215, 4.6), (285, 3.), (355, .25), (409, 0.)])
        row[-1, 2] -= np.interp(x, [-455, -382, -295, -85, 62, 201, 355],
                                    [0., 4., 2.8, 1.1, 3.4, 4.3, 0.])
        row[:6, 2] += dz * np.array([1., 1., .91, .68, .35, .09])
        row[-5:, 2] += dz * np.array([0., .45, .86, 1., 1.] if dz < 0 else [0., .08, .35, .77, .98])
    # Turn the skirt forward behind the fascia above the copilot service
    # placard. A straight end here cuts across the edge on oblique views.
    x, y, z = rings.transpose(2, 0, 1)
    width = np.interp(x, [419, 448, 461, 480, 491], [0, 10, 23, 12, 0])
    y += width * np.clip((y-637)/26, 0., 1.) * np.clip((385-z)/47, 0., 1.)
    # Recess the underside of the cheek behind the rolled sheet, leaving
    # the outboard cup and the edge of the service label exposed.
    relief = np.interp(z, [258, 280, 310, 325, 357], [0, 7, 17, 15, 0])
    x += relief * np.clip((y-640)/18, 0, 1) * np.clip((490-x)/22, 0, 1) * np.clip((x-418)/28, 0, 1)
    port_shoulder(rings)
    # Leave clearance over the lamp channel at the forward end of
    # the crown. This is the closest section in the compass view.
    z[:, 17:] -= 9.2*np.exp(-((x[:, 17:]-15)/112)**4-((y[:, 17:]-618)/54)**4)
    return rings


def padding(part):
    """Loft the circular nose, broad top and blind underside as one padded strip."""
    path = curve(BROW, 5)
    normal = unit(np.cross(np.gradient(path, axis=0), Y))
    rings = []
    for p, n in zip(path, normal):
        x, y, z = p
        # Last section seats against the instrument frame. The upstanding
        # cheek continues down into the ledge beside the air valve.
        front = np.interp(x, [-505, -478, -400, 0, 400, 463, 486, 504],
                          [654, 674, 721, 721, 729, 700, 674, 667])
        depth = front-y
        # The outer skin of the roll must meet the deck at the
        # outer tangent, especially where the sections lean inboard.
        seat = (height(x+13*n[0], front) - z - 13*n[2])*min(1., 2*n[2])
        if x < -410:
            # The pilot end of the roll stays tangent to the lamp rail
            # until the front return. Turn down only at the deck joint.
            seat *= np.clip((x+506)/64, 0., 1.)
        if x > 475:
            # At the last rib the deck ends. Turn the padding down the
            # remaining distance to the sill with a monotone vertical section.
            end = profile(z, [(265, 265), (321, 301), (340, 311), (361, 316),
                              (390, 329), (410, 364)])
            seat = end - z - 13*n[2]
        nose = [p + 13*(np.sin(a)*n - np.cos(a)*Y) for a in np.linspace(1.571, -1.571, 12)]

        def surface(t, outer):
            r = t + (t*t - t) * np.clip((-410 - x) / 45, 0, 1)
            lift = seat*r*r*(3-2*r) + 6*t*(1-t)
            # A deeper skirt drops to the lamp channel on the straight.
            skirt = 10*np.clip(1-abs(x)/440, 0, 1) if not outer else 0.
            # Relieve the underside where the lamp rail crosses the display.
            skirt *= np.interp(x, [-265, -175, -55, 5, 90], [1., .23, .10, .37, 1.])
            # The inside of the end pad narrows over the lower screw.
            relief = 6 * t*t * np.clip((x-437)/42, 0, 1)
            relief += 8 * np.clip((x-442)/40, 0, 1) * np.sin(np.pi*t)
            # Port end feathers into the sheet below the last tab.
            relief += 11 * np.clip((-x-466)/24, 0, 1) * np.clip((360-z)/56, 0, 1) * t
            # The underside clears the outer lamp carrier and turns
            # down behind the sheet. The top deck follows its own seam.
            relief += np.interp(x, [188, 277, 358, 391, 425], [0, 4, 7, 6, 0]) * np.sin(np.pi*t)
            offset = 13 if outer else -13 + relief
            return p + depth*t*Y + offset*n + (lift-skirt*np.sin(np.pi*t))*Z
        span = (.22, .46, .70, .90, 1.)
        rings.append(nose + [surface(t, False) for t in span]
                     + [surface(t, True) for t in reversed(span)])
    section(part("Vinyl", "Shroud"), .001*roll_ends(path, rings), curved_end=True)

    # Tuck the matte return into the nose. Keep the upper tangent in 0416.
    lip = []
    for x, y, z in path:
        if x < -12 or x > 448:
            continue
        reach = np.interp(x, [-12, 60, 125, 196, 260, 325, 391, 448],
                          [0., .33, .65, 1., 1., 1.04, .62, 0.])
        # Draw the underturn aft, rising clear of the second right
        # fastener in the oblique pilot view while keeping the top tangent.
        draw = np.interp(x, [0, 95, 155, 210, 265, 362], [0, 1.7, 3.7, 3.5, 2.6, 0])
        lip.append([(x, y+v-(4.8*reach+draw)*r, z+h-(6.55*reach-.54*draw)*r)
                    for v,h,r in [(-5,-2,0), (-7,-4,.36), (-8,-7,.82),
                                  (-9,-9,1), (-7,-10,1), (0,-10,.94),
                                  (4,-9,.73), (6,-6,.25), (0,-3,0)]])
    section(part("BrowFelt", "BrowReturn"), .001*np.array(lip))

    # Close the back of the light recess against the sheet. Its inner land
    # is hidden immediately behind the panel, including at the two ends.
    land = curve([(-478, 696, 276), (-469, 697, 310), (-439, 698, 354),
                  (-366, 688, 391), (-220, 676, 416), (0, 676, 422),
                  (260, 679, 420), (380, 698, 402), (441, 698, 377),
                  (465, 710, 338), (470, 707, 300), (476, 705, 285)], 3)
    out = unit(np.cross(np.gradient(land, axis=0), Y))
    recess = [[p + dy*Y + h*n for dy, h in
               ((-1, -6), (18, -8), (18, 14), (-1, 14))] for p, n in zip(land, out)]
    part("Crackle", "Closeout").loft(.001*np.array(recess))

    # The return runs continuously from the padded cheek against the
    # instrument frame to the sill. The sloping edge clears the valve.
    for side in (-1, 1):
        cheek = []
        # The pilot brow projects farther aft, so the inner and outer
        # lands of the gusset narrow sooner. Keep the whole upper cap
        # inside the rolled section at both ends of its fore-aft span.
        # z, inner land, aft and forward stations, outer land at each.
        lower = [(268, 493, 638, 658, 503, 500), (279, 491, 634, 659, 503, 500),
                 (303, 486, 628, 662, 502, 497)]
        port = [(328, 487, 615, 659, 505, 498), (352, 471, 609, 661, 494, 489),
                (376, 448, 608, 656, 474, 461), (395, 415, 619, 655, 445, 430),
                (406, 379, 652, 686, 412, 393)]
        starboard = [(328, 490, 647, 692, 507, 499), (352, 476, 642, 700, 496, 486),
                     (376, 428, 643, 691, 476, 456), (395, 414, 648, 689, 453, 440),
                     (406, 399, 652, 686, 435, 429)]
        if side > 0:
            # Wrap behind the pad at the valve, leaving the sightline
            # to the lower end screw on the instrument sheet clear.
            lower = [(269, 482, 651, 705, 498, 496), (273, 482, 649, 706, 500, 497),
                     (281, 487, 649, 693, 501, 498), (303, 491, 647, 688, 507, 499)]
        for z, x, aft, front, outer, land_x in lower + (port if side < 0 else starboard):
            cross = [(x-4, front), (x-3, front-9), (x+5, aft+9),
                     (x+11, aft+3), (outer-4, aft), (outer, aft+3),
                     (outer-3, aft+13), (land_x, front), (x+6, front+3)]
            cheek.append([(side*u,y,z) for u,y in cross][::side])
        section(part("Vinyl", "Cheek"), .001*np.array(cheek))


def lamps(part):
    """Pale channel, port tabs and fluted starboard end in 0393/0397."""
    rail = curve([(-436, 636, 379), (-407, 634, 399), (-354, 634, 411),
                  (-220, 634, 419), (0, 634, 420), (220, 634, 419),
                  (330, 636, 420.6), (393, 638, 411.6), (436, 642, 394.4)], 5)
    rail[:, 2] += np.interp(rail[:, 0], [-436, 50, 140, 300, 436], [0, 0, 2.3, 3.2, .7])
    # Heads on the exposed aft face. 0393, 0397 and 0420 constrain
    # pitch, 0411–0413 the short return over the mode controller.
    heads = [(-409, 626, 398), (-327.5, 620.2, 411.7), (-220.3, 616., 417.65),
             (-116., 612.6, 417.4), (-2.8, 622.9, 416.5), (103.7, 623.8, 418.65),
             (210.7, 622.1, 421.), (320, 626, 419.), (399, 630, 408)]
    carrier = rail.copy()
    carrier[:, 1] = 9. + profile(rail[:, 0], [(x, y) for x, y, z in heads])
    carrier[:, 2] += np.interp(rail[:, 0], [-436,-336,-240,0,100,220,330,436],
                               [0,-1,-1,-1.4,.45,.50,-.25,0])
    carrier[:, 2] += np.interp(rail[:, 0], [0, 100, 160, 215, 280, 355], [0, -.45, 0, 1.4, 1, 0])
    rail[:, 1] = carrier[:, 1] + 2.
    # The upper flash line crosses the right fixing at a shallower
    # angle than the bead. Raise the upper lip without lifting the bead.
    upper = np.interp(carrier[:,0], [0, 80, 135, 170, 205, 280, 340], [0, 1.4, 2.15, 1.45, 0., .15, 0.])
    channel = part("Carrier")
    section(channel, [.001*(p + np.outer(u, Y) + np.outer(v+1.5+.5*h, Z))
                      for p, h in zip(carrier, upper)
                      for u, v in [rounded(17., 16.5+h, 3., 3).T]])
    bead = rail-5*Z-4*Y
    bead[:, 2] -= np.interp(rail[:, 0], [-270, -90, 95, 155, 234, 366], [0, -.6, .6, .8, 1., 0])
    part("LampStrip").sweep(.001*bead, .003, Y, 10)
    # The lower rail and the lip retain the wide return of the lens.
    spans = []
    for x, y, z in rail:
        drop = np.interp(x, [-436, -350, 0, 100, 139, 215, 324, 386, 436],
                         [7, 10, 11.5, 11.65, 11.85, 12, 15.5, 19, 14])
        # Round the last few millimetres into the upper vane.
        turn = np.clip((x-378)/58, 0., 1.)**2
        trim = np.interp(x, [0, 150, 288, 352, 388, 410], [0, 1.95, 2.3, 1.8, 0., 0.])
        spans.append([(x-8*turn, y+v+turn*(15-.52*v), z-h+turn*(h*.37+6)) for v, h in
                      ((-6, 5), (-3, 7), (8, drop-2.), (28, drop-2.8),
                       (44, drop+.45-trim), (44, drop-3.35-trim), (9, drop-4), (-5, 4))])
    lens = part("Diffuser")
    section(lens, .001*np.array(spans))
    # Frosted underside diffuses the return from the lamp. Keep the
    # narrow side normals out of the long edge at the rolled lip.
    normals = lens.normals[0]
    normals[normals[:, 2] < -.22] = unit(-Z - .34*Y)
    # A thin pressed retaining bead follows the underside of the lens.
    # Keep the very end under the vane, clear of the last cup.
    # Follow both intermediate courses at the lens inflection. A
    # straight chord here leaves daylight between bead and return.
    lip = .001*np.array([row[4] for j,row in enumerate(spans)
                         if j % 2 == 0 or 35 < row[4][0] < 235])
    part("Carrier", "LensRetainer").sweep(lip, .00138, Y, 8)
    # Sheet-metal return under the lens. Both instrument layouts end
    # against the same narrow flange at the outer bend.
    flange = []
    for x, y, z in np.array(spans)[25:, 4]:
        edge = np.interp(x, [215, 273, 324, 370, 397, 420, 436], [-.77, .1, 1., 3.2, 3., 1.4, .6])
        flange.append([(x, y+v, z-h) for v, h in
                       ((-2, -.4), (15, edge+1.), (15, edge-2), (-2, -2))])
    section(part("Panel", "LampFlange"), .001*np.array(flange))
    for p in heads:
        retaining_screw(part, .001*np.array(p) + .00195*Y, -Y, .0021)
    # Exposed underside fixings are on the return, behind the main row.
    # The right-hand one is common to 0397, 0411, 0412 and 0413.
    for x, y, z in ((-299., 671., 402.8), (59., 674., 405.9), (284.2, 677.7, 407.9)):
        p = .001*np.array([x, y, z])
        part("SocketSteel", "DiffuserStuds").revolve(p, -Z, [
            (-.0017,.00175), (-.0006,.00218), (.0001,.0019), (.00055,.001)], 9, seated=True)
    nozzle(part)
    port_lamp(part)


def port_lamp(part):
    """Thin curved return and four exposed tabs on the pilot side in 0393."""
    rail = curve([(-489, 601, 325), (-480, 604, 347), (-464, 605, 366),
                  (-449, 606, 379), (-433, 626, 383)], 4)
    part("Carrier").sweep(.001*rail, 1., Y, section=rounded(.011,.004,.0018,3))
    for x, z, angle, length in ((-471,353,46,12), (-459,365,41,18),
                               (-444,378,34,17), (-419,386,26,24)):
        theta = np.radians(angle)
        tangent = X*np.cos(theta) + Z*np.sin(theta)
        normal = np.cross(tangent, Y)
        p = .001*np.array([x,611 if x < -430 else 635,z])
        part("Carrier").box(p, (.001*length,.020,.008), .003, 3,
                            (tangent,Y,normal), .001)
        retaining_screw(part, p-.010*Y, -Y, .0018)


def nozzle(part):
    """Oval discharge face turned in toward the seat, three parallel vanes."""
    # Sections across the diagonal face. Close the lower end around the
    # screw, leaving the padded return entirely behind the flange.
    rows = [(338, 456, 633, 461, 630), (339, 451, 636, 465, 627),
            (342, 443, 642, 469, 624), (349, 433, 649, 471, 621),
            (358, 425, 654, 469, 618), (370, 417, 659, 463, 615),
            (382, 411, 663, 454, 613), (393, 404, 664, 441, 613),
            (401, 394, 666, 426, 614), (407, 386, 663, 411, 618),
            (410, 380, 659, 401, 622)]

    rows = curve(rows, 2)

    def frame(z):
        u, v, a, b = [np.interp(z, np.transpose(rows)[0], c) for c in np.transpose(rows)[1:]]
        axis = unit((a-u)*X + (b-v)*Y)
        mid = np.array([(a+u)/2, (v+b)/2, z])
        return mid, axis, np.cross(axis, Z), np.hypot(a-u, b-v)

    def point(p):
        p = np.array(p)
        p[...,2] += 2.1*np.clip((357-p[...,2])/16,0.,1.)
        return .001*(p + [-.7, 8.7, -4.8])

    for material, levels, rise, depth in (
            ("Carrier", [r[0] for r in rows], 0., 5.),
            ("Nylon", np.linspace(353, 398, 19), 4., 3.)):
        loops = []
        for z in levels:
            mid, axis, normal, width = frame(z)
            if rise:
                width = 32 * np.sqrt(1. - ((z-375.5)/22.8)**2)
                mid -= 1.4*axis
            else:
                trim = np.interp(z, [338,345,358,368,391,405], [3.,7.,1.,1.,3.,0.])
                width -= trim
                mid -= .5*trim*axis
            u, v = rounded(width, depth, 1.3, 2).T
            ring = mid + np.outer(u, axis) + np.outer(rise-v, normal)
            loops.append(point(ring))
        part(material).loft(loops)
    for z in (374, 384, 394):
        mid, axis, normal, width = frame(z)
        path = [point(mid + u*axis + (8-.0013*u*u-v)*normal + (1.8+.036*u)*Z)
                for u,v in ((-33,1),(-31,0),(-15,0),(0,0),(12,0),(19,.1),(22,1),(23,2.4))]
        part("Nylon").sweep(path, [.5, 1, 1, 1, 1, 1, .87, .5], Z,
                             section=rounded(.0075, .008, .003, 3))
    for z, u in ((342, 1), (387, 24), (399, 23)):
        mid, axis, normal, width = frame(z)
        retaining_screw(part, point(mid + u*axis + 2.5*normal), normal, .0018)


# Inner edge of the windscreen retainer, in body mm. 0414 and
# 0416 fix the two cheeks, 0417 the tangent at the port demister.
RETAINER = [
    (-497, 714, 465), (-470, 753, 475), (-440, 782, 478), (-405, 814, 480),
    (-365, 859, 466), (-320, 893, 454), (-270, 897, 458), (-213, 901, 463),
    (-190, 903, 465), (-150, 904, 469),
    (-100, 878, 482), (0, 900, 462), (100, 890, 470), (190, 869, 472),
    (270, 848, 482), (320, 832, 484), (365, 815, 483), (405, 787, 462),
    (440, 751, 431), (470, 712, 400), (497, 665, 340)]


def retainer(x):
    """Return the inside tangent of the rolled land at a transverse station."""
    return np.array([x, profile(x, [(a,y) for a,y,z in RETAINER]),
                     profile(x, [(a,z) for a,y,z in RETAINER])])


def turn(part):
    """Roll the binding into the sill without a second shelf over the padding."""
    rest = []
    for t in np.linspace(-492, 490, 65):
        recess = sum(h*np.exp(-((t-a)/w)**4) for a,w,h in
                     [(-123,50,.65), (109,67,1.7), (251,50,1.3), (324,56,2.35)])
        rest.append(retainer(t) + (.6-recess)*Z)
    part("Brushed", "FootStrip").sweep(.001*np.array(rest)-DECK, .00125, Z, 8)


def deck_back(x):
    """Aft limit of the demister pressing at this rib."""
    return np.interp(x, [-504,-469,-400,0,400,465,504], [644,655,692,690,692,660,644])


def deck_top(lip, y, rear):
    """Common landing surface of the port return and main pressing."""
    x = lip[0]
    t = (y-rear)/(lip[1]-rear)
    z = height(x,y-DECK[1]*1000) + DECK[2]*1000
    start = np.interp(abs(x),[0,180,300,360,450],[.55,.89,.88,.52,.17])
    u = np.clip((t-start)/(1-start),0.,1.)
    original = z+(lip[2]-z)*u*u*(3-2*u)
    # Fall away from the screw rail into the pressing. Flatten the last
    # 30 mm for the port slot, then roll over to the measured glass foot.
    weight = np.interp(x, [-420, -320, -145, -67], [0., 1., 1., 0.])
    fall = np.clip((y-705)/(lip[1]-723.), 0., 1.)
    aft = height(x, 721.) + 1000*DECK[2]
    pressing = aft + (lip[2]-aft)*fall*(1.32-.32*fall)
    # The rear flange is below the leather seam. Tuck it under the
    # cover before meeting the felt, especially on the angled port ribs.
    tuck = np.interp(x, [-500,-471,-437,-401,-370], [22.,14.,9.,5.,0.])
    return original + weight*(pressing-original) - tuck*(1.-t*t)


def shelf(part, edge, up, normal):
    """Span the demister shelf and turn under the felt at the live glass foot."""
    glass = 1000*to_survey(edge - .009*normal - .002*up)
    ribs = []
    # Fan outer ribs from the measured rolled lip to the live sill.
    # On a wide screen these stations run almost parallel to the
    # centreline. Projecting by X folds the outer ribs onto each other.
    course = curve(glass[14:-14], 2)
    arc = np.r_[0., np.cumsum(np.linalg.norm(np.diff(course, axis=0), axis=1))]
    mid = np.argmin(abs(course[:, 0]))
    x_land = course[:, 0].copy()
    for end, sign in ((0, -1), (-1, 1)):
        side = slice(None, mid) if end == 0 else slice(mid, None)
        reach = sign * RETAINER[end][0]
        span = sign * course[end, 0]
        excess = max(0., span - reach)
        t = np.abs((arc[side]-arc[mid])/(arc[end]-arc[mid]))
        if excess > 1.:
            x_land[side] += (sign*reach*t-x_land[side])*t**2
    for tip, x in zip(course, x_land):
        lip = retainer(x)
        rear = deck_back(x)
        top = [[x, y, deck_top(lip,y,rear)] for y in np.linspace(rear,lip[1],12)]
        # Roll the shoulder over the end of the instrument closeout.
        extra = tip[0] - x
        reach = abs(RETAINER[0 if x < 0 else -1][0])
        wrap = np.clip((abs(x)/reach-.785)/.205, 0., 1.)**2
        offset = wrap * extra
        for j, t in enumerate(np.linspace(0., 1., len(top))):
            sag = wrap*(.45*(1.-t)**2 + .245*np.sin(np.pi*t))
            top[j] = top[j] + .39*offset*X + np.sign(x)*offset*(
                .46*(t-1.)*Y + (.13-sag)*Z)
        lip = top[-1]
        top.extend([lip+(tip-lip)*t for t in (.14,.45,.80,1.)])
        ribs.append(np.vstack((np.array(top)[::-1],np.array(top)-8*Z)))
    part("Shroud").brow(.001*np.array(ribs),hard_sides=True)


def ledge(part, side, edge):
    """Soft grey sill along the glass. Return under the post and up to the pad."""
    rail = edge[-15:][::-1] if side > 0 else edge[:15]
    path = [(296, 501.65, 301, 531, 303), (320, 501, 306, 534, 306),
            (360, 502, 315, 538, 312)]
    for x, y, z in 1000*rail:
        # Narrow moulding at the foot of the glass. The raised
        # coaming takes over at the end of the run.
        inside = np.interp(y, [408, 522, 605, 642, 690], [504, 501, 496, 492, 485])
        # The moulding offsets were measured above the survey sill
        # (rev 8). The airframe rim at these stations is 15 mm lower.
        # Restore the trim height independently of the outer rebate.
        top = z + np.interp(y, [408, 525, 605, 665, 690], [40, 47, 51, 46, 29])
        # Turn from the photographed inner bead to the stationary rebate.
        edge_height = 1000*to_survey([0., y*.001, z*.001])[2]
        # Terminate just under the seal. The wider rim otherwise
        # passes through the deck on the last few sill stations.
        inset = np.clip((y-rail[-1,1]*1000+48)/48, 0., 1.)
        fall = min(22., max(0., abs(x)-inside-29)*.8) * inset
        path.append((y, inside, top-fall*.68, abs(x)-10, max(top-3, edge_height+19)-fall))
    # The inside moulding curves up before reaching the post. Start
    # the arc 9 mm forward of the corner station with a short overlap
    # under the post. Roll the binding onto the inboard face.
    y0, z0 = path[5][0] + 9, path[5][2] + 2
    radius = y0 - path[3][0] + 9
    for j in (3, 4, 5):
        y, x, _, out, high = path[j]
        z = z0 + radius - np.sqrt(radius**2 - (y0-y)**2)
        # The inner corner tucks under the face of the right post.
        if side > 0 and j == 3:
            x += 6
        path[j] = y, x, z, out, max(z-3, high)
    y, x, z, out, high = path[-1]
    # Continue around the rebate under the deck instead of doubling
    # back to a fixed outboard station behind the corner.
    spread = np.clip((out-x-12)/22, 0., 1.)
    path.extend([(y+12, x-4, z-14+5*spread, out-3, high-12+3*spread),
                 (y+24, x-9, z-14+spread, out-10, high-9-4*spread)])
    rings = []
    edging = []
    for y, x, z, out, high in path:
        run = np.clip(min((y-360)/50, (690-y)/48), 0., 1.)
        fall = high-z - 10*run
        depth = max(27+8*run, z-286) if y < 470 else 27+8*run
        # The narrow ivory binding is visible just inside the dark
        # seal. It rolls inwards with the top of the kick panel.
        width = np.clip((y-424)/102, 0., 1.)
        a = x + 2 - 4*width
        b = -2 - 7*width
        if 390 < y < 650:
            edging.append([(side*(a+u), y, z+b+v) for u,v in
                           ((1,-1), (-1,.5), (1.4,2))])
        lip = [(x+7, -depth), (a, b), (a+2, b*.45), (x+5, -.6), (x+8, 0),
               (out-3, fall-1), (out, fall), (out+2, -depth)]
        rings.append([(side*u, y, z+h) for u, h in lip][::side])
    section(part("DoorTrim", "ForwardLedge"), .001*np.array(rings))
    bead = .001*np.array([(side*(x+9), y, z+.5) for y,x,z,_,_ in path])
    part("GlazingRubber", "SillBead").sweep(bead, .0017, Z, 8)
    section(part("RailPaint", "SillBinding"), .001*np.array(edging))
