"""Fixed kick panels and lower door upholstery, in the factory station frame."""

import numpy as np
import arm_rest
import paperwork
import door_lining
from trim_section import section
from cabin_stations import FLOOR, PANEL_FRAME, carpet, station, to_model, to_survey
from surfaces import unit, FINISHES, GRAIN_PITCH_M, RELIEF, X, Y, Z, catmull_rom, retaining_screw, rounded, triangles

AXES = (Y, -X, Z)


class DoorSection:
    """Usable trim lands on the inboard side of the actual rebated opening, mm."""

    def __init__(self, rims, side):
        hand = "Right" if side > 0 else "Left"
        flange = rims["flange"+hand]*1000
        glass = rims["door"+hand]*1000
        self.bottom = flange[:,2].min()+14
        self.crown = glass[:,2].min()+5
        self.rear = flange[:,1].min()+15
        # The card parting line follows the sloping hinge post.
        # Fit it to the straight run of the throat below the glass.
        leg = flange[(flange[:,1]>0) & (abs(flange[:,2])<self.crown)]
        self.rake, self.intercept = np.polyfit(leg[:,2], leg[:,1], 1)
        self.head = glass[:,1].max()-28

    def front(self,z):
        """Leading land on the extension of the straight hinge line."""
        return self.intercept + self.rake*z

    def wall_land(self, z):
        """Intersection of a survey course with the raked metal jamb, mm."""
        y = self.front(z)
        for _ in range(2):
            _, _, h = to_model([0., y*.001, z*.001])
            y = 1000*to_survey([0., self.front(1000*h)*.001, h])[1]
        return y

    def along(self,y):
        return self.rear + (y+544)*(self.head-self.rear)/773


def return_fold(x, y, crease, cove, flat):
    """Continuous pressed return below the passenger vent. Sections in survey mm."""
    # In 0398 the top rolls into the side above the two studs. The bottom
    # tangent rises to meet it under the nozzle, leaving no exposed end grain.
    land = [290, 325, 361, 408, 500, 545, 568, 595, 604, 615]
    reach = np.interp(y, land, [0, 20, 39, 38, 26, 19, 10, 0, 0, 0])
    high = min(crease-2, np.interp(y, land, [128, 140, 146, 156, 177, 186, 191, 193, 189, 182]))
    if 361 <= y <= 500:
        high = 1000*arm_rest.STARBOARD[2] + arm_rest.RIGHT_RAKE*(y-402)
    base = np.interp(y, land, [38, 15, 17, 21, 35, 71, 102, 153, 158, 154])
    if flat > 0:
        # Under the two studs the trough flattens toward the jamb.
        # Its nose turns forward beneath the single outlet return.
        base = np.interp(y, land, [38, 17, 21, 31, 58, 76, 98, 132, 150, 154])
        reach += np.interp(y, [547, 568, 589, 605, 618], [0, 1, 5, 2, 0])
    base = min(high-14, max(cove+22, base))
    # Ease both tangents into the same wall at the nose of the pressing.
    # Extending the shoulder of the vent dish into this fade produced a fork.
    wall = x-3 - 4.8 * np.interp(y, [300, 410, 563, 604], [0, 1, 1, 0])
    # Fade the lower tangent of the vent recess along with the pressing.
    top = x-3-9*flat*np.interp(y, [530, 565, 595], [1., .63, 0.])
    lip = top - reach*.78
    flare = .6*np.clip(1-reach/18., 0., 1.)
    return [(wall+(top-wall)*t - f*reach*.78, base+t*(high-base))
            for t, f in ((0.,0.), (.12,.05), (.37,.49), (.68,.91))] + [
                (lip, high-4), (lip+.04*reach, high-2),
                (lip+.18*reach, high-flare), (top-.062*reach, high+flare),
                (top, high+4)]


def kick_wall(part, side, door):
    """Smooth backing between the front edge of the moving leaf and the pedal bay."""
    sections = []
    # Station, half width and height under the ledge. Finish behind the
    # stiff kick plate. The attachment flange carries the load of the pouch.
    stations = np.array([
            (233, 501.65, door.crown-5), (290, 501.65, 284), (361, 502, 309),
            (408, 504, 309), (500, 501, 306), (565, 499, 314),
            (605, 496, 321), (640, 492, 321), (688, 484, 312),
            (715, 479, 304), (766, 463, 257), (845, 456, 224),
            (954, 433, 200), (1045, 405, 180)])
    # The upper wall is vacuum formed around the angled outlet. Cut the
    # meridians closely at the valve, opening out on the flatter fields.
    rim = np.array([.48255,.53258,.07182] if side > 0 else arm_rest.VENT)
    cx,cy,cz = 1000*(rim + PANEL_FRAME - .006*Y)
    cx = abs(cx)
    pitch = np.r_[500, 515, 531, 546, np.arange(551, 627, 4), 635, 653] if side > 0 else np.r_[arm_rest.COURSES, np.arange(536, 641, 3)]
    courses = np.unique(np.r_[stations[:, 0], pitch])
    for y in courses:
        x, top = [np.interp(y, stations[:, 0], a) for a in stations.T[1:]]
        # The lower sweep is behind the kick plate. Shallow formed lines
        # fade out on the jamb, below the underside of the shelf.
        # The faint swage leaves the underside of the vent dish and
        # runs aft to the jamb. Its photo slope includes the wall rake.
        crease = np.interp(y, [233,323,340,361,408,450,500,565,688,1045],
                           [227,224,228,230,223,215,205,196,158,18])
        if side > 0:
            crease = np.interp(y, [233, 355, 435, 510, 566, 610, 715, 1045],
                               [215, 230, 218, 204, 196, 193, 135, 28])
        flat = np.interp(y, [233, 395, 520, 710, 1045], [0., 1., 1., .7, 0.])
        # Continue behind the kick panel. Avoid a second face against the
        # floor: the blue return itself closes the well below this land.
        heel = np.interp(y, [233, 350, 615, 795, 1005, 1045], [-376, -370, -331, -175, -150, -143])
        cove = 66 + np.interp(y, [233, 470, 565, 715, 810, 1045], [-30, -67, -86, -126, -157, -179])
        lower = np.interp(y, [233, 350, 610, 740, 870, 1005, 1045], [465, 477, 483, 476, 451, 414, 397])
        if side < 0:
            cove = np.interp(y,[233,329,361,450,500,565,620,680,810,1045],
                             [42,18,23,21,15,1,-14,-34,-82,-116])
        if side > 0:
            cove -= np.interp(y, [355, 465, 510, 600, 660, 710, 790], [0, 8, 13, 19, 15, 9, 0])
        face = [(lower, heel), (x-5, cove-22), (x-2, cove-7), (x+1, cove),
                (x-1, cove+5), (x-2, cove+18), (x-3, crease-34)]
        if side > 0:
            face[2:5] = [(x-3, cove-6), (x+3, cove), (x-1, cove+3)]
        # The inside field rolls in towards the nozzle. Its centre sits
        # back inside the dark bore. Do not pass a wall across the dish.
        # Both flanks are pressed from the same continuous vinyl.
        # Round the undercut back to the wall before the lower cove.
        if side > 0:
            face[-1:] = return_fold(x, y, crease, cove, flat)
        else:
            # The visible step crosses the little triangle behind
            # the document pouch and turns down at the pedal well.
            relief = np.interp(y,[290,340,361,500,615,688,775],[0,0,.72,1,1,.71,0])
            face[1:6] = [(x-5,cove-22),(x-4,cove-14),(x-3,cove-9),
                         (x+1+3.45*relief,cove-3),(x+2+3.65*relief,cove),
                         (x-2,cove+5),(x-3,cove+11),(x-2,cove+15)]
            face[-1:] = arm_rest.ledge(x, y, cove)
            crease = max(crease, face[-1][1]+9.)
            top = max(top, crease+11.)
        # Keep the dish courses below the bead at their original pitch.
        # The upper return narrows towards the forward screw, then opens
        # toward the post where the rubber turns up around the corner.
        if side > 0:
            # Keep the bead above the terminating fold even where they meet.
            start = max(crease-11, face[-1][1]+.6)
            heights = np.r_[np.linspace(start, max(crease+3, start+2), 4),
                            np.linspace(crease+9, top, 19)]
            if 290 < y < 715:
                top = np.interp(y, [290, 361, 408, 500, 565, 605, 640, 666, 688, 715],
                                [284, 293, 296, 311, 326, 335, 336, 332, 324, 304])
                heights[-6:] = np.linspace(heights[-7], top, 7)[1:]
        else:
            # Cluster courses on the visible lower quadrant.
            start = max(crease-10, face[-1][1]+.6)
            # Four closely spaced stations resolve the parting line
            # from jamb to pocket. Blend back to a uniform spacing at
            # the circular shoulder, preserving the outlet wall.
            shoulder = np.clip(cz-57, start+.37*(top-start), start+.72*(top-start))
            heights = np.r_[np.linspace(start, shoulder, 7, endpoint=False),
                            np.linspace(shoulder, top, 31)]
            if 290<=y<=517:
                heights = np.r_[np.linspace(start,crease-2.2,3),
                                crease + np.array([-.93, -.27, .49, 1.5]),
                                np.linspace(crease+3.2,top,31)]
            if 536<=y<=641:
                # Register courses across the cylindrical draw. A long
                # diagonal over the lower quadrant can catch the cup.
                heights = np.r_[np.linspace(start,cz-32.,4,endpoint=False),
                                np.linspace(cz-32.,cz+32.,29),
                                np.linspace(cz+32.,top,6)[1:]]
        for z in heights:
            r = np.hypot((y-cy)*1.077, z-cz)
            if side > 0:
                # The swage crosses the padded face, inboard of the ledge.
                # Ease the shoulder back into the window and the kick plate.
                relief = flat*np.interp(y, [530, 565, 595], [1., .63, 0.])
                field = x-3 - 9*relief*np.exp(-((z-crease)/54)**2)
            else:
                relief = np.interp(y,[290,330,352,408,427,475,517,531],
                                   [0,0,.89,1,.95,.37,0,0])
                field = x-20.6*relief*np.interp(z-crease,[-18,-6,8,62,104],
                                                [0,.92,1,.88,0])
                # Shallow pressed seam throws a broken highlight in both
                # 1831 and 1834. Keep the aft screw seats on flat land.
                field += np.interp(y,[290,323,475,531],[0,1,1,0])*np.interp(
                    z-crease,[-7,-2.2,-.93,-.27,.49,1.5,3.2,18],[0,.1,.55,1.51,1.35,.53,-.1,0])
            axis = cx - .40*(y-cy) - 1.3
            depth = np.interp(r, [0, 22, 25, 27, 30, 33, 36, 40, 46],
                              [29, 11, 3, 1.5, 1.3, 2, 4, 7, 9])
            if side > 0:
                # Flare toward the sill, rounding off the lower quadrant.
                depth = np.interp(r, [0, 22, 25, 28, 31, 35, 41, 58],
                                  [29, 11, 4, .4, -2.4, -2.8, -.3, 7])
                # The lower lip turns into the bore behind the black liner.
                depth += 21.*np.clip((31.1-r)/7., 0., 1.)*np.clip((cz-z+4)/14, 0., 1.)
                depth -= 1.35*np.exp(-((r-36)/8)**2)*np.clip((cz-z)/22, 0, 1)
            else:
                # 0394 sees the underside of the port valve boss over the
                # breakers. Its lip rolls back into the card below the bore.
                r = np.hypot((y-cy)*1.03, z-cz)
                axis = cx - .24*(y-cy) + .078*(z-cz)
                # A single drawn wall continues around the black rim.
                depth = 28*np.exp(-(r/21)**2) - 3.8*np.exp(-((r-32)/13)**2)
                depth += .015*max(0., r-33)**2 + 3.4*np.exp(-((r-39)/16)**2)
                depth += 10*np.exp(-((r-51)/13)**2)*np.clip((cz-z-10)/33, 0, 1)
            t = np.clip((r-33)/44, 0, 1)
            blend = t*t*(3-2*t)
            if side > 0:
                # Merge the gently tilted shoulder before reaching the crease.
                drop = np.clip((cz-z-33)/22, 0., 1.)
                blend = max(blend, drop*drop*(3-2*drop))
                # Keep the field between the cup and the panel flat.
                # Blend out the tilted valve axis within the cup radius.
                w = np.clip((y-cy-21)/31, 0., 1.)
                blend = max(blend, w*w*(3.-2.*w))
            else:
                # Fade the lip into the field directly below the outlet.
                field -= 3.*np.clip(1.-(z-start)/12., 0., 1.)
            u = (axis+depth)*(1-blend) + field*blend
            if side < 0 and r<42.:
                # Deep draw behind the 39.3 mm ball. The pressing must
                # clear the hidden quadrant at any swivel angle.
                n = unit(X-.24*Y+.078*Z)
                seat = np.hypot(y-cy+4*n[1],z-cz+4*n[2])
                land = axis+1.6/n[0]
                socket = cx + 4*n[0] + np.sqrt(max(0.,24.15**2-seat**2))
                socket = max(socket,land+np.interp(r,[20,22.4,24,26],[16,12,7,0]))
                width = np.interp(r,[23.,25.35,34.2,42.],[0.,1.,1.,0.])
                if r<26.:
                    u = max(u, socket)*(1.-width)+land*width
                else:
                    u = land*width + u*(1.-width)
            face.append((u,z))
        if side > 0:
            # The wall goes behind the padded end flange at panel height.
            seat = np.interp(y, [590, 605, 624, 646, 664, 685, 715], [0, .14, .40, .74, 1, .99, 0])
            face = [(u + seat*max(0, 507-u)*np.interp(z, [12, 83, 276, 312], [0, 1, 1, 0]), z)
                    for u, z in face]
        else:
            # The lower quadrant of the port valve turns into the jamb
            # ahead of the dark panel return. Keep the bore and lip fixed.
            seat = np.interp(y, [606, 628, 644, 668, 700], [0, 4.2, 6., 3., 0.])
            jamb = np.interp(y, [639, 648, 672, 688, 715], [0, 1, 1, .99, 0])
            for i, (u, z) in enumerate(face):
                r = np.hypot((y-cy)*1.03,z-cz)
                fade = np.clip((r-34.2)/9., 0., 1.)
                u += fade*seat*np.interp(z, [178, 211, 232, 249, 262], [0, 1, 1, .5, 0])
                # Tuck the vinyl behind the flange for its full height.
                margin = jamb*np.interp(z, [173, 203, 274, 308], [0, 1, 1, 0])
                face[i] = (u + margin*max(0, 494-u), z)
        back = [(max(x+8,face[-1][0]+4), top),
                (max(x+8, max(p[0] for p in face)+5), (top+crease)/2),
                (x+7, crease-11), (x+6, cove), (lower+6, heel)]
        if seat:
            back = [(max(u, max(a for a,b in face)+3), h) if j < 3 else (u,h)
                    for j,(u,h) in enumerate(back)]
        # The first land follows the raked leading edge of the moving
        # card. Finish the second course on the same slope at half depth.
        def course(z):
            if y == 233:
                return door.wall_land(z) + 3
            if side < 0 and y <= 408:
                # Close ranks around the rounded aft end of the pilot
                # armrest while following the rake at the bottom.
                start = door.wall_land(z)+3
                return np.interp(y, [233, 290, 323, 408],
                                 [start, (start+max(323., start+5.))*.5,
                                  max(323., start+5.), 408])
            if y == 290:
                return (door.wall_land(z) + 3 + 361) / 2
            return y
        sections.append([(side*u, course(z), z) for u,z in face+back])
    section(part("KickSatin", "KickWall"), .001*np.array(sections),
            openings=arm_rest.openings(side))

    # Seat the washers on the actual courses, including the shoulder.
    # The screw over the right diagonal bead is visible at grazing
    # incidence in 0393 and nearly broadside in 0398.
    bead = (507.5, 190.5) if side > 0 else (509, 186)
    fixings = ((628, 316), bead, (door.wall_land(232)+17, 232), (door.wall_land(179)+24, 179))
    if side < 0:
        fixings = ((617, 307), bead, (317, 269), (330, 208), (330.7, 165.3))
    for y, z in fixings:
        xs = [np.interp(z, np.array(r)[:-5,2], np.array(r)[:-5,0]) for r in sections]
        us = [np.interp(z, np.array(r)[:-5,2], np.array(r)[:-5,1]) for r in sections]
        p = .001*np.array([np.interp(y, us, xs), y, z])
        if side < 0 and z == 269:
            part("AnodizedBlack", "PostBacking").revolve(p, X, [
                (-.001, .0109), (.001, .0109), (.00151, .0102), (.0015, .0041),
                (-.001, .0041)], 20, True)
            p += .0012*X
        cup(part, p, -side*X)


def cup(part, p, n):
    """Recessed Phillips screw inside a bright swaged finishing washer."""
    p = np.array(p)
    # The two upward-facing studs on the starboard return project
    # above their washers in the grazing view from 0398.
    stud = n[2] > .99 and p[0] > 0
    part("Tarnish" if p[0] > 0 and abs(p[2]-.1905) < .001 else "Brushed",
         "BeadCup" if p[0] > 0 and abs(p[2]-.1905) < .001 else "Cups").revolve(p,n, [
        (-.0014,.0055), (.0003,.0056), (.0013,.0049), (.0015,.0038),
        (.0004,.003), (-.0014,.0028)], 12, True)
    top = .0029 if stud else .001
    part("Fasteners").revolve(p,n, [(-.001,.0029), (top-.0003,.003), (top,.0023)], 12)
    up = X if abs(n[2]) > .5 else Z
    for d in (.8*up+.6*Y, .8*Y-.6*up):
        part("Retainer").bar(p+top*n-.0018*d, p+top*n+.0018*d, .00037, 5)


def kick_return(part, side, door):
    """Upright trim fixing and the flange behind the hinge-side welt."""
    cup(part, [side*.482, .001*(door.wall_land(15)+26), .015], -side*X)
    joint = .001*np.array([(side*x, door.front(z)+6.5, z) for x,z in (
        (502, door.crown), (502, 211), (502, 91), (496, -35), (482, -180),
        (466, -336), (465, door.bottom))])
    # Close the hinge-side channel behind the removable welt. The free
    # flange turns outboard towards the door rebate without riding on it.
    returns = []
    for x, y, z in joint:
        returns.append([(x, y + .001, z), (side*.533, y + .001, z),
                        (side*.533, y - .004, z), (side*.526, y - .004, z),
                        (side*.526, y - .002, z), (x, y - .002, z)])
    section(part("WindowTaupe", "HingeStile"), np.asarray(returns))
    # Short return tucked behind the ledge. The inner face ends under
    # the post flange while the outer edge meets the door seal land.
    shoulder = []
    for y, z in ((door.wall_land(271)+4, 305), (314, 308), (332, 310), (352, 313)):
        # Inner edge follows the kick wall, outer roll seats under
        # the fixed jamb. Keep the return inside the closed leaf.
        rebate = 1000*to_survey([0., .001*y, .001*z])[2]
        shoulder.append([(side*x, y, h) for x, h in (
            (511, 271), (511, z-7), (516, z), (529, rebate),
            (531, rebate-4), (531, 271))])
    section(part("DoorTrim", "KickReturn"), .001*np.array(shoulder))
    toe = []
    for y, x, z in ((0, 469, -355), (6, 467, -336), (11, 465, -317),
                    (16, 465, -315), (23, 464, -310), (37, 463, -305), (47, 462, -305)):
        # The return widens under the threshold, forward of the card.
        land = door.front(z)+4+y
        toe.append([(side*u, land, h) for u,h in [(x, z), (x+2, z-10), (x, -375),
                    (x-5, -393), (x+6, -396), (485, -381), (492, z)]])
    section(part("DoorTrim", "JambToe"), .001*np.array(toe))
    part("WindowTaupe").sweep(joint, 1., X, section=rounded(.012, .012, .004, 3))
    part("Retainer", "HingeBead").sweep(joint-.003*Y, .0022, X, 7)


def kick_plate(part, side):
    """Hard kick plate behind each map pocket with a rolled front corner."""
    plate = []
    # The blue facing stops short of the firewall. The grey backing
    # follows the footwell to the bulkhead behind it (0409).
    end = 990 if side > 0 else 1005
    for y in (350, 425, 485, 578, 612, 614, 650, 705, 740, 810, 882, 942, end):
        x = np.interp(y, [350, 580, 720, 830, 1005], [453, 458, 456, 441, 397])
        foot = np.interp(y, [350, 575, 700, 845, 1005], [446, 435, 417, 400, 329])
        top = np.interp(y, [350, 565, 614, 660, 930, 1005],
                        [-230, -211, -205, -169, -117, -144] if side < 0 else
                        [-219, -203, -184, -183, -164, -155])
        if side < 0:
            # Roll behind the second clear sleeve, then into the pedal well.
            foot = np.interp(y, [350, 690, 845, 942, 1005], [444, 435, 426, 421, 400])
            x = max(x, foot+2)
            if y>=810:
                x = max(x, np.interp(y,[810,882,942,1005],[443,435,427,407]))
        if side > 0:
            foot = max(foot, 391)
        if side > 0 and y < 614:
            # The folded blue return rises behind the right map pocket.
            top = -255
        bottom = 1000*FLOOR+2
        top += 64
        mid = .5*(top+bottom)
        rows = [(foot, bottom), (foot+4, bottom+12), (x-2, mid), (x, top-4), (x+1, top),
                (x+6, top), (x+7, top-4), (x+5, mid), (foot+11, bottom+15), (foot+7, bottom)]
        plate.append([(side*u, y, z) for u,z in rows])
    section(part("Pocket", "KickPlate"), .001*np.array(plate))
    for x, y, z in ((451, 692, -179), (456, 617, -184), (404, 940, -196), (393, 861, -388)):
        # On the port side the retaining cup seats below the rolled lip.
        if side < 0:
            # 1833 shows the upper screw in the turned-over facing.
            # The lower edge is captured by the floor trim.
            if y in (940,861):
                continue
            if y == 617:
                x, z = 457, -221
            if y == 692:
                x, z = 436, -156
        if side > 0 and y in (692, 940):
            z -= 22
        retaining_screw(part, .001*np.array([side*x, y, z+64]), -side*X, .003)


def map_pocket(part):
    """0395 and 0398. The forward eye is at (417, 680, -180) on the fixed side."""
    anchors = np.array([
            (431,433,-215, 440,441,-414), (421,448,-211, 430,453,-413),
            (411,486,-204, 424,502,-395), (413,548,-205, 421,575,-398),
            (414,610,-204, 418,650,-401), (421,663,-201, 415,721,-404),
            (418,675,-187, 416,747,-407), (430,692,-186, 424,754,-406)])
    rows = []
    # Bias-cut hide gathers in diagonal folds under the eyelets. Let
    # the face fall slack towards the middle but tension the rolled hem.
    anchors[:, [2,5]] += round(1000*FLOOR+461)
    # The high forward eye draws the top binding up towards the
    # firewall. The hem above the rear corner pulls away from the stud.
    anchors[:,2] += [9, 9, 8, 5, 7, 10, 11, 11]
    anchors[:,1] += [0, 0, 0, 0, 4, 6, 8, 9]
    # Let the loaded cloth sag between the four fixed studs.
    anchors[:,2] -= [0, 3, 7, 5, 3, 0, 0, 0]
    anchors[:,5] += [17, 10, -4, -10, -10, -2, 0, 0]
    courses = catmull_rom(anchors, 4)
    for j, row in enumerate(courses):
        top, base = row[:3], row[3:]
        t = j / (len(courses)-1)
        face = []
        for u in (0., .022, .055, .095, .123, .14, *np.linspace(.19, 1., 14)):
            a, b, c = top*(1-u) + base*u
            soft = np.sin(np.pi*t)
            line = np.exp(-((u-.026-2.10*t)/.070)**2)
            ridge = np.exp(-((u-.14-2.10*t)/.114)**2)
            pull = np.exp(-((u-2.9*(1-t))/.082)**2)
            ripple = 6.4*line - 7.7*ridge + 2.8*pull
            fullness = 10*np.sin(np.pi*u) + 3.3*np.exp(-((u-.055)/.046)**2)
            x = a - fullness*soft + ripple*np.sin(np.pi*u)**.45
            face.append([x, b, c-6*soft*(1-u)])
        rows.append(face)
    skin = .001*np.array(rows)
    # Match diagonals on both faces so the lining cannot pierce a deep fold.
    flap = part("MapHide", "MapPockets")
    ids = np.arange(skin.shape[0]*skin.shape[1]).reshape(skin.shape[:2])
    faces = triangles(ids[:-1,:-1], ids[1:,:-1], ids[1:,1:], ids[:-1,1:])
    flap.add(skin, faces)
    flap.add(skin+.003*X, faces[:,::-1])
    rim = np.r_[ids[:,0], ids[-1,1:], ids[-2::-1,-1], ids[0,-2:0:-1]]
    edge = skin.reshape(-1,3)[rim]
    a = np.arange(len(edge))
    b = np.roll(a,-1)
    flap.add(np.vstack((edge, edge+.003*X)), triangles(b, a, a+len(a), b+len(a)))
    hem = part("Pocket", "Piping")
    # End the cord inside the turned corner, clear of the eyelet.
    part("MapBinding").sweep(skin[:-4,0], 1., Z, section=rounded(.004,.004,.0018,3))
    hem.sweep(skin[:,4], .00066, X, 6)
    hem.sweep(skin[:,-2], .0014, X, 6)
    # Side folds return to the board, leaving the mouth open.
    for end in skin[[0,-1]]:
        hem.sweep(end+.0125*X, 1., X, section=rounded(.025,.004,.0018,2))
    for x,y,z in ((417,680,-180), (432,445,-215), (438,444,-404), (418,734,-404)):
        stud = .001*np.array([x,y,z+461]) + FLOOR*Z
        if y == 680:
            # The front tab turns over the binding. Its eyelet faces
            # up and back, clear of the returned lining (0398 and 0409).
            normal = unit(-.38*X-.47*Y+.8*Z)
            stud += .0027*normal-.0019*Z
            across = unit(np.cross(normal, Z))
            tangent = np.cross(normal, across)
            # A single corner folded across the bias. Roll the long
            # edge over the binding and bury the other two into the welt.
            stud += .0017*across + .0006*tangent
            folds = []
            for u, top, bottom in [(-19,-6,13), (-18,-8,17), (-14,-9,19),
                                   (-9,-9,17), (1,-8,8), (9,-6,1), (12,-4,-2)]:
                ends = [(top,-2), (bottom,-2), (bottom+.6,-.8),
                        (bottom,-.25), (top,-.25), (top-1,-.85)]
                folds.append([stud + .001*(u*across + v*tangent +
                              (h-.07*max(v-4,0)**2-.12*max(-u-12,0)**2)*normal)
                              for v,h in ends])
            hem.loft(folds)
            part("Tarnish").revolve(stud, normal, [
                (-.001,.0059), (.0007,.0062), (.0012,.005), (.0005,.0034),
                (-.001,.0034)], 20, True)
            part("Scuffed").bar(stud-.001*normal, stud, .0034, 14)
            continue
        hem.box(stud+.0056*X, (.011, .029, .023), .009, 3, AXES, .002)
        part("Alloy").revolve(stud,-X,[(-.002,.007), (.001,.007), (.003,.0058),
                                         (.003,.0035), (.001,.0035)], 20, True)
        part("Brass").bar(stud-.0005*X, stud-.002*X, .0035, 14)


def build(assembly, rims):
    """Author fixed trim directly in the body frame, outside the door pivots."""
    part = assembly.group("Cabin/Lining")
    for side in (-1,1):
        door = DoorSection(rims,side)
        kick_wall(part, side, door)
        kick_return(part, side, door)
        kick_plate(part, side)
        leaf = assembly.group("Airframe/Doors/" + ("Right" if side > 0 else "Left") + "/Cabin")
        upholstery(leaf, side, door)
        door_lining.fittings(leaf, side, door, rims)
    map_pocket(part)
    arm_rest.equipment(part)
    paperwork.holder(assembly)


def upholstery(leaf, side, door):
    """One pressed card per leaf. Keep the fixed half of the jamb on the fuselage."""
    # Rounded lower corners, parting line behind the post and flush lands
    # beneath the window seal. The kick plate stays forward of this seam.
    cards, ledge, welt = [], [], []
    for y, bottom in [(-544, -311), (-541, -330), (-533, -350), (-519, -362),
                      (-495, -365), (-450, -367), (-350, -368), (-215, -368),
                      (-90, -368), (0, -368), (86, -368), (152, -364), (183, -358),
                      (202, -347), (216, -330), (224, -313), (228, -295), (229, -280)]:
        # Lower leading edge inclines forward under the latch. Both faces
        # lie above the threshold when the door swings outward.
        crown = door.crown
        bottom += door.bottom+368 + 6*np.clip((y-86)/104, 0., 1.)
        seam = door.crown - 32 - 19*((y+82)/462)**2

        def at(x, z):
            rake = np.interp(y, [-544, -280, 0, 229], [0, 4, 19, 55])
            taper = np.interp(z, [bottom, -220, -50, seam], [16, 7, 0, 0])
            # Leave a landing for the 3 mm welt below the fixed
            # jamb bead. The turned corner must clear it at first opening.
            # Round the toe into the straight leg. The same generator
            # lines carry the welt, turned edge and pressed face.
            edge = door.along(y) + rake*(seam-z)/(seam-bottom)
            flare = np.clip((y-86)/143, 0., 1.)
            edge += flare*(door.front(z)-6-door.head-55*(seam-z)/(seam-bottom))
            return (side*(x-taper), edge, z)
        face = [at(x,z) for x,z in (
            (511, bottom), (505, bottom+1), (501, bottom+4),
            (499, bottom+10), (499, bottom+20), (500, -168), (503, -159),
            (502, -155), (501, -151), (498, -103), (500, 39), (503, 99),
            (502, seam-21), (501.65, seam-11), (504, seam-7), (504, seam+9))]
        back = [at(519, seam+9), at(522, 99), at(522, -174), at(519, bottom)]
        cards.append(face+back)
        welt.append(at(500, bottom+6))
        if y == -544:
            aft = [at(501, h) for h in (seam-6, 86, -80, -180, -240, -290)]
        if y == 229:
            front = [at(501, h) for h in (-255, -215, -180, -120, -60, 80, seam-6)]
        # The leading lip tucks outboard of the post cap.
        cap = 2.8*np.clip((y-152)/53, 0., 1.)
        ledge.append([(side*(x+cap), at(x, z)[1], z) for x,z in (
            (521, seam-9), (505, seam-9), (501.65, seam-5), (501.65, seam+6),
            (501.65, crown-4), (503, crown+1), (510, crown+4), (542, crown+4), (542, seam))])
    section(leaf("CardVinyl", "DoorCards"), .001*np.array(cards))
    lower = welt[:5] + welt[6:13:2] + welt[13:]
    cord = .001*np.array(aft[::2] + lower + front[::2] + [row[1] for row in ledge[-4:2:-3]])
    # Roll the welt around a radius larger than the cord diameter.
    inset = .18*(np.roll(cord,1,axis=0)-cord)
    outset = .18*(np.roll(cord,-1,axis=0)-cord)
    turn = np.stack((cord+inset,cord+outset),axis=1).reshape(-1,3)
    leaf("CardVinyl", "DoorCards").sweep(turn, .0030, X, 6, closed=True)
    # The compressible skirt runs outside the threshold and turns up
    # inside the jamb. It leaves with the leaf on opening.
    skirt = []
    for y, z in [(-544, -302), (-538, -339), (-519, -357), (-496, -362),
                 (-395, -363), (-265, -363), (-85, -363), (95, -363),
                 (180, -362), (233, -362), (253, -358), (267, -349),
                 (275, -335), (278, -316)]:
        skirt.append([(side*x,door.along(y),h+door.bottom+368) for x,h in [(498,z+6), (501,z), (510,-376),
                      (512,-378), (515,-373), (515,z+6)]])
    section(leaf("WindowTaupe", "Skirt"), .001*np.array(skirt))
    section(leaf("CardVinyl", "WindowLedge"), .001*np.array(ledge))


def half_width(y):
    """Finished clear half-breadth between the bulkhead and baggage trim."""
    return np.interp(y, [-1.334, station(90), -1.019, station(73), station(65.33), -.606],
                     [.42545, .4445, .466, .48895, .47625, .47625])


def insert_edge(y):
    """The two tangent lines bounding the perforated insert in 0400."""
    t = (y+.937)/.310
    lo = .121 - .015*t
    rise = .101*np.sin(1.54*t)*np.clip((-.627-y)/.019, 0., 1.)
    return lo, lo + .011 + rise


def inlay(mesh, side):
    """The clustered, shadowed mouths in the cloth. No driver is visible behind them."""
    # 0400 resolves a dark centre and short scallops on a lozenge pitch.
    # Form the small dark wells on the canted substrate. Only the
    # half-millimetre lips stand proud of it.
    # Each lip has six sides. Share both end rings with the walls.
    a = np.arange(6)
    b = (a+1) % 6
    angle = -side*a*np.pi/3
    rim = np.outer(np.cos(angle), Y) + np.outer(np.sin(angle), Z)
    caps = np.array([(0,i+1,i) for i in range(1,5)])
    faces = np.vstack([triangles(a,b,b+6,a+6),caps,6+caps[:,::-1]])
    for j in range(10):
        for i in range(26):
            y = -.924 + .011*i + .0055*(j % 2)
            lo, hi = insert_edge(y)
            z = lo + .008 + j*.0095
            if z > hi-.006:
                continue
            for dy, dz, radius in ((0.,0.,.00265),(-.0036,.0023,.00125),
                                   (.0034,.0024,.00135),(0.,-.0039,.00115)):
                u = y+dy
                p = np.array([side*(half_width(u)-.009), u, z+dz])
                mesh.add([p+side*.00075*X+radius*rim,
                          p-side*.00053*X+.78*radius*rim], faces)


def quarter_panel(part, side):
    """Lower side moulding and elbow recess, measured at the welt in 0400."""
    wall = []
    # Turn onto the bulkhead at FS90. A longer aft skirt would block
    # the forward third of the open baggage hatch on the port side.
    for y, foot, rim in ((station(90)-.010, .361, .294), (station(90), .385, .294),
                         (-1.019, .435, .255), (-.907, .451, .248),
                         (station(73), .460, .249), (-.685, .456, .254),
                         (-.603, .455, .254), (-.551, .455, .254)):
        # Overlap the fixed lower jamb return by 2 mm. Coplanar
        # skins used to expose a false second upright behind the welt.
        x = half_width(y) - .002*np.clip((y+.695)/.061, 0., 1.)
        low = carpet(y) + .004
        wall.append([(side*u, y, v) for u, v in (
            (foot+.014, low), (foot, low), (foot, low+.024), (x-.009, -.118),
            (x-.003, -.047), (x, .042), (x, rim-.008), (x+.003, rim-.002),
            (x+.009, rim), (x+.016, rim), (x+.016, -.035), (x+.008, -.118))])
    section(part("QuarterVinyl","Liner"), wall)
    # Continuous rolled leading edge over the foot of the fixed pillar.
    part("QuarterVinyl","ElbowReturn").box(
        [side*.476, -.563, -.045], (.019,.023,.475), .008, 2, AXES,.003)
    lip = []
    for y in np.linspace(-1.052, -.561, 16):
        u, v = rounded(.007, .004, .0018, 2).T
        z = .009 - .142*((y+.564)/.50)**2
        lip.append([side*(half_width(y)-.0035), y, z]+np.outer(u, X)-np.outer(v, Z))
    part("QuarterShadow", "PocketFold").loft(lip)
    loops, shelf = [], []
    for y in np.linspace(-.937, -.627, 18):
        lo, hi = insert_edge(y)
        u, v = rounded(.010, hi-lo, .004, 2).T
        loops.append([side*(half_width(y)-.004), y, (lo+hi)/2]+np.outer(u, X)-np.outer(v, Z))
        t = (y+.937)/.310
        u, v = rounded(.023+.042*t, .010+.018*t, .004, 2).T
        shelf.append([side*(half_width(y)-.010-.021*t), y, lo-.005-.009*t]+np.outer(u, X)-np.outer(v, Z))
    part("InsertCloth", "QuarterInsert").loft(loops)
    inlay(part("InsertHoles", "QuarterInsert/Weave"), side)
    part("QuarterVinyl", "ArmShelf").loft(shelf)
    for y in (-.667, -.698):
        p = np.array([side*(half_width(y)-.036), y, insert_edge(y)[0]-.0005])
        part("Alloy").revolve(p, Z, [(-.004, .010), (.003, .010), (.005, .008)], 12)
        part("Brushed").bar(p+.005*Z, p+.0056*Z, .006, 10)

    # The two small bright heads are in the card itself. The two
    # larger cups above the shelf follow its inclined surface.
    for y, z in ((-.7605, .1485), (-.8857, .131)):
        pin = np.array([side*(half_width(y)-.010), y, z])
        part("Brushed", "Fasteners").bar(pin, pin-side*.004*X, .0044, 10)


FINISHES.update({
    "MapHide": ((.287,.329,.408),0.,.47),
    "MapBinding": ((.028,.026,.032),0.,.58),
    "QuarterVinyl": ((.304,.291,.274),0.,.64),
    "QuarterShadow": ((.222,.211,.193),0.,.65),
    "InsertCloth": ((.593,.529,.482),0.,.91),
    "InsertHoles": ((.262,.219,.215),0.,.83),
})
GRAIN_PITCH_M["QuarterVinyl"] = .00086
RELIEF["MapHide"] = ("leather", .006)
RELIEF["InsertCloth"] = ("tweed", .0024)
