"""The single-speed blower of the Sakae 12: its pressure ratio from the impeller, the engine speed and the intake air.

JSBSim multiplies the intake pressure by a number that knows only the engine speed. A gear-driven blower does the same
work on each kilogram of air at one speed, so its pressure ratio rises as the air gets colder. The impeller is on
TAIC sheet 851: 290 mm, geared 7.53 to 1. The head coefficient and the ram recovery are derived from the trials of
c/n 4593 (taib-3), which held 35 inHg up to 14,000 ft in the climb and up to 16,000 ft at 326 mph. No speed row takes part.
"""
import math

IMPELLER_M, GEAR = 0.290, 7.53  # taic-1 sheet 851
TESTED_INHG, TESTED_RPM = 35.0, 2550.0  # taib-3
CLIMB, LEVEL = (14000.0, 105.0), (16000.0, 283.3)  # feet and knots: taib-3 chart at an ASSUMED 105 kt calibrated; taib-3 table, true
COLDEST = (2600.0, 216.65)  # rev/min and kelvin at which JSBSim's multiplier is set: no flight condition asks for more
INHG, HEAT, KT = 3386.38, 1004.7, 0.514444  # Pa; J/(kg K); m/s
PEAK_PISTON_FPS, STROKE_IN = 100.0, 150 / 25.4  # JSBSim's default; jawiki-sakae
PRESSURE_FIT = (2116.217, -7.648932746e-2, 1.0925498604e-6, -7.1135726027e-12, 1.7470331356e-17)  # JSBSim's own fit, psf by feet


def ratio(head, rpm, kelvin):
    """Pressure ratio at an engine speed and a total temperature of the intake air."""
    tip = math.pi * IMPELLER_M * rpm * GEAR / 60
    return (1 + head * tip * tip / (HEAT * kelvin)) ** 3.5


def intake_air(feet, knots, ram, calibrated=False):
    """Pressure in Pa and total temperature in K at the intake, in the standard atmosphere."""
    kelvin = 288.15 - 0.0019812 * feet
    pressure = 101325 * (kelvin / 288.15) ** 5.25588
    speed = knots * KT * (math.sqrt(kelvin / 288.15 * 101325 / pressure) if calibrated else 1.0)
    total = 1 + speed * speed / (2 * HEAT * kelvin)
    return pressure * (1 + ram * (total**3.5 - 1)), kelvin * total


def head_for(inhg, rpm, pressure, kelvin):
    """Head coefficient that gives a manifold pressure from this intake air."""
    tip = math.pi * IMPELLER_M * rpm * GEAR / 60
    return ((inhg * INHG / pressure) ** (1 / 3.5) - 1) * HEAT * kelvin / (tip * tip)


def tested():
    """Head coefficient and ram recovery that give both critical altitudes of the trials."""
    low, high = 0.0, 1.0
    for _ in range(50):
        ram = (low + high) / 2
        climb = head_for(TESTED_INHG, TESTED_RPM, *intake_air(*CLIMB, ram, calibrated=True))
        level = head_for(TESTED_INHG, TESTED_RPM, *intake_air(*LEVEL, ram))
        low, high = (ram, high) if climb < level else (low, ram)
    return climb, ram


def reference_altitude_ft(head, rated_inhg):
    """The altitude at which JSBSim's multiplier, rated pressure over standard pressure, is the largest ratio."""
    want = rated_inhg * 70.7262 / ratio(head, *COLDEST)
    low, high = 0.0, 60000.0
    for _ in range(50):
        middle = (low + high) / 2
        low, high = (middle, high) if sum(c * middle**n for n, c in enumerate(PRESSURE_FIT)) > want else (low, middle)
    return middle


def intake(head, rpm, p, v, op):
    """JSBSim expression for the intake impedance that turns its multiplier into the ratio for the present air.

    JSBSim passes the share e / (e + z) of the intake pressure, with e the peak over the mean piston speed.
    """
    turning = op("max", p(rpm), v(300))
    tip_squared = op("pow", op("product", turning, v(math.pi * IMPELLER_M * GEAR / 60)), v(2))
    warmed = op("quotient", op("product", v(head / HEAT * 1.8), tip_squared), p("propulsion/tat-r"))
    present = op("pow", op("sum", v(1), warmed), v(3.5))
    fixed = op("sum", v(1), op("product", v((ratio(head, *COLDEST) - 1) / COLDEST[0]), turning))
    engine = op("quotient", v(PEAK_PISTON_FPS * 360 / STROKE_IN), turning)
    return op("product", engine, op("max", v(0.001), op("difference", op("quotient", fixed, present), v(1))))


if __name__ == "__main__":
    head, ram = tested()
    print(f"c/n 4593: head coefficient {head:.4f}, ram recovery {ram:.3f}")
    for name, inhg, metres, rpm in (("Japanese rating", 29.92 + 150 / 25.4, 4200, 2500), ("TAIC sheet 851", 35.8, 4206, 2500)):
        rated = head_for(inhg, rpm, *intake_air(metres / 0.3048, 0, 0))
        print(f"{name}: head coefficient {rated:.4f}, c/n 4593 {100 * (head / rated - 1):+.1f} %")
