"""Local witness marks in painted sheet. Dimensions here are in metres."""

import numpy as np
from surfaces import triangles, unit
import wing_data as wd


def bay(t, lands):
    """Height and slope of a shallow pillow clamped along each stiffener."""
    i = np.clip(np.searchsorted(lands, t), 1, len(lands)-1)
    pitch = lands[i] - lands[i-1]
    phase = 2*np.pi*np.clip((t-lands[i-1])/pitch, 0, 1)
    return .5-.5*np.cos(phase), np.pi*np.sin(phase)/pitch


def pressing(mesh):
    """Tilt the shading normals only. Preserve every contact and control clearance."""
    ribs = wd.INCH*np.array(wd.RIBS)
    for points, normals in zip(mesh.points, mesh.normals):
        x, y, _ = points.T
        z = normals[:,2]
        pick = (abs(z)>.95) & (abs(x)>.63) & (abs(x)<5.27) & (y>-.61) & (y<.302)
        if not np.any(pick):
            continue
        # In the tapered panel follow the same fraction of the local chord.
        taper = np.clip((abs(x)-wd.BREAK)/(wd.TIP_STATION-wd.BREAK),0.,1.)
        scale = 1-taper*(1-wd.TIP/wd.ROOT)
        chord = (y+wd.plan.sweep*taper-wd.plan.leading_y)/scale+wd.plan.leading_y
        h, dx = bay(abs(x), ribs)
        g, dy = bay(chord, np.array([-.562,-.265,.020,.296]))
        # The upper spar lap has a 0.16 mm shoulder, spread over 18 mm.
        step = .00016/.018*np.exp(-((chord+.562)/.018)**2)/np.sqrt(np.pi)
        tilt = np.c_[np.sign(x)*dx*g, h*dy/scale]*.00019
        tilt[:,1] += np.where(z>0,step,0.)
        normals[pick,:2] -= tilt[pick]
        normals[pick] = unit(normals[pick])


def dimples(part, heads):
    """A 0.07 mm dish around a seated head, blending back to the local tangent."""
    # One annulus per actual fastener. The inner edge tucks under its rolled
    # rim. Fade the slope to zero in the same paint at 5 mm radius.
    i = np.arange(8)
    j = np.roll(i, -1)
    band = triangles(i, i+8, j+8, j)
    faces = np.vstack((band,band+8))
    for ring in np.vstack(heads.points).reshape(-1,25,3):
        centre = ring[:8].mean(0)
        if not (.77 < abs(centre[0]) < 5.25 and -.575 < centre[1] < .29):
            continue
        radial = unit(ring[:8]-centre)
        n = unit(np.cross(radial[0],radial[2]))
        if abs(n[2]) < .97:
            continue
        flush = np.linalg.norm(ring[8:16].mean(0)-centre) < .0005
        seat = centre+(.00009 if flush else .00016)*n
        r = (.00212,.00336,.0051)
        slope = .030 if flush else .047
        normals = np.vstack((unit(n-.3*slope*radial),unit(n-slope*radial),np.tile(n,(8,1))))
        part.add([seat+height*n+radius*radial for height,radius in
                  zip((.000035,.000072,.000105),r)],faces,normals)


def sheet(assembly):
    """Resolve in aircraft space after the attachments have been seated."""
    pressing(assembly.meshes["Airframe/HighWingTrim"])
    hw = assembly.group("Airframe/WingServices","wing_hardware")
    for side in ("Left","Right"):
        for row in ("Wing","Spar"):
            dimples(hw("Enamel","RivetDishes"),assembly.meshes["Airframe/Rivets/"+row+side])
