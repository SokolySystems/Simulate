"""172S flap cover and two independent slots. IPC 27-50-00 Fig 02, MM 27-51-00.

The 0560027-8 cover applies to S8050. The 1.016 mm detent behind it
is item 31. The grip dimensions are from IMG_0396, 0409, 0412 and 0072.
All parts receive the switch bank installation once, after assembly.
"""

import numpy as np

from skin_mesh import grid, patch
from drive import recessed
from surfaces import X, Y, Z, rounded, triangles

FACE = .59302
TOP = -.05655
EXTRA = .0089


def ring(x, y, z, w, h, radius, n=4):
    """Round-cornered opening, all dimensions in millimetres."""
    u, v = rounded(w,h,radius,n).T
    return .001*np.column_stack([x+u,np.full_like(u,y),z+v])


def switch_bank(panel, loops):
    """Form the front of the bank with a real well instead of closing behind the lever."""
    rows = np.array(loops)
    for start in (0,2):
        grid(panel, rows[:,start:start+2])
    cap = triangles(np.array([0]), np.array([1]), np.array([2]), np.array([3]))
    panel.add(rows[0],cap[:,::-1])
    panel.add(rows[-1],cap)
    # Front station 145–200 mm straddles both slots. Preserve the
    # identical edge vertices and normals elsewhere on the front rail.
    left, = np.flatnonzero(np.isclose(rows[:,0,0],.145))
    grid(panel, rows[:left+1,[3,0]])
    grid(panel, rows[left+1:,[3,0]])
    window = ring(177.34,595.,-74.12,23.6,46.,2.3)
    panel_face = np.vstack([rows[left,[3,0]], rows[left+1,[0,3]]])
    patch(panel, panel_face, [window], axes=(0,2))
    back = window+.034*Y
    grid(panel, [window,back],wrap=True)
    # The opening continues into the real bracket. Never seal the pivots
    # behind the switch bank with a polygon through both shafts.
    grid(panel, rows[:left+1,[1,2]])
    grid(panel, rows[left+1:,[1,2]])
    rear = np.vstack([rows[left,[2,1]], rows[left+1,[1,2]]])
    patch(panel,rear,[back],axes=(0,2),flip=True)


def arm_slot(y):
    """The detent side necks inward below 10 degrees. The opposite edge is straight."""
    profile = [(186.14,-54.92),(185.84,-53.67),(184.93,-53.21),(178.62,-53.19),
               (177.93,-53.82),(177.86,-54.57),(177.86,-72.68),(178.33,-75.6),
               (178.74,-75.79),(179.39,-77.12),(179.86,-79.4),(180.61,-85.21),
               (181.55,-92.11),(182.05,-93.6),(182.73,-94.71),(184.19,-95.04),
               (185.24,-94.81),(185.98,-94.24),(186.14,-93.54)]
    return .001*np.array([[x,y,z] for x,z in profile])


def cover(part):
    """Embossed lip, rolled recess and discoloured steel screws."""
    plate = part("GateMetal","FlapCover")
    outline = ring(177.97,593.02,-74.60,47.23,61.33,2.43)
    inner = ring(170.12,593.02,-73.255,3.94,37.41,1.94,6)
    outer = arm_slot(593.02)
    apertures = [inner,outer]
    back = .00122*Y
    rim = [outline, ring(177.97,593.24,-74.6,48.31,62.41,2.97),
           ring(177.97,593.57,-74.6,48.71,62.81,3.17), outline+back]
    patch(plate,outline,apertures,axes=(0,2),chart_scale=100.)
    grid(plate,rim,wrap=True,reverse=True)
    for edge in apertures:
        grid(plate,[edge,edge+back],wrap=True)
    patch(plate,outline+back,[a+back for a in apertures],axes=(0,2),flip=True,chart_scale=100.)
    # The inner guide and slot bottom are visible with the handle UP.
    well = part("HardRubber","GateWell")
    for x,w in ((.17509,.00525),(.16653,.00084)):
        well.box((x,.616,-.07412),(w,.0137,.0448),.00039,2)
    # Behind the pointer the amber edge is visible obliquely in 0409.
    part("Cadmium","GateGuide").box((.16612,.614,-.0794),(.0025,.004,.0236),.001,2)
    # Two ends visible under the right overhang in 0072. Their unseen
    # attachment is approximated. Keep the sliding shaft unobstructed.
    for z, depth in ((-.05858,.6072),(-.06488,.6074)):
        part("Cadmium","GateStops").revolve(np.array([.18534,depth,z]), X,
            [(-.00024,.00094),(0.,.00139),(.0038,.00142)],14,seated=True)
    part("FlexNickel","GateReturn").box((.18845,.60535,-.074),(.00117,.02153,.04),.00051,2)
    panel = part("FlexNickel","Detent")
    sides = []
    for z,x in ((-82.,180.24),(-75.,180.15),(-70.,179.87),(-67.,179.22),
                (-63.,178.33),(-59.,178.09),(-54.,178.05)):
        sides.append(.001*np.array([[x,594.52,z],[x+1.016,594.52,z],
                                     [x+1.016,603.,z],[x,603.,z]]))
    panel.loft(sides)
    for x,z,angle,metal in ((159.72,-49.73,.73,"ClipScrews"),(196.13,-49.73,.41,"ClipScrews"),
                            (159.72,-100.97,.12,"Oxide"),(196.13,-100.97,.56,"Tarnish")):
        p = .001*np.array([x,593.16,z])
        recessed(part, p, angle, .00331, metal, "Gate"+metal)
        part("FlexNickel","GateSeat/Washer").revolve(p, -Y,
            [(-.001,.00341),(.00071,.00366),(.00103,.00329)],16,seated=True)
    for x,z,u,v in ((185.9,-61.1,9.,-.7),(187.,-61.4,4.35,-.87),(185.9,-64.6,1.76,-.54),
                    (170.4,-92.,.94,.05),(181.7,-90.4,-.59,4.52),(159.5,-55.,2.1,4.14)):
        p = .001*np.array([x,592.99,z])
        part("Alloy","GateWear").bar(p,p+.001*(u*X+v*Z),.000156,5,tip=.000041)


def scale(assembly, part, fascia, step):
    """Blue and white speed ranges and the fine vertical silk screen in 0409 and 0072."""
    for i in range(4):
        z = TOP - (i*step + EXTRA if i else 0.)
        x = .16533 if i == 0 else .16457
        assembly.display(fascia+f"/Placards/Flap{i}",(x,FACE-.00018,z),
                         .00493 if i==0 else .00657,.0041,f"{10*i}°")
        part("Ivory","Ticks").box((.16349 if i==0 else .16135,FACE-.00022,z-.00028),
                                   (.00051,.00024,.00033))
    for text,z,h in (("WING",-.06372,.01526),("FLAPS",-.0896,.0186)):
        assembly.display(fascia+"/Placards/"+text,(.15982,FACE-.00018,z),.00376,h,"\n".join(text))
    # The lower speed scale flares exactly to the left edge of the dogleg.
    levels = [(z,x) for x,_,z in arm_slot(0.)[6:15]*1000.]
    rows = [.001*np.array([[172.23,592.84,z],[r-.076,592.84,z],[r-.076,593.08,z],[172.23,593.08,z]])
            for z,r in reversed([(-72.55,177.86),*levels,(-94.81,182.87)])]
    part("Ivory","GateScale").loft(rows)
    part("ScaleBlue","ArcUpper").box((.17496,.59295,-.063),(.00546,.00031,.0191))
    strokes = part("Ivory","BandNumerals")
    for z in (-.06028,-.06422):
        strokes.box((.17521,.59272,z),(.00042,.00019,.00256))
        strokes.bar((.17449,.59268,z+.00065),(.17529,.59268,z+.00134),.00021,6)
    strokes.revolve(np.array([.17507,.59279,-.06814]),-Y,[(0,.00104),(.00014,.00104),
                    (.00014,.00067),(0,.00067)],14,True)
    label = fascia+"/Placards/ArcLower"
    assembly.display(label,(.17592,.59266,-.08204),.00353,.00789,"8\n5")
    assembly.metadata[label] = "BandInk","display_surface",(),"8\n5"


def paddle(group, early):
    """A shallow wing section, centred on the threaded shaft. Old rake is for surveys."""
    shank = group("Chrome")
    shank.bar((.18338,.606,-.05655),(.18338,.5758,-.0554),.00145,16)
    shank.revolve(np.array([.18338,.586,-.05589]),-Y,[
        (.0001,.00204),(.001,.00226),(.004,.00253),(.005,.00351),(.0086,.00365)],20)
    # The visible cap is thicker at mid-chord. Leave its flat polished
    # face facing the seats and a slight bevel around the shoulder.
    rings = []
    for y, left, right, mid, thick in (
        (579.,168.39,190.98,-54.27,8.77), (578.19,167.66,191.63,-54.3,9.97),
        (577.,167.43,191.87,-54.55,9.92), (552.4,167.11,192.47,-60.58,5.56),
        (550.92,167.27,192.26,-60.94,5.11), (550.36,167.85,191.72,-61.14,4.08),
        (550.09,168.38,191.21,-61.15,3.12),
    ):
        section = []
        for x,z in ((1.,0.),(.988,.325),(.958,.56),(.71,.72),(.32,.925),(.08,1.),(-.13,.98),
                    (-.72,.735),(-.945,.629),(-.98,.50),(-.998,.258),(-1.,-.095),
                    (-.986,-.438),(-.958,-.645),(-.55,-.88),(-.12,-1.),(.07,-1.),
                    (.42,-.89),(.938,-.661),(.983,-.493),(.997,-.196)):
            section.append([(left+right+(right-left)*x)*.5,y,mid+.5*z*thick])
        rings.append(.001*np.array(section))
    blade = group("Ivory","Selector")
    blade.loft(rings)
    if early:
        # IMG_0072 shows the cap approximately level. 0395/96, 0409
        # and 0412 share a second roll, around the threaded mount.
        u = np.array([.01462,1.,-.07532])
        u /= np.linalg.norm(u)
        x,y,z = u
        skew = np.array([[0.,-z,y],[z,0.,-x],[-y,x,0.]])
        angle = -.226704
        matrix = np.eye(3)+np.sin(angle)*skew+(1.-np.cos(angle))*(skew@skew)
        origin = np.array([.17878,.581,-.05313])
        for p,n in zip(blade.points,blade.normals,strict=True):
            p[:] = (p-origin)@matrix.T+origin
            n[:] = n@matrix.T


def rockers(sensed, step):
    """Both arms pivot on one transverse bolt (IPC 27-50-00 Fig 02, MM 27-51-00 Fig 201).

    Fit a circular sweep to the marks at the depth of the face. The
    working radius is inferred from the drawing. At either stop the
    witness lies on the same plane. Rotation also tilts the exposed grip.
    """
    middle = .5*(EXTRA+3*step)
    reach = .092
    radius = np.hypot(reach,middle)
    origin = np.array([.1701, FACE+reach, TOP-middle])
    full = 2*np.arctan2(middle,reach)
    first = full/2+np.arcsin((EXTRA+step-middle)/radius)
    slope = (full-first)/20
    excess = first/10-slope
    if sensed:
        return [("flap_angle_30",origin,X,slope,False),
                ("flap_angle_10",origin,X,excess,False)]
    # MM 27-51-00 §3 A(10). At full DOWN the selector keeps the down
    # contact made. The actuator limit opens. Model .040 rad of command
    # overtravel in the spare lower slot, without overrunning the pointer.
    return [("flap_handle",origin,X,30*slope,False),
            ("flap_handle_first_third",origin,X,30*excess,False),
            ("flap_handle_last_third",origin,X,.12,False)]


def follow_up(assembly, step):
    """Drive the floating arm and its pointer from the independent follow-up."""
    needle = assembly.group("Cabin/Controls/FlapIndicator","cockpit_control",rockers(True, step))
    wire = needle("SatinNickel","Stem")
    wire.bar((.1701,.609,TOP),(.1701,.59097,TOP),.00108,14)
    needle("Ivory","Pointer").revolve(np.array([.1701,.595,TOP]),-Y,
        [(.0003,.00128),(.0018,.00128),(.0025,.00151),(.0042,.00149),
         (.0046,.00124),(.00491,.00081)],18)
    needle("Cadmium","Tip").bar((.1701,.59016,TOP),(.1701,.58996,TOP),.00065,12)


def build(assembly, part, fascia, step, early):
    """Measured detents move the commanded grip, not the feedback pointer."""
    cover(part)
    scale(assembly,part,fascia,step)
    lever = assembly.group("Cabin/Controls/Flap","cockpit_control",rockers(False, step))
    paddle(lever,early)
    follow_up(assembly,step)
