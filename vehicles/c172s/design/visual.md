# 172S visual model

## Configuration and ownership

The two 172S liveries use the same bare-wheel airframe. The default tail is
[N642SP, serial 172S8050](https://registry.faa.gov/AircraftInquiry/Search/NNumberResult?nNumberTxt=642SP).
The [operator's equipment page](https://www.blueskyaa.com/aircraft/n642sp)
lists a modern G3X and G5 installation. N642SP has a provisional glass
panel. The N172SP demonstrator retains the early steam-gauge layout
comparable to the examples below. Historical installation dates are unknown.

- The generic BSD-3-Clause `usd/c172.usdc` stays shared with traffic and
  the 172P. The S variant adds `usd/c172s_airframe.usda` with generated
  `usd/c172s_skin.usdc` above `usd/c172s_detail.usdc`. Each tail root adds its own
  `<tail>_panel.usdc` below its paint. Lower switchgear and flight controls
  stay shared. The analog layer preserves the original vertex order in
  batches where fixed fittings share a finish with the lower panel.
  Imported 172S paint uses the analog panel unless registered N642SP.
  The stronger skin replaces the coarse meshes at their original
  paths and deactivates obsolete parts. It retains the aperture edges,
  gear stations, control frames and interior of the shared detail layer.
- The [windscreen and antenna notes](canopy.md) record the installation
  references, matched photographs, shared sill stations and contact tests.
  Tail layers also set the registration on the panel.
- The [instrument pack](../../../instruments/ga-analog-six-pack/instruments.json)
  owns the case layout, units, calibrated scales and typeface. The 172P
  pins the same pack and has no authored display surfaces. The
  [N172SP installation](analog_panel.json) selects layered instruments,
  their receiver bindings and the two additional display positions.
  [Indicate plates](../../../adapters/sim-indicate/assets/light-aircraft/README.md)
  supply the moving horizon, turn coordinator, HSI and VOR indicators.
  The horizon moves in an opening of 73% of the printed face radius.
  The fixed annulus carries the bank marks. Each removable panel cutout
  leaves room for the dial mechanism, including the pressure drums.
- N172SP has fifteen live instruments and five radio readouts.
  The fuel gauge uses gross US gallons per tank, with a long left hand
  and a short right hand. Its 28-gallon range, the clock and oil scales
  are representative. NAV1 drives the HSI and the upper VOR/ILS indicator.
  NAV2 drives the lower VOR/LOC indicator. The ADF drives the bearing
  pointer below them, and the audio panel carries the marker lamps. The
  transponder has a window of its own. See
  [radio controls](../../../book/src/flying.md#flying-the-mechanical-172-panels)
  and [coverage](../../../crates/sim-navaids/data/README.md). The remaining
  radio trays, audio controls, breakers and
  switches are visual models. The yokes, pedals, push-pull controls, flap
  selector, trim wheel and pointer follow commands. The flap selector uses
  coarse detents. The estimated throws are named in `tools/panel.py`.
- The model opts into daylight interior adaptation via `sim:enclosedCabin`.
  It boosts indirect fill in the enclosed cockpit. Direct light retains
  the shadow map. A finish can specify `sim:grainPitchM` in metres to
  texture the painted panel, vinyl brow, moulded trim, grips and upholstery.
  The shader measures the grain in each part's frame and filters it at
  distance. `sim:relief` names a finish of its own, such as `leather`, `tweed`,
  `webbing`, `fleece` or `handled`, and the pitch is then that of its pattern.
  The loader rejects an unknown name. The neutral clay package clears both
  independently of the material colours. Acrylic panes are a single double-sided sheet. Baked
  vertex occlusion is measured in the neutral pose, so control motion
  does not dynamically recompute every contact shadow.
- The seats are padded panels between sunken seams, laid out after the rear
  seats of 172S8060: side bolsters, a shoulder panel over a split lumbar pad,
  a thigh pad ahead of a split seat, and a raised strip between the two rear
  places. [`c172_upholstery.py`](../../tools/c172_upholstery.py) builds them for
  both Skyhawks. A seam is 16 mm deep, closes at a dark gap 2.2 mm wide, and is
  crowded with vertices so that the baked light can follow it. The shoulder
  belts run over the outer bolsters. The bolsters of the front seats are assumed.
- The colours of the leather, door trim, inserts and belts were set so that
  `rear_bench` shows the levels of the 172S8060 photograph. The panel is a
  neutral grey after N328ME, whose photograph has a cool cast. Neither
  photograph has a known exposure or white balance.
- The source materials, upholstery patterns, section shapes, service
  panel placement, hinge travel, tread and small hardware are visual
  estimates. The existing physics model supplies the aircraft dynamics.
  All details use a single mesh resolution. There is no separate LOD
  authoring or certification of the airframe for training.

## N642SP glass panel

[glass_panel.json](glass_panel.json) locates each unit by the centre of
its mounting footprint in aircraft metres. Positive tilt about X moves
the top aft. **All four positions and zero tilts are provisional, awaiting
photographs.** The bores run normal to the fascia. Recheck fit, clearance,
view framing and sight lines after moving or inclining a unit.

| Unit | Provisional centre (X, Y, Z) m | Width × height in mm | Depth in mm | Lit area in mm |
|---|---|---|---|---|
| MainDisplay | −0.232, 0.6064, 0.210 | 275.5 × 198.6 | 90.7 overall | 230.9 × 138.5 |
| StandbyDisplay | −0.044, 0.6064, 0.240 | 84 × 90 | 60 behind panel | 64 × 49 |
| Navigator | 0.086, 0.6064, 0.195 | 158.8 × 112 | 82 behind panel | 116 × 72 |
| ModeController | 0.086, 0.6064, 0.290 | 158.8 × 53.3 | 66.3 behind panel | None |

The supplied dimensions cover the main unit, its 262.0 × 185.1 mm
opening and lit rectangle, and the controller envelope. The main image
has 1280 × 768 square pixels. Keep the supplied rounded physical bounds,
centred laterally with the top 22 mm below the bezel top. Overall depth
is assumed to include 10 mm of bezel and 20 mm of knobs, leaving 60.7 mm
behind the panel. The supplied picture estimates put the lower row 17 mm
up, knobs 22 mm in and keys 53 and 79 mm in from each side (about ±2 mm).
The light sensors bisect the key pairs and the card slot is centred.
No source pixels or installation photos were supplied for this fit.
All standby and navigator dimensions, the controller cutout, screw
locations, key assignments, auxiliary controls, finish and brightness
are provisional. The screens are blank emissive surfaces. The controls
have local pivots for future interaction.

All paths below start at `/C172/Cabin/InstrumentPanel/Avionics/`.
Append each suffix to its unit. Braces list separate prim names.
Keys travel along local Y, knobs turn about Y and the pitch wheel turns
about X. Each unit has a separate `Bezel` and `Chassis`. Each `Screen`
is a single four-corner `display_surface` with the standard plate UVs,
pilot upper left at (0, 0). Its `Mask` and `CoverGlass` are siblings.

| Unit | Screen and control suffixes |
|---|---|
| MainDisplay | `Screen`, `Knob{Left,Right}/{Outer,Inner}`, `Keys/{Nearest,DirectTo,Menu,Back}` |
| StandbyDisplay | `Screen`, `SettingKnob`, `Keys/Power` |
| Navigator | `Screen`, `TuningKnob/{Outer,Inner}`, `VolumeKnob`, `Keys/{Home,DirectTo}` |
| ModeController | `HeadingKnob`, `AltitudeKnob`, `PitchWheel`, `Keys/{Autopilot,FlightDirector,Heading,Navigation,Approach,Altitude,VerticalSpeed,Level}` |

From the design eye (−0.26, 0.10, 0.53) m, `check_canopy.py` projects the
neutral pilot yoke, shaft and glareshield triangles onto the lit plane
at Y = 0.5994 m. It keeps full triangles crossing the display width.
The projected yoke clears the bottom by at least 38.85 mm and the brow
clears the top by at least 22.38 mm. Neither covers any lit pixels.
This bound applies only to the current layout and neutral pose. The
separate `main_display` inspection view looks straight ahead from
(−0.232, 0.190, 0.210) m with 29° vertical field of view. At 16:9 the
whole unit spans about 94% of the frame height.

### Lighting and lettering dependencies

Opaque `display_surface` meshes currently receive and block baked
occlusion and cabin light. The black diffuse screen material with
emission (0.025, 0.046, 0.064) falls below the cabin lamp test. To
exclude the three screens completely, identify emissive screens
separately from printed faces and placards. Skip them in
`occlusion::{occludes, receives}` and `cabin_light::receives` so they
contribute no facets, probes or bounce and retain neutral occlusion
and no window light. Keep table writers, readers and donor reuse in
sync. Regenerate and verify lighting for each panel. Each installed
172S tail has its own occlusion and daylight tables. The analog panel
has many vertices with no glass-panel counterpart. For imported paint
on the installed package, reuse the donor with the matching panel.
Restrict direct use of the trainer tables to the verified package
manifest, since an edited stage may order its vertices differently.

Registration and switch placards still carry `sim:placard` text.
The live face loader returns before lettering when there are no dials,
mounts or radios. Verify placard-only atlas support separately before
accepting N642SP lettering in the simulator.

## References and measurements

Coordinates are original-image pixels from the upper left, X right, Y down.
Measurements are hand selections. Allow several pixels on bright edges and
larger uncertainty where a part is partly hidden. These are reference-only
photographs. Copyright remains with the respective photographers or publishers.
The package contains no source photography, traced logos or photo textures.

| Source | Image and features used |
|---|---|
| [Blue Sky Aviation Association aircraft photograph](https://www.blueskyaa.com/wp-content/uploads/2021/02/IMG_1014-e1685987888459.jpg) | 750 × 496, N642SP in flight, bare wheels. Beacon (47,149), nose axle (522,361), starboard and port main axles (349,346) and (435,356), spinner tip (609,265), starboard tip light (223,157). Door lever (373,262) held out of the camera solve. |
| [Todd Royer at KOSH, 25 July 2012](https://image.airport-data.com/aircraft/820598.jpg) | 1920 × 1120, N642SP port profile. Lever (761,575), baggage hatch from (910,577) to (979,682), firewall (511,565), spinner approximately X = 247–318. Anchors N642SP livery similarity fit: spinner tip (248,568), beacon top (1610,343), rudder top-aft corner (1708,368); 0.00567 m/px. Traces upper Damask Red cowl swoosh tapering to a point under the door handle (380,576–735,582), broad Burgundy/Maroon wave continuing aft as the upper pinstripe (402,603–1088,611), lower Midnight Navy stripe (660,636–1082,626), fin/rudder crescents (1485,509–1648,511), and aft-slanted `N642SP` (`dx/dy = 0.38`, box 1088,598–1368,650). |
| [Sam Andrews at FDK, 3 June 2006](https://image.airport-data.com/aircraft/24252.jpg) | 1920 × 1440, N642SP starboard front. Chin opening (1478,701), intake edges (1434,589) and (1465,631), exhaust end (1415,742), lift strut endpoints (1225,741) and (905,550). Cross-checks N642SP starboard aft-slanted registration, glossy Matterhorn White polyurethane paint, white wing struts/spinner/wingtips, heat-tinted exhaust steel, and satin-black propeller blades. Both historical views show wheel pants; the operator image determines the bare-wheel configuration. |
| [2001 Cessna 172S Skyhawk SP N5147J (s/n 172S9021)](https://commons.wikimedia.org/wiki/File:2001_CESSNA_172S_SkyHawk_SP_N5147J_(172S9021)_(5056422764).jpg) | 1633 × 1196, starboard profile in factory Midnight Sapphire Blue, metallic Pewter Silver, and metallic Ruby scheme over Matterhorn White. Anchors `n172sp_livery.json` similarity fit (`photo.side = "starboard"`): spinner tip (1403,569), beacon top (251,388), rudder top-aft corner (165,405); 0.00670 m/px, residuals 0.004, 0.058, 0.054 m. Cross-checked against port view [N436SP](https://commons.wikimedia.org/wiki/File:N436SP_(40049600225).jpg) (1200 × 800) and starboard view [G-JMKE](https://commons.wikimedia.org/wiki/File:Cessna_172S_Skyhawk_%E2%80%98G-JMKE%E2%80%99_(45077563364).jpg) (3276 × 2184). Note: demonstrator registration `N172SP` represents this factory scheme (actual FAA N172SP is a 1977 R172K and s/n 172S8001 was originally N798TC). |
| [2019 172S nose and bare wheels](https://www.controller.com/listing/for-sale/255069401/2019-cessna-172s-skyhawk-sp-piston-single-aircraft) | 614 × 408, two side views. Port nose axle (241,360) and upper fork (256,308). Cowl joint, exhaust, oleo, cuffs and fittings are inferred from the same type. |
| [1998 N240JA](https://www.aircraft.com/aircraft/201192229/1998-cessna-172s-skyhawk-sp) | 614 × 460. Flight gauges centred near (27,166), (100,166), (174,164), (31,247), (101,245), (178,242). Tachometer (181,319). |
| [Great Basin Aviation N328ME panel](https://www.greatbasinaviation.com/storage/6959/9fd0b337-3e18-44e7-91e8-10ef276ded5f/n328me_orig.jpeg?w=1080) | 1080 × 607, a [2000 172S](https://www.greatbasinaviation.com/fleet). Outer top centres (213,121) and (403,120) establish in-plane scale. Held-out centres (310,120), (214,221), (312,216), (402,216), (405,314). Radios from (560,59) to (717,371), throttle (552,436), mixture (621,429), wheels (273,334) and (815,318). |
| [1998 172S8060 rear seats](https://resources.globalair.com/aircraftforsale/images/ads/140293_98_Cessna172SP_sn172S8060-Int1.webp?bgcolor=white&mode=pad) | 1200 × 881. Split backrests, piped grey leather, side inserts, shoulder restraint and buckles near (640,549) and (1030,644). |

The repeatable resection in
[`reference.rs`](../../../apps/simulate-app/src/cockpit_rig/verify_shots/fidelity_audit/c172s/reference.rs)
uses the actual composed meshes. The exterior fit assumes a centred principal
point, square pixels, no distortion and unloaded gear. The operator-pose
render keeps the vertical field of view and extends the horizontal frame
to 16:9. Compare silhouettes after cropping to the original aspect ratio.
The N172SP panel check is a two-point front-view similarity fit. Perspective,
lens distortion, alternate instrument installations and unknown seat and
control positions limit comparisons. The fixed simulator Sun and simulated
propeller shutter differ from the historical exposure. Each detail run
writes the fitted pose and the held-out residuals to `reference.txt` next
to `operator_pose.png`. Use the N642SP run for livery comparisons.

## Datums and checks

The USD frame is X starboard, Y forward, Z up, in metres. The flight model
uses structural inches aft, right and up. The [POH landmarks](../geometry/landmarks.json)
place LEMAC at FS 25.90. The original unswept wing leading edge is Y =
0.44942 m, sampled by the renderer over 0.6–2.5 m absolute span in 0.1 m
bins. This fixes the model origin at structural X = 122.4724 in. Only
`wing_structure` enters this fit. Fittings use `wing_hardware`.

| Element | Source and position |
|---|---|
| Propeller disc | FS −38.4, Y = 2.08264 m, thrust Z = 0.055 m. [McCauley design](mccauley_1a170e_jha7660.json) gives 76 × 60 in. The two visible blades and spinning disc share a 0.9652 m radius. The twist follows a constant pitch helix with estimated section thickness and chord. |
| Axles | FS −6.8 and 58.2 give Y = 1.280 and −0.371 m, or 65 in between axles. The [JSBSim contacts](../fdm/c172s.xml) give half-track 50.25 in and ground 51.1811 in below the thrust line. The unloaded tyre bottoms are at Z = −1.245 m. |
| Pilot eye | Model (−0.26, 0.10, 0.53) m corresponds to structural (118.54, −10.24, 18.70) in. The XML EYEPOINT follows the S datum. The camera mounting contract remains shared across the family. |

The fixed-gear spring fairings follow a rigid approximation of the deflected
chord. Their outboard ends rise with the axles while the roots overlap the
sill sockets. Brake carriers and the steering fork follow suspension travel
independently of wheel spin. The source does not specify spring deflection
curves, so these are visual kinematics. The station and contact checks use
the renderer and JSBSim independently of the photo fit.

## Exterior shell

[The skin generator](../tools/skin.py) reads the installed glass edges and
control pivots. Keep the pane vertices in aircraft metres. The roof shoulder
clears the headliner and the rolled A posts enclose the inner reveal. Neither
panel needs to move for this shell. If the cabin changes, check
`/C172/Cabin/{WindowReveals,Lining}/DoorTrim`, especially the forward header
and the strip between the screen and the door glass. Regenerate the skin
after any change to the glass or the hinge frames.

### Shape references

The owner's wet walkaround photographs are external references. The following
hand selections use the 2600 × 1950 originals, from the top left. Allow
about 10–25 px on oblique or shadowed boundaries. The shots have different
poses. Their pixel distances cannot calibrate aircraft stations.

| IMG | Evidence used |
|---|---|
| 0436, 0437, 0438, 0439, 0457 | Port access panel near (1790,725) in 0436. In 0437 the visible rolled inlet spans roughly (1480,385) to (1880,780), with fins behind the upper lip and a baffle across the bottom. White blade bands begin near (2420,1810). In 0457 the two cowl spear points are near (1785,670) and (1615,823). |
| 0441, 0459–0462 | In 0441 the exhaust end is near (770,910), with the chin screen near (1650,430). The rounded oil door in 0459 has a latch near (1590,890). Duct depths, fin stack, pipe bore and cooling exit geometry are estimates. |
| 0435, 0446, 0465 | Door hinges at about (1110,595) and (1100,1280) and boarding step near (705,1630) in 0435. The port baggage panel in 0446 extends roughly from (830,190) to (1740,1080), with latch hardware near (1450,880). |
| 0430–0434, 0440, 0442, 0456, 0468 | Wheel and brake installation, belly rows and drains, pitot, round covers, wing end light and antenna feet. The light bezel in 0456 is centred near (1240,940). The original bare-wheel assemblies remain. |
| 0443, 0445, 0455, 0474–0478 | Flap and aileron pressings, trailing hems, hanger recesses and control gaps. The last portrait view shows a hinge strap across the opening. |
| 0448–0451, 0453, 0475 | Fin and rudder outline, horn clearances, lamps, aft lap joints and lettering. In 0453 the registration extends from about (620,705) to (2110,820) on a sloping baseline. In 0448 the word and initials occupy roughly (665,955) to (1140,1160). The lettering is an original set of strokes. |

The paint generator clips ribbons to individual triangles, including the
separate moving rudder. It collapses short paint edges and flips narrow
triangles within each decal. The depth change at a flipped diagonal
is limited to 0.1 mm. The tail number stays on the outer cone where the
dorsal fillet passes through it. The 0.47 mm lateral offset and extra 0.15 mm
on the number leave the rivet crowns exposed. The older photo fit in the
N642SP JSON records the previous alignment. Its direct YZ curves now set the
stripes. N172SP retains its sapphire, silver and ruby design. Body white and
enamel differ slightly in colour and roughness. Darker metal and recesses
provide local contrast. No photographic dirt, weather layer, equipment
branding or parked-aircraft accessories are included.

### Measurements and limits

The dimensional reference is the 172S Information Manual, revision 5,
172SPHUS05, Fig. 1-1, identified by the [flight model](../fdm/c172s.xml).
The drawing itself was unavailable offline. The length, height and tail
span below are provisional nominal targets pending comparison with that
edition. The two local chords are section estimates. The documented
58.80 in mean aerodynamic chord in Fig. 6-1 is a different quantity.
Residuals measure the exported neutral geometry against the listed targets.
They describe numerical agreement only.

| Feature | Target | Source or assumption | Absolute residual |
|---|---:|---|---:|
| Span over tips | 10.9982 m | 36 ft 1 in. XML wingspan 36.083 ft is rounded | <0.001 mm to inches, +0.102 mm to XML |
| Spinner tip to rudder | 8.2804 m | 27 ft 2 in nominal | <0.001 mm |
| Unloaded ground to beacon | 2.7178 m | 8 ft 11 in nominal, XML BOGEY plane | <0.001 mm |
| Stabilizer span | 3.4544 m | 11 ft 4 in nominal | <0.001 mm |
| Constant section through flap | 1.6256 m | 64 in assumed to absolute X 2.58 m | <0.001 mm |
| Outer section before rolled tip | 1.1176 m | 44 in assumed at absolute X 5.30 m | <0.001 mm |
| Wheelbase | 1.6510 m | [Fig. 1-1 note 2 and Fig. 6-9](../geometry/landmarks.json), FS −6.8 and 58.2 | <0.001 mm |
| Propeller diameter | 1.9304 m | [76 in design](mccauley_1a170e_jha7660.json) | <0.001 mm |

For a second check, integrate the symmetric planform between the extreme
leading and trailing edges, continuing the inner chord across the cabin
and bridging the flap and aileron slots. The resulting 16.2791 m² is
1.227 ft² above the 174 ft² XML area. Integrating chord squared over span
and dividing by that area gives 1.5020 m, 0.333 in above the recorded
58.80 in MAC. These differences remain in the visual model. The flight
model and the LEMAC station are unchanged.

Under `/C172/Airframe`, the wall, doors, roof and belly retain the paths
`CabinWhite`, `CabinStripe`, `CabinTrim` and `GearStruts`. The rest is
`TailCone`, `Fin`, `Stabilizer`, `HighWingTrim`, `NoseCowlingWhite`,
`NoseCowlingStripe`, `NoseBowl/*`, `CowlHardware/*`, `LiftStrut{Left,Right}`
and `MainGearLeg{Left,Right}`. Hardware groups include `Doors`, `WingServices`,
`WingHardware`, `WingLights`, `TailServices` and `AntennaHardware`.
The spinner and blade bands ride `/C172/Powerplant/PropellerHub`.
Under `/C172/ControlSurfaces`, each `Flap{Left,Right}`, `Aileron{Left,Right}`,
`Rudder`, `Elevator` and `Elevator/TrimTab` retains its `Surface` and
control frame. Pressed ribs are integral. Their end buttons travel under
`Pressings`. The trim tab uses its own swept axis in the elevator frame.

| Mesh scope | Vertices | Triangles |
|---|---:|---:|
| Shared generated layer | 81,057 | 109,677 |
| Included rivet batches | 12,866 | 11,028 |
| Layer with N642SP paint | 88,993 | 121,150 |
| Layer with N172SP paint | 86,858 | 117,955 |

There are 1,838 low domes of diameter 4.24 mm, six triangles and seven
vertices per head. Rows merge by part under `Airframe/Rivets` and
`ControlSurfaces/*/Pressings`. Separate larger fasteners use bevelled
shanks. Row pitches and locations are representative. The loader excludes
only the spinning disc from vertex occlusion. The totals include all
generated fittings and one livery. Retained detail, glazing, wheels, cabin
and panel cost extra. The complete composed tails have 354,669 and 436,470
mesh triangles respectively.

[check_skin.py](../tools/check_skin.py) tests the installed stages. It
welds coincident material edges in memory, checks winding and corner normals,
rejects triangles with longest edge over 225 times the shortest altitude,
samples door and inspection slots, checks trim coverage and attachment
points, and tests moving triangles against adjacent fixed panels at nine
angles plus neutral. It also checks the rudder sweep against the space
between the elevator halves, the flap to aileron gap and the blade to
bowl clearance (at least 30.94 mm axially). Ranges follow the XML
travel limits, with ±15° assumed for the elevator tab. These discrete
checks do not certify all possible combinations or mechanical loads.
Door skins and inspection lids are static.
Inspect reflections, edge thickness, remaining light leaks and control
extremes in both clay and painted views before visual acceptance.

## Rebuild and inspect a change

Work from the Simulate root. The Python scripts pin their interpreter,
OpenUSD and NumPy via [uv](https://docs.astral.sh/uv/). They use local
design files and meshes. For an exterior change, start with the installed
detail layer. Only when rebuilding the cabin too, run `build_detail.py`
first. It writes the shared detail file and both panel files together.
With the pinned dependencies in the cache, the exterior rebuild is offline.

```sh
set -e
export PYTHONDONTWRITEBYTECODE=1
mkdir -p target
d=$(mktemp -d "$PWD/target/c172-check.XXXXXX")
mkdir "$d/candidate"
cp -R vehicles/c172s/. "$d/candidate"
uv run --offline --script vehicles/c172s/tools/skin.py "$d/candidate/usd/c172s_skin.usdc"
for tail in n642sp n172sp
do
  uv run --offline --script vehicles/tools/c172_livery.py "$d/candidate/usd/${tail}_livery.json" \
    "$d/candidate/usd/c172s_airframe.usda" "$d/candidate/usd/c172.usdc" \
    "$d/candidate/usd/${tail}_livery.usda"
done
uv run --offline --script vehicles/tools/syspack_rehash.py "$d/candidate"
uv run --offline --script vehicles/c172s/tools/check_detail.py "$d/candidate" --clay "$d/clay"
uv run --offline --script vehicles/c172s/tools/check_canopy.py "$d/candidate"
uv run --offline --script vehicles/c172s/tools/check_skin.py "$d/candidate"
```

The simulator view tests live in the library. Confirm the test names with
`cargo test -p simulate-app --lib -- --list` and check that each selected
test actually ran. The following captures need a GPU.

```sh
for pkg in clay candidate
do
  for tail in n642sp n172sp
  do
    SIMULATE_C172_PACKAGE="$d/$pkg" SIMULATE_C172_TAIL="$tail" \
      SIMULATE_VERIFY_OUT="$d/$pkg-$tail" cargo test -p simulate-app \
      --lib render_c172_detail -- --ignored
  done
done
```

The checker verifies digests and composed geometry, including normals,
contacts, stations and sight lines. It checks N172SP dials and radios,
and N642SP screen bounds, UVs, emission, controls and winding. The ignored test needs
an offscreen GPU. The candidate replaces the renderer's model. JSBSim,
the camera contract and instrument pack still come from the build.
Inspect both tails, geometry in neutral materials, the lit operator pose,
the stopped propeller, loaded and extended gear, wing undersides, cabin,
control motion and actual banked flight. Check `comm`, `vor` and
`windscreen` from outside. In `instruments_oblique`, check the case depths,
the registration and the rim around each instrument. On N642SP inspect
`main_display` for the full bezel, recessed glass and unobstructed lower
controls. On N172SP compare
`approach_radios`, `approach_obs` and `approach_loss`. The first captures
Newark ILSQ and TEB. The next adds 5° of NAV2 OBS. The third detunes NAV1.
In `approach_transponder` the transponder identifies with code 4200.
Preserve the test binary, model
and shot hashes with the review. The candidate gate only covers the model.

After review, install the approved skin and both projected paint layers
in `vehicles/c172s/usd`. Keep the cabin and panel layers from their own build.
Include intentional assembly edits separately. Changes to the shared
instrument definitions require rehashing the instrument package and
both dependent vehicles. A geometry change also requires a fresh bake
of the occlusion and cabin light. Inspect the resulting diff, especially other fleet tables.

```sh
uv run --offline --script vehicles/tools/syspack_rehash.py vehicles/c172s
uv run --offline --script vehicles/tools/syspack_rehash.py --check
cargo test -p sim-maplibre --lib regenerate_172s_light_tables -- --ignored
cargo test -p sim-pack --lib --test c172p_and_variants
cargo test -p sim-indicate --lib
cargo test -p sim-maplibre --lib -- usd_aircraft usd_pass
cargo test -p simulate-app --lib c172s_photo_landmarks_use_the_exported_stations
cargo test -p simulate-app --lib -- c172 gauge_hud_tests

unset SIMULATE_C172_PACKAGE
for tail in n642sp n172sp
do
  SIMULATE_C172_TAIL="$tail" SIMULATE_VERIFY_OUT="$d/installed-$tail" \
    cargo test -p simulate-app --lib render_c172_detail -- --ignored
done
SIMULATE_VERIFY_OUT="$d/fleet" cargo test -p simulate-app --lib \
  render_fidelity_audit_shots -- --ignored
SIMULATE_VERIFY_OUT="$d/views" cargo test -p simulate-app --lib \
  render_vehicle_view_sets -- --ignored
SIMULATE_VERIFY_OUT="$d/mission" cargo test -p simulate-app --lib \
  render_c172_mission_flight -- --ignored
SIMULATE_VERIFY_OUT="$d/contact" cargo test -p simulate-app --lib \
  c172_parked_wheels_touch_the_drawn_terrain -- --ignored
```

Verify the installed shots against the candidate and the previous fleet.
The final terrain audit needs real DEM coverage at Newark and Denver.
It waits for the rendered runway resolution before checking wheel and
ground height against the drawn terrain. A missing or coarse tile at
timeout fails the audit. These checks concern visual assembly, placement
and pilot interfaces. Flight-card validation is a separate procedure.
