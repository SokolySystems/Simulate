"""Check the assembled pitch trim drive including the swept hinge.

Use the joints reopened from USD. Solve the eye on the guide line and
form the minimum rotation by Rodrigues' formula, independently of the
runtime quaternion path. Work in millimetres throughout the sweep.
"""
import numpy as np
from check_detail import check

LINK = ("TrimPushrod","TrimBall","ClevisPin","ClevisNut")
SLIDE = ("TrimShaft","TrimEye","TrimRace")
ROOT = "/C172/ControlSurfaces/Elevator"
X,Y,_ = np.eye(3)


def cross(v):
    """Skew matrix such that cross(v) @ u equals the vector product v x u."""
    return np.cross(v,np.eye(3)).T


def turn(axis,deg):
    a = np.radians(deg)
    k = cross(axis)
    return np.eye(3)+np.sin(a)*k+(1-np.cos(a))*k@k


def joint(stage):
    def attributes(name,i):
        prim = stage.GetPrimAtPath(ROOT+"/"+name)
        return tuple(prim.GetAttribute(f"sim:control{i}:{k}").Get()
                     for k in ("channel","origin","axis","perUnit","slides","rest"))
    hinge = attributes("TrimTab/Surface",0)
    link = attributes(LINK[0],1)
    check(hinge[0]=="trim_elevator" and hinge[3:]==(-1.,False,0.),"swept trim hinge")
    check(link[0]=="trim_elevator_link" and link[4:]==(False,0.),"channel constraint")
    for name in LINK+SLIDE:
        law = "trim_elevator_link" if name in LINK else "trim_elevator_screw"
        check(attributes(name,0)==hinge and attributes(name,1)==(law,*link[1:]),name+" joints")
    axis,rod = np.array(hinge[2]),np.array(link[2])
    for u in (axis,rod):
        check(abs(np.linalg.norm(u)-1.)<1e-7,"unit axis")
    reach = 1000.*link[3]
    check(380.<reach<390. and rod[1]>.98,"installed channel length and sense")
    return np.array(hinge[1])*1000,axis,np.array(link[1])*1000,rod*reach


def interval(lower,upper):
    return np.r_[np.linspace(lower,0,7),np.linspace(0,upper,7)[1:]]


def verify(stage,meshes,clear):
    pivot = np.array(stage.GetPrimAtPath(ROOT).GetAttribute("xformOp:translate").Get())
    h,u,p,span = joint(stage)
    r = np.linalg.norm(span)
    guide = p+span
    check(abs(guide[1])+abs(guide[2])<1e-5,"neutral actuator line")
    get = lambda k: (meshes["Elevator/"+k]-pivot)*1000
    rod = np.vstack([get(k) for k in LINK])
    screw = np.vstack([get(k) for k in SLIDE])
    local = {"spar":[],"elevator":[],"tab":[]}
    for name,faces in meshes.items():
        if name in ("Elevator/"+k for k in LINK+SLIDE):
            continue
        group = ("tab" if name.startswith("Elevator/TrimTab/") else
                 "elevator" if name.startswith("Elevator/") else "spar")
        a = (faces-pivot)*1000
        keep = ((a.min(1)<[535,185,150])&(a.max(1)>[487,-440,-150])).all(1)
        if keep.any():
            local[group].append(a[keep])
    spar,leaf,tab = (np.vstack(local[key]) for key in ("spar","elevator","tab"))
    strokes = []
    for pitch in interval(-28,23):
        b = turn(X,pitch)
        fixed = np.vstack((spar,leaf@b.T))
        for angle in interval(-22,19):
            t = turn(u,angle)
            pin = b@(h+t@(p-h))
            offset = guide-pin
            transverse = offset-Y*(offset@Y)
            along = np.sqrt(r*r-transverse@transverse)
            eye = guide+Y*(along-offset@Y)
            start,end = b@span/r,(eye-pin)/r
            k = cross(np.cross(start,end))
            q = (np.eye(3)+k+k@k/(1.+start@end))@b
            check(np.linalg.norm(q@span+pin-eye)<.0001,"both pins seated")
            strokes.append(eye[1])
            if angle==0:
                check(abs(eye[1])<.0001,"elevator alone fed the neutral screw")
            a = (rod-p)@q.T+pin
            shaft = screw+(eye-guide)
            other = np.vstack((fixed,(h+(tab-h)@t.T)@b.T))
            code = f"pitch {pitch:.2f} tab {angle:.2f}"
            clear(other,a,"trim channel "+code)
            clear(other,shaft,"trim screw "+code)
            clear(shaft,a,"channel against eye "+code)
    check(-19.<min(strokes)<-17. and 20.<max(strokes)<22.,"trim stops")
    print(f"Tab channel clear in {len(strokes)} poses, screw {min(strokes):.2f}..{max(strokes):.2f} mm")
