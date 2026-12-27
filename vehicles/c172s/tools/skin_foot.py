"""Installed fin cove, rudder shoe and fixed trim tab. All coordinates in metres."""

import numpy as np

from skin_mesh import Cast, grid
from skin_post import BAYS, RAKE, line, width
from surfaces import Mesh, X, Y, Z

RUD = "ControlSurfaces/Rudder/"


def fair_fin(rings):
    """Carry the actual skin to the lip, including the fastener land below the flash."""
    for row in rings:
        z = row[5, 2]
        if not .404 < z < .99:
            continue
        # In the plane normal to the pins the cove surrounds the nose
        # through the full throw. Turn the bottom into the bearing saddle.
        w = width(z)
        fade = np.interp(z, [.434, .454, .505, .756, .95], [0, 1, 1, 1, 0])
        y = line(z)
        recess = np.interp(z,[.420,.456,.533],[.35,.62,1])
        for half, sign in ((row, 1), (row[::-1], -1)):
            for i, (dx,dy) in enumerate(((.14,.082),(.53,.073),(.86,.051),
                                         (.962,.022),(.984,.005),(1,.001))):
                gain = fade if i >= 4 else fade*np.interp(z,[.508,.533],[0,1])
                half[i,:2] += gain*([sign*w*dx,y+dy*recess]-half[i,:2])
            for p in half[6:18]:
                d = p[1]-y
                t = np.interp(d,[.020,.150,.270,.430,.650],[1,1,.92,.46,0])
                tuck = np.interp(d,[0,.150,.270,.430],[0,.0065,.0044,0])
                tuck *= np.interp(z,[.52,.69],[1,0])
                p[0] += fade*t*(sign*(w+.025*d)-p[0])-sign*tuck*fade


def shoe_section(p, h):
    """Loft from the spindle pocket to the straight folded edge in 0448."""
    # Retain the as-installed sockets and drive clearance up to the crossover.
    s = np.interp(h,[.143,.27,.35,.419,.56,.82],[.270,.352,.409,.452,.560,.82])
    end = np.interp(s,[.27,.55,.58,.82],[-5.224,-5.304,-5.314,-5.372])
    if h < .4:
        p[4] = p[5]+[0,-.034,.002]
        p[4,0] *= .945
        p[3] = p[5]+[0,-.110,.018]
        p[3,0] = np.interp(h,[.152,.275,.342,.377],[.027,.032,.038,.041])
    else:
        mid,r,d = BAYS[0]
        fold = np.interp(h,[.400,.45,.505,.563],[0,1,1,0])
        # The slit has shoulders normal to the post. Its undercut wall
        # turns forward again behind the fixed return.
        w = width(h)-.006
        if abs(h-mid)<r:
            run = [.080,.041,d+.004,d,d-.001,d-.002,d-.003]
            radii = [.869,.955,.989,.956,.741,.422,0]
        else:
            run = [.080,.041,.012,-.006,-.019,-.031,-.036]
            radii = [.869,.955,1,.966,.802,.448,0]
        for j,(offset,f) in enumerate(zip(run,radii),3):
            slide = -RAKE*d*fold*np.clip((j-3)/2,0,1)
            if h < mid-r:
                offset = [.080,.045,.022,.012,.006,.003,.002][j-3]
            if h >= mid+r:
                mix = np.interp(h,[.501,.565],[1,0])
                offset += mix*([.080,.043,.024,.015,.008,.004,.003][j-3]-offset)
            p[j] = [w*f,line(h+slide)-offset,h+slide]
    # The chord stations follow a common plane all the way to the
    # trailing fold. Only the bottom edge climbs aft to meet the tab.
    for j,t in enumerate([1,.90,.46]):
        p[j] = (1-t)*p[3]+t*np.array([.00165,end,s])


def reform(assembly):
    """Work in the installed frame, before punching the spindle and cable sockets."""
    from skin_foils import foil
    origin = np.array(assembly.stage.GetPrimAtPath("/C172/ControlSurfaces/Rudder")
                      .GetAttribute("xformOp:translate").Get())
    surface = RUD+"Surface"
    rows = assembly.meshes[surface].points[0].reshape(-1,19,3)+origin
    mid,r,_ = BAYS[0]
    # Order the five adjacent sections by their uncut span station.
    # The old nose offsets had swapped two sections under the lower pin.
    edges = iter((mid-r-.001, mid-r+.001, mid, mid+r-.001, mid+r+.001))
    for row in rows:
        z = row[9,2]
        if z >= .82:
            continue
        if .435 < z < .51:
            z = next(edges)
        weight = np.interp(z,[.64,.82],[1,0])
        p = row[:10].copy()
        shoe_section(p,z)
        row[:10] += weight*(p-row[:10])
        row[10:] = row[8::-1]*[-1,1,1]
    mesh = Mesh()
    foil(mesh, rows-origin)
    assembly.meshes[surface] = mesh


def plate(mesh, profile, left, right, origin):
    """Closed aluminium sheet between two planes normal to the spindle."""
    y, z = np.asarray(profile).T
    if (right-left)*np.sum(y*np.roll(z,-1)-z*np.roll(y,-1)) < 0:
        profile = profile[::-1]
    mesh.loft([np.c_[np.full(len(profile), x), profile]*.001-origin
               for x in (left,right)])


def fittings(assembly, moving, fixed):
    """IPC 55-40-00 fig 1, tip, filler strip and non-actuated ground tab."""
    from skin_post import POST
    # 0448 puts the free edge 36 mm behind the mounting row at half height.
    # The overlap tapers towards the wick, with a rolled corner at the heel.
    outline = [(-5210,269),(-5291,553),(-5311,551),(-5349,335),
               (-5349,329),(-5347,322),(-5343,316),(-5337,312),(-5330,309)]
    plate(moving("Enamel","GroundTrimTab"),outline,-3.65,3.65,POST)
    metal = moving("OldZinc","TabFasteners")
    chart = Cast(assembly.meshes[RUD+"Surface"])
    for side in (-1,1):
        normal = side*X
        for h in np.linspace(.278,.541,7):
            point = .0036*normal + (-5.228-.272*(h-.28))*Y+h*Z-POST
            metal.bar(point,point+.0013*normal,.0034,10,tip=.0024)
        lap = np.array([[side*3.7,y,z] for y,z in
                        [(-5210,269),(-5291,553),(-5292,553),(-5211,269)]])
        grid(moving("OldZinc","TabLap"),
             np.linspace(lap[[0,3]], lap[[1,2]], 6)*.001-POST,side>0)
        # The overlap on the grey filler runs from the hinge to the tab.
        rows = []
        for t in np.linspace(0,1,23):
            # 0450 sees the filler taper to a lap at the cable socket.
            # The aft width and straight lower fold are clear in 0448.
            y = -4.810-.400*t
            z = .175+.094*t
            width = np.interp(t,[0,.13,.34,1],[.08,.52,.94,1])
            band = [chart.point(np.array([y-.282*(h-z)*t,h])-POST[1:],side,.00085)
                    for h in z+width*np.array([0,.022,.046,.063])]
            rows.append(band)
        grid(moving("HeelSheet","FootStrip"),rows,side<0)
        for t in np.linspace(.062,.936,6):
            point = chart.point(np.array([-4.855-.355*t,.235+.086*t])-POST[1:],side,.0008)
            metal.bar(point,point+.001*normal,.003,9,tip=.002)
        # Lower bearing, MM detail G. The fixed saddle cap returns around
        # the spindle. The arm follows the moving side of the cut.
        cap = [(-4694,450),(-4696,397),(-4704,386),(-4722,380),
               (-4730,381),(-4736,386),(-4744,400),(-4757,430),
               (-4767,446),(-4768,451),(-4766,455),(-4761,457)]
        plate(fixed("Enamel","BearingApron"),cap,side*61.1,side*62.3,0)
        # The saddle hem below the opening is in shadow in both 0448 and 0473.
        seat = [(-4740,393),(-4749,410),(-4764,442),(-4768,444),
                (-4763,427),(-4751,403)]
        plate(fixed("OldZinc","ApronHem"),seat,side*62.3,side*62.8,0)
        # Radius the arm behind the fixed bearing. The forward toe
        # wraps below the sleeve at the starboard and port stops.
        arm = [(-4799,353),(-4802,361),(-4804,373),(-4803,383),
               (-4800,389),(-4804,394),(-4811,394),(-4819,388),
               (-4837,370),(-4840,363),(-4839,354),(-4835,350),
               (-4827,348),(-4810,348)]
        # The backing lies at 15 mm from centre. This cheek is recessed
        # behind the torque tube in 0450, separate from the horn at the heel.
        def seat(y,z):
            return -4783+.63*(y+4799), 366+.76*(z-366)
        plate(moving("RecessSteel","BearingArm"),[seat(*p) for p in arm],15*side,20*side,POST)
        for y,h in (seat(-4811,373),seat(-4830,359)):
            pt = .020*normal+.001*(y*Y+h*Z)-POST
            moving("BrakeSteel","ArmBolts").bar(pt-.0045*normal,pt+.0006*normal,.004,8,tip=.0032)
