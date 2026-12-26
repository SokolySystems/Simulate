"""Section changes in the windshield apron, expressed in cabin metres."""

import numpy as np


def ease(t):
    """Cubic transition clamped at both ends."""
    t = np.clip(t, 0., 1.)
    return t*t*(3.-2.*t)


def form(points):
    """Carry the lip and both cheeks on the same continuous former."""
    x,y,z = points.T
    u = abs(x)
    # The measured section at the shoulder is shorter than the old one.
    # Pull the side inward, roll the upper quadrant down, leave the crown.
    a = .056 * np.exp(-((y-.821)/np.where(y>.821,.071,.113))**2)
    a *= ease((1.02-y)/.064)*ease((y-.57)/.070)*ease((z-.207)/.114)*ease((u-.310)/.235)
    b = .034*np.exp(-((u-.36)/.136)**4)*ease((z-.305)/.084)
    b *= ease((.996-y)/.110)*ease((y-.68)/.130)*ease(u/.25)
    return points + np.column_stack((-np.sign(x)*a, b, -.20*a*ease((z-.26)/.08)))


# Millimetres at the flange, and fitted forming offsets across the three intermediate courses.
SHIFT = np.array([
    [-0.3967, 0.0185, 0.1509],
    [-0.1413, 3.0434, 0.3908],
    [-0.1898, 8.5289, 0.5631],
    [0.4996, 15.7384, 0.8839],
    [0.196, 23.9473, 1.0594],
    [-0.3229, 32.829, 1.5042],
    [-1.2562, 41.3735, 2.3284],
    [-2.8046, 48.2352, 3.1587],
    [-6.27, 50.7174, 2.9448],
    [-9.859, 49.3962, 2.3181],
    [-15.305, 44.679, 1.3874],
    [-19.7833, 36.8136, -0.0401],
    [-22.9052, 27.1965, -1.4915],
    [-23.6313, 17.3048, -2.1149],
    [-22.1103, 8.5877, -2.4264],
    [-19.5484, 1.3738, -2.3062],
    [-16.1534, -2.2214, -1.9705],
    [-12.1407, -3.4064, -1.715],
    [-8.2441, -2.7598, -1.486],
    [-5.1919, -1.0847, -1.106],
    [-3.1748, -0.0858, -0.5246],
    [-1.8491, -0.0701, -0.0689],
    [-0.8622, 0.1014, 0.0044],
]) * .001
NET = np.array([
    [-3.17361, 0.78041, 2.21056],
    [1.24237, -3.23898, -2.38698],
    [1.59922, 0.64083, 0.57639],
    [-2.34885, 4.95674, 0.5266],
    [-1.27623, 5.7022, 0.80034],
    [-1.1531, -0.01281, -0.77682],
    [-0.81471, -1.72363, -1.10531],
    [-4.07062, -6.52514, -0.54942],
    [-2.02878, -10.22705, -0.03909],
    [-1.01887, -2.02032, -0.4781],
    [-4.62997, -1.60069, 3.29239],
    [0.9415, -0.50683, 0.40458],
    [-4.20234, 0.75498, 1.29732],
    [-0.02762, -4.98946, -0.78371],
    [0.58095, -1.71234, -0.88703],
]) * .001


def allowance():
    """Change in free edge from the original jig to the clamped lower edge."""
    return np.pad(SHIFT, ((1, 9), (0, 0)))


def shape(rows):
    """Fan the shoulder into the notch and spring the intermediate sections."""
    u = np.arange(33)
    for i, t in enumerate(np.linspace(0, 1, 12)):
        row = rows[i]
        run = np.column_stack([np.interp(u-6*t, u, a) for a in allowance().T])
        row += run*(1-t)**1.35
        if i in (0, 11):
            continue
        peaks = [np.exp(-((u-x)/3.)**2-((i-y)/3.)**2)
                 for y in (2, 5.5, 9) for x in (8, 11, 14, 17, 20)]
        change = np.array(peaks).T @ NET
        row[4:26] += change[4:26]*min(1, i/2, (11-i)/2)
        row[:10,2] -= .00046*np.exp(-((u[:10]-4)/2.25)**2-((i-7)/3.)**2)


def bend(rows):
    """Cross the centre of the high curvature band on each transverse course."""
    axis = [9.15,9.8,10.55,11.3,12.,12.65,13.3,14.,14.6,15.2,15.7,16.]
    return np.array([[np.interp(u,np.arange(len(row)),a) for a in row.T]
                     for row,u in zip(rows,axis)])


def web(y):
    """Common half-breadth through the upper stringers and apron tangent."""
    # Port and opposite views share the firewall reference. The lower
    # stringer is below the swell and returns independently to the cowl.
    return np.interp(y,[.410,.550,.650,.73,.80,.84,.876,.914,.958,1.01],
                     [.559,.557,.556,.554,.549,.546,.543,.539,.535,.533])


def press(assembly):
    """Reform the two apron strips, retaining all common wall and flange edges."""
    apron = assembly.meshes['Airframe/NoseCowlingWhite']
    rim = abs(apron.points[0][:33]) + allowance()
    for name, mesh in assembly.meshes.items():
        if not name.startswith('Airframe/') or name == 'Airframe/CabinGlass':
            continue
        for j,p in enumerate(mesh.points):
            if mesh is apron and j < 2:
                grid = p.reshape(8,33,3)
                sign = [np.sign(grid[0,-1,0]),1,1]
                lip = grid[0] + allowance()*sign
                p[:] = form(p)
                grid[:4,:24] += (1-np.arange(4)/4)[:,None,None]*(lip-grid[0])[:24]
                p[33:] = fair(p[33:],rim)
                continue
            x,y,z = p.T
            ix = (y>.53)&(y<1.021)&(z>.207)&(z<.44)&(abs(x)<.6)
            if not np.any(ix):
                continue
            if name.startswith('Airframe/WindowSurrounds/'):
                # Near the retainer, use the exact flange mapping, not a
                # second projection through the neighbouring fairing.
                continue
            if '/Rivets/' in name or name.endswith('/Fasteners'):
                blocks = p.reshape(-1,25,3) if '/Rivets/' in name else p[None]
                middle = blocks.mean(1)
                blocks += (fair(form(middle),rim) - middle)[:,None]
            else:
                p[ix] = fair(form(p[ix]),rim)
    for key in ('CabinWhite','NoseCowlingWhite'):
        for p in assembly.meshes['Airframe/'+key].points:
            x,y,z = p.T
            gate = ease((y-.55)/.15)*ease((1.008-y)/.07)*ease((abs(x)-.485)/.045)
            gate *= ease((z+.26)/.31)*ease((.258-z)/.045)
            x += np.sign(x)*gate*(web(y)-abs(x))


def fair(points, lip):
    """Round each transverse reveal between the flange and the lower cheek.

    Normalized rise runs from zero at the vertical tangent to one at
    the rim. Intersect along a diagonal so neither slope is singular.
    """
    x,y,z = points.T
    u = abs(x)
    sx,sz = [np.interp(y, lip[::-1,1], v[::-1]) for v in lip.T[::2]]
    width = web(y)
    power = np.interp(y,[.62,.70,.76,.82,.846,.891,.92],[3.,3.6,4.5,4.75,4.4,3.7,3.4])
    lo,hi = np.zeros_like(z),np.ones_like(z)
    for _ in range(25):
        h = (lo+hi)/2
        tx = width-(width-sx)*h**power
        tz = .215+(sz-.215)*h
        low = tx-tz > u-z
        lo,hi = np.where(low,h,lo),np.where(low,hi,h)
    fade = ease((y-.545)/.110)*ease((.958-y)/.070)*ease((z-.217)/.04)
    change = (tx-u)*fade*ease((u-z-sx+sz+.005)/.010)
    return points + np.column_stack((np.sign(x)*change, np.zeros_like(x), change))
