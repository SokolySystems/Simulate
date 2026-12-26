"""Fixed kick panels and lower door upholstery, in the factory station frame."""

import numpy as np
from trim_section import section
from cabin_stations import FLOOR, PANEL_FRAME, carpet, station, to_model, to_survey
from surfaces import X, Y, Z, catmull_rom, retaining_screw, rounded, triangles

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
        self.length = flange[:,1].max()-flange[:,1].min()
        self.head = glass[:,1].max()-28

    def front(self,z):
        return self.head + .062*self.length*max(0, self.crown-z)/(self.crown-self.bottom)

    def wall_land(self, z):
        """Intersection of a survey course with the raked metal jamb, mm."""
        y = self.front(z)
        for _ in range(2):
            _, _, h = to_model([0., y*.001, z*.001])
            y = 1000*to_survey([0., self.front(1000*h)*.001, h])[1]
        return y

    def along(self,y):
        return self.rear + (y+544)*(self.head-self.rear)/773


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
    rim = np.array([.48255,.53258,.07182] if side > 0 else [-.482,.491,.049])
    cx,cy,cz = 1000*(rim + PANEL_FRAME - .006*Y)
    cx = abs(cx)
    courses = np.unique(np.r_[stations[:, 0], np.arange(498, 669, 7)])
    for y in courses:
        x, top = [np.interp(y, stations[:, 0], a) for a in stations.T[1:]]
        # The lower sweep is behind the kick plate. Shallow formed lines
        # fade out on the jamb, below the underside of the shelf.
        # The faint swage leaves the underside of the vent dish and
        # runs aft to the jamb. Its photo slope includes the wall rake.
        crease = 225 - .279*(y-230)
        if side > 0:
            crease = np.interp(y, [233, 355, 435, 510, 566, 610, 715, 1045],
                               [215, 230, 218, 204, 196, 193, 135, 28])
        flat = np.interp(y, [233, 395, 520, 710, 1045], [0., 1., 1., .7, 0.])
        # Continue behind the kick panel. Avoid a second face against the
        # floor: the blue return itself closes the well below this land.
        heel = np.interp(y, [233, 350, 615, 795, 1005, 1045], [-376, -370, -331, -175, -150, -143])
        cove = 66 + np.interp(y, [233, 470, 565, 715, 810, 1045], [-30, -67, -86, -126, -157, -179])
        lower = np.interp(y, [233, 350, 610, 740, 870, 1005, 1045], [465, 477, 483, 476, 451, 414, 397])
        face = [(lower, heel), (x-5, cove-22), (x-2, cove-7), (x+1, cove),
                (x-1, cove+5), (x-2, cove+18), (x-3, crease-34)]
        # The inside field rolls in towards the nozzle. Its centre sits
        # back inside the dark bore. Do not pass a wall across the dish.
        if side > 0:
            face[-1] = (x - 3 - 8 * flat, crease-34)
        heights = np.linspace(crease-10, top, 23)
        if side > 0:
            heights = np.r_[crease-11, crease-4, crease, crease+3,
                            np.linspace(crease+9, top, 19)]
        for z in heights:
            r = np.hypot((y-cy)*1.077, z-cz)
            if side > 0:
                # The swage crosses the padded face, inboard of the ledge.
                # Ease the shoulder back into the window and the kick plate.
                lip = np.interp(z-crease, [-10, -4, 0, 3, 10], [0, -1, 2, 1, 0])
                field = x + flat * (lip - 15 * np.exp(-((z-crease)/54)**2))
            else:
                field = x + 8*flat*np.clip(1-abs(z-crease)/11, 0, 1)
            axis = cx - .40*(y-cy) - 1.3
            depth = np.interp(r, [0, 22, 25, 27, 30, 33, 36, 40, 46],
                              [29, 11, 3, 1.5, 1.3, 2, 4, 7, 9])
            if side > 0:
                # Flare toward the sill, rounding off the lower quadrant.
                depth = np.interp(r, [0, 22, 25, 28, 31, 35, 41, 58],
                                  [29, 11, 4, .7, -.6, 0, 4, 8])
            t = np.clip((r-33)/44, 0, 1)
            blend = t*t*(3-2*t)
            face.append(((axis+depth)*(1-blend) + field*blend, z))
        back = [(max(x+8,face[-1][0]+4), top),
                (max(x+8, max(p[0] for p in face)+5), (top+crease)/2),
                (x+7, crease-11), (x+6, cove), (lower+6, heel)]
        # The first land follows the raked leading edge of the moving
        # card. Finish the second course on the same slope at half depth.
        def course(z):
            if y == 233:
                return door.wall_land(z) + 3
            if y == 290:
                return (door.wall_land(z) + 3 + 361) / 2
            return y
        sections.append([(side*u, course(z), z) for u,z in face+back])
    section(part("DoorTrim", "KickWall"), .001*np.array(sections))

    # Seat the washers on the actual courses, including the shoulder.
    # The screw over the right diagonal bead is visible at grazing
    # incidence in 0393 and nearly broadside in 0398.
    bead = (518.5, 190.5) if side > 0 else (509, 186)
    for y, z in ((624, 292), bead, (284, 232), (270, 179)):
        xs = [np.interp(z, np.array(r)[:-5,2], np.array(r)[:-5,0]) for r in sections]
        us = [np.interp(z, np.array(r)[:-5,2], np.array(r)[:-5,1]) for r in sections]
        cup(part, .001*np.array([np.interp(y, us, xs), y, z]), -side*X)


def cup(part, p, n):
    """Recessed Phillips screw inside a bright swaged finishing washer."""
    p = np.array(p)
    part("Brushed", "Cups").revolve(p,n, [
        (-.0014,.0055), (.0003,.0056), (.0013,.0049), (.0015,.0038),
        (.0004,.003), (-.0014,.0028)], 12, True)
    part("Fasteners").revolve(p,n, [(-.001,.0029), (.0007,.003), (.001,.0023)], 12)
    up = X if abs(n[2]) > .5 else Z
    for d in (.8*up+.6*Y, .8*Y-.6*up):
        part("Retainer").bar(p+.001*n-.0018*d, p+.001*n+.0018*d, .00037, 5)


def kick_return(part, side, door):
    """Triangular turned-in flange under the two bright studs in 0393 and 0398."""
    rows = []
    for y, depth, high, low in ((249, 9, 73, -40), (254, 19, 78, -54),
                                (269, 32, 79, -56), (327, 38, 83, -50),
                                (380, 38, 90, -40), (421, 34, 96, -17),
                                (467, 27, 102, 19), (520, 18, 111, 68),
                                (561, 12, 118, 96), (595, 5, 122, 109)):
        x = 500-depth
        high += 64
        if side > 0:
            high += np.interp(y, [249, 380, 421, 467, 520, 561, 595], [0, 6, 8, 6, 6, 7, 6])
            x -= np.interp(y, [249, 420, 520, 561, 595], [0, 1, 4, 7, 5])
        low += 64
        rows.append([(side*u, max(y, door.wall_land(z)+3+(y-249)*.45), z) for u,z in (
            (505, high), (x+8, high), (x+3, high-1), (x, high-6),
            (x+depth*.30, low+min(5, .25*(high-low))), (x+depth*.42, low), (505, low))])
    section(part("DoorTrim", "KickPanel"), .001*np.array(rows))
    for y, z in ((.418, .161), (.388, .157)):
        cup(part, [side*.478, y, z + (.0067 if side > 0 else 0)], Z)
    cup(part, [side*.482, .282, .015], -side*X)
    joint = .001*np.array([(side*x, door.front(z)+6.5, z) for x,z in (
        (502, door.crown), (502, 211), (502, 91), (496, -35), (482, -180),
        (466, -336), (465, door.bottom))])
    # Close the hinge-side channel behind the removable welt. The free
    # flange turns outboard towards the door rebate without riding on it.
    returns = []
    for x, y, z in joint:
        returns.append([(x, y + .001, z), (side*.533, y + .001, z),
                        (side*.533, y - .021, z), (side*.526, y - .021, z),
                        (side*.526, y - .005, z), (x, y - .005, z)])
    section(part("WindowTaupe", "HingeStile"), np.asarray(returns))
    # Short return tucked behind the ledge. The inner face ends under
    # the post flange while the outer edge meets the door seal land.
    shoulder = []
    for y, z in ((door.head + 2, 309), (263, 311), (298, 310), (316, 305)):
        # Inner edge follows the kick wall, outer roll seats under
        # the fixed jamb. Keep the return inside the closed leaf.
        rebate = 1000*to_survey([0., .001*y, .001*z])[2]
        shoulder.append([(side*x, y, h) for x, h in (
            (511, 271), (511, z-7), (516, z), (529, rebate),
            (531, rebate-4), (531, 271))])
    section(part("DoorTrim", "KickReturn"), .001*np.array(shoulder))
    toe = []
    for y, x, z in ((268, 463, -355), (278, 461, -336), (288, 463, -317), (296, 465, -315), (310, 456, -310),
                    (336, 449, -305), (355, 446, -305)):
        toe.append([(side*u, y, h) for u,h in [(x, z), (x+2, z-10), (x, -375),
                    (x-5, -393), (x+6, -396), (485, -381), (492, z)]])
    section(part("DoorTrim", "JambToe"), .001*np.array(toe))
    part("WindowTaupe").sweep(joint, 1., X, section=rounded(.012, .012, .004, 3))
    part("Retainer", "HingeBead").sweep(joint-.003*Y, .0022, X, 7)


def kick_plate(part, side):
    """Hard kick plate behind each map pocket with a rolled front corner."""
    plate = []
    # The blue facing stops short of the firewall. The grey backing
    # follows the footwell to the bulkhead behind it (0409).
    end = 966 if side > 0 else 1005
    for y in (350, 425, 485, 578, 612, 614, 650, 705, 740, 810, 882, 942, end):
        x = np.interp(y, [350, 580, 720, 830, 1005], [453, 458, 456, 441, 397])
        foot = np.interp(y, [350, 575, 700, 845, 1005], [446, 435, 417, 400, 329])
        top = np.interp(y, [350, 565, 614, 660, 930, 1005],
                        [-230, -211, -205, -169, -117, -144] if side < 0 else
                        [-219, -203, -176, -166, -153, -156])
        if side < 0:
            # Roll behind the second clear sleeve, then into the pedal well.
            foot = np.interp(y, [350, 690, 845, 942, 1005], [444, 435, 426, 421, 400])
            x = max(x, foot+2)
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
        if side < 0 and y == 617:
            x, z = 457, -221
        retaining_screw(part, .001*np.array([side*x, y, z+64]), -side*X, .003)


def map_pocket(part):
    """0395 and 0398. The forward eye is at (417, 673, -186) on the fixed side."""
    anchors = np.array([
            (431,433,-215, 440,441,-414), (421,448,-211, 430,453,-413),
            (411,486,-204, 424,502,-395), (413,548,-205, 421,575,-398),
            (414,610,-206, 418,650,-401), (419,663,-205, 415,721,-404),
            (418,675,-187, 416,747,-407), (430,692,-186, 424,754,-406)])
    rows = []
    # Bias-cut hide gathers in diagonal folds under the eyelets. Let
    # the face fall slack towards the middle but tension the rolled hem.
    anchors[:, [2,5]] += round(1000*FLOOR+461)
    courses = catmull_rom(anchors, 4)
    for j, row in enumerate(courses):
        top, base = row[:3], row[3:]
        t = j / (len(courses)-1)
        face = []
        for u in (0., .022, .055, .095, .123, .14, *np.linspace(.19, 1., 14)):
            a, b, c = top*(1-u) + base*u
            soft = np.sin(np.pi*t)
            line = np.exp(-((u-.10-1.54*t)/.070)**2)
            ridge = np.exp(-((u-.185-1.54*t)/.114)**2)
            pull = np.exp(-((u-2.9*(1-t))/.082)**2)
            ripple = 9.6*line - 12.4*ridge + 6.4*pull
            fullness = 10*np.sin(np.pi*u) + 3.3*np.exp(-((u-.055)/.046)**2)
            x = a - fullness*soft + ripple*np.sin(np.pi*u)**.45
            face.append([x, b, c-6*soft*(1-u)])
        rows.append(face)
    skin = .001*np.array(rows)
    # Match diagonals on both faces so the lining cannot pierce a deep fold.
    flap = part("Pocket", "MapPockets")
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
    hem.sweep(skin[:,0], 1., Z, section=rounded(.009,.008,.0035,3))
    hem.sweep(skin[:,4], .00125, X, 6)
    hem.sweep(skin[:,-2], .0014, X, 6)
    # Side folds return to the board, leaving the mouth open.
    for end in skin[[0,-1]]:
        hem.sweep(end+.0125*X, 1., X, section=rounded(.025,.004,.0018,2))
    for x,y,z in ((417,673,-186), (432,445,-215), (438,444,-404), (418,734,-404)):
        stud = .001*np.array([x,y,z+461]) + FLOOR*Z
        hem.box(stud+.0056*X, (.011, .029, .023), .009, 3, AXES, .002)
        part("Alloy").revolve(stud,-X,[(-.002,.008), (0,.008), (.002,.006)],18)
        part("Brass").bar(stud-.002*X, stud-.003*X, .0036, 14)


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
        pull(leaf, side, door)
    map_pocket(part)


def upholstery(leaf, side, door):
    """One pressed card per leaf. Keep the fixed half of the jamb on the fuselage."""
    # Rounded lower corners, parting line behind the post and flush lands
    # beneath the window seal. The kick plate stays forward of this seam.
    cards, ledge, welt = [], [], []
    for y, bottom in [(-544, -311), (-541, -330), (-533, -350), (-519, -362),
                      (-495, -365), (-450, -367), (-350, -368), (-215, -368),
                      (-90, -368), (0, -368), (86, -368), (152, -368), (190, -368),
                      (205, -367), (216, -364), (224, -358), (228, -350), (229, -339)]:
        # Lower leading edge inclines forward under the latch. Both faces
        # lie above the threshold when the door swings outward.
        crown = door.crown
        bottom += door.bottom+368
        seam = np.interp(y, [-544, -375, 70, 229], [194, 207, 217, 211])

        seam += door.crown - 266

        def at(x, z):
            rake = np.interp(y, [-544, -280, 0, 229], [0, 4, 19, 55])
            taper = np.interp(z, [bottom, -220, -50, seam], [16, 7, 0, 0])
            # Leave a landing for the 3.8 mm welt below the fixed
            # jamb bead. The turned corner must clear it at first opening.
            edge = door.along(y) + rake*(seam-z)/(seam-bottom) - 6*np.clip((y-190)/39, 0, 1)
            if y == 229:
                edge = door.front(z) - 6
            return (side*(x-taper), edge, z)
        face = [at(x,z) for x,z in (
            (511, bottom), (505, bottom+1), (501, bottom+4),
            (499, bottom+10), (499, bottom+20), (501, -184), (503, -174),
            (502, -169), (501, -164), (498, -103), (500, 39), (503, 99),
            (502, seam-21), (501.65, seam-11), (504, seam-7), (504, seam+9))]
        back = [at(519, seam+9), at(522, 99), at(522, -174), at(519, bottom)]
        cards.append(face+back)
        welt.append(at(500, bottom+6))
        if y == -544:
            aft = [at(501, h) for h in (seam-6, 86, -80, -180, -240, -290)]
        if y == 229:
            front = [at(501, h) for h in (-315, -260, -215, -180, -80, 80, seam-6)]
        ledge.append([(side*x, door.along(y) - 6*np.clip((y-190)/39, 0, 1), z) for x,z in (
            (521, seam-9), (505, seam-9), (501.65, seam-5), (501.65, seam+6),
            (501.65, crown-8), (503, crown-3), (510, crown), (542, crown), (542, seam))])
    section(leaf("DoorTrim", "DoorCards"), .001*np.array(cards))
    cord = .001*np.array(aft + welt + front + [row[1] for row in ledge[-4:2:-1]])
    # Roll the welt around a radius larger than the cord diameter.
    inset = .18*(np.roll(cord,1,axis=0)-cord)
    outset = .18*(np.roll(cord,-1,axis=0)-cord)
    turn = np.stack((cord+inset,cord+outset),axis=1).reshape(-1,3)
    leaf("DoorTrim", "DoorCards").sweep(turn, .0038, X, 8, closed=True)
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
    section(leaf("DoorTrim", "WindowLedge"), .001*np.array(ledge))
    for y,z in ((.196,.179),(.204,-.055),(-.456,.182),(-.462,-.11),(.16,-.337)):
        x = np.interp(z, [-.337, -.22, -.05, .1, .18], [.484, .494, .501, .503, .502])
        cup(leaf, [side*x, .001*door.along(1000*y), z+.001*(door.bottom+368)], -side*X)


def pull(leaf, side, door):
    """Turned upper lip of the arm rest around the latch recess in 0399."""
    shelf = []
    for y, x, high, low in (
            (-519, 484, 55, 28), (-489, 478, 55, 34), (-375, 466, 61, 25),
            (-196, 457, 69, 11), (-121, 450, 72, 4), (-96, 448, 73, 1),
            (-86, 447, 68, 0), (23, 444, 69, -9), (120, 440, 70, -17),
            (169, 440, 70, -20), (184, 446, 75, -22), (208, 465, 87, -23),
            (225, 474, 91, -24), (232, 483, 85, -20)):
        shelf.append([(side*a, door.along(y), z+door.crown-238) for a,z in (
            (509, high), (x+12, high), (x+5, high-1), (x+1, high-5),
            (x, high-11), (x+4, high-16), (x+9, high-18),
            (x+11, low+7), (x+17, low+1), (x+21, low), (509, low))])
    section(leaf("DoorTrim", "Armrest"), .001*np.array(shelf))
    latch = .001*door.along(193)
    h = .001*(door.crown-159)
    leaf("WindowTaupe").box((side*.493, latch-.054, h+.001), (.153, .015, .031), .013, 4, AXES, .003)
    leaf("HardRubber").box((side*.483, latch-.054, h+.002), (.146, .007, .016), .007, 4, AXES, .002)
    leaf("BluedSteel").bar((side*.492, latch-.105, h+.002), (side*.443, latch-.018, h+.002), .007, 14)
    leaf("Yoke", "Latch").box((side*.434, latch, h), (.053, .027, .027), .010, 4, AXES, .005)
    # Shallow return below the armrest. The lower side of the slip pocket
    # is let into the card, with a rolled lip along the visible edge.
    pocket = []
    for y, depth in ((-488, -4), (-484, 0), (-461, 15), (-350, 18),
                     (-120, 20), (105, 15), (161, 3), (170, -4)):
        pocket.append([(side*x,door.along(y), z+door.bottom+368) for x,z in (
            (493-depth,-174), (493-depth,-181), (484,-326), (487,-337),
            (491,-333), (497-depth,-181), (497-depth,-174))])
    section(leaf("DoorTrim", "LowerPocket"), .001*np.array(pocket))
    leaf("DoorTrim", "LowerWelt").sweep(.001*np.array(pocket)[:,0], .0032, Z, 8)


def half_width(y):
    """Finished clear half-breadth between the bulkhead and baggage trim."""
    return np.interp(y, [-1.334, station(90), -1.019, station(73), station(65.33), -.606],
                     [.42545, .4445, .466, .48895, .47625, .47625])


def insert_edge(y):
    """Upper and lower stitch lines of the 0400 triangular insert."""
    t = (y+.987)/.326
    lo = .115 - .006*t
    return lo, lo + .010 + .096*np.sin(1.49*t)*np.clip((-.661-y)/.028, 0., 1.)


def inlay(mesh, side):
    """Broken rosettes with exposed cloth centres, on the canted quarter insert."""
    rng = np.random.default_rng(400)
    for i in range(29):
        for j in range(10):
            y = -.966 + .0107*i + .005*(j % 2) + rng.uniform(-.0015,.0015)
            lo, hi = insert_edge(y)
            z = lo + .008 + j*.010 + rng.uniform(-.001,.001)
            if z > hi-.0055:
                continue
            start = rng.uniform(-np.pi, np.pi)
            theta = np.linspace(start,start+rng.uniform(4.4,6.2),8)
            r = rng.uniform(.0036,.0055,len(theta))
            # Each broken ring is one ribbon of dark yarn. The
            # section narrows at the ends of the crescent.
            loops = []
            for a, b in ((1.,.0003),(.44,.0003),(.44,-.0003),(1.,-.0003)):
                course = y + a*r*np.cos(theta)
                loops.append(np.column_stack((side*(half_width(course)-.00945+b),
                                              course,z+a*r*np.sin(theta))))
            section(mesh, np.stack(loops,axis=1))


def quarter_panel(part, side):
    """Lower side moulding and elbow recess, measured at the welt in 0400."""
    wall = []
    for y, foot, low, rim in ((-1.334, .359, -.310, .294), (station(90), .385, -.325, .294),
                              (-1.019, .435, -.406, .255), (-.907, .451, -.419, .248),
                              (station(73), .460, -.428, .249), (-.685, .456, -.427, .251),
                              (-.606, .455, -.424, .251)):
        x = half_width(y)
        low = carpet(y) + .004
        wall.append([(side*u, y, v) for u, v in (
            (foot+.014, low), (foot, low), (foot, low+.024), (x-.009, -.118),
            (x-.003, -.047), (x, .042), (x, rim-.008), (x+.003, rim-.002),
            (x+.009, rim), (x+.016, rim), (x+.016, -.035), (x+.008, -.118))])
    section(part("Liner"), wall)
    lip = []
    for y in np.linspace(-1.081, -.612, 25):
        u, v = rounded(.017, .013, .005, 3).T
        z = -.032 - .230*((y+.61)/.46)**2
        lip.append([side*(half_width(y)-.008), y, z]+np.outer(u, X)-np.outer(v, Z))
    part("Liner", "PocketFold").loft(lip)
    loops, shelf = [], []
    for y in np.linspace(-.987, -.661, 21):
        lo, hi = insert_edge(y)
        u, v = rounded(.010, hi-lo, .004, 3).T
        loops.append([side*(half_width(y)-.004), y, (lo+hi)/2]+np.outer(u, X)-np.outer(v, Z))
        u, v = rounded(.055, .031, .010, 3).T
        shelf.append([side*(half_width(y)-.020), y, lo-.016]+np.outer(u, X)-np.outer(v, Z))
    part("Textile", "QuarterInsert").loft(loops)
    inlay(part("InlayYarn", "YarnEnds/Weave"), side)
    part("WindowTaupe", "ArmShelf").loft(shelf)
    for y in (-.667, -.698):
        p = np.array([side*(half_width(y)-.021), y, insert_edge(y)[0]-.0005])
        part("Alloy").revolve(p, Z, [(-.004, .010), (.003, .010), (.005, .008)], 20)
        part("Brushed").bar(p+.005*Z, p+.0056*Z, .006, 16)
