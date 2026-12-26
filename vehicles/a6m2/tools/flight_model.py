#!/usr/bin/env python3
"""Writes fdm/a6m2.xml, the JSBSim flight model of A6M2 Model 21 c/n 4593.

Performance targets come from Informational Intelligence Summary 85. No source publishes the
aerodynamic coefficients: CD0, the lift peaks and bsfc are fitted, the blower and ram are derived, the stability
terms are estimated from the model's own geometry. design/flight_model.json says which is which.

Structural frame: x inches aft of the spinner tip, y inches right, z inches above the propeller axis.
"""
import json
import math
import os

import blower
import details
import propeller_map
import shape

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
SPEC = os.path.join(ROOT, "design", "sumitomo_hamilton_3b.json")
IN, LB, FT = 1 / 0.0254, 1 / 0.45359237, 1 / 0.3048
AREA, SPAN = 22.44 * FT**2, 12.0 * FT  # jawiki-zero
GEAR_RATIO = 0.6875  # jawiki-sakae
DIAMETER = json.load(open(SPEC, encoding="utf-8"))["diameter_in"] / 12
PROPELLER = propeller_map.Propeller(SPEC)
LOW_STOP, HIGH_STOP = PROPELLER.spec["governing_stops_deg"]
RATED_RPM, MAX_RPM, MIN_RPM = 2500.0, 2550.0, 1400.0  # last one ESTIMATE
MAP_RATED, MAP_TAKEOFF = 29.92 + 150 / 25.4, 29.92 + 250 / 25.4  # jawiki-sakae
HEAD, RAM = blower.tested()  # derived from the two critical altitudes of the 1942 trials
BSFC, VE = 0.3631, 0.86  # fitted to 937 hp at 4,200 m; as vehicles/p38g
CHARGE_RISE = 158.0  # degR at 2,500 rpm: pressure ratio 2.0 at an ASSUMED 0.65 efficiency
CD0, OSWALD = 0.0205, 0.80  # fitted; assumed
CL_CLEAN, CL_FLAP = 1.38, 1.775  # fitted to the power-off stalls
FLAP_DEG = 60.0  # ESTIMATE
EMPTY, OIL_L, GASOLINE = 1754.0, 60.0, 0.72


def chords():
    """Area-weighted mean chord of the drawn wing and its quarter point, metres aft of the spinner tip."""
    rows = json.load(open(os.path.join(ROOT, "design", "wing_planform.json"), encoding="utf-8"))["rows"]
    area = mac = quarter = 0.0
    for (y0, a0, b0), (y1, a1, b1) in zip(rows, rows[1:]):
        c, step = (b0 - a0 + b1 - a1) / 2, y1 - y0
        area += c * step
        mac += c * c * step
        quarter += ((a0 + a1) / 2 + c / 4) * c * step
    return mac / area, quarter / area


MAC, QUARTER = chords()
CG = QUARTER + 0.02 * MAC  # 27 % of the mean chord, ESTIMATE


def at(s, y, z):
    """Structural location in inches from metres."""
    return f"<x> {s * IN:.2f} </x> <y> {y * IN:.2f} </y> <z> {z * IN:.2f} </z>"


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
    ("Pilot and parachute", 80.0, 3.05, 0.25),
    ("Engine oil, 60 L", 54.0, 1.62, 0.0),
    ("Ammunition: 120 rounds 20 mm, 1,400 rounds 7.7 mm", 75.0, 2.35, -0.05),
    ("Radio, sight, guns and other normal load, by difference", 140.0, 3.00, 0.0),
)
TANKS = ((-1.05, 2.40, 190.0, 190.0), (1.05, 2.40, 190.0, 190.0), (0.0, 1.98, 145.0, 62.0))  # y, s, litres full and normal


def mass():
    """Printed empty weight, then the normal load that makes 2,421 kg."""
    slugs = EMPTY * LB / 32.174
    length = shape.LENGTH * FT
    inertia = [slugs * (r * d / 2) ** 2 for r, d in ((0.25, SPAN), (0.38, length), (0.39, (SPAN + length) / 2))]
    out = "".join(f"""        <{n} unit="SLUG*FT2"> {i:.0f} </{n}>\n""" for n, i in zip(("ixx", "iyy", "izz"), inertia))
    out += f"""        <emptywt unit="LBS"> {EMPTY * LB:.1f} </emptywt>
        <location name="CG" unit="IN"> {at(CG, 0, 0.0)} </location>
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
            <retractable> 1 </retractable>""" if kind == "BOGEY" else ""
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
    """Tail wheel first: the loader reads unit 0 as the single wheel. It swivels freely (IIS 85 p. 4)."""
    x, s, z = details.AXLE
    out = contact("BOGEY", "TAIL", 8.592, 0, -0.352 - 0.076, 5000, 500, steer=360.0)
    for name, side in (("LEFT", -1), ("RIGHT", 1)):
        out += contact("BOGEY", f"{name}_MAIN", s, side * x, z - details.TYRE_R, 27000, 2400, name)
    out += contact("STRUCTURE", "BELLY", 2.4, 0, -0.75, 40000, 5000)
    out += contact("STRUCTURE", "PROPELLER", 0.35, 0, -DIAMETER / FT / 2, 30000, 4000)
    for name, side in (("LEFT_WINGTIP", -1), ("RIGHT_WINGTIP", 1)):
        out += contact("STRUCTURE", name, 2.6, side * 6.0, 0.05, 15000, 2000)
    return f"    <ground_reactions>\n{out}    </ground_reactions>\n"


def propulsion():
    """Three tanks, one Sakae 12 and its propeller."""
    tanks = "".join(f"""        <tank type="FUEL">
            <location unit="IN"> {at(s, y, -0.20 if y else 0.05)} </location>
            <capacity unit="LBS"> {full * GASOLINE * LB:.1f} </capacity>
            <contents unit="LBS"> {part * GASOLINE * LB:.1f} </contents>
            <density unit="LBS/GAL"> {GASOLINE * 3.785412 * LB:.2f} </density>
        </tank>
""" for y, s, full, part in TANKS)
    return f"""    <propulsion>
{tanks}        <engine>
            <feed> 0 </feed>
            <feed> 1 </feed>
            <feed> 2 </feed>
            <piston_engine name="sakae_12">
                <!-- 130 x 150 mm, 14 cylinders, single-stage single-speed blower. Rated 950 PS at 2,500 rpm and +150 mmHg
                     at 4,200 m; take-off 940 PS at 2,550 rpm and +250 mmHg, open above 98 % throttle. -->
                <minmp unit="INHG"> 8.0 </minmp>
                <maxmp unit="INHG"> 29.9 </maxmp>
                <displacement unit="IN3"> {27.86 * 61.0237:.1f} </displacement>
                <bore unit="IN"> {130 / 25.4:.3f} </bore>
                <stroke unit="IN"> {150 / 25.4:.3f} </stroke>
                <cylinders> 14 </cylinders>
                <cylinder-head-mass unit="LBS"> 12 </cylinder-head-mass>
                <compression-ratio> 6.7 </compression-ratio>
                <maxhp> 937.0 </maxhp>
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
                <ratedpower1> 937.0 </ratedpower1>
                <!-- Not a rating: these two set the largest pressure ratio of the blower, {blower.ratio(HEAD, *blower.COLDEST):.3f}.
                     fcs/blower-intake brings it down to the ratio at the present speed and air temperature. -->
                <ratedrpm1> {blower.COLDEST[0]:.0f} </ratedrpm1>
                <ratedaltitude1> {blower.reference_altitude_ft(HEAD, MAP_RATED):.0f} </ratedaltitude1>
            </piston_engine>
            <thruster>
                <location unit="IN"> {at(0.35, 0, 0)} </location>
                <orient unit="DEG"> <roll> 0.0 </roll> <pitch> 0.0 </pitch> <yaw> 0.0 </yaw> </orient>
                <sense> 1 </sense>
                <propeller name="sumitomo_hamilton_3b">
                    <!-- NACA TR 658, scaled by blade width: tools/propeller_map.py from design/sumitomo_hamilton_3b.json. -->
                    <!-- About 14 slug ft2 by estimate; below roughly 40 JSBSim's half-second running start overshoots and stops the engine. -->
                    <ixx> 40.0 </ixx>
                    <diameter unit="IN"> {DIAMETER * 12:.2f} </diameter>
                    <numblades> 3 </numblades>
                    <gearratio> {1 / GEAR_RATIO:.5f} </gearratio>
                    <minpitch> {LOW_STOP:.1f} </minpitch>
                    <maxpitch> {HIGH_STOP:.1f} </maxpitch>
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
            <location unit="IN"> {at(0.35, 0, 0)} </location>
            <direction> <x> 1 </x> <y> 0 </y> <z> 0 </z> </direction>
        </force>
    </external_reactions>
""", fcs("fcs/propeller-tip-mach", mach)


def engine_channel():
    """Automatic mixture, blower heating and the constant-speed governor, as vehicles/p38g does them."""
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
    out += fcs(f"{e}/charge-volumetric-efficiency", op("product", p(f"{e}/charge-density-factor"), v(VE)), f"{e}/volumetric-efficiency")
    out += fcs("fcs/blower-intake", blower.intake(HEAD, f"{e}/engine-rpm", p, v, op), f"{e}/air-intake-impedance-factor")
    out += fcs(f"{e}/governor-rpm-req", op("sum", v(MIN_RPM), op("product", p("fcs/advance-cmd-norm[0]"), v(MAX_RPM - MIN_RPM))))
    out += fcs("fcs/governor-advance-ratio", op("quotient", p("velocities/vt-fps"), op("product", p(f"{e}/governor-rpm-req"), v(disc))))
    ready = op("product", op("difference", p(f"{e}/map-inhg"), v(10)), p(f"{e}/charge-density-factor"), v(46))
    power = op("product", op("max", p(f"{e}/power-hp"), ready), v(550))
    speed = op("pow", op("quotient", p(f"{e}/governor-rpm-req"), v(60 / GEAR_RATIO)), v(3))
    out += fcs("fcs/governor-power-coefficient", op("quotient", power, op("product", p("atmosphere/rho-slugs_ft3"), speed, v(DIAMETER**5))))
    out += fcs("fcs/governor-rpm-trim-rate", op("product", op("difference", p(f"{e}/engine-rpm"), p(f"{e}/governor-rpm-req")), v(0.01)))
    out += tip_loss_force()[1]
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
    return out + fcs("fcs/governor-blade-angle", op("max", v(LOW_STOP), op("min", v(HIGH_STOP), op("sum", beta, p("fcs/governor-rpm-trim")))), f"{e}/blade-angle")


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


# Share of full aileron the pilot can hold, by dynamic pressure. Free to about 200 kt, heavy above, and "virtually
# impossible to reverse a turn" above 300 mph indicated (230 psf, IIS 85 p. 4). The numbers are ESTIMATES.
HEAVY = [(0, 1.0), (135, 1.0), (180, 0.70), (230, 0.40), (300, 0.20), (400, 0.10)]


def controls():
    """Engine, surfaces, flaps, gear and the four extra movements."""
    pitch = op("max", v(-1), op("min", v(1), op("sum", p("fcs/elevator-cmd-norm"), p("fcs/pitch-trim-cmd-norm"))))
    parked = op("ifthen", op("gt", p("gear/unit[1]/WOW"), v(0.5)), v(1), v(0))
    return f"""    <flight_control name="FCS: a6m2">
        <property value="0">systems/wing-fold-cmd-norm</property>
        <property value="0">systems/hook-cmd-norm</property>
        <channel name="Engine">
{engine_channel()}        </channel>
        <channel name="Pitch">
{fcs("fcs/pitch-sum", pitch)}{surface("fcs/elevator-control", "fcs/pitch-sum", -0.45, 0.35, "fcs/elevator-pos-rad")}        </channel>
        <channel name="Roll">
{fcs("fcs/aileron-force-limited", op("product", p("fcs/aileron-cmd-norm"), lookup("aero/qbar-psf", HEAVY)))}{surface("fcs/left-aileron-control", "fcs/aileron-force-limited", -0.35, 0.35, "fcs/left-aileron-pos-rad")}{surface("fcs/right-aileron-control", "-fcs/aileron-force-limited", -0.35, 0.35, "fcs/right-aileron-pos-rad")}        </channel>
        <channel name="Yaw">
{surface("fcs/rudder-control", "fcs/rudder-cmd-norm", -0.45, 0.45, "fcs/rudder-pos-rad")}        </channel>
        <channel name="Hydraulics">
{moved("fcs/flap-drive", "fcs/flap-cmd-norm", 5, "fcs/flap-pos-norm")}{fcs("fcs/flap-angle", op("product", p("fcs/flap-pos-norm"), v(FLAP_DEG)), "fcs/flap-pos-deg")}{moved("fcs/gear-drive", "gear/gear-cmd-norm", 12, "gear/gear-pos-norm")}        </channel>
        <channel name="Doors">
            <!-- 0 folding tips, 1 cowl flaps, 7 arrestor hook. No cowl flap lever is wired yet: ASSUMED open on the wheels. -->
{moved("systems/wing-fold", "systems/wing-fold-cmd-norm", 8, "systems/door[0]/pos-norm")}{fcs("systems/cowl-flap-cmd-norm", parked)}{moved("systems/cowl-flaps", "systems/cowl-flap-cmd-norm", 4, "systems/door[1]/pos-norm")}{moved("systems/hook", "systems/hook-cmd-norm", 2, "systems/door[7]/pos-norm")}        </channel>
    </flight_control>
"""


def lift_table():
    """Lift coefficient by body angle of attack and flap angle: straight, then a rounded, gentle stall."""
    slope, zero = 0.081, -3.0  # lifting line at aspect ratio 6.4; mean incidence 1.2 deg on a 2 % cambered section
    flaps = {0: (0.0, CL_CLEAN), FLAP_DEG: (0.62, CL_FLAP)}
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
    plan = [(0.0, *shape.TAIL[0][1:])] + list(shape.TAIL)
    area = sum((b0 - a0 + b1 - a1) * (y1 - y0) for (y0, a0, b0), (y1, a1, b1) in zip(plan, plan[1:]))
    arm = 7.10 - CG
    volume = area * arm / (22.44 * MAC)
    slope = 3.6  # per radian at the tail's aspect ratio of 3.8
    fin_area, fin_arm = 1.75, 7.45 - CG
    fin = fin_area * fin_arm / (22.44 * 12.0)
    return {
        "area": area, "fin_area": fin_area,
        "Cmde": -slope * 0.50 * 0.95 * volume, "Cmq": -1.15 * 2 * slope * volume * arm / MAC,
        "Cmadot": -0.45 * 2 * slope * volume * arm / MAC, "Cmalpha": -0.55 * slope * 0.95 * volume + 0.25,
        "Cnb": 2.9 * fin - 0.035, "Cnr": -2 * 2.9 * fin * fin_arm / 12.0 - 0.015, "Cndr": -2.9 * 0.55 * fin,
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
    drag += term("CDflap", Q, SW, "fcs/flap-pos-norm", 0.060) + term("CDgear", Q, SW, "gear/gear-pos-norm", 0.022)
    drag += term("CDcowl", Q, SW, "systems/door[1]/pos-norm", 0.006) + term("CDbeta", Q, SW, "aero/mag-beta-rad", 0.12)
    side = term("CYb", Q, SW, "aero/beta-rad", -0.55) + term("CYdr", QT, SW, "fcs/rudder-pos-rad", 0.12)
    roll = term("Clb", Q, SW, BW, "aero/beta-rad", -0.085) + term("Clp", Q, SW, BW, B2, ROLL, -0.46)
    roll += term("Clr", Q, SW, BW, B2, YAW, 0.12) + term("Clda", Q, SW, BW, "fcs/left-aileron-pos-rad", 0.120)
    pitch = term("Cm0", Q, SW, CW, 0.025) + term("Cmalpha", Q, SW, CW, "aero/alpha-rad", t["Cmalpha"])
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
    points = "".join(f"""        <location name="{n}" unit="IN"> {at(*w)} </location>\n""" for n, w in (("AERORP", (QUARTER, 0, 0)), ("EYEPOINT", (3.25, 0, 0.86)), ("VRP", (QUARTER, 0, 0))))
    return f"""<?xml version="1.0"?>
<!-- Generated by vehicles/a6m2/tools/flight_model.py; do not edit. -->
<fdm_config name="a6m2" version="2.0" release="BETA">
    <fileheader>
        <author>Simulate Reference Flight Dynamics</author>
        <filecreationdate>2026-12-25</filecreationdate>
        <version>0.1</version>
        <description>Mitsubishi A6M2 Model 21, c/n 4593 as tested at San Diego in 1942. Fitted to Informational Intelligence Summary 85.</description>
    </fileheader>
    <metrics>
        <wingarea unit="FT2"> {AREA:.2f} </wingarea>
        <wingspan unit="FT"> {SPAN:.3f} </wingspan>
        <chord unit="FT"> {MAC * FT:.3f} </chord>
        <htailarea unit="FT2"> {t["area"] * FT**2:.1f} </htailarea>
        <htailarm unit="FT"> {(7.10 - CG) * FT:.2f} </htailarm>
        <vtailarea unit="FT2"> {t["fin_area"] * FT**2:.1f} </vtailarea>
        <vtailarm unit="FT"> {(7.45 - CG) * FT:.2f} </vtailarm>
{points}    </metrics>
{mass()}{ground()}{propulsion()}{controls()}{tip_loss_force()[0]}{aerodynamics()}</fdm_config>
"""


def main():
    """Writes the model with LF line endings."""
    path = os.path.join(ROOT, "fdm", "a6m2.xml")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(document())
    total = EMPTY + sum(l[1] for l in LOADS) + sum(t[3] for t in TANKS) * GASOLINE
    print(f"mean chord {MAC:.3f} m, quarter at s {QUARTER:.3f} m, normal load {total:.0f} kg; {({k: round(x, 3) for k, x in tail_terms().items()})}")


if __name__ == "__main__":
    main()
