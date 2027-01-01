"""Right elevator tab control, IPC 55-20-00 Fig 01 A, MM 27-31-00.

The pin, bearing and folded steel channel are in the installed elevator
frame. Relative eye positions, channel gauge, bearing dimensions and
screw dimensions are inferred. The actuator end lies on the elevator axis
at zero trim. Internal hardware is separate from the flight mesh.
"""
import numpy as np
from skin_mesh import Cast, patch, grid
from surfaces import X, Y, Z, unit

ROOT = "ControlSurfaces/Elevator"
TAB = ROOT+"/TrimTab"
AFT = np.array([.51125,-.38415,-.039])
FORWARD = AFT[0]*X
REACH = np.linalg.norm(FORWARD-AFT)
SCREW_END = .072


def ears(mesh, center, along, up, outline, x0, x1, bore, second=None):
    """Stamped cheek in the spanwise plane. Preserve an open bearing seat."""
    rim = center + .001*np.asarray(outline) @ np.stack((along,up))
    theta = np.linspace(0,2*np.pi,19)[:-1]
    hole = center + bore*(np.outer(np.cos(theta),along)+np.outer(np.sin(theta),up))
    uv = np.stack((along,up),axis=1)
    a,b = .001*x0*X,.001*x1*X
    holes = [hole] if second is None else [hole,hole+(second-center)]
    for offset,flip in [(a,True),(b,False)]:
        patch(mesh, rim+offset, [h+offset for h in holes], axes=uv, flip=flip)
    signed = np.cross(rim-center,np.roll(rim-center,-1,axis=0))@X
    grid(mesh,[rim+a,rim+b],wrap=True,reverse=signed.sum()<0)
    for h in holes:
        grid(mesh,[h+a,h+b],wrap=True,reverse=True)


def arc(radius, start, stop, n):
    return [(radius*np.cos(a),radius*np.sin(a)) for a in np.linspace(start,stop,n)]


def horn(assembly, tab):
    """0334128-3 with S3895-1 at the fitted lower sheet."""
    skin = Cast(assembly.meshes[TAB+"/Surface"],2)
    foot = tab("Enamel","HornBase")
    # The return flange is bedded against the local fluted skin.
    row = []
    for y in [-.404,-.397,-.389,-.381,-.373,-.367]:
        cross = []
        for x in [.5018,.506,.51125,.5165,.521]:
            cross.append(skin.point((x,y),-1))
        row.append(cross)
    row=np.array(row)
    grid(foot,row-.0014*Z,reverse=True)
    for edge in [row[0], row[-1,::-1],row[::-1,0],row[:,-1]]:
        grid(foot,[edge,edge-.0014*Z])
    # The horn rises to the underside of this pad, below the hinge leaves.
    rim = [*arc(7.05,np.pi,2*np.pi,11),(9.,19.),(15.,33.)]
    for y in (-368,-374,-384,-394,-402):
        z = skin.point((AFT[0],.001*y),-1)[2]-.0014
        rim.append((y-1000*AFT[1],1000*(z-AFT[2])))
    rim.extend([(-16.,32.),(-10.,13.)])
    ears(tab("Forging","Horn"),AFT,Y,Z,rim,-2.45,2.45,.0051)
    # Spherical seat. The outer race turns with the horn, the inner
    # race with the channel pin. The hinge is swept in the fitted frame.
    outer=np.array([-2.43,2.43])
    seat=np.linspace(2.43,-2.43,7)
    shell=[(x,5.06) for x in outer]+[(x,np.sqrt(4.53**2-x*x)) for x in seat]
    tab("Brushed","Bearing").revolve(AFT,X,np.array(shell)*.001,22,True)


def bearing(link,center):
    ball=[(x,np.sqrt(4.39**2-x*x)) for x in np.linspace(-3.42,3.42,9)]
    ball.extend([(3.42,2.48),(-3.42,2.48)])
    link("Chrome","TrimBall").revolve(center,X,np.array(ball)*.001,22,True)


def drilled(pin,direction,up,center):
    """AN3 shank with a real transverse bore through the threaded end."""
    r=.00238
    x0,x1=-.00643,.01254
    theta=np.linspace(0,2*np.pi,19)[:-1]
    u,v=.00075*np.cos(theta),.00075*np.sin(theta)
    holes=[]
    for side in [-1,1]:
        w=np.sin(np.linspace(-np.pi/2,np.pi/2,13))*r
        def point(x,y):
            return center+np.outer(x,X)+np.outer(y,direction)+side*np.outer(np.sqrt(r*r-y*y),up)
        rim=np.vstack((point(np.full_like(w,x1),w),point(np.full_like(w,x0),w[::-1])))
        hole=point(.01022+u,v)
        holes.append(hole)
        patch(pin,rim,[hole],axes=np.stack((X,direction),axis=1),flip=side<0)
    grid(pin,holes,wrap=True,reverse=True)
    angle=np.arange(24)*np.pi/12
    ring=center+r*(np.outer(np.cos(angle),direction)+np.outer(np.sin(angle),up))
    pin.cap(ring+x1*X)
    pin.cap(ring[::-1]+x0*X)


def channel(link):
    """2432003-1. The web stops short of the bearing. The cheeks form a fork."""
    direction=unit(FORWARD-AFT)
    up=np.cross(X,direction)
    mesh=link("WhitePaint","TrimPushrod")
    length=REACH*1000
    steps=np.linspace(18.,length-18.,11)
    side=[*arc(5.5,.5*np.pi,1.5*np.pi,10),*((v,-5.3) for v in steps),
          *((length+y,z) for y,z in arc(5.5,-.5*np.pi,.5*np.pi,10)),
          *((v,4.1) for v in steps[::-1])]
    for lo,hi in [(-5.45,-4.18),(4.18,5.45)]:
        ears(mesh,AFT,direction,up,side,lo,hi,.00249,FORWARD)
    web=np.array([-.00418*X,.00418*X])
    rows=np.array([AFT+.001*v*direction+web for v in steps])
    upper,lower=rows-.00406*up,rows-.00530*up
    grid(mesh,upper)
    grid(mesh,lower,reverse=True)
    grid(mesh,[lower[0],upper[0]])
    grid(mesh,[upper[-1],lower[-1]])
    for center in (AFT,FORWARD):
        clevis(link,center,direction,up)


def clevis(link,center,direction,up):
    # AN3-6, two washers, MS17825-3 nut and MS24665-132 cotter.
    pin=link("Chrome","ClevisPin")
    bearing(link,center)
    drilled(pin,direction,up,center)
    pin.bar(center-.00924*X,center-.00643*X,.00448,6)
    cad=link("Cadmium","ClevisNut")
    for s in (-1,1):
        cad.revolve(center,s*X,[(.00545,.00475),(.00643,.00475),
            (.00643,.00245),(.00545,.00245)],18,True)
    ears(cad,center,direction,up,arc(4.45,0,2*np.pi,7)[:-1],6.43,9.50,.00247)
    for j in range(6):
        az=(j+.5)*np.pi/3
        radial=np.cos(az)*up+np.sin(az)*direction
        cad.box(center+.01027*X+.00323*radial,(.00154,.00215,.0014),
                .00017,1,(X,radial,np.cross(X,radial)))
    ring=center+.01022*X
    pin.sweep([ring+.00451*up,ring+.0057*up+.00093*X,ring+.00678*up,
               ring+.00572*up-.00093*X,ring+.00451*up],.00039,direction,7)
    for s in (-1,1):
        pin.sweep([ring+.00451*up+s*.00032*X,ring+.0029*up+s*.00032*X,
            ring-.0046*up+s*.00032*X,ring-.0051*up+s*.0017*X],.00029,direction,6)


def slide(socket):
    """0310362-5. The shank disappears behind the fixed guide at both stops."""
    place=socket("Forging","TrimEye")
    place.revolve(FORWARD,X,[(-.0025,.0078),(.0025,.0078),
                  (.0025,.00511),(-.0025,.00511)],24,True)
    seat=[(x,np.sqrt(4.53**2-x*x)) for x in np.linspace(2.43,-2.43,7)]
    place=socket("Brushed","TrimRace")
    race=[(-2.43,5.06),(2.43,5.06)]+seat
    place.revolve(FORWARD,X,.001*np.array(race),24,True)
    shaft=socket("Chrome","TrimShaft")
    shaft.bar(FORWARD+.0078*Y,FORWARD+SCREW_END*Y,.004,20)


def guide(assembly):
    """A return around the stabilizer opening. Keep the shaft bore open."""
    fixed=assembly.group("Airframe/TailServices","cabin_exterior")
    origin=np.asarray(assembly.stage.GetPrimAtPath("/C172/"+ROOT).GetAttribute(
        "xformOp:translate").Get())
    c=origin+FORWARD+.046*Y
    surround=fixed("WellPrimer","TrimGuide")
    rim=np.array([[-.0098,-.0106],[.0094,-.0106],[.0094,.0106],[-.0098,.0106]])
    rim=c+rim@np.stack([X,Z])
    theta=np.arange(22)*np.pi/11
    hole=c+.00547*(np.outer(np.cos(theta),X)+np.outer(np.sin(theta),Z))
    patch(surround,rim,[hole],axes=np.stack([X,Z],axis=1))
    liner=fixed("DryRubber","TrimBushing")
    liner.revolve(c,Y,[(-.003,.0052),(-.002,.0067),(-.0003,.0067),
        (-.0003,.0054),(.0024,.0054),(.0024,.00422),(-.003,.00422)],24,True)


def install(assembly):
    hinge, = assembly.metadata[TAB+"/Surface"][2]
    horn(assembly,assembly.group(TAB,"elevator",[hinge]))
    rod=("trim_elevator_link",AFT,unit(FORWARD-AFT),REACH,False)
    channel(assembly.group(ROOT,"elevator",[hinge,rod]))
    screw=("trim_elevator_screw",*rod[1:])
    slide(assembly.group(ROOT,"elevator",[hinge,screw]))
    guide(assembly)
