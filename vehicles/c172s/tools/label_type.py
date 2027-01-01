"""Small type on the pedestal, microphone and fuel selector.

Filled contours use the same twenty-unit cap grid as the breaker panel.
The lowercase row has a 14-unit x-height with descenders to 26. No fonts
or photographs are embedded in the aircraft.
"""


def mixed_case(caps):
    """Return the lower-case alphabet and extra sorts read in 0069, 1828 and 1830."""
    result = {
        "'": (3, "0 0 3 0 2.3 6 .5 6"),
        ",": (4, "1 17 4 17 4 20 2.1 23 0 23 1.6 20 1 20"),
        ":": (3, "0 6 3 6 3 9 0 9 / 0 17 3 17 3 20 0 20"),
        "j": (6, "3 0 6 0 6 3 3 3 / 3 6 6 6 6 21 5 24 3 25 0 25 0 22 2 22 3 21"),
        "°": (8, "1 1 4 0 7 1 8 4 7 7 4 8 1 7 0 4 / 2 4 2.7 5.4 4 6 5.4 5.4 6 4 5.4 2.7 4 2 2.7 2.7"),
        "4": (14, "0 12 8 0 12 0 12 12 14 12 14 15 12 15 12 20 9 20 9 15 0 15 / 3.3 12 9 12 9 3.5"),
        "7": (13, "0 0 13 0 13 2.6 9.8 7.4 7.3 13.6 6.2 20 3 20 4 13.5 6.7 7.1 9.5 3 0 3"),
        "8": (14, "7 0 10.5 .6 13 2.5 13.5 5.6 12.4 8.4 11 9.5 13.4 11.6 14 14.5 13 17.3 10.6 19.4 7 20"
              " 3.4 19.4 1 17.3 0 14.5 .6 11.6 3 9.5 1.6 8.4 .5 5.6 1 2.5 3.5 .6"
              " / 7 2.8 4.5 3.3 3.6 5.5 4.5 7.7 7 8.3 9.5 7.7 10.4 5.5 9.5 3.3"
              " / 7 10.9 4.3 11.7 3.1 14.1 4.1 16.4 7 17.2 9.9 16.4 10.9 14.1 9.7 11.7"),
        "a": (12, "0 10 1 7.7 3.5 6.3 6.2 6 9.4 6.6 11.6 8.6 11.6 17 12 20 9 20 8.6 18.8 6 20 3 20"
              " 1 19 0 17 0 14.6 1.5 12.9 4 12 8.5 11.3 8.5 10 7 8.8 4.5 8.8 3.2 10"
              " / 8.5 13.5 4.1 14.5 3 15.8 3.9 17.3 6.4 17.3 8.5 15.9"),
        "b": (13, "0 0 3 0 3 7.4 5.8 6 8.5 6 11 7.4 12.6 10 13 13 12.5 16 11 18.7 8.6 20 5.9 20 3 18.6 3 20 0 20"
              " / 6 8.8 4 9.7 3 13 4 16.3 6 17.2 8 17 9.4 15.7 9.9 13 9.4 10.3 8 9"),
        "e": (13, "13 14 3 14 3.9 16.5 6.3 17.4 8.3 17.1 9.5 15.8 12.8 15.8 11.4 18.4 9 19.7 6 20 3 19.3 1 17.6"
              " 0 14.5 0 11.6 1.2 8.9 3.6 6.6 6.4 6 9.7 6.6 11.7 8.5 13 11.6"
              " / 3.1 11.5 9.8 11.5 8.7 9.3 6.5 8.6 4.3 9.3"),
        "f": (8, "0 6 2 6 2 3 3 1 5 0 8 0 8 2.8 5.8 2.8 5 4 5 6 8 6 8 8.7 5 8.7 5 20 2 20 2 8.7 0 8.7"),
        "g": (13, "9.8 6 13 6 13 18 12.3 21.2 10 23.3 7 24 3.5 23.6 .9 22 .4 20 3.9 20 4.8 21.1 7.4 21.4"
              " 9.1 20.4 9.8 17.3 7.1 18.8 4.2 18.8 1.5 17.2 0 14.2 .1 10.6 1.5 7.9 4 6 7 6 9.8 7.4"
              " / 6.4 8.7 4.1 9.7 3.2 12.6 4.2 15 6.4 16 8.6 15.1 9.7 12.6 8.8 9.8"),
        "i": (3, "0 0 3 0 3 3 0 3 / 0 6 3 6 3 20 0 20"),
        "k": (13, "0 0 3 0 3 11.6 8.6 6 12.8 6 7.3 11.5 13 20 9.3 20 5.1 13.7 3 15.8 3 20 0 20"),
        "l": caps["I"],
        "m": (20, "0 6 3 6 3 7.5 5.2 6 7.8 6 10.1 7.9 13 6 16.2 6 18.6 7.1 20 10 20 20 17 20 17 10.9"
              " 15.6 9 13.6 9 11.7 10.8 11.7 20 8.5 20 8.5 10.5 7.3 9 5.3 9 3 10.8 3 20 0 20"),
        "n": (12, "0 6 3 6 3 7.6 5.6 6 8.4 6 10.8 7.3 12 10.2 12 20 9 20 9 11.2 8.4 9.5 6.6 8.9 4.6 9.5 3 11.5 3 20 0 20"),
        "r": (9, "0 6 3 6 3 8 5.8 6.3 9 6 9 9.2 6.5 9.2 4.2 10.5 3.1 12.9 3.1 20 0 20"),
        "t": (8, "0 6 2 6 2 2 5 2 5 6 8 6 8 8.7 5 8.7 5 16.1 6 17.2 8 17.2 8 20 5 20 2.9 19 2 17 2 8.7 0 8.7"),
        "y": (13, "0 6 3.3 6 6.7 15.7 9.9 6 13 6 7.8 20.6 6 23.1 4.1 24 1.3 24 1.3 21.3 3.4 21.3 4.8 19.4"),
    }

    def transformed(spec, sx, sy, dy):
        w, lines = spec
        loops = []
        for line in lines.split("/"):
            xy = [float(v) for v in line.split()]
            p = [(sx*x if sx > 0 else -sx*(w-x), sy*y+dy) for x, y in zip(xy[::2], xy[1::2], strict=True)]
            loops.append(" ".join(f"{x:g} {y:g}" for x, y in p))
        return abs(w*sx), " / ".join(loops)

    for c in "cosvwxz":
        result[c] = transformed(caps[c.upper()], .84, .7, 6.)
    result["d"] = transformed(result["b"], -1., 1., 0.)
    result["p"] = transformed(result["b"], 1., -1., 26.)
    result["q"] = transformed(result["b"], -1., -1., 26.)
    result["u"] = transformed(result["n"], -1., -1., 26.)
    result["h"] = (12, result["n"][1].replace("0 6 3 6", "0 0 3 0", 1))
    result["9"] = transformed(caps["6"], -1., -1., 20.)
    return result


# Read from 1829 with oblique checks in 0406 and 1830. The margins are
# relative to the continuous 105 mm card, including the two indented
# columns. Split the artwork at whole lines to fit the per-tile limit.
CARD_WIDTH = 105.
CARD_PITCH = 4.
NOTICE = {
    "Category": (
        ((3.3, 101.6, "The markings and placards installed in this airplane contain operating"),),
        ((3.3, 101.4, "limitations which must be complied with when operating this airplane"),),
        ((3.3, 98.2, "in the Normal Category.  Other operating limitations which must be"),),
        ((3.3, 100., "complied with when operating this airplane in this category or in the"),),
        ((3.3, 100.3, "Utility Category are contained in the Pilot's Operating Handbook and"),),
        ((3.3, 56.1, "FAA Approved Airplane Flight Manual."),),
    ),
    "Utility": (
        ((8.7, 34.4, "Normal Category -"), (35.1, 82.9, "No acrobatic maneuvers, including")),
        ((35.1, 58., "spins, approved."),),
        ((8.7, 33.6, "Utility Category -"), (35.1, 82.9, "No acrobatic maneuvers approved,")),
        ((35.1, 70.2, "except those listed in the"),),
        ((35.1, 74.3, "Pilot's Operating Handbook."),),
        ((31.2, 81.9, "Baggage compartment and rear seat"),),
        ((31.2, 61.7, "must not be occupied."),),
    ),
    "Recovery": (
        ((8.7, 30.3, "Spin Recovery -"), (31.2, 80.9, "Opposite rudder - forward elevator -")),
        ((31.2, 57.7, "neutralize controls."),),
        ((8.7, 71.3, "Flight into known icing conditions prohibited."),),
        ((3.3, 84.5, "This airplane is certified for the following flight operations"),),
        ((3.3, 68.2, "as of date of original airworthiness certificate:"),),
        ((34.3, 68.4, "DAY - NIGHT - VFR - IFR"), (90.0, 103.0, "0505087-23")),
    ),
}
