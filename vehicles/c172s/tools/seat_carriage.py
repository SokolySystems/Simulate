"""Front seat running gear, in the floor survey frame (0418–0419)."""

import numpy as np
import seat_trim
from cabin_stations import FLOOR_FRAME, survey_y
from surfaces import X, Y, Z, rounded, smooth_curve, unit


def track(part, p, side):
    """A rolled tee with a broad polished crown above the mounting flange."""
    # Roll the outside tee over a narrower mounting flange. At
    # the bottle the opposite edge is wide enough for the recesses.
    extra = -.009 if abs(p[0]) > .2 else .004 if side > 0 else 0.
    part("Runner", "Rails").box(p-.5*extra*side*X, (.035+extra, .754, .010),
                                .002, 3, bevel=.001)
    part("Alloy").box(p + .006*Z, (.007, .747, .009), .001)
    part("Runner", "RailHead").box(p + .010*Z, (.0172 if abs(p[0]) < .2 else .014, .750, .006), .002, 3, bevel=.0013)
    groove = p + .0051*Z + side*.010*X
    part("Scuffed", "TrackGroove").box(groove, (.004, .748, .00045), .0002)
    if abs(p[0]) < .2:
        # Full pitch of scalloped recesses on the passenger flange
        # (0418). The crown covers the outer edge of each depression.
        stations = np.arange(-13, 14)*.0254+.011 if side > 0 else np.linspace(-.345, .345, 27)
        for j, y in enumerate(stations):
            c = p + y*Y + .005*Z - side*.011*X
            c[1] = survey_y(c[1] + FLOOR_FRAME[1], c[2] + FLOOR_FRAME[2]) - FLOOR_FRAME[1]
            if p[0] < 0:
                # The wider rolled edge covers the flush pins in 0418/19.
                if j % 2 == 0:
                    seat = c + side*.0025*X
                    part("Scuffed", "TrackHoles").bar(seat, seat+.00025*Z, .0015, 8)
            else:
                seat = c-.004*X+.0011*Y
                # Flush heads alternate with open holes. The rolled
                # web hides the back arc from this low angle.
                recess = part("BluedSteel", "RailPins") if j % 2 else part("Scuffed", "TrackHoles")
                recess.revolve(seat, Z, [(-.00025, .006), (.00034, .006)], 8, seated=True)


def truck(part, c, side, inner):
    """Slender pressing with a short toe and the pivot in the inner cheek."""
    c = c - (.011 if inner else .003)*Y
    if inner and side > 0:
        c += .006*Y - .006*X - .002*Z
    # The channel flares into a short, folded toe. The two inner
    # runners have different clearances beside the bottle bracket.
    shoe = part("Scuffed", "Shoes")
    reach = .024 if inner and side > 0 else .028
    foot = c + (.002 if inner else .003)*Y
    sections = []
    for y, w, h in ((-.025,.017,.011), (-.023,.024,.015), (-.019,.028,.017),
                    (.010,.029,.018), (reach-.006,.032,.022),
                    (reach-.002,.029,.020), (reach,.022,.014)):
        # The pressed lip is broader on the side away from the latch.
        # The pin and the slot underneath stay centred on the runner.
        flare = np.clip((y+.022)/.032, 0., 1.)
        extra = flare * (.011 if inner and side > 0 else .022 if not inner else 0.)
        if inner and side < 0:
            extra = .0152*flare
        if not inner and side < 0:
            extra *= .794
        u, v = rounded(w+extra, h, .002, 1).T
        sections.append(foot + y*Y + np.outer(u+side*extra*.5, X) - np.outer(v, Z))
    if side < 0 and inner:
        for row in sections:
            row[:, 1] += .386*np.minimum(0., row[:, 0]-foot[0])
    shoe.loft(sections)
    top = c + .156*Z - .055*Y + side*(.029 if inner else .024)*X
    if inner and side > 0:
        top += .016*X
    base = c if inner else c+.011*side*X
    part("FramePaint", "Legs").sweep([base, top], 1., X, section=rounded(.023, .032, .002, 2))
    for sign in (-1, 1):
        cheek = c + .012*sign*X
        path = [(-21,-7),(18,-7),(20,3),(11,17),(-10,23),(-21,10)]
        if inner:
            # The folded vertical end covers the full front of the slide.
            path = [(-21,-7),(22,-7),(23,13),(15,23),(-10,23),(-21,10)]
        part("FramePaint", "FootEars").loft([
            [cheek + .001*(x*X+y*Y+z*Z) for y,z in path] for x in (-1.5,1.5)])
        pin = cheek + sign*.001*X - (.012 if inner else .001)*Y + .005*Z
        part("Brushed", "FootBolts").revolve(pin, sign*X, [(0,.0045),(.004,.0045)], 7, seated=True)
    edge = base + .010*side*X + .014*Y
    part("Alloy", "LegWear").bar(edge, edge+.25*(top-base), .00055, 5)


def crank(part, rod, angle):
    """Pilot height adjuster. Turn the dogleg around the shaft, preserving its throw."""
    pivot = rod + .104*X - .0105*Y + .038*Z
    forward = np.cos(angle)*Y + np.sin(angle)*Z
    up = np.cross(X, forward)
    # In 0418 the first straight moves inboard, then the grip returns
    # towards the seat centre. Hold short tangents either side of the bend.
    points = [(0, 0), (62, -8), (80, -11), (87, -11), (96, -6),
              (146, 32), (157, 36), (165, 37)]
    arm = smooth_curve([pivot+.001*(u*forward-v*X) for u,v in points], 24)
    part("FramePaint", "Crank").sweep(arm, 1., up, section=rounded(.014, .0165, .003, 2))
    part("BluedSteel").bar(pivot-.014*X, pivot+.037*X, .010)
    part("Brushed").bar(pivot-.015*X, pivot-.013*X, .007, 12)
    part("Alloy", "CrankWear").bar(arm[13]+.007*up, arm[21]+.007*up, .00045, 6)
    # The grip turns freely on its fore-and-aft stub at the second bend.
    tip = arm[-1]
    part("Retainer", "Grip").revolve(tip, forward, [
        (-.001, .008), (.002, .010), (.017, .010), (.020, .0096)], 16)
    part("Alloy", "GripCap").revolve(tip, forward, [
        (.019, .0101), (.021, .0101), (.022, .009), (.021, .008)], 16)


def release(part, rod):
    """Spool and steel retaining band above the transverse latch rod."""
    part("Alloy").bar(rod-.145*X, rod+.145*X, .004)
    for sign in (-1, 1):
        part("Retainer").bar(rod+sign*.128*X, rod+sign*.061*X, .005)
    handle = rod + np.sign(rod[0])*.026*X - .008*Y + .045*Z
    axis = unit(X + .03*Y + .08*Z)
    part("FramePaint", "Spool").revolve(handle, axis, [
        (-.043,.015), (-.042,.016), (-.041,.0163), (-.039,.016),
        (-.038,.0148), (-.028,.0103), (-.020,.009), (.020,.009),
        (.028,.0103), (.038,.0148), (.039,.016), (.041,.0163),
        (.042,.016), (.043,.015)], 16)
    part("Brushed", "ReelBand").bar(handle-.005*axis, handle+.005*axis, .0107, 16)
    part("SocketSteel", "ReelBand").box(handle+.003*X-.003*Y+.046*Z, (.0095,.002,.096), .001, 2,
                                     (X, unit(Y+.31*Z), unit(Z-.31*Y)))
    pivot = rod + np.sign(rod[0])*.094*X - .024*Y + .077*Z
    part("Brushed").bar(handle + np.sign(rod[0])*.033*X, pivot, .002, 8)
    # The retaining strap turns back under the rod behind the grip.
    foot = rod - .065*X
    part("BluedSteel").sweep([rod+.064*X, foot-.005*Z, foot+.004*Z,
                              handle-.006*Z], .0028, Y, 8)
    part("BluedSteel").bar(rod+.055*X, handle+.029*X, .0025, 8)


def support(part, x, station, crank_angle):
    """Only the shoes and furniture above them travel along the rails."""
    side = np.sign(x)
    front = station + (.112 if side < 0 else .070)
    for dx in (.1195 if side < 0 else .126, .409):
        inner = dx < .2
        rise = (.001 if side < 0 else .0015) if inner else .0084
        track(part, np.array([side*dx, -.040, -.577+rise]), side)
        for y in (station-.097, front):
            c = np.array([side*(dx-.003), y, -.559+rise])
            truck(part, c, side, inner)
    rod = np.array([side*.2711, front, -.553])
    release(part, rod)
    if side < 0:
        crank(part, rod, crank_angle)
        # Cross strap on the outboard upright below the cushion.
        tab = np.array([-.3925, front-.024, -.4718])
        part("FramePaint", "LatchTab").box(tab, (.074,.018,.021), .005, 2)
        bolt = tab+.010*Y
        part("Alloy", "TabBolt").revolve(bolt, Y, [
            (-.002,.0056), (0.,.0056), (.0006,.004), (.001,.001)], 12)
        for d in (X, Z):
            face = bolt+.00086*Y
            part("Scuffed", "Cross").bar(face-.003*d, face+.003*d, .00047, 5)
        # Fold the latch back under the upright at the retaining pin.
        part("FramePaint", "LatchTab").sweep(
            [tab-.012*X, tab-.018*X-.027*Z, tab-.003*X-.030*Z, tab+.003*X-.007*Z],
            .0022, Y, 8)
    else:
        # The black box behind the inboard foot and the cable hanging
        # below the cross rod appear in 0419. Depth follows the rail.
        bolt = np.array([.1515, front+.0165, -.47822])
        across = unit(X+.60*Y)
        normal = unit(np.cross(Z, across))
        axes = (across, normal, Z)
        box = bolt-.016*across-.017*normal
        part("Scuffed").box(box, (.063, .030, .031), .003, 2, axes, .002)
        part("FramePaint", "BoxCover").box(box+.016*normal, (.063,.002,.029), .001, 2, axes)
        part("SocketSteel", "BoxPivot").bar(bolt-.001*normal, bolt+.002*normal, .005, 10)
        plug = box+.031*across+.006*normal
        part("Brass").bar(plug, plug+.002*across, .009, 12)
        part("Cadmium", "BoxTab").box(box+.033*across+.013*normal, (.006,.007,.024), .001, 2, axes)
        lead = [plug, plug+.013*X-.009*Z, plug+.041*X+.029*Z,
                plug+.066*X+.046*Z]
        part("Runner").sweep(smooth_curve(lead, 14), .0025, Z, 8)
        cable = [rod - .12 * X, (.221, front+.009, -.556), (.235, front+.036, -.566),
                 (.206, front+.044, -.566), (.255, front+.038, -.56), (.32, front+.019, -.545),
                 (.299, front+.052, -.535), plug+.006*X-.028*Z, plug]
        part("Yoke").sweep(smooth_curve(cable, 30), .0022, Z, 8)
        part("Retainer").bar(rod - .105 * X, rod - .072 * X, .007, 10)
    # Recess the stamped pan under the rolled apron, including the
    # inboard turn visible either side of the extinguisher in 0419.
    part("Scuffed").box((side*.254, station-.012, -.394), (.362, .377, .029), .010, 4, bevel=.005)


def seat_pair(assembly, front, pilot_advance=0., passenger_advance=0.,
              passenger_recline=0., passenger_lift=0., crank_angle=np.radians(-2.53)):
    """Install the front trim on the two carriages. The rear bench has no rails."""
    if not front:
        seat_trim.seat_pair(assembly, False)
        return
    path = "Cabin/FrontSeats"
    group = assembly.group(path)

    def part(material, name=None):
        assembly.origins[path + "/" + (name or material)] = FLOOR_FRAME
        return group(material, name)

    offset = passenger_advance - pilot_advance - .16*min(0., passenger_advance)
    for side, y, angle, lift in ((-1, -.186+pilot_advance, 0., 0.),
                                 (1, -.161+passenger_advance,
                                  np.radians(passenger_recline), passenger_lift)):
        x = side*.225
        support(part, x, y, crank_angle)
        back = seat_trim.reclined(np.array([x, y-.304, .001]), y, angle)
        up = np.cos(angle)*seat_trim.UP - np.sin(angle)*seat_trim.AHEAD
        frame = (-X, up, np.cross(up, X))
        seat_trim.cushion(part("Sheepskin"), back, .419, .555, .122,
                          back=True, fleece=True, frame=frame)
        seat_trim.cushion(part("SeatPile"), np.array([side*.254, y, -.330]),
                          .405, .479, .171, fleece=True)
        stem = back.copy()
        stem[0] = -.272 if side < 0 else .2694
        stem -= (.043 if side < 0 else .066) * (np.cos(angle)*Y + np.sin(angle)*Z)
        seat_trim.headrest(part, stem, .555, frame, lift)
        seat_trim.restraints(part, side, True, y, offset, angle, lift)
