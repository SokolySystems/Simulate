"""Early conventional 172S instruments, information manual figures 2-3 and 7-2."""

import numpy as np
from surfaces import X, Y, Z, retaining_screw

ROOT = "Cabin/InstrumentPanel"
SHEET = .599


def face(x, z):
    """Measured from the six-pack centreline, in the same survey frame."""
    return np.array([x, SHEET, z])


def ink(assembly, name, center, w, h, label):
    assembly.display(ROOT + "/Placards/" + name, center, w, h, label)


def sector(mesh, c, inner, outer, start, end):
    """Narrow painted arc, clockwise degrees from twelve on the live dial."""
    angles = np.deg2rad(np.linspace(start, end, 2 + int(abs(end-start) / 5)))
    radial = np.outer(np.sin(angles), X) + np.outer(np.cos(angles), Z)
    n = len(radial)
    triangles = []
    for j in range(n-1):
        triangles.extend([(j, j+1, j+1+n), (j, j+1+n, j+n)])
    mesh.add(c + np.vstack((inner*radial, outer*radial)), triangles)


def paired(assembly, part, c, name):
    """Opposed arcs. Both hubs end 1.15 mm aft of the dial, below the far blade."""
    part("Yoke", "DualBack").disc(c, .0245, n=48)
    base = c - .00015 * Y
    # Fig 2-3 and §§2, 7. Red zero is 1.5 gallons remaining, per wing.
    # Full spans and linear subdivisions follow this installation.
    instruments = {
        "fuel": (("L GAL", 26.5, 10, (), (0,), ("0", "13.25", "26.5")),
                 ("R GAL", 26.5, 10, (), (0,), ("0", "13.25", "26.5"))),
        "oil": (("°F", 250, 10, (100, 245), (245,), ("0", "125", "250")),
                ("PSI", 120, 12, (50, 90), (20, 115), ("0", "60", "120"))),
        "flow": (("EGT", 1, 18, (), (), ()),
                 ("GPH", 18, 18, (0, 12), (), ("0", "9", "18"))),
        "vacuum": (("VAC", 4, 12, (1.5, 2.5), (), ("3", "5", "7")),
                   ("AMP", 120, 12, (), (), ("-60", "0", "+60"))),
    }
    for sign, spec in zip((-1, 1), instruments[name]):
        text, span, count, band, limits, numbers = spec
        key = name.title() + ("Left" if sign < 0 else "Right")
        # Opposed crescents leave the inner sectors clear for pointer pivots.
        center = base - sign * .007 * X
        def angle(t):
            return sign*(121 - 62*t)
        lo, hi = sorted((angle(0), angle(1)))
        sector(part("Ivory", "Scales"), center, .0228, .0231, lo, hi)
        for j in range(count+1):
            a = angle(j/count)
            length = .0025 if j % (count//2) == 0 else .00125
            sector(part("Ivory", "Graduations"), center, .0231, .0231+length, a-.42, a+.42)
        if band:
            ends = sorted(angle(t / span) for t in band)
            sector(part("ScaleGreen"), center-.00005*Y, .025, .02665, *ends)
        for line in limits:
            a = angle(line / span)
            sector(part("Red", "Limit"), center-.0001*Y, .0228, .02665, a-.8, a+.8)
        for j, word in enumerate(numbers):
            a = np.radians(angle(j/2))
            at = center + .019*(np.sin(a)*X + np.cos(a)*Z) - .0001*Y
            # The midpoint sits between the opposite 1.7 mm journal and
            # the 22.8 mm inner arc. Keep its original 6.8 mm footprint.
            width = .0068 if name == "fuel" and j == 1 else .00265*len(word)+.0015
            ink(assembly, key+str(j), at, width, .0041, word)
        ink(assembly, key, base + .008*sign*X-.016*Z, .012, .0042, text)
        part("Retainer", "Journals").bar(center, center - .001*Y, .0017, 12)
    if name == "oil":
        ink(assembly, "Oil", base + .016*Z, .011, .004, "OIL")
    if name == "flow":
        # Manual peak-index adjustment, at nine o'clock.
        p = c - .022*X - .0064*Y
        part("AnodizedBlack", "Peak").bar(p, p - .009*Y, .0037, 14)


def clock(assembly, part, c):
    """Supplement 9 figure 1. The upper selector cycles volts, °F and °C."""
    part("Yoke", "ClockFace").disc(c, .0245, n=48)
    part("Retainer", "LCDFrame").box(c-.0006*Y, (.041, .0012, .0225), .0018, 3)
    for z, height, key in ((.0058, .007, "Environment"), (-.004, .011, "Time")):
        window(assembly, key, c+z*Z-.0013*Y, .038, height, key.lower(), "UnpoweredLCD")
    for x, z, word in ((0., .019, "OAT"), (-.009, -.019, "SELECT"), (.009, -.019, "CONTROL")):
        p = c + x*X + z*Z
        part("Retainer", "ClockKeys").bar(p, p-.008*Y, .00205, 12)
        ink(assembly, "Clock"+word, p-.0002*Y-np.sign(z)*.005*Z, .013, .0032, word)


def bank(assembly, part, glass):
    """Put four paired cases and the LCD next to the pilot's flight instruments."""
    for x, z, name in ((-.456, .140, "fuel"), (-.456, .075, "oil"),
                       (-.401, .140, "flow"), (-.401, .075, "vacuum"), (-.401, .205, "clock")):
        c = face(x, z)
        # 2 1/4 inch hole. Set each rolled lip clear of its neighbour and the insert.
        part("AnodizedBlack", "SmallCases").revolve(c, Y, [
            (-.004, .0239), (-.006, .0241), (-.0072, .0249),
            (-.0072, .0262), (-.006, .0269), (.001, .0269)], 40, True)
        glass.disc(c - .005*Y, .0242, n=40)
        for sign in (-1, 1):
            retaining_screw(part, c + .008*Y + sign*(.020*X + .022*Z), radius=.002, seated=True)
        if name == "clock":
            clock(assembly, part, c)
        else:
            paired(assembly, part, c, name)
    hands(assembly)
    # Over the blank sector between the zero and full scale marks, below the needle.
    window(assembly, "Auxiliary/Tach", face(-.137, .0165)-.0002*Y, .020, .0052, "tach")
    # Tach scale law in the shared pack. The green band extends to
    # 2700 at 10,000 feet. Two shorter index marks show SL and 5,000.
    for rpm, r in ((2500, .0297), (2600, .031)):
        a = -135 + 270*rpm/3500
        sector(part("Ivory", "AltitudeLimits"), face(-.137,.037)-.0001*Y, r, .034, a-.65, a+.65)
    h = face(.364, .123) + .005*Y
    part("AnodizedBlack", "HourCounter").box(h, (.055,.007,.024), .002, 3)
    window(assembly, "Hours", h - .004*Y + .003*Z, .039, .009, "hours")
    ink(assembly, "Hours", h - .004*Y - .006*Z, .019, .004, "HOURS")


def window(assembly, suffix, center, width, height, source, finish="DisplayOff"):
    """A plain register. The engine window shader supplies every glyph, including warnings."""
    key = f"{ROOT}/{suffix}"
    assembly.origins[key] = center
    assembly.display(key, np.zeros(3), width, height)
    assembly.metadata[key] = finish, "display_surface", (), None
    assembly.instruments[key] = {"profile": "engine-window", "receiver": source}


def hands(assembly):
    """The first blade passes above both journals. The second clears it by 0.45 mm."""
    part = assembly.group(ROOT + "/Auxiliary", "instrument_needle")
    for channel, (name, x, y, z) in enumerate((
        ("FuelLeft", -.449, .59755, .140),
        ("FuelRight", -.463, .59690, .140),
        ("OilTemp", -.449, .59755, .075),
        ("OilPressure", -.463, .59690, .075),
        ("Egt",     -.394, .59755, .140),
        ("Flow",    -.408, .59690, .140),
        ("Suction", -.394, .59755, .075),
        ("Amps",    -.408, .59690, .075),
        ("Peak",    -.394, .59625, .140),
    ), start=116):
        path = ROOT + "/Auxiliary/" + name
        assembly.origins[path] = np.array([x, y, z])
        assembly.needles[path] = channel
        index = name == "Peak"
        mesh = part("Red" if index else "Ivory", name)
        # Local twelve o'clock. The peak index points inward from the tick band.
        outline = ([(-1.05, 23.8), (.0, 20.9), (1.05, 23.8)] if index else
                   [(-.66, -.7), (.66, -.7), (.46, 18.), (.14, 22.8),
                    (-.14, 22.8), (-.46, 18.)])
        rim = .001 * np.array([u*X + v*Z for u, v in outline])
        mesh.loft([rim+.0001*Y, rim-.0001*Y])
        if not index:
            mesh.bar(.0001*Y, -.0001*Y, .00115, 16)
