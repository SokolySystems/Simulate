"""Registered front crown between ATA 56 retainer and the front carry-through."""
import numpy as np

from airframe_map import map_point
from skin_mesh import grid
from surfaces import unit
from wing_data import CAP_EDGE
from wing_survey import fixed


def crown_sheet(trim,front,rear):
    """Fair the roof into the extruded nose, maintaining the original spine."""
    cap = map_point('wing',fixed(CAP_EDGE,'Flap'))[22:]
    # The side return follows the actual tangent breaks. Sweep the outer
    # shoulder up to the metal section. Preserve the centre between spars.
    def adjust(p):
        x,y,z = p.T
        # Between the two spars shift only the outer eaves. The last
        # transverse course meets the cap at its actual height and width.
        mask = (abs(x)>.25) & (abs(x)<.499) & (y>=-.507) & (y<0) & (z>.755)
        t = np.clip((abs(x[mask])-.25)/.24709,0,1)
        u = np.clip((abs(x[mask])-.47346)/.02363,0,1)
        edge = np.interp(y[mask],cap[::-1,1],cap[::-1,0])
        level = np.interp(y[mask],cap[::-1,1],cap[::-1,2])
        h = np.interp(y[mask],[-.506,-.406,-.306,-.206,-.106,-.006],
                      [.79602,.80901,.82001,.82701,.82901,.82201])
        z[mask] = h+(level-h)*t*t*(3-2*t)
        x[mask] += np.sign(x[mask])*u*(edge-.49709)
    for p,n in zip(trim.points,trim.normals):
        adjust(p)
        x,y,z = p.T
        mask = (abs(x)>.25)&(y>=-.507)&(y<0)&(z>.755)
        if mask.any():
            t = np.clip((abs(x[mask])-.25)/.24709,0,1)
            n[mask,0] = -.6*t*(1-t)*np.sign(x[mask])
            n[mask,2] = 1.
            n[mask] = unit(n[mask])
    adjust(rear)
    a = abs(front[:,0])/front[-1,0]
    rows = [front]
    for x,y,z in cap[1:4]:
        t = (cap[0,1]-y)/(cap[0,1]-rear[-1,1])
        v = np.clip((a-.46)/.46,0,1)
        v = v*v*(3-2*v)
        # Match header tangent without a planar chord across the bay.
        # Return to the original straight crown before the front spar.
        # These are the centre heights, independent of the outer roll.
        peak = np.interp(y, [-.006, .073, .176, .274, .34],
                         [.82202, .82171, .82129, .82067, .813])
        station = front*(1-t)+rear[len(rear)//2]*t
        station[:,0] = front[:,0]*(x)/front[-1,0]
        station[:,1] += (y-station[-1,1])*a*a
        station[:,2] = peak+(z-peak)*v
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
    # opaque print differ by 1.5 mm along the sheet.
    loops["lip"] = loops["header"]+.009*fore
    loops["lipOutside"] = loops["lip"].copy()
    loops["lipInside"] = loops["lip"]-offset
    loops["headerAft"] = loops["header"]-.018*fore
    for hand in ("Left", "Right"):
        loops["notch"+hand] = loops["bead"+hand].copy()
        faces("notch", hand)
