"""Registered front crown between ATA 56 retainer and the front carry-through."""
import numpy as np

from airframe_map import map_point
from skin_mesh import grid
from skin_shoulder import COURSE, bend
from surfaces import unit
from wing_data import CAP_EDGE
from wing_survey import fixed


def register_crown(trim, rear=None):
    """Carry stations and slope onto the cap before forming the aft return."""
    cap = map_point('wing', fixed(CAP_EDGE, 'Flap'))[22:]
    knots = cap[::-1]
    slope = np.gradient(knots[:,2], knots[:,1])

    def adjust(points, normals=None):
        x,y,z = points.T
        mask = (abs(x)<.499) & (y>=-.507) & (y<0) & (z>.755)
        if not mask.any():
            return
        # Share the chord stations and tangents of the inboard cap. The
        # last ring is the handoff line for the separate aft crown.
        stations = np.r_[cap[4:9,1], -.540]
        idx = np.rint((-y[mask]-.006)*10).astype(int)
        y[mask] = stations[idx]
        t = np.clip((abs(x[mask])-.47346)/.02363,0,1)
        edge = np.interp(y[mask],knots[:,1],knots[:,0])
        x[mask] += np.sign(x[mask])*t*(edge-.49709)
        z[mask] = np.interp(y[mask],knots[:,1],knots[:,2])
        if normals is not None:
            normals[mask] = [0.,0.,1.]
            normals[mask,1] = -np.interp(y[mask],knots[:,1],slope)
            normals[mask] = unit(normals[mask])

    if trim is not None:
        for p,n in zip(trim.points, trim.normals):
            adjust(p,n)
    if rear is not None:
        adjust(rear)
    return cap


def crown_sheet(trim,front,rear):
    """Extend the surveyed cap skin to the centre, ending at the rear spar."""
    cap = register_crown(None, rear)
    rows = [front]
    for x,y,z in cap[1:4]:
        station = front.copy()
        station[:,0] *= x/front[-1,0]
        station[:,1:] = y,z
        # Match the surveyed header to the unaltered carry-through crown.
        station[:,2] += (front[:,2]-front[-1,2])*max(0., (y-cap[3,1])/(cap[0,1]-cap[3,1]))
        rows.append(station)
    grid(trim,rows,True)
    # The two formed skins have different station counts. Zip their
    # matching runs without long diagonals across the crown.
    last = rows[-1]
    outline = np.vstack((last,rear[::-1]))
    f = []
    i,j = 0,len(outline)-1
    while i<len(last)-1 or j>len(last):
        if j==len(last) or i<len(last)-1 and last[i+1,0]<outline[j-1,0]:
            f.append((i,j,i+1))
            i += 1
        else:
            f.append((i,j,j-1))
            j -= 1
    trim.add(outline,f)
    return {side:np.array(rows)[1:, -1 if side>0 else 0] for side in (-1,1)}

def interfaces(loops, rows, normals):
    """Export lip and notch in aircraft metres. The inner face is a 3 mm allowance."""
    vertices = np.vstack(rows)

    def faces(line, suffix=""):
        outer = loops[line + suffix]
        ids = np.linalg.norm(outer[:,None]-vertices, axis=2).argmin(1)
        offset = .003*normals[ids]
        loops[line+"Inside"+suffix] = outer-offset
        loops[line+"Outside"+suffix] = outer.copy()
        return offset

    offset = faces("header")
    fore = unit(rows[-2]-rows[-1])
    # The forward edge of the retainer and the inner edge of the
    # opaque print differ by 0.5 mm along the sheet.
    loops["lip"] = loops["header"]+.005*fore
    loops["lipOutside"] = loops["lip"].copy()
    loops["lipInside"] = loops["lip"]-offset
    loops["headerAft"] = loops["header"]-.018*fore
    lower = normals[:len(COURSE)*len(rows[0])].reshape(len(COURSE),len(rows[0]),3)
    for hand,side in (("Left",-1),("Right",1)):
        loops["notch"+hand] = loops["bead"+hand].copy()
        faces("notch", hand)
        # Interpolate in the same forming columns as the streak itself.
        path = loops["bend"+hand]
        direction = unit(bend(lower[:,len(rows[0])//2::side]))
        loops["bendOutside"+hand] = path.copy()
        loops["bendInside"+hand] = path-.003*direction


# Aft crown in aircraft metres. Use the closing rib's last two
# generators through the lip. The aft sheet rolls into the backlight.
RIB = map_point("wing",fixed(CAP_EDGE,"Flap"))[-3:]
LIP = -RIB[-1,1]


def deck(x,s):
    """Height at unsigned span and aft distance from the reference station."""
    a = np.maximum(0,s-LIP)
    forward = np.interp(s,-RIB[:,1],RIB[:,2])
    slope = np.diff(RIB[-2:,2])[0]/np.diff(RIB[-2:,1])[0]
    return forward-slope*a-.156*a*a-.006*(x/.575)**2*(a/.31)**3


def return_edge(side,top):
    """Perimeter from crest to flap lip, straight running gap, then corner roll."""
    s = np.array([.54,-RIB[-2,1],.647,.743,LIP,LIP,.922,1.,1.075,1.15,1.183,1.21])
    x = np.array([RIB[-1,0]]*5+[.575]*5+[.532,.503])
    z = deck(x,s)
    z[-2:] = .681,.665
    return np.vstack((np.column_stack((side*x,-s,z)),top[-1]))


def carry_tangent(meshes):
    """Share the upper generators' normal across the fixed sheet boundaries."""
    knots = map_point("wing",fixed(CAP_EDGE,"Flap"))[22:][::-1]
    slope = np.gradient(knots[:,2],knots[:,1])
    for key in ("CabinTrim","WingServices/RootNose","HighWingTrim"):
        mesh = meshes["Airframe/"+key]
        for p,n in zip(mesh.points,mesh.normals):
            x,y,z = p.T
            target = np.interp(y,knots[:,1],knots[:,2])
            # The closed rib and rolled wall retain their own normals.
            ok = ((abs(x)<.62)&(y>=-LIP-.00001)&(y<=.26701)&
                  (abs(z-target)<.0045)&(n[:,2]>.63))
            u = np.clip((abs(x[ok])-.532)/.068,0,1)
            v = np.interp(y[ok],knots[:,1],slope)
            n[ok] = unit(np.column_stack((-.037*u*np.sign(x[ok]),-v,np.ones(len(v)))))
