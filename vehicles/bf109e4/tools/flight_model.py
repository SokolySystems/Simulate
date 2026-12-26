#!/usr/bin/env python3
"""Writes fdm/bf109e4.xml, the JSBSim flight model of the Bf 109 E-4.

Weights, engine ratings, control travels and stalls are sourced; no source publishes the drag, the lift slope or
the stability derivatives. design/flight_model.json says which value is sourced, fitted, estimated or assumed.

Structural frame: x inches aft of the spinner nose, y inches right, z inches above the propeller axis.
"""
import json
import math
import os

import details
import propeller_map
import shape
import tail
import wing

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
SPEC = os.path.join(ROOT, "design", "vdm_9_11081e.json")
IN, LB, FT = 1 / 0.0254, 1 / 0.45359237, 1 / 0.3048
AREA, SPAN = 174.0, 9.90 * FT  # RAE's area, to which its lift coefficients belong
GEAR_RATIO = 9 / 14
DIAMETER = json.load(open(SPEC, encoding="utf-8"))["diameter_in"] / 12
RATED_RPM, MAX_RPM, MIN_RPM = 2400.0, 2400.0, 1400.0  # last one ESTIMATE
ATA = 28.959  # inHg in 1 kg/cm2
MAP_RATED, MAP_TAKEOFF, STATIC_FT = 1.30 * ATA, 1.40 * ATA, 4500 * FT  # DB 601 A-1 handbook, late supercharger
RATED_HP = 1020 * 0.98632
RAM, BSFC, VE = 0.77, 0.40, 0.86  # see design/flight_model.json
CHARGE_RISE = 158.0  # degR at 2,400 rpm: pressure ratio 2.2 at an ASSUMED 0.7 efficiency
# Charge correction by altitude in feet, fitted to the 5-minute line of the handbook chart: 990, 1060, 1020, 835 and 585 PS
CHARGE = [(0, 1.0785), (6890, 1.0736), (9843, 1.031), (14764, 0.9717), (20013, 0.9847), (25591, 1.0212), (28871, 1.054), (32808, 1.1016), (36089, 1.1437)]
CD0, OSWALD = 0.0248, 0.80  # fitted to the eight level speeds, least squares; assumed
CL_CLEAN, CL_FLAP = 1.383, 1.920  # RAE: 95.5 and 81 mph Vi at 5,580 lb
FLAP_DEG = 42.0
EMPTY, FUEL = 2010.0, 303.0


def chords():
    """Mean aerodynamic chord of the drawn wing and its quarter point, metres aft of the spinner nose."""
    steps = [(i + 0.5) * wing.HALF_SPAN / 400 for i in range(400)]
    chord = lambda x: wing.chord(max(x, wing.ROOT_X))
    area = sum(map(chord, steps))
    return sum(chord(x) ** 2 for x in steps) / area, sum((wing.lead(max(x, wing.ROOT_X)) + chord(x) / 4) * chord(x) for x in steps) / area


MAC, QUARTER = chords()
CG = wing.ROOT_LEAD + 24.8 * 0.0254  # RAE: 24.8 in aft of the root leading edge at 5,580 lb, gear down


def at(s, y, z):
    """Structural location in inches from metres."""
    return f"<x> {s * IN:.2f} </x> <y> {y * IN:.2f} </y> <z> {z * IN:.2f} </z>"


PROPELLER = propeller_map.Propeller(SPEC)


def rows(pairs, pad=28):
    """A one-way JSBSim table body."""
    return "\n".join(" " * pad + f"{a:>10g}{b:>10.4f}" for a, b in pairs)


def lookup(prop, pairs):
    """A one-way table factor."""
    return f"""<table>
                            <independentVar lookup="row">{prop}</independentVar>
                            <tableData>
{rows(pairs)}
                            </tableData>
                        </table>"""


RADIATORS_IN_FLIGHT = lookup("velocities/vc-kts", [(146, 0.5), (200, 0.0)])  # best climb is 139 kt at most; where they close is an ESTIMATE


def fcs(name, body, output=None):
    """One flight-control function; `body` is its expression."""
    out = f"\n                <output>{output}</output>" if output else ""
    return f"""            <fcs_function name="{name}">
                <function> {body} </function>{out}
            </fcs_function>
"""


def p(name):
    return f"<property>{name}</property>"


def v(value):
    return f"<value> {value:.7g} </value>"


def op(kind, *terms):
    return f"<{kind}> {' '.join(terms)} </{kind}>"


LOADS = (  # name, kilograms, station, side, height. Stations read off the model, ESTIMATE
    ("Pilot and parachute", 100.0, 3.45, 0.15),
    ("Engine oil, 30 L", 27.0, 0.75, 0.10),
    ("Ammunition, by difference to the stated load", 100.0, 2.45, 0.10),
)
TANK = (3.95, -0.10)  # station and height of the tank under and behind the seat, ESTIMATE
EMPTY_CG = (2540.0 * CG - FUEL * TANK[0] - sum(kg * s for _, kg, s, _ in LOADS)) / EMPTY  # so that the loaded aircraft balances where RAE weighed it


def mass():
    """Equipped empty weight, then the load that makes 2,540 kg."""
    slugs = EMPTY * LB / 32.174
    length = shape.LENGTH * FT
    inertia = [slugs * (r * d / 2) ** 2 for r, d in ((0.25, SPAN), (0.38, length), (0.39, (SPAN + length) / 2))]
    out = "".join(f"""        <{n} unit="SLUG*FT2"> {i:.0f} </{n}>\n""" for n, i in zip(("ixx", "iyy", "izz"), inertia))
    out += f"""        <emptywt unit="LBS"> {EMPTY * LB:.1f} </emptywt>
        <location name="CG" unit="IN"> {at(EMPTY_CG, 0, 0.0)} </location>
"""
    for name, kg, s, z in LOADS:
        out += f"""        <pointmass name="{name}">
            <weight unit="LBS"> {kg * LB:.1f} </weight>
            <location name="POINTMASS" unit="IN"> {at(s, 0, z)} </location>
        </pointmass>
"""
    return f"    <mass_balance>\n{out}    </mass_balance>\n"


def contact(kind, name, s, y, z, spring, damp, brake="NONE", steer=0.0):
    """One ground contact."""
    gear = f"""
            <max_steer unit="DEG"> {steer} </max_steer>
            <brake_group> {brake} </brake_group>
            <retractable> {int(steer == 0.0)} </retractable>""" if kind == "BOGEY" else ""
    return f"""        <contact type="{kind}" name="{name}">
            <location unit="IN"> {at(s, y, z)} </location>
            <static_friction> 0.80 </static_friction>
            <dynamic_friction> 0.50 </dynamic_friction>
            <rolling_friction> 0.020 </rolling_friction>
            <spring_coeff unit="LBS/FT"> {spring} </spring_coeff>
            <damping_coeff unit="LBS/FT/SEC"> {damp} </damping_coeff>{gear}
        </contact>
"""


def ground():
    """Tailwheel first: the loader reads unit 0 as the single wheel. It swivels freely and stays down.

    The contacts stand where the unloaded struts hold the tyres; 4,700 kg press a main strut in by 224 mm (manual)."""
    _, _, axle, down, _, _ = details.leg_axes()
    hub = [a + details.STATIC * d for a, d in zip(axle, down)]
    x, s, z = hub[0] + math.sin(details.CAMBER) * details.TYRE[0], shape.ORIGIN_S - hub[1], hub[2] - math.cos(details.CAMBER) * details.TYRE[0]
    out = contact("BOGEY", "TAIL", details.TAIL_AXLE[1], 0, details.TAIL_AXLE[2] - details.TAIL_STATIC - details.TAIL_TYRE[0], 5500, 420, steer=360.0)
    for name, side in (("LEFT", -1), ("RIGHT", 1)):
        out += contact("BOGEY", f"{name}_MAIN", s, side * x, z, 14100, 1300, name)
    out += contact("STRUCTURE", "BELLY", 2.0, 0, -0.55, 40000, 5000)
    out += contact("STRUCTURE", "PROPELLER", 0.20, 0, -DIAMETER / FT / 2, 30000, 4000)
    for name, side in (("LEFT_WINGTIP", -1), ("RIGHT_WINGTIP", 1)):
        out += contact("STRUCTURE", name, 2.7, side * 4.9, wing.skin_z(4.7, 2.7, -1), 15000, 2000)
    return f"    <ground_reactions>\n{out}    </ground_reactions>\n"


def propulsion():
    """One tank, one DB 601 A-1 and its propeller."""
    tanks = f"""        <tank type="FUEL">
            <location unit="IN"> {at(TANK[0], 0, TANK[1])} </location>
            <capacity unit="LBS"> {FUEL * LB:.1f} </capacity>
            <contents unit="LBS"> {FUEL * LB:.1f} </contents>
            <density unit="LBS/GAL"> {FUEL / 400 * 3.785412 * LB:.2f} </density>
        </tank>
"""
    return f"""    <propulsion>
{tanks}        <engine>
            <feed> 0 </feed>
            <piston_engine name="db601_a1">
                <!-- 150 x 160 mm, 12 cylinders, direct injection, blower on a slipping hydraulic coupling. Five minutes:
                     990 PS at sea level and 1,020 PS at 4,500 m, 1.30 ata, 2,400 rpm; one minute: 1,100 PS at 1.40 ata,
                     open above 98 % throttle. -->
                <minmp unit="INHG"> 8.0 </minmp>
                <maxmp unit="INHG"> 29.9 </maxmp>
                <displacement unit="IN3"> {33.93 * 61.0237:.1f} </displacement>
                <bore unit="IN"> {150 / 25.4:.3f} </bore>
                <stroke unit="IN"> {160 / 25.4:.3f} </stroke>
                <cylinders> 12 </cylinders>
                <cylinder-head-mass unit="LBS"> 12 </cylinder-head-mass>
                <compression-ratio> 6.9 </compression-ratio>
                <maxhp> {RATED_HP:.1f} </maxhp>
                <cycles> 4.0 </cycles>
                <idlerpm> 600.0 </idlerpm>
                <maxrpm> {MAX_RPM} </maxrpm>
                <maxthrottle> 1.0 </maxthrottle>
                <minthrottle> 0.0 </minthrottle>
                <sparkfaildrop> 0.10 </sparkfaildrop>
                <volumetric-efficiency> {VE} </volumetric-efficiency>
                <bsfc unit="LBS/HP*HR"> {BSFC} </bsfc>
                <boost-loss-factor> 0.0 </boost-loss-factor>
                <ram-air-factor> {RAM} </ram-air-factor>
                <boostoverride> 0 </boostoverride>
                <numboostspeeds> 1 </numboostspeeds>
                <takeoffboost unit="INHG"> {MAP_TAKEOFF - 29.92:.3f} </takeoffboost>
                <ratedboost1 unit="INHG"> {MAP_RATED - 29.92:.3f} </ratedboost1>
                <ratedpower1> {RATED_HP:.1f} </ratedpower1>
                <ratedrpm1> {RATED_RPM} </ratedrpm1>
                <ratedaltitude1> {STATIC_FT:.0f} </ratedaltitude1>
            </piston_engine>
            <thruster>
                <location unit="IN"> {at(shape.PROP_S, 0, 0)} </location>
                <orient unit="DEG"> <roll> 0.0 </roll> <pitch> 0.0 </pitch> <yaw> 0.0 </yaw> </orient>
                <sense> 1 </sense>
                <propeller name="vdm_9_11081e">
                    <!-- Tables generated by tools/propeller_map.py from design/vdm_9_11081e.json: NACA TR 658. -->
                    <!-- About 17 slug ft2 by estimate; below roughly 40 JSBSim's half-second running start overshoots and stops the engine. -->
                    <ixx> 40.0 </ixx>
                    <diameter unit="IN"> {DIAMETER * 12:.2f} </diameter>
                    <numblades> 3 </numblades>
                    <gearratio> {1 / GEAR_RATIO:.5f} </gearratio>
                    <minpitch> 22.5 </minpitch>
                    <maxpitch> 60.0 </maxpitch>
                    <minrpm> {MIN_RPM * GEAR_RATIO:.1f} </minrpm>
                    <maxrpm> {MAX_RPM * GEAR_RATIO:.1f} </maxrpm>
                    <table name="C_THRUST" type="internal">
                        <tableData>
{PROPELLER.body("ct")}
                        </tableData>
                    </table>
                    <table name="C_POWER" type="internal">
                        <tableData>
{PROPELLER.body("cp")}
                        </tableData>
                    </table>
                </propeller>
            </thruster>
        </engine>
    </propulsion>
"""


def tip_loss_force():
    """What the propeller tips lose to compressibility, against the thrust (NACA TR 639; see propeller_map.py)."""
    e = "propulsion/engine[0]"
    mach = op("quotient", op("product", p(f"{e}/engine-rpm"), v(propeller_map.tip_mach_factor(DIAMETER, GEAR_RATIO))), p("atmosphere/a-fps"))
    return f"""    <external_reactions>
        <force name="propeller-tip-loss" frame="BODY">
            <function>
                <product>
                    <max> <property>{e}/thrust-lbs</property> <value> 0 </value> </max>
                    <difference>
                        <table>
                            <independentVar lookup="row">fcs/governor-advance-ratio</independentVar>
                            <independentVar lookup="column">fcs/governor-power-coefficient</independentVar>
                            <independentVar lookup="table">fcs/propeller-tip-mach</independentVar>
{PROPELLER.loss_table(" " * 28)}                        </table>
                        <value> 1 </value>
                    </difference>
                </product>
            </function>
            <location unit="IN"> {at(shape.PROP_S, 0, 0)} </location>
            <direction> <x> 1 </x> <y> 0 </y> <z> 0 </z> </direction>
        </force>
    </external_reactions>
""", fcs("fcs/propeller-tip-mach", mach)


def engine_channel():
    """Metered fuel, blower heating and the constant-speed governor, as vehicles/p38g does them."""
    e = "propulsion/engine[0]"
    disc = DIAMETER * GEAR_RATIO / 60
    out = """            <switch name="fcs/mixture-phi">
                <default value="1.20"/>
                <test logic="AND" value="0.0"> fcs/mixture-cmd-norm[0] LT 0.08 </test>
            </switch>
"""
    out += fcs("fcs/mixture-amc", op("product", p("fcs/mixture-phi"), p("atmosphere/P-psf"), v(3.6349e-4)), "fcs/mixture-pos-norm[0]")
    # A gear-driven blower heats the charge by its tip speed, whatever the throttle does.
    out += fcs(f"{e}/charge-density-factor", op("quotient", p("atmosphere/T-R"), op("sum", p("atmosphere/T-R"), op("product", v(CHARGE_RISE), op("pow", op("quotient", p(f"{e}/engine-rpm"), v(RATED_RPM)), v(2))))))
    out += fcs(f"{e}/charge-volumetric-efficiency", op("product", p(f"{e}/charge-density-factor"), lookup("atmosphere/pressure-altitude", CHARGE), v(VE)), f"{e}/volumetric-efficiency")
    out += fcs(f"{e}/governor-rpm-req", op("sum", v(MIN_RPM), op("product", p("fcs/advance-cmd-norm[0]"), v(MAX_RPM - MIN_RPM))))
    out += fcs("fcs/governor-advance-ratio", op("quotient", p("velocities/vt-fps"), op("product", p(f"{e}/governor-rpm-req"), v(disc))))
    out += tip_loss_force()[1]
    ready = op("product", op("difference", p(f"{e}/map-inhg"), v(10)), p(f"{e}/charge-density-factor"), v(READY))
    power = op("product", op("max", p(f"{e}/power-hp"), ready), v(550))
    speed = op("pow", op("quotient", p(f"{e}/governor-rpm-req"), v(60 / GEAR_RATIO)), v(3))
    out += fcs("fcs/governor-power-coefficient", op("quotient", power, op("product", p("atmosphere/rho-slugs_ft3"), speed, v(DIAMETER**5))))
    out += fcs("fcs/governor-rpm-trim-rate", op("product", op("difference", p(f"{e}/engine-rpm"), p(f"{e}/governor-rpm-req")), v(0.01)))
    out += """            <integrator name="fcs/governor-rpm-trim">
                <input> fcs/governor-rpm-trim-rate </input>
                <c1> 1.0 </c1>
                <clipto> <min> -6.0 </min> <max> 6.0 </max> </clipto>
            </integrator>
"""
    beta = f"""<table>
                    <independentVar lookup="row">fcs/governor-advance-ratio</independentVar>
                    <independentVar lookup="column">fcs/governor-power-coefficient</independentVar>
                    <tableData>
{PROPELLER.body("beta")}
                    </tableData>
                </table>"""
    return out + fcs("fcs/governor-blade-angle", op("max", v(22.5), op("min", v(60), op("sum", beta, p("fcs/governor-rpm-trim")))), f"{e}/blade-angle")


def surface(name, source, low, high, output):
    """A control surface moved in proportion to its command."""
    return f"""            <aerosurface_scale name="{name}">
                <input>{source}</input>
                <range> <min> {low} </min> <max> {high} </max> </range>
                <output>{output}</output>
            </aerosurface_scale>
"""


def moved(name, source, seconds, output, full=1.0):
    """A part driven at a steady rate."""
    return f"""            <kinematic name="{name}">
                <input>{source}</input>
                <traverse>
                    <setting> <position> 0 </position> <time> 0 </time> </setting>
                    <setting> <position> {full} </position> <time> {seconds} </time> </setting>
                </traverse>
                <output>{output}</output>
            </kinematic>
"""


READY = 38.0  # horsepower for each inch of manifold pressure above 10 at 2,400 rpm, so that the governor leads a throttle movement
# RAE: at 400 mph the pilot, pushing with all his strength, can apply one fifth of the aileron. The force needed grows
# with dynamic pressure, so the share he can hold falls as its inverse from there. The elevator, "heavy" in the same report, is an ESTIMATE.
AILERON_QBAR, ELEVATOR_QBAR = 0.2 * 0.5 * 0.0023769 * (400 * 1.46667) ** 2, 150.0


def held(command, limit):
    """Command cut down to what the pilot's strength can hold."""
    return op("product", p(command), op("min", v(1), op("quotient", v(limit), op("max", p("aero/qbar-psf"), v(1)))))


def controls():
    """Engine, surfaces, flaps, gear, slats and radiator flaps."""
    deg = math.radians
    share = op("quotient", p("fcs/flap-pos-deg"), v(FLAP_DEG))
    droop = op("product", v(deg(12.5)), share)
    up, down = op("sum", v(deg(26.667)), op("product", v(deg(25 - 26.667)), share)), op("sum", v(deg(13.333)), op("product", v(deg(15.667 - 13.333)), share))
    cmd = p("fcs/aileron-force-limited")
    left = op("sum", droop, op("product", cmd, op("ifthen", op("gt", cmd, v(0)), down, up)))
    right = op("difference", droop, op("product", cmd, op("ifthen", op("gt", cmd, v(0)), up, down)))
    pitch = op("product", p("fcs/elevator-force-limited"), op("ifthen", op("gt", p("fcs/elevator-force-limited"), v(0)), v(deg(34)), v(deg(33))))
    parked = op("ifthen", op("gt", p("gear/unit[1]/WOW"), v(0.5)), v(1), v(0))
    # RAE: the slats open at 111 mph indicated clean and 90 mph with flaps, lift coefficients 0.82 and 1.09
    opening = lookup("fcs/flap-pos-deg", [(0, slat_alpha(0.0, 0.815)), (FLAP_DEG, slat_alpha(FLAP_DEG, 1.085))])
    slat = op("ifthen", op("lt", p("aero/qbar-psf"), v(4)), v(0), op("max", v(0), op("min", v(1), op("quotient", op("difference", p("aero/alpha-deg"), opening), v(3)))))
    return f"""    <flight_control name="FCS: bf109e4">
        <property value="0">systems/radiator-flap-cmd-norm</property>
        <channel name="Engine">
{engine_channel()}        </channel>
        <channel name="Pitch">
{fcs("fcs/elevator-force-limited", held("fcs/elevator-cmd-norm", ELEVATOR_QBAR))}{fcs("fcs/elevator-travel", pitch, "fcs/elevator-pos-rad")}{fcs("fcs/tailplane-wheel", lookup("fcs/pitch-trim-cmd-norm", [(-1, deg(-8)), (0, 0.0), (1, deg(3))]))}{lag("fcs/tailplane-screw", "fcs/tailplane-wheel", 2.0, "fcs/tailplane-pos-rad")}        </channel>
        <channel name="Roll">
{fcs("fcs/aileron-force-limited", held("fcs/aileron-cmd-norm", AILERON_QBAR))}{fcs("fcs/left-aileron-travel", left, "fcs/left-aileron-pos-rad")}{fcs("fcs/right-aileron-travel", right, "fcs/right-aileron-pos-rad")}{fcs("fcs/aileron-difference", op("product", v(0.5), op("difference", p("fcs/left-aileron-pos-rad"), p("fcs/right-aileron-pos-rad"))))}        </channel>
        <channel name="Yaw">
{surface("fcs/rudder-control", "fcs/rudder-cmd-norm", round(-deg(34), 4), round(deg(34), 4), "fcs/rudder-pos-rad")}        </channel>
        <channel name="Flaps and gear">
{moved("fcs/flap-drive", "fcs/flap-cmd-norm", 8, "fcs/flap-pos-norm")}{fcs("fcs/flap-angle", op("product", p("fcs/flap-pos-norm"), v(FLAP_DEG)), "fcs/flap-pos-deg")}{moved("fcs/gear-drive", "gear/gear-cmd-norm", 10, "gear/gear-pos-norm")}            <!-- The runtime reads each leg by itself; the tailwheel is fixed and stays down. -->
{fcs("fcs/tail-gear-leg", op("sum", v(1.0), v(0.0)), "gear/unit[0]/pos-norm")}{fcs("fcs/left-gear-leg", p("gear/gear-pos-norm"), "gear/unit[1]/pos-norm")}{fcs("fcs/right-gear-leg", p("gear/gear-pos-norm"), "gear/unit[2]/pos-norm")}        </channel>
        <channel name="Slats and radiators">
            <!-- Doors 0 and 1 are the slats, 2 and 3 the radiator flaps. No radiator lever is wired yet: open on the wheels, half closed in the climb as the manual says, closed at speed. -->
{fcs("systems/slat-demand", slat)}{lag("systems/left-slat", "systems/slat-demand", 8.0, "systems/door[0]/pos-norm")}{lag("systems/right-slat", "systems/slat-demand", 8.0, "systems/door[1]/pos-norm")}{fcs("systems/radiator-demand", op("max", p("systems/radiator-flap-cmd-norm"), op("max", parked, RADIATORS_IN_FLIGHT)))}{moved("systems/left-radiator", "systems/radiator-demand", 6, "systems/door[2]/pos-norm")}{moved("systems/right-radiator", "systems/radiator-demand", 6, "systems/door[3]/pos-norm")}        </channel>
    </flight_control>
"""


def lag(name, source, rate, output):
    """A part that follows its demand with a short delay."""
    return f"""            <lag_filter name="{name}">
                <input> {source} </input>
                <c1> {rate} </c1>
                <output> {output} </output>
            </lag_filter>
"""


SLOPE, ZERO = 0.0765, -3.9  # lifting line at aspect ratio 6.05; incidence 1.7 deg and a 2 % cambered section
FLAPS = {0: (0.0, CL_CLEAN), 20: (0.42, 1.66), FLAP_DEG: (0.72, CL_FLAP)}  # lift added and peak; the middle row is ESTIMATED


def slat_alpha(flap, lift):
    """Angle of attack in degrees at which the wing carries a lift coefficient."""
    return round((lift - FLAPS[flap][0]) / SLOPE + ZERO, 2)


def lift_table():
    """Lift coefficient by body angle of attack and flap angle: straight, then a rounded, gentle stall."""
    slope, zero, flaps = SLOPE, ZERO, FLAPS
    alphas = [-20, -12, -4, 0, 4, 6, 8, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 25, 30, 40, 90]
    out = [" " * 34 + "".join(f"{f:>10g}" for f in flaps)]
    for a in alphas:
        line = ""
        for shift, peak in flaps.values():
            reach = (peak - shift) / slope + zero  # where the straight line would touch the peak
            knee, top = reach - 2.5, reach + 2.5
            value = slope * (a - zero) + shift
            if knee < a <= top:
                value = peak - slope * (top - a) ** 2 / 10
            elif a > top:
                value = max(peak - 0.030 * (a - top), 0.45 * peak * (90 - a) / 60)
            line += f"{max(value, -0.90):>10.4f}"
        out.append(" " * 24 + f"{math.radians(a):>10.4f}" + line)
    return "\n".join(out)


def term(name, *factors):
    """One coefficient times its state variables."""
    body = "".join(f"                    {v(f) if isinstance(f, (int, float)) else f if f.startswith('<') else p(f)}\n" for f in factors)
    return f"""            <function name="aero/coefficient/{name}">
                <product>
{body}                </product>
            </function>
"""


Q, SW, BW, CW = "aero/qbar-psf", "metrics/Sw-sqft", "metrics/bw-ft", "metrics/cbarw-ft"
QT = "aero/tail-qbar-psf"
WASH = 0.8  # share of the far wake speed that reaches the tail, ESTIMATE
B2, C2 = "aero/bi2vel", "aero/ci2vel"
ROLL, PITCH, YAW = "velocities/p-aero-rad_sec", "velocities/q-aero-rad_sec", "velocities/r-aero-rad_sec"


def tail_terms():
    """Tail areas of the drawn outlines and the derivatives they give by strip theory; all ESTIMATES."""
    area, wing_area = 24.46 / FT**2, AREA / FT**2  # RAE
    arm = 7.62 + tail.TAIL_SHIFT - CG
    volume = area * arm / (wing_area * MAC)
    slope = 3.7  # per radian at the tail's aspect ratio of 4.1
    fin_area, fin_arm = 12.61 / FT**2, 7.95 - CG
    fin = fin_area * fin_arm / (wing_area * 9.90)
    return {
        "area": area, "arm": arm, "fin_area": fin_area, "fin_arm": fin_arm, "Cmit": -slope * 0.95 * volume,
        "Cmde": -slope * 0.60 * 0.95 * volume, "Cmq": -1.15 * 2 * slope * volume * arm / MAC,
        "Cmadot": -0.45 * 2 * slope * volume * arm / MAC, "Cmalpha": -0.55 * slope * 0.95 * volume + 0.33,
        "Cnb": 2.9 * fin - 0.035, "Cnr": -2 * 2.9 * fin * fin_arm / 9.90 - 0.015, "Cndr": -2.9 * 0.70 * fin,
    }


def aerodynamics():
    """The six axes."""
    t = tail_terms()
    wave = [(0.0, 0.0), (0.60, 0.0), (0.66, 0.002), (0.70, 0.010), (0.75, 0.035), (0.80, 0.080)]
    lift = f"""            <function name="aero/coefficient/CLalpha">
                <product>
                    {p(Q)}
                    {p(SW)}
                    <table>
                        <independentVar lookup="row">aero/alpha-rad</independentVar>
                        <independentVar lookup="column">fcs/flap-pos-deg</independentVar>
                        <tableData>
{lift_table()}
                        </tableData>
                    </table>
                </product>
            </function>
""" + term("CLde", Q, SW, "fcs/elevator-pos-rad", 0.36)
    drag = term("CD0", Q, SW, CD0) + term("CDi", Q, SW, "aero/cl-squared", 1 / (math.pi * SPAN**2 / AREA * OSWALD))
    drag += term("CDstall", Q, SW, lookup("aero/alpha-rad", [(-0.35, 0.10), (-0.21, 0.0), (0.21, 0.0), (0.31, 0.06), (0.44, 0.18), (1.57, 1.1)]))
    drag += term("CDmach", Q, SW, lookup("velocities/mach", wave))
    drag += term("CDflap", Q, SW, "fcs/flap-pos-norm", 0.060) + term("CDgear", Q, SW, "gear/gear-pos-norm", 0.026)
    drag += term("CDradiators", Q, SW, "systems/door[2]/pos-norm", 0.0070) + term("CDbeta", Q, SW, "aero/mag-beta-rad", 0.12)
    side = term("CYb", Q, SW, "aero/beta-rad", -0.55) + term("CYdr", QT, SW, "fcs/rudder-pos-rad", 0.12)
    roll = term("Clb", Q, SW, BW, "aero/beta-rad", -0.085) + term("Clp", Q, SW, BW, B2, ROLL, -0.46)
    roll += term("Clr", Q, SW, BW, B2, YAW, 0.12) + term("Clda", Q, SW, BW, "fcs/aileron-difference", 0.150)
    pitch = term("Cm0", Q, SW, CW, 0.025) + term("Cmalpha", Q, SW, CW, "aero/alpha-rad", t["Cmalpha"])
    pitch += term("Cmtailplane", QT, SW, CW, "fcs/tailplane-pos-rad", t["Cmit"])
    pitch += term("Cmde", QT, SW, CW, "fcs/elevator-pos-rad", t["Cmde"]) + term("Cmq", Q, SW, CW, C2, PITCH, t["Cmq"])
    pitch += term("Cmadot", Q, SW, CW, C2, "aero/alphadot-rad_sec", t["Cmadot"]) + term("Cmflap", Q, SW, CW, "fcs/flap-pos-norm", -0.06)
    yaw = term("Cnb", Q, SW, BW, "aero/beta-rad", t["Cnb"]) + term("Cnr", QT, SW, BW, B2, YAW, t["Cnr"])
    yaw += term("Cnp", Q, SW, BW, B2, ROLL, -0.03) + term("Cndr", QT, SW, BW, "fcs/rudder-pos-rad", t["Cndr"])
    axes = (("LIFT", lift), ("DRAG", drag), ("SIDE", side), ("ROLL", roll), ("PITCH", pitch), ("YAW", yaw))
    # The tail stands in the propeller wash: far wake speed is twice the induced speed at the disc.
    wake = op("sum", p("velocities/vt-fps"), op("product", v(2 * WASH), p("propulsion/engine[0]/prop-induced-velocity_fps")))
    wash = f"""        <function name="{QT}">
            {op("product", v(0.5), p("atmosphere/rho-slugs_ft3"), op("pow", wake, v(2)))}
        </function>
"""
    return "    <aerodynamics>\n" + wash + "".join(f"""        <axis name="{n}">\n{body}        </axis>\n""" for n, body in axes) + "    </aerodynamics>\n"


def document():
    """The whole model."""
    t = tail_terms()
    points = "".join(f"""        <location name="{n}" unit="IN"> {at(*w)} </location>\n""" for n, w in (("AERORP", (QUARTER, 0, 0)), ("EYEPOINT", (3.48, 0, 0.66)), ("VRP", (QUARTER, 0, 0))))
    return f"""<?xml version="1.0"?>
<!-- Generated by vehicles/bf109e4/tools/flight_model.py; do not edit. -->
<fdm_config name="bf109e4" version="2.0" release="BETA">
    <fileheader>
        <author>Simulate Reference Flight Dynamics</author>
        <filecreationdate>2026-12-25</filecreationdate>
        <version>0.1</version>
        <description>Messerschmitt Bf 109 E-4, W.Nr 4101. Fitted to the maker's E-3 specification and RAE R and M 2361, because no trial of an E-4 was found.</description>
    </fileheader>
    <metrics>
        <wingarea unit="FT2"> {AREA:.2f} </wingarea>
        <wingspan unit="FT"> {SPAN:.3f} </wingspan>
        <chord unit="FT"> {MAC * FT:.3f} </chord>
        <htailarea unit="FT2"> {t["area"] * FT**2:.1f} </htailarea>
        <htailarm unit="FT"> {t["arm"] * FT:.2f} </htailarm>
        <vtailarea unit="FT2"> {t["fin_area"] * FT**2:.1f} </vtailarea>
        <vtailarm unit="FT"> {t["fin_arm"] * FT:.2f} </vtailarm>
{points}    </metrics>
{mass()}{ground()}{propulsion()}{controls()}{tip_loss_force()[0]}{aerodynamics()}</fdm_config>
"""


def main():
    """Writes the model with LF line endings."""
    path = os.path.join(ROOT, "fdm", "bf109e4.xml")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(document())
    total = EMPTY + FUEL + sum(l[1] for l in LOADS)
    print(f"mean chord {MAC:.3f} m, quarter at s {QUARTER:.3f} m, balance {(CG - QUARTER) / MAC + 0.25:.3f}, empty balance s {EMPTY_CG:.3f} m, {total:.0f} kg; {({k: round(x, 3) for k, x in tail_terms().items()})}")


if __name__ == "__main__":
    main()
