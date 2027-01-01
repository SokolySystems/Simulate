"""Original block lettering for the two breaker panels and silk-screened legends.

The cap is twenty units high, y down. A stem is three units. The first
number is the black width. Separate loops cut counters by even-odd fill.
Coordinates are in the artwork, independent of the size of an atlas tile.
"""

from functools import cache

from label_type import NOTICE, mixed_case

import numpy as np

GLYPHS = {
    "!": (4, "0 0 4 0 3.5 13 0.5 13 / 0 16 4 16 4 20 0 20"),
    "A": (16, "0 20 6 0 10 0 16 20 12.7 20 11.2 15 4.8 15 3.3 20 / 5.6 12 10.4 12 8 3"),
    "B": (14, "0 0 8 0 11 0.6 13 2.6 13.5 5.3 13 7.6 11 9.5 13.2 11 14 13.5 14 15.2 13 17.8 11 19.4 8 20 0 20"
          " / 3 2.8 8 2.8 9.7 3.4 10.4 5 10 7 8.4 8.1 3 8.1 / 3 11 8 11 10 11.8 11 13.9 10.4 16 8.5 17.1 3 17.1"),
    "C": (15, "15 6 12 6 11 4 9 3 6 3 4 4.5 3 8 3 12 4 15.5 6.3 17 9 17 11 16 12 13 15 13 14.5 16 13 18"
          " 10.5 19.6 8 20 5 19.6 2.6 18 1 15.5 0 12 0 8 1 4.5 2.6 2 5 0.4 8 0 11 0.6 13.4 2.2"),
    "D": (15, "0 0 7 0 10.6 0.7 13.4 3 14.7 6.8 15 10 14.7 13.2 13.4 17 10.6 19.3 7 20 0 20"
          " / 3 3 7 3 9.6 3.6 11.3 6 11.9 10 11.3 14 9.6 16.4 7 17 3 17"),
    "E": (13, "0 0 13 0 13 3 3 3 3 8.2 12.1 8.2 12.1 11.2 3 11.2 3 17 13 17 13 20 0 20"),
    "F": (13, "0 0 13 0 13 3 3 3 3 8.5 11.6 8.5 11.6 11.5 3 11.5 3 20 0 20"),
    "G": (16, "15.7 6 12.4 6 11 4 9 3 6 3 4 4.5 3 8 3 12 4 15.5 6.3 17 9 17 11.6 16 13 13 13 12 8 12 8 9"
          " 16 9 16 20 13.6 20 13.2 18 10.7 19.6 8 20 5 19.6 2.6 18 1 15.5 0 12 0 8 1 4.5 2.6 2 5 0.4 8 0 11 0.4 14 2.2"),
    "H": (15, "0 0 3 0 3 8.2 12 8.2 12 0 15 0 15 20 12 20 12 11.2 3 11.2 3 20 0 20"),
    "I": (3, "0 0 3 0 3 20 0 20"),
    "J": (12, "9 0 12 0 12 14 11.6 16.6 10 18.8 8.3 19.7 6 20 3 19.4 1 17.7 0 15 0 13 3 13 3.4 15.6 5 17 7 17 8.5 15.9 9 14"),
    "K": (15, "0 0 3 0 3 9.6 11.1 0 15 0 8 8 15 20 11.3 20 5.8 10.5 3 13.6 3 20 0 20"),
    "L": (12, "0 0 3 0 3 17 12 17 12 20 0 20"),
    "M": (18, "0 0 4.5 0 9 15 13.5 0 18 0 18 20 15 20 15 5 10.5 20 7.5 20 3 5 3 20 0 20"),
    "N": (15, "0 0 3.5 0 12 14.6 12 0 15 0 15 20 11.5 20 3 5.4 3 20 0 20"),
    "O": (16, "8 0 11 0.5 13.5 2.3 15.4 5.6 16 10 15.4 14.4 13.5 17.7 11 19.5 8 20 5 19.5 2.5 17.7 .6 14.4 0 10 .6 5.6 2.5 2.3 5 .5"
          " / 8 3 10.5 3.7 12.3 6 13 10 12.3 14 10.5 16.3 8 17 5.5 16.3 3.7 14 3 10 3.7 6 5.5 3.7"),
    "P": (14, "0 0 8.4 0 11 .5 13 2.3 14 5 14 7 13 9.7 11 11.5 8.4 12 3 12 3 20 0 20"
          " / 3 2.9 8.1 2.9 10 3.6 11 5.4 10.7 7.6 9 9 3 9"),
    "Q": (17, "8 0 11.5 .65 14 2.8 15.5 6 16 10 15.5 14 14 17 17 19.4 15 21.5 12 19 8 20 4.5 19.2 2 17 .5 14 0 10 .5 6 2 3 4.5 .8"
          " / 8 3 5.5 3.8 3.7 6 3 10 3.7 14 5.5 16.3 8 17 9.4 16.8 7.4 15 9.4 12.9 11.7 15 12.7 12.7 13 10 12.3 6 10.5 3.8"),
    "R": (14, "0 0 8.5 0 11 .5 13 2.3 14 5 14 7 13 9.5 10.3 11.5 14 20 10.6 20 7.1 12 3 12 3 20 0 20"
          " / 3 2.9 8.1 2.9 10 3.6 11 5.4 10.7 7.6 9 9 3 9"),
    "S": (14, "13.7 5.6 10.6 5.6 10 4 8.4 3 5.6 3 3.6 4 3.3 5.9 4.6 7.4 10.2 9 12.3 10.2 13.6 12 14 14.5"
          " 13.3 17 11.1 19.1 8.5 20 5.4 20 2.6 19 0.8 17 0 14 3.1 14 4 16.1 6.1 17.1 8.6 17 10.4 16 10.9 14"
          " 9.7 12.3 4 10.6 1.6 9.2 .4 7 .3 4.2 1.6 1.8 4 0.4 6.8 0 9.6 .4 12 1.7"),
    "T": (14, "0 0 14 0 14 3 8.5 3 8.5 20 5.5 20 5.5 3 0 3"),
    "U": (15, "0 0 3 0 3 13 3.6 15.3 5.3 16.7 7.5 17 9.7 16.7 11.4 15.3 12 13 12 0 15 0 15 13 14.5 16"
          " 13 18.2 10.4 19.6 7.5 20 4.6 19.6 2 18.2 .5 16 0 13"),
    "V": (16, "0 0 3.4 0 8 16 12.6 0 16 0 9.8 20 6.2 20"),
    "W": (22, "0 0 3.2 0 6.1 15 9.4 0 12.6 0 16 15 18.8 0 22 0 17.7 20 14.3 20 11 5.5 7.7 20 4.3 20"),
    "X": (15, "0 0 3.7 0 7.5 7 11.3 0 15 0 9.4 9.7 15 20 11.3 20 7.5 12.6 3.7 20 0 20 5.7 9.7"),
    "Y": (15, "0 0 3.5 0 7.5 8.5 11.5 0 15 0 9 12 9 20 6 20 6 12"),
    "Z": (14, "0 0 14 0 14 3 4 17 14 17 14 20 0 20 0 17 10 3 0 3"),
    "1": (7, "0 3.5 3 2.4 4.5 0 7 0 7 20 4 20 4 5.4 0 6.6"),
    "2": (13, "0 6 1 3 3 1 6 0 9 .4 11.5 2 13 5 12.4 8 10.5 10.6 5.1 15.1 4 17 13 17 13 20 0 20 0 18 1 15.5"
          " 4 12 8.6 8.4 10 6 9.5 4.2 8 3 5 3 3.5 4.3 3 6"),
    "3": (13, "0 5.5 1 2.6 3 .7 6 0 9.5 .6 12 3 12.5 6 11.8 8 10 9.6 12 11 13 14 12.4 16.8 10.6 18.8 7 20 3.5 19.5"
          " 1 17.6 0 14 3 14 4 16 6.2 17 9 16.3 10 14 9 12 7 11.1 5 11.1 5 8.4 7.6 8.3 9.4 6.5 9.3 4.5 7.4 3 5.3 3 3.6 4 3 5.5"),
    "5": (13, "2 0 12 0 12 3 4.4 3 3.7 8 6 7 9 7 11.6 8.6 13 11.4 13 15 11.7 18 9.1 19.6 6.5 20 3.5 19.4"
          " 1 17.5 0 14.6 3 14.6 4.4 16.6 7 17.2 9.2 16.1 10.2 13.4 9.4 11 7.5 9.7 5 9.8 3 11.3 .5 11"),
    "6": (13, "12.7 5.4 9.6 5.4 9 3.8 7 2.9 5.2 3.5 3.8 5.3 3 9 5.2 7.5 7 7.2 10 7.9 12.3 10.2 13 13.5 12 17 10 19.2 7 20"
          " 3.5 19.3 1.6 17.3 .4 14.4 0 10.5 .5 6.3 1.8 3.1 4 1 7 0 9.6 .5 11.8 2.4"
          " / 3.3 13.4 4 15.6 5.4 16.9 7 17.1 9 16.3 10 13.6 9.2 11.1 7 10.2 5.1 10.5 3.8 11.8"),
    "/": (9, "6.2 0 9 0 2.8 20 0 20"),
    ".": (3, "0 17 3 17 3 20 0 20"),
    "-": (9, "0 9 9 9 9 11.7 0 11.7"),
    " ": (5, ""),
    # Direct-to: the D with an arrow through it. The shaft joins the letter
    # and parts its counter in two, since crossing loops would cut each other.
    "⇥": (32, "0 8.5 6 8.5 6 0 13 0 16.6 0.7 19.4 3 20.7 6.8 20.9 8.5 25 8.5 25 5 32 10 25 15 25 11.5 20.9 11.5"
          " 20.7 13.2 19.4 17 16.6 19.3 13 20 6 20 6 11.5 0 11.5"
          " / 9 3 13 3 15.6 3.6 17.3 6 17.7 8.5 9 8.5 / 9 11.5 17.7 11.5 17.3 14 15.6 16.4 13 17 9 17"),
}
GLYPHS["0"] = GLYPHS["O"]
GLYPHS.update(mixed_case(GLYPHS))


@cache
def outline(char, weight):
    """Convert a closed contour to paired endpoints, in design units."""
    edges = []
    for index, loop in enumerate(GLYPHS[char][1].split("/")):
        points = np.fromstring(loop, sep=" ").reshape(-1, 2)
        if weight:
            # Spread the silk-screened strokes along their normals. Keep
            # the counters open and limit the miter on A, V and W.
            edge = np.roll(points, -1, axis=0) - points
            area = np.sum(points[:, 0] * edge[:, 1] - points[:, 1] * edge[:, 0])
            normal = edge[:, ::-1] * [1, -1] / np.linalg.norm(edge, axis=1, keepdims=True)
            bisector = normal + np.roll(normal, 1, axis=0)
            miter = np.maximum(.68, np.sum(bisector * normal, axis=1, keepdims=True))
            points += weight * np.sign(area) * (-1 if index else 1) * bisector / miter
        edges.extend(np.stack([points, np.roll(points, -1, axis=0)], axis=1))
    return np.asarray(edges).reshape(-1, 2)


def lettering(path, label, width, height):
    """Set extents in mm from the printed cap boxes in 0394, 0407–10."""
    name = path.split("/")[-1]
    if label == "⇥":
        return .52*height * GLYPHS[label][0]/20, .52*height, 0.
    if "/Legends/" in path and "/Avionics/" in path:
        return min(width-.4, len(label)*height*.48), .61*height, 0.
    if name in ("Flap0", "Flap1", "Flap2", "Flap3"):
        return width - .88, 2.58, 0.
    if name == "ArcLower":
        return 1.27, 2.41, 3.75
    if name in ("WING", "FLAPS"):
        return 2.18, 2.92, 3.75
    if path.startswith("Cabin/ControlLock/Line"):
        # The last two lines are slightly condensed. All dimensions
        # refer to the printed guard, independent of the pin attitude.
        return width - 1., (4.54, 4.54, 4.48, 4.08, 4.01)[int(name[-1])], 0.
    if path.endswith("/Placards/Ignition") or name.startswith("Ignition") and name[-1].isdigit():
        return width - 1.2, 2.49, 0.
    if "/Breakers/Row" in path:
        if name.endswith("Label"):
            index = int(name[6])
            widths = (12.3, 11.9, 10.5, 13.0) if "/Row0/" in path else (
                20., 13.7, 20.6, 16.9, 14.7, 16.1, 16.2, 0., 40.6)
            return widths[index], 5.05 if "/Row0/" in path else 4.78, 0.
        if "/Row1/" in path and name in {"Button8", "Button9"}:
            return (4.17 if len(label) > 1 else 2.42), 4.15, 0.
        return (4.6 if len(label) > 1 else 2.95), 4.6, 0.
    if "/Placards/" not in path:
        return None
    if name in ("IgnitionOFF", "IgnitionR", "IgnitionL", "IgnitionBOTH", "IgnitionSTART"):
        return width - .45, 3.32, 0.
    if name in ("TrimTake", "TrimOff"):
        return 3.1, 3.33, 4.57
    if name == "MicMake":
        return 13.1, 4.1, 0.
    if name == "MicModel":
        return 11.68, 2.09, 0.
    if name in FUEL:
        cap, pitch = ((3.43, 4.43) if name in ("Fuel0", "Fuel2") else
                      (3.51, 5.0) if name == "Fuel1" else (3.21, 4.91))
        return width - .68, cap, pitch
    if name.startswith("Starter"):
        row = int(name[7:] or 0)
        width -= (1.6 if row in (3, 5, 6, 7) else 0.)
        return width - .3, (3.66, 1.91, 2.10, 3.84, 3.61, 3.46, 2.20, 2.18, 2.14)[row], 0.
    if name.startswith("Bus") and name[3:].isdigit():
        i = int(name[-1])
        width = (10.95, 9.55, 11.84, 12.83, 15.74, 9.67, 5.5, 8.8, 13.2, 7.9)[i]
        # Single headings and the two smaller rows over the bus pair
        # were set separately. Compare 0408 and 0410 at the stroke axes.
        return width, 3.39 if "\n" in label else 3.88, 5.1
    if name.startswith("Light"):
        if name == "Lights":
            return 15.5, 3.34, 0.
        i = int(name[-1])
        return (11., 9.13, 12., 9.45, 8.83, 14.92, 12.45)[i], 3.45, 4.48
    if name.startswith("Off"):
        return (8.1, 8.47, 8.68, 8.33, 8.46, 8.39, 8.37)[int(name[-1])], 3.51, 0.
    if name.startswith(("Breaker", "APRating")):
        return (4.25 if len(label) > 1 else 2.35), 3.85, 0.
    if name.startswith(("Power", "Alternate", "Mixture", "Dimmer1")):
        cap = 3.24 if name in ("Alternate", "Alternate1", "Alternate2") else 3.22
        if name == "Dimmer11":
            cap = 3.18
        if name == "Mixture1":
            cap = 3.84
        if name == "Mixture2":
            cap = 3.59
        if name in ("Power1", "Power2"):
            cap = 3.19
        if name == "Mixture":
            cap = 3.97
        return width - 2, cap, 0.
    if name.startswith("Vents"):
        return width - 2.15, 3.18, 0.
    if name in ("Flaps", "FlapsExtended"):
        return 39.1, 3.39, 0.
    return {
        "Bright0": (3.17, 3.51, 4.43), "Bright1": (3.19, 3.53, 4.49),
        "BeaconRemote": (27.2, 2.96, 0.),
        "Master": (16.45, 3.15, 0.), "MasterOn": (5.97, 3.45, 0.),
        "Battery": (17.1, 3.0, 0.), "PumpOn": (5.69, 3.44, 0.),
        "Avionics": (20.4, 3.68, 0.), "AvionicsMaster": (17.6, 3.79, 0.),
        "AvionicsOn": (6.26, 3.36, 0.), "AP0": (8., 3.3, 0.), "AP1": (18., 3.3, 0.),
        "Dimmer0": (21., 3.46, 4.21), "GoAround": (17.2, 3.83, 4.58),
        "Speed": (64., 3.29, 0.),
        "TrimDown": (15.03, 3.25, 4.61), "TrimUp": (13.9, 3.34, 4.1),
        "Shutoff": (32.8, 4.16, 5.27),
        "Jack": (9.98, 3.1, 4.49),
    }.get(name)


# Endpoint corrections in millimetres, relative to the common type setting.
# A positive pair translates a word right. Differences adjust its width.
WORD_ENDS = {
    "Guard2": ((.17, 2.5), (1.5, -.1)),
    "Guard3": ((.25, 2.1), (2.15, 0.)),
    "Guard4": ((.19, 1.2), (1.65, -.12)),
    "Line1": ((0., -.85), (.05, 0.)),
    "Line2": ((.19, .26), (1.42, -.2)),
    "Line3": ((.32, .13), (1.58, -.05)),
    "Line4": ((.32, -.83), (.42, -.41)),
    "Starter": ((.39, .49), (-.09, .23), (-.07, -.24)),
    "Starter1": ((-.17, -.05), (-.15, .24), (.26, -.21), (.02, .42), (.51, .56), (.25, .22)),
    "Starter3": ((-.54, -.29), (-.43, .03), (-.30, .49), (.14, .12)),
    "Starter4": ((.02, .30), (.15, .79), (.02, -.24)),
    "Starter5": ((-.38, .15), (-.53, .24)),
    "Starter6": ((-.50, -.12), (-.19, -.36), (-.70, .06), (-.04, -.04), (-.04, .50), (.48, .80)),
    "Starter7": ((-.48, -.13), (-.30, -.39), (-.26, -.20), (.58, .18), (.61, .55), (.61, .45), (.31, .70)),
    "Starter8": ((-.17, .26), (.12, .22), (-.06, .07), (.24, .46), (.37, .53), (.33, .14), (.03, .31)),
    "Vents2": ((-.09, .62), (.65, .81)),
    "Vents3": ((-.1, .32), (.04, .61)),
    "Speed": ((.10, .14), (.26, .53), (.39, .72), (1.10, .78), (.38, -.15)),
    "Mixture": ((.33, -.14),),
    "Mixture1": ((.34, .69),),
    "Mixture2": ((.43, .12),),
    "Power": ((-.25, .68),),
    "Power1": ((.25, -.14),),
    "Power2": ((.0, -.15),),
    "Light5": ((.45, .54),),
    "Light1": ((.10, -.22),),
    "Light2": ((.27, -.31),),
    "Light3": ((.14, -.3),),
    "Light4": ((.2, -.1),),
    "Off4": ((.64, .27),),
    "FlapsExtended": ((-.07, .02), (-.20, -.50)),
    "Dimmer0": ((.22, .22), (.47, .29)),
    "Dimmer1": ((.53, .15), (.23, -.20)),
    "Dimmer11": ((.63, .40), (.49, .10)),
    "Alternate1": ((.34, -.57), (-.66, -.31)),
    "Alternate2": ((.2, .03), (-.19, -.12)),
    "Flaps": ((-.45, .15), (.25, .60), (.69, .53)),
}


def word_fit(name, line, span, tracking, scale):
    """Give each word its own baseline interval while keeping glyphs proportional."""
    ends = WORD_ENDS.get(name)
    x = -span / 2
    runs = []
    for i, word in enumerate(line.split(" ")):
        if not word:
            x += GLYPHS[" "][0] + tracking
            continue
        length = sum(GLYPHS[c][0] + tracking for c in word) - tracking
        start, end = ends[i] if ends else (0., 0.)
        advance = (length * scale + end - start) / length
        pos = x * scale + start
        for ch in word:
            runs.append((ch, pos, advance))
            pos += (GLYPHS[ch][0] + tracking) * advance
        x += length + GLYPHS[" "][0] + 2 * tracking
    return runs


# On 0408 the field between these letters is the wrinkle-painted sheet.
# The replacement G5, ELT, fuel pump and A/P legends have visible tape.
PRINTED = {
    "Bus0", "Bus1", "Bus2", "Bus3", "Bus4", "Bus5", "Bus7", "Bus8",
    "TrimTake", "TrimOff", "Lights", "Shutoff", "Avionics", "AvionicsMaster", "AvionicsOn", "TrimDown", "TrimUp",
    *(f"{prefix}{i}" for prefix in ("Light", "Off") for i in range(1, 7)),
}


FUEL = {f"Fuel{i}" for i in range(6)}
GATE = {"Flap0", "Flap1", "Flap2", "Flap3", "WING", "FLAPS"}


def on_paint(path):
    """Factory screen print on the wrinkle finish, distinct from applied label tape."""
    if "/Placards/" not in path:
        return False
    name = path.rsplit("/", 1)[-1]
    return (name in FUEL or name in GATE or name in PRINTED or name in ("Bright0", "Bright1", "Jack", "Flaps", "FlapsExtended")
            or name.startswith(("Vents", "Power", "Alternate", "Dimmer", "Mixture")))


def card_art(name, text, width, height):
    """Fit both columns and the small plate number independently of the main rows."""
    rows = NOTICE[name]
    if text != "\n".join(" ".join(words for _, _, words in row) for row in rows):
        raise ValueError(f"{name} lost a line")
    ink = []
    for i, row in enumerate(rows):
        for left, right, words in row:
            cap = 2.24 if words == "0505087-23" else 2.81
            span = sum(GLYPHS[c][0] + 2.6 for c in words) - 2.6
            for ch, x, step in word_fit(name, words, span, 2.6, (right-left)/span):
                base = [(x + (left+right)/2)/width, (i+.406)/len(rows)]
                ink.append((outline(ch, .48) - [0, 10]) * [step/width, cap/(20*height)] + base)
    return np.vstack(ink)


def edges(path, text, points, supports=None):
    """Fit the longest line between the measured ends. Shorter lines share its scale."""
    if any(ch not in GLYPHS and ch != "\n" for ch in text):
        return None
    width, height = np.linalg.norm(points[[1, 3]] - points[0], axis=1) * 1000
    if path.split("/")[-1] in NOTICE:
        return card_art(path.split("/")[-1], text, width, height)
    sizes = lettering(path, text, width, height)
    if sizes is None:
        return None
    extent, cap, pitch = sizes
    lines = text.splitlines()
    tracking = 3.72 if path.startswith("Cabin/ControlLock/Line") else 3.1
    spans = [sum(GLYPHS[c][0] + tracking for c in line) - tracking for line in lines]
    scale = min(.985 * width, extent) / max(spans)
    name = path.split("/")[-1]
    weight = .24 if name.startswith(("Bus", "Light", "Starter", "Speed", "Flaps")) else 0.
    if path.startswith("Cabin/ControlLock/Line"):
        weight = .25 if text == "!" else .405
    if name.startswith("Vents"):
        weight = .78
    if name.startswith("Mic"):
        weight = .41
    if "/Breakers/Row" in path:
        # Measured vertical stems of the condensed tape and recessed numerals in 0408.
        weight = -.32 if name.endswith("Label") else -.20
    # Stroke-centre measurements on the least exposed view of each row.
    shift = .07 if name.startswith("Bus") else 0.
    strokes = []
    # The inter-word spaces in the guard were left clear of ink.
    if path.startswith("Cabin/ControlLock/Line"):
        name = "Guard" + name[-1]
    for row, (line, span) in enumerate(zip(lines, spans, strict=True)):
        y = (row - (len(lines) - 1) / 2) * pitch / height
        if name == "Fuel1":
            # Leave room for the descender under the gallon capacity.
            y -= .34 / height
        inset = shift
        for ch, x, step in word_fit(path.split("/")[-1], line, span, tracking, scale):
            offset = [.5 + (x + inset) / width, .5 + y]
            if name == "Shutoff":
                offset[0] -= .5 * (max(spans) - span) * scale / width
            letter = (outline(ch, weight) - [0, 10]) * [step / width, cap / (20 * height)]
            # Shallow rake of the ink on the lower plate, clearest on NAV
            # and the vertical OFF strokes. Keep the backing square.
            if name.startswith(("Light", "Off", "Power", "Dimmer1")):
                letter[:, 0] += .024 * letter[:, 1] * height / width
            strokes.append(letter + offset)
    if supports is not None and (name.startswith("Guard") or name in GATE):
        # Keep the ink inside a clear margin, away from atlas neighbours.
        top = max(.005, np.min([s[:, 1].min() for s in strokes]) - .012)
        bottom = min(.995, np.max([s[:, 1].max() for s in strokes]) + .012)
        supports.append([(.003, bottom), (.997, bottom), (.997, top), (.003, top)])
    elif supports is not None and (name in PRINTED or name == "Jack"):
        # Trim the carrier to each printed character, retaining the label's
        # continuous ink coordinates for the dial atlas.
        for stroke in strokes:
            left, top = stroke.min(0)
            right, bottom = stroke.max(0)
            supports.append([(left, bottom), (right, bottom), (right, top), (left, top)])
    if path.endswith("/Placards/Jack"):
        # Arrow between the two lines, pointing to the jack on the return.
        arrow = np.array([[-9.8, -.39], [5.2, -.39], [5.2, -1.74], [12., 0.],
                          [5.2, 1.74], [5.2, .39], [-9.8, .39]]) / [width, height] + .5
        if supports is not None:
            supports.extend([[(.10, .55), (.72, .55), (.72, .45), (.10, .45)],
                             [(.70, .70), (.99, .70), (.99, .30), (.70, .30)]])
        strokes.append(np.stack([arrow, np.roll(arrow, -1, axis=0)], axis=1).reshape(-1, 2))
    ink = np.concatenate(strokes).astype(np.float32)
    if not np.all((ink >= 0) & (ink <= 1)):
        raise ValueError(f"{path} lettering exceeds its atlas tile")
    return ink
