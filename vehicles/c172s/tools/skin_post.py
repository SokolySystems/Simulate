"""Swept spar return and control nose, in installed metres (0448, 0452 and 0473)."""

import numpy as np
from pxr import Gf
from surfaces import X, Y, Z, unit
from skin_mesh import Cast, Fasteners, grid

# 6-15-00 fig 1 and IPC 53 locate the aft bulkhead, not the skin overlap.
# Extend the line of the three visible pins to that station. The apparent
# gap runs forward of the pins by one half the depth of the middle slot.
RAKE = .489
AXIS = unit(Z-RAKE*Y)
POST = (1.10728-228.687*.0254)*Y+.314*Z
# Height on the lip, half-length in Z and cut depth in Y.
BAYS = ((.478,.022,.023), (1.140,.023,.013), (1.664,.024,.007))


def line(h):
    """Aft edge of the fixed return. Y points forward."""
    return -4.790-.489*(h-.510)


def width(h):
    """Half breadth from the common views of the cheek and rivet rows."""
    return np.interp(h,[.510,.677,1.14,1.687],[.061,.061,.050,.039])


def rolled(row, z):
    """Fold the fixed sheet back around the moving nose, leaving a hollow cove."""
    t = np.interp(z,[.05,.15,.22,1.22,1.30],[0,.72,1,1,0])
    if not t:
        return row
    h = .514+.962*z
    y = line(h)-.185-.033*z
    w = width(h)
    # Above the dorsal the two outer tangents end on the same straight edge.
    fold = [(w*.145,y+w+.014),(w*.54,y+w+.011),(w*.85,y+w*.79),
            (w-.002,y+.017),(w-.001,y+.002),(w,y+.001)]
    for i,(x,b) in enumerate(fold):
        for j,s in ((i,1),(-1-i,-1)):
            row[j,:2] += t*(np.array([s*x,b])-row[j,:2])
    return row


def stations():
    """Two shoulders on each end of the three relieved bays."""
    for h,r,_ in BAYS:
        for s in (-1,1):
            for d in (r-.001,r+.001):
                yield (h+s*d-.514)/.962


def leading(yz, height, z):
    """Roll the moving skin under the fixed edge. Recess it square to the pin."""
    h = .514+.962*z
    # Relieve the sides of the elevator spindle socket at full throw.
    yz[:,2] *= 1-.034*np.clip(1-abs(h-.369)/.054,0,1)
    t = np.interp(z,[.09,.175,.26,1.22,1.30],[0,.72,1,1,0])
    y = line(h)-.185-.033*z
    w = width(h)-.006
    for mid,r,depth in BAYS:
        if abs(h-mid)<r+.002:
            t = 1
            inset = depth if abs(h-mid)<r else 0.
            break
    else:
        inset = 0.
    if not t:
        return
    # 19 points from aft to nose to aft. The two terminal lands stay on
    # the same generators as the adjacent plain rudder sheet.
    d = np.array([.050,.024,.007,-.006,-.013,-.018,-.020])
    x = w*np.array([.91,.972,.99,.915,.72,.45,0])
    if h < .58:
        d = np.maximum(d,.010)
    if inset:
        d = np.array([.050,.032,inset+.003,inset,inset-.002,inset-.003,inset-.004])
        x = w*np.array([.91,.95,.98,.91,.63,.38,0])
    for i in range(7):
        for j,s in ((3+i,-1),(15-i,1)) if i!=6 else ((9,0),):
            offset = d[i]+.012*np.clip((z-1.21)/.035,0,1)
            if abs(h-mid)<r+.002:
                # A cut normal to the post turns down as it runs aft.
                # Sweep the outer and inner shoulders together. Changing the
                # sweep across a 2 mm shoulder turned the fold back on itself.
                sweep = depth if mid == 1.140 else np.clip(offset, 0, depth)
                slide = -RAKE*sweep*min(1,i/2)
                height[j] += slide/.962
                offset -= (.489+.033/.962)*slide
            yz[j,1:] += t*(np.array([y-offset,s*x[i]])-yz[j,1:])


def install(assembly):
    """Express the finished drawing in the through-pin frame, preserving the channel."""
    node = assembly.stage.GetPrimAtPath("/C172/ControlSurfaces/Rudder")
    origin = node.GetAttribute("xformOp:translate")
    delta = np.array(origin.Get())-POST
    for key,mesh in assembly.meshes.items():
        if key.startswith("ControlSurfaces/Rudder/"):
            mesh.points = [p+delta for p in mesh.points]
    origin.Set(Gf.Vec3d(*POST))
    node.GetAttribute("sim:hingeAxis").Set(Gf.Vec3d(*AXIS))
    fixed = assembly.group("Airframe/TailServices", "cabin_exterior")
    moving = assembly.group("ControlSurfaces/Rudder","rudder")
    # The cap wraps behind the trailing edge above the lap (0452).
    # The short step disappears into the socket of the tail lamp.
    from skin_foot import plate
    plate(moving("Enamel", "LampJoggle"),
          [(-5664,1774),(-5679,1774),(-5685,1793),(-5689,1795),
           (-5694,1822),(-5667,1822)], -2.9, 2.9, POST)
    moving("Seam","CapSeam").bar(-POST-5.679*Y+1.774*Z- .003*X,
                                   -POST-5.679*Y+1.774*Z+ .003*X, .00068, 6)
    arm = fixed("Forging")
    pins = fixed("Brushed")
    for h,r,depth in BAYS:
        pin = POST+(h-POST[2]-.003)*AXIS/AXIS[2]
        pins.bar(pin-.010*AXIS,pin+.010*AXIS,.005,14)
        for t in (-.004,.004):
            centre = pin+t*AXIS
            arm.box(centre+.018*unit(Y+RAKE*Z),(.017,.047,.0027),.001,2,(X,unit(Y+RAKE*Z),AXIS))
        for s in (-1,1):
            # Return the sheet under each shoulder. Keep the shadow the
            # width of the opening when the nose rolls clear at full throw.
            inset = s*(width(h)-.013)*X
            # Turn the near edge of the liner under the lip. 0452
            # sees the middle bay obliquely when the rudder is over.
            throat = depth - (.0009 if r == .023 else .0001 if r == .024 else 0.)
            for lo,hi,start,end in (
                (-.012,0.,-r-.012,r+.012), (throat,depth+.012,-r-.012,r+.012),
                (0.,throat,-r-.012,-r), (0.,throat,r,r+.012), (0.,throat,-r,r),
            ):
                rows = [[inset+(line(v)-d)*Y+(v-RAKE*d)*Z for d in (lo,hi)]
                        for v in (h+start,h+end)]
                backing = lo == 0 and hi == throat and start == -r
                sheet = moving("WellShadow","SlotBack") if backing else moving("Enamel","BayReturn")
                grid(sheet, np.array(rows)-POST, s>0)
            for dh in (-.003,.003):
                point = pin+dh*AXIS
                arm.bar(point+s*.009*X,point+s*.012*X,.0018,8)
                # The two thin returns belong to the rudder side of the
                # bearing. Seat them on the liner and carry them with it.
                p = inset+s*.001*X+line(h)*Y+h*Z+dh*AXIS-POST
                moving("DullAlloy", "BayWeb").bar(p,p-depth*(Y+RAKE*Z),.0014,8)
    from skin_foot import fittings
    fittings(assembly, moving, fixed)
    cheeks(assembly, fixed, moving)


def cheeks(assembly, fixed, moving):
    """Dark return visible under the folded edge and fasteners flanking the cut."""
    fin = Cast(assembly.meshes["Airframe/Fin"])
    rudder = Cast(assembly.meshes["ControlSurfaces/Rudder/Surface"])
    from surfaces import Mesh
    def seat_row(path, chart, slots, fixed):
        sheet = assembly.meshes[path]
        points = np.vstack(sheet.points).reshape(-1,25,3)
        normals = np.vstack(sheet.normals).reshape(points.shape)
        for j,h in slots:
            # 0448,0452. The aft row draws in towards the post near the tip.
            d = np.interp(h,[.64,1.05,1.18,1.68],[.049,.031,.027,.018])
            if side > 0:
                d -= .005
            v = np.array([line(h),h])
            if fixed:
                v[0] += .035 if abs(h-1.163)<.001 else .012
            else:
                v -= POST[1:]
                v[0] -= d
            tmp = Mesh()
            Fasteners(tmp).head(*chart.seat(v,side))
            points[j], normals[j] = tmp.points[0], tmp.normals[0]
        sheet.points, sheet.normals = [points.reshape(-1,3)], [normals.reshape(-1,3)]

    for side in (-1,1):
        rows = []
        for h in np.linspace(.496,1.687,49):
            rows.append([[side*(width(h)-dx),line(h)+dy,h] for dx,dy in
                         ((.002,.002),(.002,-.0007),(.003,-.0013))])
        grid(fixed("DoorSeal","HingeHem"),rows,side>0)
        for h,r,d in BAYS[1:]:
            for offset in (-.004,.014):
                t = h+offset
                p,n = fin.seat((line(t)+.010,t),side)
                Fasteners(fixed("Rivet","SparButtons")).head(p,n)
        ids = np.arange(16,46)+(47 if side>0 else 0)
        heights = np.interp(np.arange(len(ids)),[0,12,13,14,15,16,17,18,27,28,29],
                            [.673,1.043,1.079,1.113,1.145,1.180,1.214,1.248,
                             1.635,1.669,1.687])
        seat_row("ControlSurfaces/Rudder/Pressings", rudder, zip(ids, heights), False)
        # Match the original 26-head fin row by its installed station and
        # side so revisions to the horizontal tail do not change indexing.
        name = "Airframe/Rivets/Tail"
        points = np.vstack(assembly.meshes[name].points).reshape(-1,25,3).mean(1)
        slots = []
        for j,(x,y,h) in enumerate(points):
            if side*x > 0 and .754 < h < 1.672 and .056 < y-line(h) < .100:
                # Preserve the pitch break immediately above the middle bay.
                h = np.interp(h,[1.122,1.168,1.214,1.259,1.624,1.670],
                              [1.122,1.163 if side<0 else 1.199,1.242,1.284,1.619,1.670]) if h>1.122 else h
                slots.append((j,h))
        seat_row(name,fin,slots,True)
