# Flying the Simulator

The bindings below are the defaults. The flight keys, gamepad presets, and
stick assignments can all be changed in the Flight Hub's controls tab. The
code is authoritative: flight keys live in `apps/simulate-app/src/controls/keys.rs`,
cockpit keys in `apps/simulate-app/src/keyboard.rs`, hub keys in
`apps/simulate-app/src/esc_menu/keymap.rs`, and gamepad presets in
`apps/simulate-app/src/controls/preset.rs`.

## Vehicles

`V` cycles the free-flight vehicle, and the hub's hangar tab picks one
directly:

| Vehicle | Flight model | What the stick commands |
|---|---|---|
| C172S Skyhawk SP | JSBSim, `vehicles/c172s` (`N642SP` default, `N172SP` selectable) | Control surfaces and throttle directly |
| C172P Skyhawk II | JSBSim, `vehicles/c172p` (`D-ECJB` default, `N53295` selectable) | Control surfaces and throttle directly |
| Lockheed P-38G Lightning | JSBSim, `vehicles/p38g` | Control surfaces and throttle directly; opens on its period panel with the HUD and glass dock hidden |
| X500 quadrotor | Rigid body flown by Aviate's multirotor controller in-process | Velocity: stick for horizontal speed, throttle above or below centre to climb or descend, rudder for yaw rate. Your commands reach it by radio: when terrain or distance cuts the link, it climbs to 60 m and flies home until it hears you again |
| Fixed-wing fly-by-wire | JSBSim C172 flown by Aviate's fixed-wing controller in-process | Bank and pitch attitude, throttle, rudder for heading |
| C172 on a Pilotage mission | The same JSBSim C172 and Aviate controller, commanded in MAVLink by Pilotage's host core, with Navigate's navigation sets beside it on the same sensors | Nothing: it starts in the air near Zaragoza on the first shareable link's route, Pilotage arms and flies it, and the window title shows the mission phase and each navigation set's error. Restart flies it again; it cannot be rewound |
| Kinematic | Kinematic 6-DoF model | Direct |

The hangar's Raketa starts a spaceflight instead. The rocket stands on Launch
Complex 39A and ascent guidance flies it to a 185 km parking orbit, where
guidance lets go and orbital propagation carries it. `M` takes it from
guidance at any time. In your hands the throttle is main-engine thrust up to
4 g, with unlimited propellant, and the stick swings the nose: forward and
back tilt it away from and towards the chase view, the rudder across it.
Touching the throttle or stick in orbit brings the vessel back to flight
dynamics, and it returns to orbital propagation once it coasts above the
atmosphere again. A spaceflight has no rewind history, and it ends with an
error if the rocket comes back down to the ground.

The two Aviate vehicles run a Tier 0 loop inside the app. See
[Flying an External Autopilot](external-autopilots.md#tier-0-aviate-in-process).

## Keyboard

Flight keys act while held:

| Key | Action |
|---|---|
| `Left` / `Right` | Roll |
| `Down` / `Up` | Pitch up (stick back) / pitch down |
| `A` / `D` | Rudder left / right |
| `W` / `S` | Throttle up / down |
| `B` | Wheel brakes |
| `E` | Starter |
| `Delete` | Push to talk, with avionics that have a radio to talk on |

Cockpit keys act once per press:

| Key | Action |
|---|---|
| `Esc` | Open or close the Flight Hub |
| `Space` | Pause or resume |
| `]` | Cycle time warp |
| `V` | Next free-flight vehicle |
| `K` | Next aerodrome; respawns there |
| `Tab` | Cycle the operator view: cockpit, chase, sensor aperture, chart map, volumetric scene |
| `C` | Cycle the virtual camera |
| `Insert` | In the cockpit, look at the instrument panel, or ahead again |
| `H` | Show or hide the glass PFD/MFD/HSI dock |
| `F6` / `F7` | Toggle the PFD or HSI overlay |
| `F8` | Toggle the cockpit interior |
| `P` | Cycle the avionics preset: gauges, single moving map, glass cockpit |
| `U` | Show or hide the full-window conformal HUD |
| `J` | Expand or minimize the EFB moving map |
| `Backspace` | Open or close the flat page of the cockpit, in an aircraft with systems |
| `L` | Cycle sky time: auto, live UTC, dawn, noon, dusk, night |
| `N` | Cycle onboard sensor realism: realistic, degraded navigation, ideal |
| `F` / `G` | Flaps down / up one notch |
| `Y` or `[` | Landing gear up/down (retractable gear) |
| `O` | Landing light |
| `M` | In a scenario or a spaceflight, take manual control. In free flight, cycle the magnetos: both, left, right, off |
| `R` / `T` | Mixture richer / leaner |
| `Q` | WP-3D yaw damper, P-38G flap hold valve |
| `I` | P-38G coolant and oil cooler flaps |
| `Z` / `X` | P-38G feather left / right propeller |
| `Cmd+Q` / `Super+Q` | Quit |

Hold the middle mouse button and move the mouse to turn the view. The right
button does the same where it is not on a switch guard. In the cockpit the view
stays where you leave it until you press `Insert`. Each aircraft starts with the
cockpit view that you last left it with.

Aircraft system keys only act on aircraft that have the system. The package's
`controls` section declares which ones it has (see [The `syspack` Vehicle
Contract](syspack-contract.md)). A piston engine needs leaning at altitude just
as a real one does.

### Flying the mechanical 172 panels

Close the Flight Hub and look down at the instrument panel. The bottom
centre instrument is a horizontal situation indicator (HSI). It shares
NAV1 with the upper VOR/ILS indicator. The lower VOR/LOC indicator reads
NAV2. Each receiver holds its own frequency and course. The dial below
them is the direction finder (ADF). A `>` on the radio stack identifies
the receiver you control. The three digits at the right of a NAV line
show the selected magnetic course.

| Keys | Function |
|---|---|
| `F9` | Select NAV1, NAV2, the ADF or the transponder |
| `F1` / `F2` | Decrease or increase frequency by 1 MHz, on the ADF by 10 kHz |
| `Page Down` / `Page Up` | Decrease or increase frequency by 50 kHz, on the ADF by 1 kHz |
| `F3` / `F4` | Turn the course selector (OBS) left or right by 10° |
| `Home` / `End` | Turn the OBS left or right by 1° |
| `F10` | Seek a received VOR and set the inbound course once. On the ADF, tune the strongest beacon |
| `F11` | Seek a received front-course localizer and set its course once |
| `F12` | Set the inbound course for the current signal |
| `F5` | Use geometric runway guidance, identified as `SIM RW`. Its course follows the runway until you turn the OBS |
| `,` / `.` / `/` | Move the heading bug left or right by 5°, or sync it to heading |

The frequency and course steps repeat when held. Seek leaves the current
setting intact if no station is available. A manual frequency change or
successful seek leaves `SIM RW` mode. The HSI overlay and the HUD follow
the flight plan while one is active, and NAV1 otherwise. Without a signal
they keep the selected course and drop the deviation bar. Many runways
have no localizer, and there `F5` guides you instead. Radio tuning does
not change the flight plan or steer the autopilot.

These keys work the switches of either 172S that feed its electric
instruments and its avionics:

| Keys | Function |
|---|---|
| `Shift` + `6` | Master switch, with the alternator |
| `Shift` + `7` | Alternator switch, with the master on |
| `Shift` + `8` | Avionics switch |

A click works them on the drawn panel too: on the upper half of a rocker for
on, on the lower half for off. The master is a split rocker with the
alternator to the left of the battery. The alternator goes off with the
battery and does not go on without it. A flight that begins cold on a ramp
begins with all three off. In the built-in 172S without a separate systems
installation, switch on the master with `Shift` + `6` before holding `E` to
crank. With the battery switch off, the flap handle still moves but the
motor stops. The flaps resume travel from their actual position when power
returns.

The tail N172SP has the whole mechanical panel. These keys work its clock,
annunciators and failures:

| Keys | Function |
|---|---|
| `Shift` + `1` | Upper button of the clock: outside temperature or voltage |
| `Shift` + `2` / `3` | Select and control buttons of the clock |
| `Shift` + `4` / `5` | Dim the annunciators, or test them while held |
| `Shift` + `9` / `0` | Fail or restore the left or right vacuum pump |
| `Shift` + `[` / `]` | Lower or raise the reference mark of the exhaust temperature |

In either 172S, `Shift` + `O` opens and closes the glove box.

For a simulator check, put an airborne 172S northeast of Newark on
the front course of runway 22L. Select NAV1, tune 108.70 MHz and press
`F12`. The snapshot identifies ILSQ and selects 219°. Watch the vertical
bar for lateral error and the horizontal needle for glide. Both can lose
reception independently. The OBS changes the displayed course, while the
localizer beam stays fixed. On a valid localizer these mechanical
indicators show TO regardless of the OBS setting. On NAV2 press `F10` and turn the OBS to move
the VOR needle. A reciprocal course changes TO to FROM. Loss of a
station clears its identifier to `----` and hides the invalid guidance.

The bottom line of the stack is the distance measuring set (DME), which
follows NAV1. It shows the straight-line distance, the rate at which that
changes and the minutes to the station. Over a station it reads your
height. Speed and minutes are right only on a direct track to the station.
The head of the yellow ADF pointer shows the magnetic bearing to the
beacon. The pointer rests at the 3 o'clock position without a signal, dips
towards the low wing in a turn and wavers more with distance. The three
lamps on the audio panel flash as you cross marker beacons: blue for the
outer, amber for the middle and white for the inner marker.

The transponder (XPDR) answers the approach radars of the airports
around you. With it selected, the same keys do other work:

| Keys | Function of the transponder |
|---|---|
| `F1` / `F2` | First digit of the code |
| `Page Down` / `Page Up` | Second digit |
| `F3` / `F4` | Third digit |
| `Home` / `End` | Fourth digit |
| `F10` | Set 1200, the code for visual flight in the United States |
| `F11` | Turn the function switch: off, `SBY`, `ON`, `ALT` |
| `F12` | Send the identification pulse for 18 seconds |

Its window shows the function, in `ALT` the pressure altitude in hundreds
of feet, and the code. `R` flashes with every answer: once in about five
seconds for each radar that reaches you. It stays dark where hills or the
horizon hide you from all of them.

Traffic appears on the displays only after your receiver has heard it.
Aircraft report their position by radio, so one behind a mountain or far
below the horizon stays unseen until its signal arrives.

What you receive depends on the radio path. Terrain, distance and the
horizon hide a station from a low aircraft. A localizer whose opposite
direction is in use stays silent. The simulator uses a fixed snapshot of
stations: VORs worldwide, and localizers, glide slopes, DMEs, beacons and
markers in the United States only. For the display architecture see
[Avionics](avionics-integration.md).

### Keys and knobs of installed avionics

Installed avionics can bring keys and knobs of their own. Where the drawn
cockpit has them, the mouse, a finger and the wheel work them: click a key,
hold it to hold it in, and turn a knob with the wheel or by a drag. A knob
that is also pushed is pushed by a click. A hand that stays still on it
holds it in.

| Keys | Function |
|---|---|
| `Shift` + `F1` to `F12` | The softkeys of the display under the cursor, or of the first display |
| `Shift` + `H` / `N` / `P` | The autopilot's heading, navigation and approach modes |
| `Shift` + `T` / `V` / `I` / `L` | Its altitude hold, vertical speed, airspeed and level modes |
| `Shift` + `Page Up` / `Page Down` | Turn the knob of the selected altitude by one click |
| `Shift` + `X` / `G` | The autopilot disconnect and go-around buttons |
| `Shift` + `F` / `K` / `M` / `Backspace` | Direct-to, nearest, menu and back of the display under the cursor, or of the first display |
| `,` / `.` / `/` | Turn the heading knob by one click, or push it |
| `-` / `=` | Turn the knob of the altimeter setting by one click |

Without `Shift` the function keys belong to the simulator's own radios, and
all of them do in an aircraft whose avionics have no softkeys. While the
Flight Hub is open they select its tabs. The same goes for the letters: where
the avionics have no such key, `Shift` changes nothing.

### Satellite navigation, jamming and passive detection

Over Earth, each aircraft carries a GPS receiver that listens to the 27
published slots and wide-area augmentation satellites. Other transmitters
on the air raise its noise floor and degrade or break its fix; recovery
takes time once the interference clears.

On the hub's Weather tab, `JAMMER AHEAD` places a ground transmitter 3 km
ahead of the aircraft (`OFF`, `GPS, 0.6 W`, `GPS, 1 KW`, `915 MHZ, 10 W`,
or `RADAR, 1 KW`). Every receiver on the aircraft responds to transmitters
in its own band:

- Without GPS, light aeroplanes fall back to dead reckoning from heading,
  airspeed and the last known wind; the WP-3D coasts on an inertial set
  that drifts at about one nautical mile an hour; aircraft without either
  hold their last fix.
- Without GPS, the X500 keeps altitude and attitude by barometer and gyro,
  leans by hand under stick control, and descends vertically if told to
  land or return home.
- Weather radars paint in-band interference as bright radial strobes and
  lose wind measurements behind them; the radio altimeter drops its track
  after its one-second memory; VOR, localizer, glide slope and DME raise
  their flags.
- A wideband passive monitor listens without transmitting, reports
  bearings to active transmitters in range, and triangulates a ground
  position once the flight crosses a sufficient baseline. A banner warns
  of GPS or RF interference when detected.

## Gamepads, joysticks, and yokes

Gamepads and HID devices go through gilrs: OS HID natively, the Gamepad API in
the browser. The preset follows the vehicle class unless you choose one in the
controls tab.

| Preset | Layout |
|---|---|
| Fixed-Wing Gamepad (default for aeroplanes) | Left stick yoke, `LT`/`RT` rudder, `LB`/`RB` throttle (latching), right stick free for camera look |
| Fixed-Wing Mode 2 Dual-Stick | Right stick yoke, left stick throttle and rudder |
| Quad Cam-Drone Mode 2 (default for multirotors) | Left stick climb (centred) and yaw, right stick roll and pitch |
| Quad FPV Acro Mode 2 | Left stick direct throttle and yaw, right stick roll and pitch |
| Flight Stick / Yoke - HOTAS | Axis X roll, Y pitch, slider throttle, Rz twist yaw |

Every preset also binds HID axis 0 to roll, axis 1 to pitch, and axis 2 to a
throttle lever, so a yoke works whichever gamepad preset is active.

## Scenarios

Scripted scenarios fly themselves and replay identically every run. A number
key starts one from the beginning, and `0` returns to free flight. The hub's
scenarios tab lists the same set.

| Key | Scenario |
|---|---|
| `1` | Delaware corridor cruise |
| `2` | Off-seed acquisition |
| `3` | Aggressive bank |
| `4` | Same-cell loiter |
| `5` | Apollo 11 lunar landing |
| `6` | Apollo 11 command module reentry |
| `7` | `47N` C172 traffic pattern (uncontrolled, CTAF) |
| `8` | `KEWR` C172 traffic pattern (towered) |
| `0` | Free flight |

## Flight Hub

`Esc`, or `Start` on a gamepad, opens the hub and holds the simulation. It has
six tabs. Select them with `F1` through `F6`.

| Tab | Contents |
|---|---|
| Flight & Timeline | Resume, restart, quit, take manual control, the rewind timeline, simulation rate, sky time, avionics layout, scenery mode, pacing |
| Aircraft Hangar | Airframe and flight-dynamics choice, with a live 3D preview |
| World & Aerodromes | Ranked aerodrome list, search, 3D globe, spawn mode |
| Scenarios | The scripted scenarios |
| Controls & Presets | Gamepad preset, live axis readout, axis rebind/invert/deadzone/expo, key rebinding |
| Weather | Preset, live observations, pressure and environmental controls |

To navigate the hub, use the arrow keys or the D-pad. `Enter` or `South`
confirms, `East` backs out, and `Tab`/`Shift+Tab` or the bumpers change tabs.
The mouse works throughout, and typing goes into the aerodrome search.

### Rewind

The flight keeps checkpoints at a fixed interval of simulated time, about a
minute of history (`apps/simulate-app/src/flight/rewind.rs`). On the flight
tab, the timeline steps back or forward, jumps to any point on the bar, or
returns to live. Scrubbing does not discard anything, and you can go back to
the live frontier exactly. Resuming from a scrubbed point drops the checkpoints
after it.

An aeroplane that flies into the ground stops where it hit, with its engines
stopped, and a line over the view says so. Rewind to a moment before
the crash, or restart the flight, to fly on.
