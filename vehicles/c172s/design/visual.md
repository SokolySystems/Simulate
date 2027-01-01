# 172S visual model

## Configuration and ownership

The two 172S liveries use the same bare-wheel airframe. The default tail is
[N642SP, serial 172S8050](https://registry.faa.gov/AircraftInquiry/Search/NNumberResult?nNumberTxt=642SP).
The [operator's equipment page](https://www.blueskyaa.com/aircraft/n642sp)
lists the two electronic flight displays. The owner’s photographs establish the
N642SP glass installation. The N172SP demonstrator retains the early steam-gauge layout
comparable to the examples below. Historical installation dates are unknown.

- The generic BSD-3-Clause `usd/c172.usdc` stays shared with traffic and
  the 172P. The S variant adds `usd/c172s_airframe.usda` with generated
  `usd/c172s_skin.usdc` above `usd/c172s_detail.usdc`. Each tail root adds its own
  `<tail>_panel.usdc` below its paint. Lower switchgear and flight controls
  stay shared. Only the cluster, sheet, its breaker rows and associated
  inscriptions vary by tail.
  Imported 172S paint uses the analog panel unless registered N642SP.
  The stronger skin replaces the coarse meshes at their original
  paths and deactivates obsolete parts. The cabin and skin meet along
  shared opening curves. Under the airframe the cabin generator builds
  only the two door interiors. The skin owns the wheel and propeller
  stations, disc points and bounds, intake suppression and empennage
  parent. Removing the remaining cabin overrides left all flattened
  fields unchanged on both tails before the seventh interior revision.
  The exterior generator uses `skin_screen.retainers` and `canopy.surround`.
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
- N172SP has eleven shared dial faces and five radio readouts.
  Four paired cases have nine live hands. Channels 116–119 drive left
  and right usable fuel (0–26.5 US gallons per wing), oil temperature
  (0–250 °F) and oil pressure (0–120 psi). Each fuel hand reaches zero
  with 1.5 US gallons remaining. The warning still uses gross contents.
  A supply loss parks all four below zero. One faulty transmitter parks
  just its own hand. The square turn flag and the remote electric heading
  flag move with validity. Loss of suction affects the horizon.
  In the adjacent column, channels
  120–124 drive the EGT, flow, suction and ammeter hands and the short
  EGT peak index. Opposing blades pass on separate levels above the hubs.
  Eight unprinted rectangles take the two LCD lines, tach and oil-pressure
  registers and four warning rows. Each of the two paired warnings keeps
  both side letters in one window. See [panel checks](../tools/check_panel_motion.py).
  NAV1 drives the HSI and the upper VOR/ILS indicator.
  NAV2 drives the lower VOR/LOC indicator. The ADF drives the bearing
  pointer below them, and the audio panel carries the marker lamps. The
  transponder has a window of its own. See
  [radio controls](../../../book/src/flying.md#flying-the-mechanical-172-panels)
  and [coverage](../../../crates/sim-navaids/data/README.md). Check the
  [contact list](contacts.csv) against the installed systems before assuming
  that a drawn switch or breaker carries a live reading. The flap selector,
  mechanical pointer and each wing can move independently. The trim wheel,
  pointer and tab also have separate readings. See the [systems checks](../../skills/vehicle-systems/SKILL.md)
  for the fitted and basic configurations.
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
- Both tails use the [owner's cabin](#shared-cabin). The photograph
  of 172S8060 provides a secondary check on the rear upholstery pattern.
  The 172P retains its own seat construction and fittings.
- The source materials, upholstery patterns, section shapes, service
  panel placement, hinge travel, tread and small hardware are visual
  estimates. The existing physics model supplies the aircraft dynamics.
  All details use a single mesh resolution. There is no separate LOD
  authoring or certification of the airframe for training.

## Shared cabin

### Station frame

Use the factory water line as the longitudinal axis. In metres,
`Y = 1.10728 − 0.0254 FS`. The maintenance manual (6-15-00 fig. 1)
and the 1996-on IPC chapter 53 give structural stations. The two
firewall faces are distinct. Their connecting ramp, the plate gauges
and the spacing of screws across each floor web are estimates.
The inspection pattern under the carpet follows MM 6-20-02.
Handbook section 6 fig. 6-4 gives clear spans. Measure to the turns
of the floor covering and to the finished liner, clear of fixtures.
The accessible extension beyond FS 108 has an assumed ramp, and the
six eyes have assumed 30 mm outer diameter and 4 mm wire.

[cabin_stations.py](../tools/cabin_stations.py) carries the equipment
from its local tooling datum to the structure at FS 16.66. The
survey places the pilot-facing sheet 16 mm aft of that frame. Preserve
local key offsets and move world-space joint origins exactly once.
For a rigid transport check, add the same displacement to each camera
eye, project the same world landmarks and compare at original photo
resolution before adjusting the deck or fitting the cameras again.
Check pedal travel to the quilt separately from the depth to the
firewall sheet. Check both trucks against the ends of the track at
both seat limits. Compare bindings on both composed tail stages.

### Cabin registration against the revised skin

[Station openings](station_openings.json) stores the skin handoff in
metres. The first adjacent course for the sill seal is reconstructed
from each live half-sill and post using the glass loft. Use the rim coordinates in aircraft space once. Apply
[the station map](../tools/airframe_map.py) only to parts drawn in the old
tooling frame. Keep the upholstery on the hinged leaves and carry the
fixed returns separately. Check the card and ledge parting planes at
several heights, including the curved ends. Section the visible edge of
the liner along the entire rail, then check the obscured rear divider
and the accessible passage through FS 108 on the joined stage.

The straight header, wing notches and more convex windscreen increase
the centreline height above FS 16.66 to 1,138 mm. The 41 inch dimension
in figure 6-4 would intersect this surface near FS 12.4. Keep the two
measurements separate pending a survey. The rear divider and the top of
the channel above each visor are inferred. A second, full-width baggage
tub on the skin layer obstructs the extended bay even with a correctly
registered hatch. Check from the inside with the hatch open before
accepting a new exterior.

### Photo evidence in the original tooling coordinates

All coordinates below are model estimates in metres, X right, Y forward,
Z up. Use the installed window edges, roof envelope, floor and seat
stations as constraints. Only the instrument cluster has a calibrated
photo fit. Flash, perspective and occlusion preclude a comparable
accuracy claim for the upholstery, floor hardware and liner. Hidden
fasteners, pocket depth, belt routing and left/right symmetry are
assumptions. The references remain outside the package.

| Owner views | Detail and modelling choice |
|---|---|
| 0399, 0400 | The front seats at X ±0.225 have thick grey fleece over the base and back. The rear cushion at Y −0.787 has a continuous taupe leather cushion and back. Curve the inner bolsters around each place, split each lumbar and seat pad, gather the skin at each seam junction and roll the shoulder into the upper edge. The 6 mm fall at a seam is an estimate. Oval drum headrests have separate end piping. The front webs pass from a common roof cover through guides beside the headrests. Keep the rear lap webs black. |
| 0393, 0399, 0400 | The cream door panels have pressed folds, a dark pull in a recess and a tapered shelf. The quarter panel carries a patterned insert and two metal caps. Taupe returns follow the inner opening curves. The kick plate sits over the lower portion of the forward wall. |
| 0398, 0403–0405 | Retain the cream posts. The upper outlet has a dark sleeve, the lower wall outlet a silver dish. A continuous moulded liner rolls down to a narrow trim strip with four screw stations over the window. The raised fields run into the two-lamp console. The speaker is forward of the lamps. The translucent visors hang on black arms. The parked pins sit at about Z 789 mm in the station frame. |
| 0395, 0406, 0409 | Model the hanging pouch as a bowed sheet with snaps and an open top. The left kick panel carries two document sleeves with blank inserts. Thin heel plates with nine shallow ribs meet the carpet ahead of the rails. The flat metal toe boards sit below the quilted firewall. Turn the carpet up around each five-slot outlet. Follow the curved lower body at the toe boards, carpet edges and sills. Each pedal has four columns and three rows of raised pads. |
| 0418, 0419 | Slotted rails and tubular supports leave space for a 69.4 mm red bottle pitched 0.45° down towards the nose in the carpet frame with two bands, valve and gauge between the inner tracks, tucked under the front cushions. The valve faces forward and the gauge faces up. Two operating instructions follow the bottle curvature. Omit unreadable fine print, branding and loose items. |

The right end of the panel follows the folded screw land seen in 0396,
0397 and 0409. Trace the rolled outer edge separately from the grey sheet.
The light ribs run under the rolled end. The flap paddle sweeps outboard
and down towards the seats. Check the cap centres of the air and heat
controls separately from their mounting nuts. Compare printed words in
the local plane of each plate. Flash can merge closely spaced lines or
hide punctuation, especially on the starter instructions.

The 172S uses the sampling and corner functions in
[`c172_upholstery.py`](../../tools/c172_upholstery.py). The 172S-specific
height field and shoulder guides live in [`seat_trim.py`](../tools/seat_trim.py).
The front runners, shoes and crank are in [`seat_carriage.py`](../tools/seat_carriage.py).
The cushion grid bends with the stitching so that the seam bottoms retain enough
samples for baked light. Use separate lower hems for the two aprons.
Measure the return behind the front crossbar in both floor views before
adding fibres. The backrest binding follows the visible edge in 0400.
The height of the pile changes over the rounded shoulder of the foam. The wall
pattern combines staggered dark cells with a lighter woven ground. The exact pile and weave
are approximations. No photograph or crop is used as a texture.

Use colour differences within a single image, allowing for blue shadows
and near-white flash highlights. In 0399, 20 × 20 px sRGB means starting
at (787,1001) on the door, (1809,1200) on the fleece and (1481,417) on
the overhead console are (179,178,171), (220,211,213) and (149,148,156).
Use a warmer cream door, a near-neutral fleece and a darker mauve-grey
liner. In 0400 the leather reads warmer than the adjacent grey fleece,
especially outside the highlights. In 0406 the pocket at (918,765) reads
(114,121,131) against (149,143,142) on the carpet at (1315,1740). Keep
a blue-grey pouch and a muted olive-grey floor. These are relative cues.
The seventh survey compares 30 surfaces in at least two views each. Use
low-variance patches outside specular highlights. Divide linear RGB by
a pale reference in the same image and multiply by the reference's
original material value. Keep the original reference fixed when revising
a finish. [`surfaces.py`](../tools/surfaces.py) separates components
whose reflectances differ while sharing their grain and roughness.
The largest per-channel difference from the median of these samples is
under 10%. Flash falloff and shadows still affect the ratios. Inspect
both tails under fresh baked light before accepting their colours.

## N642SP glass panel

### Multi-view overlay measurements

Use the two printed bezel sizes as scale references. Express camera axes as
right, down and forward in aircraft coordinates. For a camera point
`(X,Y,Z)`, project `u=(X/Z,Y/Z)` to `c + f u (1 + k1 dot(u,u))`. Compare
in original image pixels, undoing any inspection crop and magnification.
For the fourth survey, solve the static image tracks jointly. Keep a
third of the tracks out and triangulate these only with the cameras
frozen. Share the base focal length and radial coefficient by lens,
scaling the focal length by crop zoom. The 24 mm solution gives
1849.800 px and −0.0021968. The 14 mm solution gives 1030.949 px and
0.0042089. Fit one similarity to the known panel bezels after the bundle.
Check the physical corners and control centres separately. Even a low
track error can leave depth or absolute scale undetermined, particularly
on a single plane or in a disconnected pair of close-ups.

For the fifth survey keep the supplied cameras fixed. Measure the folded
return from the steel screw centres, separately from the face of the nylon
washers. The right lamp's three ribs run from near the sheet towards the
aft carrier. With the door hidden, check that the lower vent stays on the
fixed post. Its dished metal throat tilts within the black retaining ring.
Read the ring in 0393, 0397 and 0398 and the throat in 0393 and 0398.

For the sixth survey keep the same cameras and poses. Before changing
a surface, hide the ledge, fixed post and door separately. The ledge
obscures the lower windscreen corner in 0393. The upper post overlaps
the opening in 0403. At photo pixel (2069, 1383), intersect the ray with
X = 544 mm. It passes Y = 336 mm at Z = 214 mm. The side opening begins
near Y = 502 mm at that height. Track the exterior aperture independently
of the interior moulding. In 0416 the ray at (990, 994) crosses Y = 913 mm
near Z = 257 mm. The sill there is near Z = 340 mm. The forward deck
turns down just beyond the demister slots, leaving the mismatch at the
outer sill visible. These section intersections depend on the chosen
planes and do not establish new glass stations.

Use the face of each key and the actual depth of its legend when
intersecting the rays. For the starter sign compare the two ends of a
word separately on the inclined face. A flash can merge adjacent words.
Keep ambiguous detections separate from measured heights. Compare
the roof console as one moulding in 0403 and 0405. The speaker flange
stands just proud of its common plate. Check the carpet turn-up,
threshold and screw line outboard of the rail in 0418. The pilot's
two document sleeves in 0406 have pale inserts without printed content.

For the seventh survey hold the supplied cameras fixed. Compare an
offset at the same window centre across both renders and keep lost
matches separate. A centre ray through glass or an uncovered joint
can reach the cowling. Inspect the matching edges before using that
depth to move a part. The six lower cap centres visible in both 0394
and 0408 give 0.18–0.60 mm separation on the respective cap planes.
The last centre still misses by 6.4 px in the close view. Choose the
less exposed print in each row and use the stroke centres to estimate
the cap height. Verify both ends of each word separately.

For the eighth survey, split the previous matches by photograph before
solving camera and part corrections together. Check proposed views on
the held half with the previous part positions. Keep the same lenses.
Report both the full set of matches and the windows common to both runs.
A changed silhouette can remove a match. In that case also compare the
projected outline to fixed picks, as for the right wheel in 0409.

For the ninth survey, leave the exterior and lens models fixed. Solve
the four deck views together with a common height and slope about
Y 650 mm. The change in the central shelf is +0.59 mm there and
+0.107 mm per millimetre forward, before blending into the two ends.
Use the 0393 view from underneath as well as 0417 from above to fit
the tangents of the 13 mm roll. Sight along the hood from both seats.
A lower lip can hide the display bezel even when the screws fit.
The crown fits better in 0414 and 0416, but the right handle, the
lower panel and the partly hidden compass still disagree. The wet
outline in 0415 is ambiguous. These camera poses remain provisional.

Short ribs are visible above the pilot lamp screw in 0393 and at
the right return in 0397. Keep the recessed strip grey when off.
The translucent fittings pick up light from the surroundings.
The liner and its shoulder share a grid down to the door retainer.
Follow the inner trim around the outlet from the rear seat. Across
the lower post the visible roll spans 76 mm fore and aft. The
recessed flange continues behind it to the seal. Check both open
doors from outside for daylight between the sill and trim.

From each footwell look behind the cable runs. The quilt ends below
the pulley, with yellow insulation visible above it. A plain dark
bulkhead and the underside of the instrument deck close the cavity.
Check the wheel elbows against the sky from floor level. Use rounded
sections with intermediate rings along each bend and preserve the
two end frames for the switch mounts.

Build the upper cabin in station coordinates after placing the lower
furniture. [The post and visor generator](../tools/windscreen_trim.py)
forms the two cover edges with separate curves. Check the glass-side
silhouette in 0403 and 0404, then the two screws on the port side.
The flange behind the fixed outlet is oblique to the ball. The screw
above the starboard ball is visible in both 0399 and 0403.

The 2 mm pressed shell meets the straight channel at Y 234 mm.
Check the front of the console at Y 176 mm and the rounding of its
corners in 0403 and 0405. Measure 48 and 43 inches from the carpet
to the inside of the sheet at FS 42 and 76. The detachable console
projects below that reference. Keep the plate continuous across the front spar station.
Fit the structure above the upper surface with 5 mm of clearance.
Check the visible areas of the grille and first lamp from both views.

The roof lights have independent meshes under `/C172/Cabin/Lining`.
Each group carries `Lens`, `Ring`, `Reflector` and `Switch`. Aim the
flood inserts with their own `Swivel`. The fixed dome has a `Socket`.
The table gives bezel origins in station millimetres
and direction vectors before normalisation.

| Group | Centre X, Y, Z | Direction | Evidence |
|---|---|---|---|
| `FloodLeft` | −11.25, −89.8, 791.55 | 0.083, −0.056, −1 | Forward of the pair in 0399, 0403 and 0405 |
| `FloodRight` | −14.65, −213.2, 784.6 | 0.095, 0.113, −1 | Aft of the pair in the same views |
| `Dome` | 34.6, −758, 723.8 | 0.075, 0.05, −1 | Rear rim in 0399 and 0400, switch depth assumed |

The two push switches flank the centre screw. Their assignment to
seats follows their side and needs a functional reference. The clear
lenses use a neutral finish. The pictures constrain the visible rims
better than the optical axes. The meshes carry no new electrical or
aiming channels.

For the centre power outlet, locate the four screw heads and two port
centres in 0411 and 0412. The 12.27 mm radius rim and the six centres
leave 0.70–2.18 px centre error in the independent view 0413. Keep
the white service label above the blue plate parallel to the local
sheet. Its 55.9 × 27.38 mm face rises 2.95 mm in Y across its width.
The joint below the right column cup runs at X 237.7 mm.

The keypad below the lowest display has a 15.28 mm pitch and an
extra 2.84 mm gap after 7. The oblique view in 0409 resolves the
depth of the printed faces at Y 592.07 mm. Reprojecting their centres
in 0413 gives a maximum offset of 1.38 px. When inspecting the key
row, separate its bottom lip from the joint on the dark filler below.
The right edge of the filler steps in to X 168.6 mm. The five
radial switches surround a round IDNT key at X 26.9 and Z 70.51 mm.
The 0411 and 0412 picks put their centres within 2.65 px in 0413.

Use 0411–13 together to check the copilot wheel. Fit column travel and
roll per photograph against the plate corners. The inboard grip's rear
edge is a different constraint. Intersect the projected loft with normals
to the photographed edge and count missed intersections separately.
Keep the grip attached at the hub and under the cap. In 0411, 0412 and
0413 the measured forward slides are 54.9, 56.3 and 56.7 mm. Rotate
about Y at X 234, Z 49 mm before comparing the moving parts to the point
cloud. Applying a forward correction directly to the wheel at rest would
count the slide twice.

Use sections perpendicular to X for the padded lip below the switch bank.
In the local frame before the bank tilts, its aft face lies near Y 587 mm
at X −370 mm and Y 579 mm at X 260 mm. The step near the pedestal has
a different section on either side. Exclude the hanging lock and separate
the brake handle from the padded edge when fitting these sections.

The following notes include measurements from earlier surveys. Dimensions
are construction references. Pixel errors belong to their original fits.

| Views | Evidence and consequence |
|---|---|
| 0393, 0412, 0420 | Back-project the four registration corners to the sheet. The 38 × 7.5 mm strip centres at X −48.3 and Z 165.9 mm. The remaining individual corner offsets are under 3 px in these views. |
| 0393, 0403, 0414, 0415, 0420 | Fit the visor corners, glass, lubber line and card with separate depths. The visor leads the glass by about 24 mm and the card by 16 mm. 0414 and 0415 depend on the fitted shape, with few independent ties. |
| 0393, 0420 | Fit pitch and roll on each yoke view using the hub corners, trim rocker, cap, yellow plate and disconnect. Both photographs show the wheel pushed close to its forward limit. A neutral control pose gives a different projection. |
| 0395, 0406–0407, 0411–0413 | Flap screws indicate 7.5 mm of forward rake in 51 mm of height. Rotate the bank, its inscriptions and its slide axes together. The handpiece crown lies about 27 mm forward of the cord exit. The selector plate spans 143 × 105 mm. |
| 0399, 0403, 0405 | Compare the speaker and lamp rim ellipses, switch positions and screw centres. The lamp pair runs fore and aft. The fitted front screw face on the belt cover lies near (−14.5, −374.7, 767.2) mm. The two slots meet near (−14.5, −440, 733) mm. The shroud is deeper between the webs than at its edges. |
| 0393, 0414–0417, 0420 | The screw row follows the crown of the deck. At the pilot's shoulder the vinyl roll projects aft of the light carrier by roughly 110 mm at X −392 mm. Check the lip from below as well as along the deck. The outer retainer and the sill stay fixed. |
| 0395, 0406 | The tread widens from about 72 to 88 mm between the outer pad centres. The four columns fan out as they approach the heel. |
| 0399, 0403–0405 | The black channels run from 156 to 381 mm off centre on the left and 149 to 375 mm on the right. A tapered tongue reaches the port pin at (−369.5, 254.5, 598.5) and starboard pin at (367, 253.8, 603.6) mm. The sliding clamp pivots 16.5 mm inboard of the pin in the forward pose. |
| 0400 | Use the visible rim of the aft lamp and the two shiny caps on the shelf. The caps project about 39 px apart, corresponding to a spacing of about 34 mm on the shelf. The position of the screw aft of the lamp assumes the slope of the console. |
| 0399, 0403, 0404 | The upper black outlet projects below the upholstered post. Keep its axis separate from the slope of the windscreen. |
| 0418, 0419 | Use the gauge rim and retaining bands together with the tracks. The black crank lies inboard of the pilot's seat. The installed seat stations compromise between the seat and floor views. |

Read the rounded starboard pocket in 0399 and 0405. The forming
tool is centred at X 228, Y −149 mm with a 35 mm corner radius.
On the forward roll, compare the flash peaks across 0403 and 0404.
The 12 mm roll width is a fit to the apparent slopes under a flash
near the lens. Grain, exposure and the unknown flash offset limit
the accuracy of this estimate.

The two floor outlets have separate fits in 0395 and 0406. The nominal
centres between the dividers are (383.7, 659.8, −551.1) and
(−368.2, 660.8, −551.3) mm. Their depths depend on the floor and sill
constraints. Each is visible from only one side. Before the pilot outlet moved, ten withheld points
gave 3.1 px median and 10.5 px maximum. Check from just above the heel
plates for the door trim breaking through the turned carpet.

The pilot rail crowns in 0418 are 280.6 mm apart. The inboard
running edge is near X −117.1, Z −563.5 mm and the outer near
X −397.7, Z −551.7 mm. Compare 0419 on the inner track. The outer
one has no second clear view. Compare the crank and leg against
the running edges independently of the extinguisher clamp.
In 0406 the two document sleeves have blank faces. Use a yaw
command of −0.022 for the linked pedal comparison with 0395.
The upper insulation edge, foil, ducts and control runs are visible
above the pedals. Their hidden runs are estimates.

Keep the hanging lock out of the 0394 feature fit. Retain all mixed
windows in the offset totals. The fourth survey gives 1.22 px RMS
on 301 training observations and 1.76 px on 147 held observations
there. The fifth survey uses the supplied cameras. In mm, lower
cap centre 0 in the sixth survey is (−471.264, 596.024, 7.929).
The nominal pitch is 20.619 mm with small station corrections in
`glass_panel.sheet_breakers`. Measure the steel nuts, caps and legends separately. In
0408 the first visible cap is about 49 mm from the camera along its
view axis. Compare a centred crop with the wide view to detect near
clipping before changing its depth. The toggle tips and the printing
on the sloping switch strip have separate fits in 0408 and 0410.

The glovebox presents two configurations. After lens correction the
free starboard corner lies 227 and 320 px above the hinge line in
0395 and 0396. In 0398 and 0409 it lies 93 and 73 px below that line,
exposing the liner and hooked catch. The installed lid is closed.
The four meshes in `GloveBoxLid` share one `glove_box` command. Apply the
turn about the line through the two installed pin ends. The inclined
fascia, panel datum and survey rotation all affect the axis or origin.
The stops are −0.087 radians and +98° relative to the switch plane.
Use `build_detail.py --open-glovebox` only for a temporary inspection
layer. The bin depth is assumed.

The visor pad centre lies 275.69 mm from its pivot. The installed
tilts are 20.82° on the pilot side and 18° on the passenger side.
Use `--deploy-visors` for 0403. The left arm swings −97.08°, its pane
tilts 106.91° and the right pane tilts 36.69°. For 0405 select
`--fold-right-visor` to swing the right pane aft to 140.33°.
For the rearward view
0400, `--pilot-forward-mm 122` clears the camera from the headrest.
This is a visibility study. The rail station was not measured.

Generate the installed model with all survey options omitted. Inspect
0393 and 0400 whenever either window layer changes. In the composed
stage, inspect the strongest opinions for points and face indices on
each reveal. An old point override on a newly tessellated mesh can
stretch triangles across the windshield. Check the fixed posts and the
door-mounted returns again with each door hidden separately.

The cabin and exterior generators are independent. Recompose both
layers for each comparison and inspect 0393 and 0400 for trim crossing
the glass. Regenerate the installed cabin with all survey options
omitted.

The single two-sided sun filter uses opacity 0.88. The loader preserves
the high opacity of cabin glass at or above 0.70. Check the visor against
open sky and the upper edge of the windshield in the same view.

The fourth image survey has 17 views on the panel component with at
least 12 training observations and both RMS values below 2.5 px.
0399, 0400, 0404, 0405, 0414, 0416 and 0417 need more links across
views or better agreement on the held tracks. The 0418 and 0419
extinguisher pair has its own undetermined scale and rigid transform.
Earlier lower bounds on deck screw errors assumed fixed cameras.
The full-frame window comparison still finds offsets over 10 px.
These are component measurements. Complete outline, inventory,
typography and relit colour acceptance remain open.

### Original panel-only camera fit and limits

The owner supplied the original JPEGs for reference only. Keep the files
outside the repository. [fit_panel.py](../tools/fit_panel.py) records
the hand picks in original pixels from the top left. Run it with
`uv run --offline --script vehicles/c172s/tools/fit_panel.py`. It needs
only the picks and [glass_panel.json](glass_panel.json). Corners refer to
the intersection of the straight edges, extrapolating through radii.

IMG_0420 (1950 × 2600) fixes the scale with the supplied 275.5 × 198.6 mm
main bezel and 158.8 × 53.3 mm mode controller. The other five envelopes
come from intersecting camera rays with their assumed common face plane,
rounding the results and aligning the rack. Five upper carrier fasteners,
two shaft flange screws and three sheet screws tie the outline to IMG_0393
(2600 × 1950). Assume the carrier screws are 42 mm aft of the bezel and
the sheet screws 10 mm forward of it. The two-view least-squares fit
weights corner picks at 4 px and transferred landmarks at 8 px. It allows
one radial coefficient per image, centred principal points, square pixels,
and weak priors of 1800 ± 550 px on focal length and 0 ± 0.08 on k1.
The multiplier is 1 + k1 r² in focal-length units. The ten transferred
landmarks miss by 1.5–5.0 px. No IMG_0393 unit corner enters the solve.

| Image | Estimated eye XYZ in aircraft metres | Rotation vector in radians | Focal px | k1 |
|---|---|---|---:|---:|
| 0420 | −0.3563, −0.0217, 0.2715 | 0.34873, −0.35063, −0.13588 | 1848.0 | 0.00076 |
| 0393 | −0.3896, −0.0934, 0.4336 | 0.44008, −0.43598, 0.09267 | 1836.6 | 0.01447 |

The rotation takes right, down, forward from the main bezel into camera
axes in that order. Absolute station and tilt cannot be recovered from
these nearly coplanar features alone. Keep the original sheet at
Y = 0.6064 m, zero tilt about X (positive tips the top aft), and the
pilot shaft at X = −0.232, Z = 0.049 m. Put its upper screws about 20 mm
above the axis. The picks (671,1218) and (754,1204) then put the main
display about 4 mm left of the shaft and 135 mm above it. Each JSON
centre is the footprint centre on the sheet. The position and size
allowances cover hand picks, perspective and assumed depth. They are
engineering estimates. Allow ±15 mm in Y and ±5° in tilt on every unit.
Actual manufacturing tolerances are unknown.

| Unit | X, Z in mm | Width × height in mm | Lit mm | 0420 RMS px | 0393 RMS px | 0403 RMS px |
|---|---|---|---|---:|---:|---:|
| MainDisplay | −236, 184 | 275.5 × 198.6 | 230.9 × 138.5 | 1.6 | 9.2 | 16.3 |
| StandbyDisplay | −42, 235 | 87 × 93 | 71 × 53 | 1.5 | 3.0 | 6.0 |
| ModeController | 90, 253 | 158.8 × 53.3 | — | 1.9 | 7.3 | 5.5 |
| AudioPanel | 90, 208 | 158.8 × 34 | — | 3.4 | 5.2 | 2.6 |
| Navigator | 90, 157 | 158.8 × 66 | 115 × 55 | 4.4 | 2.9 | 3.8 |
| SecondRadio | 90, 104.5 | 158.8 × 34 | 87 × 23 | 5.1 | 2.0 | 2.3 |
| Transponder | 90, 64 | 158.8 × 43 | 82 × 17 | 5.1 | 3.5 | 5.1 |

RMS is the root mean square of two-dimensional corner distances. IMG_0403
(2600 × 1950) is independent of the calibration and sizing. To check a
unit in this distant cabin view, register the plane with a homography
from the other six devices, without refitting lens distortion. Only the
two top main corners are visible. Their prediction extrapolates well
outside the stack. The other rows each use four corners. The errors in
this view include lens distortion, especially near the bottom edge.

The supplied 262.0 × 185.1 mm main cutout and 1280 × 768 square-pixel
image take precedence over rounded estimates of those boundaries.
The image starts 22 mm below the bezel top. Assume the 90.7 mm envelope
includes 10 mm of bezel and 20 mm of knob projection. The lower line
17 mm up, grips 22 mm in and keys 53 and 79 mm in have about ±2 mm
uncertainty. The controller extends 66.3 mm behind the sheet. Other
depths and bore clearances are assumed. IMG_0420 aperture picks include
the standby (1088,607) to (1272,747), navigator (1350,806) to (1600,915),
second radio (1392,988) to (1575,1013) and transponder (1390,1083) to
(1562,1087). The registration centre is near (1159,885). The five rows
of the rack follow IMG_0411–0413. Rectifying the controller corners
(555,390), (1408,613), (1341,895), (552,768) in 0412 places the pitch
wheel near (1118,709) and the level key near (1018,642).

### Common surround and analog fit

The carrier screws in 0420 give X/Z pairs in mm of (−326,301),
(−215,308), (−106,309), (7,309) and (115,311). The old channel ran
34–54 mm higher. The new screw line follows those heights within 4 mm.
The front roll reference drops from 368 to 319 mm at the centre and
blends into the original windscreen sill. The narrow reveal follows
the brow where they touch. In 0393 the sheet seam at (190,1273),
(1314,1201) and (1582,1180) gives Z from −31 to −27 mm. Move the
lower sheet edge from +20.5 to −28 mm and widen its base from 926
to about 942 mm. The two shoulders are assumed symmetric. The first
and last curves are partly hidden by the posts. A conforming grid on
both faces uses about 17 mm spacing and tighter edges around openings.
The checker rejects triangles with a corner below 15° or a diagonal
over 31 mm on the visible sheet and rack.

N172SP has 13 live panel instruments, five radio readouts, marker
lamps and the common live wet compass. The insert, cases, trays and five
sheet breakers move down 50 mm to fit the new opening. The registration
moves down 47 mm. The magnetic compass has a 48 mm circular live face at
(6.8, 662.45, 367.4) mm. A 51 × 26 mm opening narrows to 36.4 × 23.2 mm at
the glass. The gridded correction card carries the printed headings in 0415.
Handwritten corrections are left blank. The two tails share the vinyl roll,
carrier and lamp, fasteners, lower panel, right fittings, pedestal,
yokes and pedals. The trim axle follows the new wheel centre at
(−45, 610, −236) mm. Keep the existing channels and directions. The flap
paddle follows the marks cut into its gate. Using the 51 mm screw spacing
as scale gives 0, 16.0, 22.8 and 29.6 mm in 0395, and 0, 15.7, 22.3
and 29.3 mm in 0412. The independent 0409 reading gives 0, 15.5, 22.3
and 28.6 mm (about ±0.7 mm). Apply 6.7 mm per step on `flap_selector`
and 8.9 mm once on `flap_selector_off_up` whenever the lever is out
of UP. The resulting four stops are 0, 15.6, 22.3 and 29.0 mm.
Both meshes use the same two slides. Other installations retain their
own detent spacing.

IMG_0394, 0408 and 0410 establish the breaker counts, switch rows and
colours. IMG_0395, 0406 and 0407 show the power levers, microphone lead,
trim wheel, selector and pedal tread. IMG_0396–0398, 0409 and 0411
show the outlets, beacon remote and glovebox, modelled closed. The
central USB pair sits low and left to clear the analog ADF. The pilot and
copilot columns are at X −229 and +234 mm with neutral centres
at Y 410 and Z 49 mm. On the copilot side the flange screw pairs
give X 233.6 mm in 0396 and 0409, and 235.1 mm in 0393, 0412 and
0413. Allow ±3 mm laterally and ±6 mm vertically. The screws centre
at Z 52–54 mm. Retain the shaft height and 69 mm fore and aft travel.
The neutral station is an animation datum, uncertain by about 15 mm
from these nearly full-forward views. Depths, hidden fastenings, control
travel, wire routing, bevels and fine details are approximate. Only
legible text is used. Omit product designations, badges, loose items,
the lock and flag, fingerprints and unreadable placard lines.

The wheels follow the flat bars, bevelled grips, canted horn caps and
shield pads in 0393 and 0420. The steering shafts retain the existing
`Chrome` mesh suffix for binding compatibility and use dark steel. The
corrugated leads in 0396 and 0409 slide with pitch through the fixed
grommets. Flexure and twist of the cable are approximated. The trim
switch and disconnect rotate with the wheel. The floor selector in 0395
and 0406 uses a common 8.5° inclined frame for the track, plate, labels and
handle. The plate datum below the pivot is (−0.002, 0.5103, −0.4639). Check both ends from
the pilot eye. The microphone coil radius is taken as about 8 mm. The
ignition ring, stepped padded lip, parking brake and right edge closure
follow 0393, 0396, 0407 and 0410. The power grips move along the inclined bank normal, with
62 mm of travel.

### Colour and glass

Use within-image comparisons because flash, twilight and automatic
white balance affect the two frames differently. In 0420, 10 × 10 px
sRGB means starting at (927,492), (1135,960), (820,583) and (570,400)
are approximately (251,251,252) on the near-clipped lamp, (127,127,135)
on the sheet, (46,51,60) on a black bezel and (65,72,88) on the roll.
The blacks also pick up blue. Keep a modest cool cast on the satin
grey and a much weaker blue bias on black vinyl. Reserve the strongest
white for the strip. IMG_0393 puts the sheet at roughly (146,146,158)
at (310,880), the switched-off display at (5,5,15) at (815,804), and
the lower black panel near (23,22,25) at (1375,1292). The image should
read darker than the housing. The LCD has zero emission, roughness
0.115 and a separate smooth, lightly tinted cover. A future live
picture supplies its own light. The material values are estimated
linear reflectances. The sheet uses (0.134, 0.144, 0.159) with
0.42 mm grain. The translucent washer sits just above that grey around
a countersunk steel head. The rack and lower panel use the `crackle` finish
at 1.8 mm pitch, with small variations in surface slope and roughness. The roll and centre pads use leather relief. Keep the
horns smoother than their pads and the pale throttle less glossy than
the shaft. Check all colours after rebaking.

### Live picture handoff for N642SP

The live picture is still to be connected. These are the lit rectangles
in the composed model, in millimetres. X points right, Y forward and Z
up. Tilt is about +X, positive when the top moves aft. Allowances are
estimates from the unit fit. The main face plane lies 7 mm aft of the
mounting plane. The standby face sits another 4.9 mm aft, as measured
from the joint point cloud. Leave the cover and mask on their separate prims.

| Screen prim | Lit W × H (mm) | Centre X, Y, Z (mm) | ± X, Y, Z (mm) | Tilt | Pilot corner order and vertex st |
|---|---:|---|---|---|---|
| `/C172/Cabin/InstrumentPanel/Avionics/MainDisplay/Screen` | 230.9 × 138.5 | −236, 599.4, 192.05 | 6, 15, 7 | 0° ±5° | BL (0,1), BR (1,1), TR (1,0), TL (0,0) |
| `/C172/Cabin/InstrumentPanel/Avionics/StandbyDisplay/Screen` | 71 × 53 | −42, 594.5, 237 | 8, 15, 8 | 0° ±5° | BL (0,1), BR (1,1), TR (1,0), TL (0,0) |
| `/C172/Cabin/InstrumentPanel/Avionics/Navigator/Screen` | 115 × 55 | 90, 599.4, 157.5 | 9, 15, 9 | 0° ±5° | BL (0,1), BR (1,1), TR (1,0), TL (0,0) |
| `/C172/Cabin/InstrumentPanel/Avionics/SecondRadio/Screen` | 87 × 23 | 90, 599.4, 105 | 10, 15, 10 | 0° ±5° | BL (0,1), BR (1,1), TR (1,0), TL (0,0) |
| `/C172/Cabin/InstrumentPanel/Avionics/Transponder/Screen` | 82 × 17 | 86, 599.4, 71 | 10, 15, 10 | 0° ±5° | BL (0,1), BR (1,1), TR (1,0), TL (0,0) |

The pinned MS33558 plain face has capitals only. A missing character
prevents the whole label from baking. Verify glyph coverage on both
roots before reviewing small print in the atlas.

### Prim paths and visibility

Start each row at `/C172/Cabin/InstrumentPanel/Avionics/<unit>/`.
Braces give separate names. Each `Screen` holds only the four corners
of the lit area and plate UVs, pilot upper left at (0,0). The bezel,
cover glass, mask and chassis are separate. The 77 controls have local
origins on their axes. Key travel and knob rotation use Y, the wheel X.

| Unit | Screen and control suffixes |
|---|---|
| MainDisplay | `Screen`, `Knob{Left,Right}/{Outer,Inner}`, `Keys/{Nearest,DirectTo,Menu,Back}` |
| StandbyDisplay | `Screen`, `SettingKnob`, `Keys/Power` |
| ModeController | `HeadingKnob`, `AltitudeKnob`, `PitchWheel`, `Keys/{Approach,Navigation,Heading,Track,Autopilot,Level,FlightDirector,YawDamper,Airspeed,VerticalNavigation,VerticalSpeed,Altitude}`, and `Lamps/` with the names of the keys |
| AudioPanel | `VolumeKnob/{Outer,Inner}`, `Keys/{MarkerMute,Com1,Com2,Nav1,Nav2,Music,Music1,Music2,Squelch,Mic1,Mic2,Play,Aux,Pilot,Copilot,Passengers,Speaker}`, and `Lamps/` with the names of the keys, and `{MarkerOuter,MarkerMiddle,MarkerInner}` and `Scale1` to `Scale8` |
| Navigator | `Screen`, `TuningKnob/{Outer,Inner}`, `VolumeKnob`, `Keys/{Home,DirectTo}` |
| SecondRadio | `Screen`, `TuningKnob/{Outer,Inner}`, `VolumeKnob`, `Keys/{Monitor,Com,Nav,Swap,Menu}` |
| Transponder | `Screen`, `Keys/{On,Standby,Altitude,Ident,Off,Vfr,Function,Cursor,Clear,Enter,Digit0,Digit1,Digit2,Digit3,Digit4,Digit5,Digit6,Digit7,Digit8,Digit9}` |

The parts under `Lamps` have the role `panel_lamp`. The avionics light
them, and without avionics they are dark. How bright they get is assumed.
The avionics choose the colour of the lights above keys. The O, M and I
lenses are blue, amber and white, as on other marker lamps, with dark
letters on them (190-01134-12, "Volume/Squelch Control").

The mode controller has a triangular light above every key (190-01115-01,
section 24.10.4 and figure 13-1). The figure has no dimensions, so their
size and distance from the key are estimated. The audio panel has a light
above every key, white or blue (190-01134-12, "Controls" and "Blue-Select
Mode"). Dark, they hardly show. Their size and place are those of the six
that the photographs show lit. The one of MKR MUTE was not seen lit. The
figure of "Volume/Squelch Control" in the same guide shows it level with
those of the upper row.

The same figure shows the scale of the volume between MAN SQ and the
knob, eight white bars. The photographs do not show it lit. Its place is
measured from the keys around it and may be half a millimetre off.

Open on the audio panel: whether the blue and the white dot between the
banks are lights. A sister unit (190-02177-03) has a blue one for its
wireless connection. Here the dots are part of the face.

Door trim travels with its leaf under
`/C172/Airframe/Doors/{Left,Right}/Cabin`. This includes the inner card,
armrest, latch, shelf, window bead, reveal and the right map pouch. The
two document sleeves in 0406 stay on the fixed left kick panel.

For fixed cabin fittings under `/C172/Cabin/`, look in
`FrontSeats` for the sheepskin, guides and rails, `RearBench` for the
split cushions, `Lining` for the trim, pockets, mats and roof fittings,
`Extinguisher` for the bottle, `WindowReveals/Windscreen` for the vent
hardware and `WindowReveals/QuarterLights` for the rear pane trim.
`Baggage` carries a carpeted well and a plain parcel shelf. The hatch
flange defines the throat. Wall depth, shelf and bulkhead details out of
sight in 0467 are estimates. Hide the baggage leaf to check for daylight
behind the bench.

Common moving parts start at `/C172/Cabin/Controls/<group>/`. Several
mesh names retain the original finish name to keep the binding paths stable.

| Group | Mesh suffixes | Motion |
|---|---|---|
| `Pilot`, `Copilot` | `ControlWheel`, `Chrome`, `HubLeather`, `CapPlates` | Pitch slide and roll |
| `Pilot`, `Copilot` | `ColumnLoom` | Pitch slide |
| `Pilot` | `Yellow`, `DisconnectCollar`, `DisconnectLabel` | With the wheel |
| `Pilot` | `Red` | With the wheel, pressed as the disconnect |
| `Pilot` | `HardRubber`, `Charcoal` | With the wheel, rocked as the trim paddles |
| `LeftPedals`, `RightPedals` | `Charcoal`, `BluedSteel`, `WornEdges`, `Pads`, `Heel`, `HeelRibs` | Opposed yaw slides |
| `throttle_left` | `Chrome`, `Yoke` | Throttle slide |
| `mixture_left` | `Chrome`, `Red`, `Nylon` | Mixture slide |
| `Flap` | `Chrome`, `Selector` | Flap detents |
| `Trim` | `Yoke`, `HardRubber` | Wheel rotation |
| `TrimPointer` | `Selector` | Indicator slide |

Fixed switchgear is under `/C172/Cabin/InstrumentPanel/Surround`, together with
`ParkingBrake`, `PaddedLip`, `EdgeStrip`, `Microphone`, `TrimSlot`,
`SelectorFoot`, `SelectorPlate`, `SelectorTrack` and `FuelPointer`.
Three rockers there are parts of their own, `MasterAlternator`,
`MasterBattery` and `AvionicsSwitch`. The model has them switched on, and
`cockpit/controls.json` rocks them to off about a pin behind the middle.
The 20° of the master and the 8° of the avionics switch are estimated.
`RadioDimmer` and `PanelDimmer` are the silver end and the skirt of the knob
below RADIO LT and PANEL LT, and turn apart about its axle, clockwise for
more light. Before the upper legend stands a dot and before the lower a ring,
as the small and the large mark in figure 7-2 of 172SPHUS05. That the dot
means the end and the ring the skirt is assumed, and so are the 270° of
their turn. The model has both turned down. Neither has a mark, so nobody
sees how far it is turned. The knob of the glareshield and pedestal lights
below them is fixed.
`GoAroundPlunger` and `GoAroundCap` are pressed as one button. The trim
paddles rock by an estimated 8°. That their upper end is nose down and the
lower nose up is assumed, since neither is marked.
The wet compass face remains at `Instruments/glareshield/compass`
under the panel.

From (−0.260000, 0.106175, 0.513205) m the neutral N642SP yoke
clears the display centre and the four glass corner rays in the installed
frame. Check these rays after any change in eye, brow or panel geometry.
On N172SP the pilot cap masks the ADF centre at that eye. A 20 mm
rise along cabin up clears it.
The `main_display` inspection view looks 14.2° down from (−0.239, 0.330,
0.440) m at 34° vertical field of view. The unit takes about 94% of the
height. With level ailerons the yoke stays clear of it from stop to stop.
Pushed forward and turned, a grip comes in front.

### Lighting and lettering

A `display_surface` ending in `/Screen` is excluded from both receiver
lists and the common occluder list even while off. Its glass and opaque
housing remain separate. Printed dials and placards still participate.
Lettering can populate the atlas even on a panel without a dial or radio.
Fine fasteners, washers and knurls can carry `sim:omitCabinLight` to
omit the window-light samples while keeping shadow geometry. Split the
analog knurls into a mesh alongside the rubber housings to keep the
housings lit. The window-light data format stays the same. Check both
compositions against the 290,000 occlusion sample and 1.5 million
triangle limits. The `shearling` finish blends three projections in local
millimetres. Jitter the strand centres on a 1.42 mm grid on the backs
and 1.52 mm on the aprons. Gather the 4–9 mm hairs into locks spaced
about 14 mm apart. The short projected strokes fade towards the mean
when the pixel footprint exceeds their 0.39 mm width. Limit the base
tint change to ±5% over 89 mm. The dark binding and the 3–9 mm bent
fibres along the turned edge are geometry. Each exposed tip uses five
vertices. Leave the covered faces to the material.
The fibres skip occlusion and cabin-light samples. Fasteners, knurls,
washers, track holes and the small woven cells below the quarter light stay in the
occlusion geometry but skip separate cabin-light samples. Use `fleece`
at 0.68 mm for the dark grey needle felt between the rails.
The two breaker rows and selected lower panel inscriptions carry their
own proportional capitals in `sim:inkEdges`. The shapes in
[panel_print.py](../tools/panel_print.py) use a 20-unit cap, a 3-unit
stem and individual advances. Pairs of normalized endpoints define
edges. The atlas rasterizer integrates the even-odd fill horizontally
at four heights per texel. Keep `sim:placard` for readable text and
fallback. Missing or invalid outlines use the ordinary face, as do
the existing instrument keys and registration. Check glyph
coverage there, since an unsupported character can suppress a plate.
Compare both ends, cap height and stroke width on the installed surface.
The switch strip has its own tilt relative to the lower panel.
The starter plate uses nine lines. Its two exclamation marks are separate
strokes. Omit the supplier name. For the countdown and the two lines
below it, allow a wider tile than the setting width. Overshooting even
one tile edge triggers the ordinary face for that entire line. The detail
generator rejects coordinates outside the normalized square.
The two tail roots require separate AOZ3 and CLT1 tables, including
their common geometry, since either cluster can shadow the surround.
The donor for imported paint follows the installed panel. Regenerate
both pairs after an installation change and rebuild before inspecting.
The old analog pair took 1,540,096 bytes combined. Scaling each compressed
file by the change in vertex count gives roughly 1.6 MiB for another
analog pair. Actual size depends on the bake and compression.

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
place LEMAC at FS 25.90, Y = 0.44942 m. This fixes the model origin at
structural X = 122.4724 in. The surveyed planform has the nose of its mean
chord 1.23 in behind the straight inner leading edge, so that edge stands
at FS 24.67, Y = 0.480662 m. The renderer samples it over 0.6–2.5 m
absolute span in 0.1 m bins. Photographs give the shape of the wing and
the handbook its place: `wing_data.py` moves the surveyed wing forward as
one body by 1.08 mm. The root fairing keeps its joints with the cabin. Only
`wing_structure` enters this fit. Fittings use `wing_hardware`.

| Element | Source and position |
|---|---|
| Propeller disc | FS −38.4, Y = 2.08264 m, FDM thrust Z = 0.055 m. The visible disc centre is at Z = 0.04586 m. [McCauley design](mccauley_1a170e_jha7660.json) gives 76 × 60 in. The two visible blades and spinning disc share a 0.9652 m radius. The twist follows a constant pitch helix with estimated section thickness and chord. |
| Axles | Fig. 6-9 stations −6.8 and 58.2 give Y = 1.280 and −0.371 m in both poses. Free hubs are at Z = −1.036 and −0.8857 m. [BOGEY](../fdm/c172s.xml) heights are the free tread bottoms measured from the thrust line at Z = +0.055 m. |
| Pilot eye | Model (−0.260000, 0.106175, 0.513205) m corresponds to structural (118.292, −10.236, 18.040) in. The XML EYEPOINT follows the S datum. The camera mounting contract remains shared across the family. |

### Suspension datum and reference load

Author both S variants with the wheels hanging free. Use metres in the model
(+X right, +Y forward, +Z up) and inches aft, right and up in JSBSim.
The firewall lies at FDM station 78.8787 in. The X entries in the XML retain
the existing 0.01 in rounding. [Station definitions](../tools/stations.py)
give the following body coordinates, in mm. Track is between tyre centres.

| State | Nose hub Z | Main hub Z | Nose bottom Z | Main bottom Z | Track |
|---|---:|---:|---:|---:|---:|
| Free | −1036 | −885.7 | −1213.5 | −1108 | 2516.184 |
| Parked | −983 | −852.7 | −1138.5 | −1053 | 2552.7 |

Use the default simulation load of 2430.75 lb at FS 42.7023, WL +3.102 in.
The owner's actual weight at the photo session is unknown. The 0442, 0441
and 0457 network gives 67 mm of chrome in the parked pose. Use 22 mm of
tyre deflection per wheel, rounded from the wheel survey (21.8 and 23.9 mm).
The difference in loaded tread heights over 1651 mm gives 2.9645° nose up.
The CG is then 1.20556 m above level ground. Take moments about the mains
using the ground projection of the CG and contacts at that pitch.

| Per wheel | Reaction (lbf) | Total stroke (mm) | Suspension (mm) | Effective spring (lb/ft) |
|---|---:|---:|---:|---:|
| Nose | 487.76 | 75 | 53 | 1979.60 |
| Main | 971.49 | 55 | 33 | 5376.64 |

The effective BOGEY rate is the reaction times cos(pitch) divided by the
total body-axis stroke in feet. At these reactions 3000 and 5400 lb/ft
would give 49.5 and 54.8 mm. These are linear approximations local to the
reference load. [Renderer motion](../../../adapters/sim-maplibre/src/usd_aircraft/gear.rs)
allocates 22/75 and 22/55 to the tyres, capped at 44 mm, and gives the
remaining travel to the oleo or spring. A wheel-local plane flattens the
rolling tread in the colour and shadow passes. The fixed XML contacts
retain the free track while the visual wheels splay outward under load.

MM 32-10-00 describes tubular spring steel. IPC 32-10-00 Fig. 1 items 10A
and 11A show the tapered legs 0541198-7 and -8 (S8050). The drawing gives
a rough taper only. For sensitivity assume 205 GPa, a linear 48–52 to 34 mm
outside diameter, 5–7 mm wall and 132 mm rigid axle stub. Integrating
F × arm² / (E I) along the 742 mm effective leg gives 24–35 mm at the
reference reaction. These dimensions are estimates. In GLLCH the exposed
lower tyre arcs suggest 2511 mm track, about 38 mm drop by the chord law.
Opposing 2 px shifts change track by 40 mm. Independent arc heights imply
only 8–12 mm drop and a common lateral offset of 90 mm. Wheel pants hide
the hubs. The visible leg midline tilts 28.84° from image vertical,
compared with 34.03° loaded and 32.12° hanging. Give the 5400 lb/ft spring and the parked survey more weight
than that one airborne image.

Fit the parking geometry first and invert the spring rotation in
[undercarriage.py](../tools/undercarriage.py) after placing the hose,
cuff and fasteners. Use a constant-length chord about the effective sill
at |X| 486, Z −510 mm. Its horizontal run and drop to the inner axle boss
are 640.092 and 375.7 mm free, 658.35 and 342.7 mm parked. This moves
each main out 18.258 mm at rest on the ramp. The brake carrier translates
with the axle while the rotor turns with the wheel.


## Exterior shell

[The skin generator](../tools/skin.py) uses the control pivots in
`c172.usdc`. The [forward](../tools/skin_windows.py) and
[rear](../tools/skin_rear.py) glazing passes build six panes from
the section data. They write complete meshes for the fixed
`Airframe/CabinGlass`, its `WindowSurrounds` and their two door-mounted
counterparts. The pane boundaries also cut the surrounding sheet.
The skin layer has no opinions under `/C172/Cabin`. A cabin rebuild
can replace the door cards without changing the exterior topology.
See [door assembly](canopy.md#door-assembly) for the aperture export.

The [cabin](../tools/cabin.py) reads the ordered opening curves
in [station_openings.json](station_openings.json) at build time.
Revision 9 stores station metres and separates the opening, leaf and
flange of each door. Use the flange for the baggage return.
The bead follows the notch. The bend runs across clear glass.
Follow the left and right opening loops independently, including
their winding. Check the straight fold in `windscreen_trim.header`
against the retainer and the underside of the printed bond whenever
the glass or border changes.

To update the upper trim, run `python vehicles/c172s/tools/cabin_grid.py <handoff-directory>`
from the repository root. It installs the ordered `openings.json` and extracts
the front crown from `grid.json` into [cabin_crown.json](cabin_crown.json).
The header lip, visor rails and front liner share the retainer datum.
The root seal uses the inner notch. Check for 3 mm clearance to the
replacement glass, including the rear rubber at the sill.

Submillimetre hardware can share illumination while still casting shadows.
Only the individual wool fibres in `ApronNap` and `BackNap` omit occlusion.

Run [check_upper_cabin.py](../tools/check_upper_cabin.py) on the
two composed tails with NumPy and USD. The test measures the entire
liner perimeter except the four named draw corners. It traces through
the fixed and moving trim to the first hit including the glass.
An exterior first hit fails the check. Inspect the reported part and
position before changing the trim. The test samples both door reveals
at eight angles from 0 to 75 degrees. It checks moving vertices against
fixed trim, so inspect the arcs between samples when changing the hinges.
For the 0399 view open the port door 75 degrees. Keep the visor pivots
in their parked state for delivery. Check the grille wire and the
armrest textile independently, as they have distinct finishes.

The cockpit draw pass treats the historical names `NoseCowlingStripe`
and `Doors/*/CabinStripe` as opaque structural sheets. Both sides
occlude in the cockpit on either aircraft. The livery overlays retain
back-face culling. The external view uses the authored sidedness.

The seventh cabin survey uses the revised windscreen interface. The
sill at Y 502 ends at X −540, Z 215 and X 539, Z 141 mm. The header
passes through X 0, Y 336, Z 651 and ends at X ±532, Y 312, Z 609 mm.
The wing roots conceal part of the moulded returns. The cabin layer
owns the vent and socket. Compare the opening again after updating
the exterior layer. In the fourth exterior survey the side pane
ranges from absolute X 539 to 544.6 mm. Its sill slopes from Y 286, Z 187 mm at the
front to Y −412, Z 148 mm at the rear. Reconcile the door rails, window
catch, adjoining lining, post and glare shield return with these stations
in the combined cabin. Neither panel has been repositioned in the skin.

### Rear window and wing root

Model 172 IPC 56-20-00 figure 01 lists a single rear window, 0512030-32.
The two quarter lights use the same closed curve with opposite windings.
The rear sheet crosses the centre plane from one raked post to the other.
Its sill turns onto the bulkhead ahead of the fixed tailcone. The roof
picks up the section at the closing rib and the neutral flap hem. After a
wing change, rebuild the skin and both liveries and repeat the aperture
check in [the door assembly notes](canopy.md#door-assembly).

Use opposite hands and different view angles when checking the pillar.
Compare the near seal against the visible edge after accounting for the
opaque roof and post. A projection of every transparent triangle can
include the far rim through the near quarter light. In the owner series,
0449 and 0451 show the cover. Use 0467 for the exposed sealer and the
two curves of rivets. The upper screw positions, flange widths and
hidden section tangents are reconstruction estimates.

### Shape references

The owner's wet walkaround is external. Keep images, survey data and overlays
outside the package. The table identifies the regions in the original
2600 × 1950 or 1950 × 2600 frame, with pixels measured from the upper left.
The coarse selections here locate an area for review. The survey records
individual fasteners, corners, stripe ends and tracked image features.

The outside survey uses a joint adjustment of the camera positions,
orientations and object points in millimetres. Each phone lens shares
a focal length and first radial coefficient across views. Crop magnification
scales the focal length. Known stations and provisional mounting dimensions
constrain scale. A negative prefix on a point reflects X for the port side.
Moving landmarks are rotated about their local pivots per exposure.
For a projected point divide the camera right and down coordinates by
forward depth, multiply both by `f (1 + k1 r²)`, then add the fitted principal point. Scale its offset from the image centre by the crop magnification.

In the external survey directory, `cameras_outside.json` carries the poses,
`features_outside.json` separates reconstructed points from installed mesh
landmarks and `progress_outside.md` records coverage and residuals. Some
cameras have only a few marks on a nearly planar part. Do not use their
small fitting errors to accept depth. Compare held observations, project
the installed geometry and sample the silhouette at 20 px intervals.
Use the photo service's blend and edge images to find mismatches. A lit
comparison also requires a fresh light trace. This pass remains a candidate.

In the second parked survey, 1,321 repeated observations and six soft tyre
centre estimates constrain 556 tracks. The 24 mm and 14 mm lenses give
1853.96 px and 1061.99 px with radial coefficients 0.011284 and 0.010834.
The wing roots seen in 0451 link the two sides. The dorsal fittings
in 0467 link the baggage jamb to 0447 and 0468. Use one parked axle
height across all views before comparing the fork or the steering link.
The 34 connected views include weak baselines. The three pitot views
form a separate group without an absolute reference. Six views have
no repeated observations. Withhold 168 observations, leaving at least
two per track. Only 0444 and 0446 meet the numerical camera limits.
In the direct rendering trial these gave one match at 46.5 px and
no clear matches respectively. Neither result establishes absolute pose.

The second survey used local registrations with the earlier lens
estimates of 1845.432 px and 1061.494 px, radial coefficients 0.002279
and 0.010670. The 43 parked comparisons against the merged aircraft
went from 817 clear windows to 907. Median, 95th percentile and maximum
went from 7.6, 48.5 and 83.7 px to 5.8, 43.9 and 68.7 px. Only the
registered 0446 meets all three window limits. The windows overlap
and favour textured details. The matched set changes across runs.
There were no clear matches for 0430, 0444, 0445 or 0450.
The median increased in 0448, 0455 and 0473. Two windows on repeated
flap beads account for the entire 0455 score. The 0448 and 0473 views
include the original lettering drawn for the fin. Their medians remain
8.6 and 6.5 px. The share of all windows within 6 px went from 39.9%
to 52.5%. These local registrations include camera refinements from
the wing, door and paint fits. They cannot validate the absolute pose.

The third exterior survey keeps the supplied camera registrations.
Use the independent photo matches and the 6,368 triangulated points
to check surface depth before fitting image outlines. The distance
to the nearest sampled triangle fell from 7.7 to 3.5 mm at the median.
The associations change when the surface moves. On the main wing the
median fell from 9.7 to 3.0 mm, on the body from 11.3 to 4.1 mm and on
the cone from 14.3 to 3.9 mm. The rudder and left aileron still measure
6.8 and 7.5 mm. Treat the cloud and the rendered windows as separate
measurements. Both remain provisional. The light tables and earlier
checks describe a different mesh.

Use [the published cabin width](https://cessna.txtav.com/en/piston/cessna-skyhawk)
of 40 inches (1,016 mm) as a plausibility check. At Y 0.50 m and Z
−0.20 m the narrower outer half measures 554.47 mm. This leaves about
46 mm a side for the structure and lining if the maximum finished
width occurs here. The published interior dimension does not locate
that station or determine the wall thickness. Port and starboard
tracks at the cheek both required an outward correction. Farther aft
the two sets of registration observations support a shift to port.
Apply the section map after separating the leaves. Transform normals
by the inverse transpose and project the livery onto the new surfaces.

The third survey uses a parked propeller at 32.66° and a pitch input
of −0.88 for the tail. In 0449 the 95th percentile dropped from
53.6 to 13.3 px. In 0474 it fell from 50.0 to 25.9 px. In 0475
the median rose from 4.2 to 5.8 px. The single full-frame match at
the 0450 joint missed by 24.2 px. Check all three edges and the
bearing again before accepting the inboard cutout.

### Fourth exterior survey

Use the same parked state for the before and after views. Undo the
crop and roll, then invert the lens distortion before intersecting
the ray with the posed sheet. In a hole the nearest visible surface
may belong to the far side of the aircraft. For a fixing, intersect
the intended host at the height of the head. At a change of pitch,
start a separate run with its own two end centres and count.

The four cowl screws common to 0436 and 0462 repeat within 2.6 mm.
The two handle feet differ by 3.3 and 4.5 mm. The port cover fastener
in 0432–34 repeats within 3 mm. Four upper spar screws in 0443–44
give 22–30 mm along the chord, despite a spanwise difference of
2 mm or less. The rays meet at less than half a degree. Preserve
the disagreement when measuring the top lap. A small image residual
in one of these views cannot establish the depth.

The two lift struts start at |X| 522, Y 509, Z −500 mm. Measure the
pad centres 691 mm along the port strut and 738 mm along the starboard
strut. The boarding step on the port spring travels with the wheel.
The starboard spring has no tread. The effective pivot for motion lies
at |X| 486, Y −418 and Z −510 mm in the installed frame. Keep the outboard
cuff in the measured axle frame.

The rudder is plain sheet. Use the neutral lens for the unlit beacon.
On the elevator the inboard fold and lower sleeve follow the moving
root. The bearing web and rolled saddle stay fixed. The revised 0450
camera uses the joint itself and remains provisional. There is no
independent validation of the sleeve depth. Check the slot and
clevises again during articulation.

The skin layer supplies the S-model wheel centres, propeller mounts,
disc positions and bounds, intake suppression and empennage parent.
Retain the generic disc topology. Compose the exterior without cabin
opinions and give the ordered opening loops to the cabin generator.
Regenerate both paint layers after changing the host mesh.

The fourth pass remains a candidate. The new fasteners improve 0431
and 0462, but the stripe behind the port door disagrees between views.
The end residuals along the elevator hinge in 0451 and 0475 have
opposite signs. Keep the mechanical axis straight. Review the complete
per-photo ledger before accepting the fit.

### Windscreen and exterior alignment

The port entry door in 0435 and the baggage door in 0467 stood ajar
by 0.949° and about 3.70° respectively. Rotate the leaves about their pins
before fitting camera poses and shared surface points together. Check
the fit on windows left out of the solve, then compare fresh renders
per photograph, including the number of clear matches.

The single windscreen runs from the measured deck arc to a centre
header at Y 236, Z 693.9 mm. Side profiles constrain its depth between
the posts. Inspect the wing returns from above and below, then check
the same corners again with the interior fitted. On the 16 × 65 sheet
the last three rows follow the original crown. The seal and outer strip
share the new rim. See the [roof junction](canopy.md#windscreen-and-wing-junction).

Use both long edges of the lift strut to constrain the axis. The aft
view in 0445 and the near cuts in 0432 and 0433 give the strongest
port constraints. The starboard views disagree on the outer station.
With the feet fixed, the joint fit puts the wing attachment at |X| 2494,
Y 98 mm. The tie-down passes through the lower forward part of the
fairing at |X| 2360, Y 161, Z 483 mm. The ring in 0451 and strap in
0445 constrain its station. Individual strut offsets still exceed
15 mm. The D-shaped fresh air inlet at |X| 746 mm comes from the type
views. The two-screw port cover follows 0436. The port stall
warning slot at |X| 2.40 m is inferred from N112PZ and VH-VTD. The bare
stretch in 0433 rules out the earlier 1.90 m placement. Recompute both
light tables after moving the cuff, strut and wing fittings.

Use the measured tip overlap to separate the elevator balance from
the last pressing. Compare the hinge pockets in 0474, 0476 and 0477
as well as the trailing edge in 0449, 0451 and 0475 before changing the
parked command. Keep the nose-bowl joint on the lip and the blade heel,
spinner tongue and bulkhead together in the propeller frame.

### Fifth exterior survey

The parked photographs show different door positions. Solve the fixed
sheet, hinge bases and posts first. Measure the paint step perpendicular
to the local stripe, rotating the moving points about the pin. Check the
solution against the latch. In the outside picture service, put 0435
in its own request with `"doors": {"Left": 0.949}`. For 0467 use the
[revised pivot and bolt travel](canopy.md) before posing the leaf.
Keep the doors shut in 0446, 0458 and 0466. Hide the left leaf for
0399 and 0400, and the oil leaf for 0460. Keep the fixed hinge halves
visible. Use 0446 and 0466 to locate the stripe aft of the door.

The windscreen, posts, quarter lights, steps, cowl rows and fin joint
are shared by both aircraft. Use the [opening handoff](canopy.md#windscreen-and-wing-junction)
at the roof and sill. Compare the exterior by itself and then with
the cabin. The shroud still obscures most of the fitted lower edge.
The header points and the sill points used in the fit cannot also
serve as independent outline checks.

The candidate improved from 673 of 1,055 clear windows within 6 px
to 676 of 1,042 across 44 photographs. Median displacement remained
4.4 px. The external survey report records the six extra cabin views
separately, including the upper front corners. Keep the underlying
matches, even when the best edge is a reflection or another rib.
The port door camera still disagrees at the spring root. A single
row of stabiliser heads in 0450 cannot establish the camera. In
0451 and 0475 the opposing errors at the ends of the hinge remain
too large to explain by changing the elevator angle.

### Earlier measurements

Selected earlier absolute offsets at the 95th percentile in original pixels follow.
The upper wing samples constrain the fit. The two registration distances
run from photo to paint and in the reverse direction, including counters.

| Feature | Views in order | 95th percentile in pixels |
|---|---|---|
| Lower cowl | 0436, 0457 | 6.0, 5.0 |
| Lower cabin and cone | 0446, 0449, 0453 | 6.39, 15.18, 4.84 |
| Baggage reveal | 0446 front, top, aft and 0466 aft | 2.64, 2.07, 6.79, 10.58 |
| Upper wing | 0443, 0444, 0445, 0454, 0455 | 12.40, 9.82, 5.33, 2.41, 11.48 |
| Registration | 0449, 0453, 0469 (P only) | 4.0 / 5.0, 5.0 / 5.1, 7.0 / 4.1 |

Tripling the viewing distance to a fixed screw changed the apparent
offset by about 1.5 mm. Six screw drives at two distances and three
elevations supplied 36 calibration views. In 32 views the median
projected distance to the drive edges was below one rendered pixel.
Two of the high views suffered heavy occlusion. Use `usd_eye` and
`usd_axes` for projection of model landmarks. The `eye` and `axes`
fields include the capture rig correction. For column vectors the
earlier running-engine service used `inverse(eye_map) × (rotation × usd_eye + translation)`
and `usd_axes × transpose(rotation)`. The matrices are in
`outer/frame176.json` in the survey directory. The parked exterior
requests use `inverse(eye_map) × usd_eye` and unchanged axes. Keep
the two cabin viewpoints in their supplied capture coordinates.

In 0449 the 22 paired observations of the
outer elevator pocket disagree with 0474. The photographs do not establish
a common elevator angle to the required precision. Translating the
pocket by the unconstrained fit (61 mm right, 22 mm forward, 70 mm
down) would take the bearing off its shaft. The shaft remains fixed.

| IMG | Evidence used |
|---|---|
| 0436, 0437, 0438, 0439, 0457 | Port access panel near (1790,725) in 0436. In 0437 the visible rolled inlet spans roughly (1480,385) to (1880,780), with fins behind the upper lip and a baffle across the bottom. White blade bands begin near (2420,1810). In 0457 the two cowl spear points are near (1785,670) and (1615,823). |
| 0441, 0459–0462 | In 0441 the exhaust end is near (770,910), with the chin screen near (1650,430). The rounded oil door in 0459 has a latch near (1590,890). Duct depths, fin stack, pipe bore and cooling exit geometry are estimates. |
| 0435, 0446, 0465 | Door hinges at about (1110,595) and (1100,1280) and boarding step near (705,1630) in 0435. The port baggage panel in 0446 extends roughly from (830,190) to (1740,1080), with latch hardware near (1450,880). |
| 0430–0434, 0440, 0442, 0456, 0468 | Wheel and brake installation, belly rows and drains, pitot, round covers, wing end light and antenna feet. The light bezel in 0456 is centred near (1240,940). The bare tyres have separate tread grooves. The fork, damper, brake pipes and axle cuffs follow their gear frames. |
| 0443, 0445, 0455, 0474–0478 | Flap and aileron pressings, trailing hems, hanger recesses and control gaps. The last portrait view shows a hinge strap across the opening. |
| 0448–0451, 0453, 0475 | Fin and rudder outline, horn clearances, lamps, aft lap joints and lettering. In 0453 the registration extends from about (620,705) to (2110,820) on a sloping baseline. In 0448 the word and initials occupy roughly (665,955) to (1140,1160). The lettering is an original set of strokes. |

The paint generator clips ribbons to individual triangles, including the
separate moving rudder. It collapses short paint edges and flips narrow
triangles within each decal. The depth change at a flipped diagonal
is limited to 0.1 mm. The tail number stays on the outer cone where the
dorsal fillet passes through it. The 0.47 mm lateral offset and extra 0.15 mm
on the number leave the rivet crowns exposed. The older photo fit in the
N642SP JSON records the previous alignment. Its direct YZ curves now set the
stripes, with separate starboard observations for the body bands.
The registration uses original block contours in 300 units per cap
height. Measure the exposed edges and counters after projecting to the
skin, since the port and starboard corners have different apparent radii.
The fin uses separate lettering for the word and initials, with the
reading direction set independently on each side. N172SP retains its
sapphire, silver and ruby design. Body white and
enamel differ slightly in colour and roughness. Darker metal and recesses
provide local contrast. The white and enamel batches use `sim:relief`
set to `handled` with a 0.164 m grain pitch. The long wavelength branch of
`relief.wgsl` varies the paint normal and roughness, fading the finer
variation at distance. No photographic dirt, weather layer, equipment
branding or parked-aircraft accessories are included.

### Measurements and limits

The [flight model](../fdm/c172s.xml) identifies 172SPHUS05. The local
172S Information Manual prints revision 4 on Fig. 1-1 sheet 2.
Fig. 1-1 notes 2, 3 and 6 give axle spacing, propeller clearance and
normal ground attitude. The side view marks the height as a maximum. The two local chords are section estimates.
The documented 58.80 in mean aerodynamic chord in Fig. 6-1 is a different
quantity. Ground dimensions below use the reference load unless marked.

| Feature | Target | Source or assumption | Absolute residual |
|---|---:|---|---:|
| Span over tips | 10.9982 m | 36 ft 1 in. XML wingspan 36.083 ft is rounded | <0.001 mm to inches, +0.102 mm to XML |
| Overall length including wick | 8.2804 m | 27 ft 2 in nominal, parked projection 8.22576 m, body Y extent 8.16563 m | 54.64 mm short on ramp |
| Ground to beacon | 2.7178 m | 8 ft 11 in maximum, parked 2.70908 m | 8.72 mm below limit |
| Main track | 2.5527 m | 8 ft 4½ in on the ground, interpreted at reference weight | <0.001 mm |
| Disc clearance | 285.75 mm | 11¼ in, parked model 259.49 mm | 26.26 mm short |
| Stabilizer span | 3.4544 m | 11 ft 4 in nominal | <0.001 mm |
| Constant section through flap | 1.6256 m | 64 in assumed to absolute X 2.58 m | <0.001 mm |
| Outer section before rolled tip | 1.1176 m | 44 in assumed at absolute X 5.30 m | <0.001 mm |
| Wheelbase | 1.6510 m | [Fig. 1-1 note 2 and Fig. 6-9](../geometry/landmarks.json), FS −6.8 and 58.2 | <0.001 mm |
| Propeller diameter | 1.9304 m | [76 in design](mccauley_1a170e_jha7660.json) | <0.001 mm |

The unloaded tyre diameters are 355.0 and 444.6 mm. The 119 and 158 mm
section widths are estimates. Wheelbase here measures station separation
in both poses. For propeller clearance use the full 76 in disc at FS −38.4,
including blade phases between the two parked blades. The handbook shows
normal ground attitude with wings level and approximately two inches of
nose strut exposed. Holding main load and tyre deflection fixed and reducing
chrome from 67 to 50.8 mm gives 2.404° pitch, 9.28 in clearance and a
2.7569 m beacon height (39.1 mm above maximum). That sensitivity case
does not establish the handbook loading. Clearance remains unresolved.

The tie-down contact uses the ring low point at Y −4295.4, Z −14.1 mm.
Pitching about the loaded main contact leaves 342 and 200 mm clearance at
10° and 12°. The ring reaches the plane at 14.83°. The belly contact
at Y +91, Z −615 mm follows the sheet and excludes antenna projections.
Run [check_gear.py](../tools/check_gear.py) through check_skin.py on both
composed stages. Static checks cannot verify dynamic settling.


For a second check, integrate the symmetric planform between the extreme
leading and trailing edges, continuing the inner chord across the cabin
and bridging the flap and aileron slots. The resulting 16.3610 m² is
2.108 ft² above the 174 ft² XML area. Integrating chord squared over span
and dividing by that area gives 1.5104 m, 0.663 in above the recorded
58.80 in MAC. These differences remain in the visual model. The flight
model and the LEMAC station are unchanged.

Under `/C172/Airframe`, the fixed shell uses `CabinWhite`, `CabinTrim` and
`GearStruts`. Each of `Doors/Left`, `Doors/Right` and `Doors/Baggage` has
its own `CabinStripe` and projected paint. The oil hatch is
`Doors/Oil/OilDoor`. See [door assembly](canopy.md#door-assembly).
The remaining panels include
`TailCone`, `Fin`, `Stabilizer`, `HighWingTrim`, `NoseCowlingWhite`,
`NoseCowlingStripe`, `NoseBowl/*`, `CowlHardware/*`, `LiftStrut{Left,Right}`
and `MainGearLeg{Left,Right}`. Hardware groups include `Doors`, `WingServices`,
`WingServices/RootCover`, `WingHardware`, `WingLights`, `TailServices` and `AntennaHardware`.
The spinner and blade bands ride `/C172/Powerplant/PropellerHub`.
Under `/C172/ControlSurfaces`, each `Flap{Left,Right}`, `Aileron{Left,Right}`,
`Rudder`, `Elevator` and `Elevator/TrimTab` retains its `Surface` and
control frame. Pressed ribs are integral. Their end buttons travel under
`Pressings`. The trim tab uses its own swept axis in the elevator frame.

In 0455 the upper sheet continues farther aft than the lower lip.
The inboard extensions over the aileron nose are 21 and 9 mm.
At midspan the lower lip retains the original station. A section
calculation over −20° to +15° gives a minimum of 1.8 mm fore-aft
clearance from the circular nose. The articulated mesh sweep and
interference checks still need to run on the assembled aircraft.

| Mesh scope | Vertices | Triangles |
|---|---:|---:|
| Shared exterior, including glass, doors and hardware | 425,275 | 629,524 |
| Included rivet batches | 163,525 | 261,640 |
| N642SP paint | 18,282 | 28,904 |
| N172SP paint | 6,908 | 10,153 |
| Complete composed N642SP USD | 887,181 | 1,236,848 |
| Complete composed N172SP USD | 929,244 | 1,260,695 |

Count each active mesh once on the composed aircraft. The shared exterior
row counts generated meshes. The composed totals also include the 96
points of the inherited disc reshaped by the exterior layer. The rotor,
wear track and dusty tyre move together on each main wheel. The axle
collar and brake casting move with the carrier. The spring parts share
a signed Y hinge marker and the boss origin. Use the same yaw-free
rotation for the leg, hose, cuff, screws and pressure marking. The
wheel mounts encode the free tyre radius along +X in metres. The
three screw centres in 0430 are near (1633,864), (1688,990) and (1730,1081).
The wing has chordwise laps and two button rows above the rear spar.
The 6,439 rivets have an embedded rim and a shallow depression at the
centre. Typical diameter is 4.64 mm. On the cheeks the visible rims
measure 6.3 mm above the splice and up to 7.9 mm through the stripes. Each uses 25 vertices and 40 triangles. They
merge by part in `Airframe/Rivets`, `CuffRivets{Left,Right}` and the
matching `Pressings` on moving surfaces.
Larger screw heads have a recessed drive. Some runs follow measured end
points, others use interpolated spacing. On the upper door leaf eleven
fasteners share observations across 0435, 0457 and 0458. The lower inlet
uses both 0437 and 0441 to locate the screen behind the top of the frame.
The lower profile in `skin_body.py` adjusts the two sides together before
seating the struts, steps and fasteners. The 26 pressed beads across each
flap taper into a straight hem at 75.135 mm pitch. A 1.4 mm folded lip
covers the fixed side of the flap slot. The port pitot base and two
inspection covers follow the lower arc fitted in 0432–0434. The screw
patterns use individual offsets. The obscured pair on the collar is
mirrored. The teardrop `DorsalReceiver` uses four countersunk drives
and an estimated 43.1 mm forward hole pitch from 0447 and 0468.
`AntennaHardware/PaintWarning` carries DO NOT PAINT in 3.2 mm capitals.
The largest residual on the 15 fitted warning marks was 3.59 px.

The baggage pressing and both jambs follow one curved port section.
The 2.2 mm reveal lies between the moving edge and the outer cut.
The 15.25 inch width and 22 and 21 inch end heights describe the clear
throat. The leaf overlaps it by at least 8 mm. The lock, stowed release,
inner sheet and centre knuckles move together. The pins, outer knuckles,
strike, jamb rows and seal stay fixed. Use [baggage_features.csv](baggage_features.csv)
for the individual seats on the finished sheet. Do not add a second set.
In 0466 the release projects. In 0467 the door stands ajar. The receiver
close-up in 0468 constrains the four screw centres separately.
The rear glass and belly contours still disagree with the jamb solution
in 0467, particularly across the far return.

Each elevator has three recessed bearings with cheeks and pins.
The aft walls of the three sockets are 17, 19 and 24 mm aft of
the pin axis, starting at the inboard end.
The model uses 18 bead centrelines and one partial stamping per side.
The partial stamping ends at the inboard diagonal cut in 0450 and 0451. The starboard row carries across the tab,
with paired buttons on the flat lands. The mirrored port row is assumed.
The piano hinge joins the tab corners at X 339 and 1227 mm. Its axis
follows the new line with the original trim channel. The main elevator
pivot and all other flight control frames stay fixed. A shared pitch in the inboard
hinge doubler cannot establish the positions of the other elevator
brackets. Check each pocket from the corresponding side and at the
observed elevator angle. The rolled inlet apertures use boundary measurements from
0437–0440. The near metal baffle is plain above the lower attachment.
The small alignment marks on the blades are original diamonds.
The standing angle in the parked comparisons is 32.66 degrees.
The spinner uses installed radii 141.5, 99.9 and 50.4 mm at 14, 140 and
280 mm along the shaft from the hub. The axis runs from Y 2032.64,
Z 47 mm through the blunt end at Y 2415.29, Z 38.25 mm. Its −1.31°
visual tilt fits the 0436 and 0437 tip picks and 0457 flanks together.
Keep both mounts coaxial when applying the spin angle. This survey
does not determine the engine installation angles or change the FDM.
The 0440 view constrains the rear turn beside the blade socket.
At radii 160, 260, 390, 560 and 830 mm the interpolated blade chords
are 94.5, 131.1, 135.3, 122.9 and 104.1 mm. The fitted section angles
are −30, −27, −23, −20 and −13 degrees. The white bands begin at 847
and 865 mm with a black interval from 858 to 865 mm. Neither pitch
nor chord here changes the propeller dynamics.

The two fin bands use gradient samples from 0448, 0452 and 0473.
The SP initials use separate block strokes. Their height and the slant of
the upper line are independent of the registration stencil.

The narrow slot in 0478 and drain in 0431 are isolated views.
The spanwise location of the slot and even the assignment of the
drain to the inboard wing are provisional. The local 25.4 mm pitch
is an assumption. In 0478 the pair of 53 mm guide lips projects past
the return. The port guide is mirrored. Keep the slotted guide and the drain group separate
when fitting their mounting stations. The oil hatch uses a flat inboard hinge edge and
an asymmetric outer arc, with a recessed slotted latch. The eight
flush rim marks use 0459 and the fitted cowl depth. The tail lamp lens
defines the rigid aft limit and the parked ground projection. In level
body axes the flexible rudder wick projects about 22 mm aft of the glass
(0448 and 0452). It sits about 433 mm lower, so the 2.96° parked pitch
brings its tip just forward of the lamp in the ground plane.

Count the complete aircraft again after loading. The USD counts omit
runtime instrument geometry. The limits are 1,500,000 triangles and
290,000 ambient occlusion samples per tail. Cabin lighting has a separate
limit of 250,000 leaders and 288,000 receiving vertices per tail.
Check the authored meshes with `check_detail.py` and the expanded
instrument geometry in `both_skyhawks_compose_the_generated_exterior`. The airframe root
opts into `sim:shareLightProbes`. Within one mesh part the loader groups
positions rounded to 1/96 m and normal components rounded to thirds.
The first vertex in each group supplies the sample. Apply the same map
during baking and playback. Small screw and rivet batches, the intake mesh,
tyre sidewall bands, shadow lines and lettering carry `sim:omitOcclusion`,
so they can cast shadows without receiving a separate sample. Changes to
geometry, vertex order or these attributes require new tables for both
tails. The final probe counts come from the loader after the light trace.
When budgeting a revision, include both tail-specific layers and the
complete external window surrounds. A count on a partial composition
cannot establish compliance with the loader limit.
An earlier merged USD survey rounded positions and normals per mesh and gave
279,675 for N642SP and 283,917 for N172SP before runtime additions.
The joined free-gear stages give 284,600 and 281,782
respectively against a 285,000 target. These are estimates from rounded mesh coordinates.

N642SP has a sloping registration on each side. For baseline slope
`b`, undo the aft shear with `(z − b y) / (1 + b × 0.547)` in metres.
The port and starboard slopes are 0.009 and 0.007, respectively.
The uncorrected vertical extents are 316.49 and 308.79 mm. Both rows
have a 304.8 mm cap height. The starboard stencil spacing comes from
0453. N172SP has a level baseline and a registration centre at
(Y, Z) = (−3.239, −0.199) m. The smallest absolute X of the lettering
is 173.86 mm on N642SP and 169.66 mm on N172SP. Keep the same bounds
on both sides.

On the white sheet the 164 mm relief pitch controls a shallow normal
variation. Keep the painted seam and exhaust discolouration local.
Compare gloss and colour only after refreshing the lighting on both
aircraft. Rain beads in the reference photos are transient.

[check_skin.py](../tools/check_skin.py) tests the installed stages. It
welds coincident material edges in memory and checks winding and corner normals.
The longest edge divided by the shortest altitude is limited to 225 on
ordinary sheet, 400 on the named communication and VOR rods, and 512
on the tapered fuselage and fin swooshes. Glass skips this ratio.
The tool samples door and inspection slots, checks trim coverage and attachment
points, and tests moving triangles against adjacent fixed panels at nine
angles plus neutral. It also checks the rudder sweep against the space
between the elevator halves, the flap to aileron gap and the blade to
bowl clearance throughout a revolution. Ranges follow the XML
travel limits with a separate −22° to +19° tab sweep in the elevator
frame. The [tab linkage](../tools/check_tab_channel.py) also tests
combinations of elevator and tab travel. These discrete
checks do not certify all possible combinations or mechanical loads.
The cabin and baggage doors are delivered closed. Use the separate
[door sweep check](canopy.md#door-assembly) for their painted leaves.
Inspection lids remain static.
Inspect reflections, edge thickness, remaining light leaks and control
extremes in both clay and painted views before visual acceptance.

### Forward drive and evidence limits

The propeller hub defines the visual shaft. The 1.18° right and 1.31°
down angles, the offset and the parked blade clock are display fits to the
walkaround. They do not alter thrust in the flight model. The blade roots,
shutter disc and the 149-tooth rim share the installation. The cooling
sheets and generator stay in the engine frame. The inspection rig drives
the accessory train. The exterior shows the visible fan at rest.

The [bowl seats](bowl_seats.csv) use separate charts for the lip, the
cowl shoulders and the staggered cylinders. On the 1440 × 1080 view of
0437, check the two port shield screws near (895, 377) and (914, 411),
then verify the depth in 0438 and 0439. The shield pitch and screw backs
are estimates. The red feature in the two defocused views does not
identify a specific starter. The motor and rear boot follow the early
installation pending confirmation. The
[drive clearance test](../tools/check_engine_bay.py) reads the composed
triangles in millimetres against the support land, separately from the
mesh builder. Its clearances apply only to these display surfaces.

Use the [trim observations](survey/trim_points.json) and
[cameras](survey/trim.json) for the indexed wheel, independently of
which switch state is shown. Keep all original images and composites
outside the package.

## Rebuild and inspect a change

Work from the Simulate root. The Python scripts pin their interpreter,
OpenUSD and NumPy via [uv](https://docs.astral.sh/uv/). They use local
design files and meshes. For the exterior alone, `skin.py` needs only
`c172.usdc` beside its output. To rebuild the cabin too, `build_detail.py`
writes the shared detail and both panel files. Compose both layers
before projecting paint and reviewing the two aircraft.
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

To inspect every changed mesh of both tails, compose the original
layers separately. The comparison reports points, topology, normals,
bound material and shader values, transforms and remaining attributes.
Replace `HEAD` with the reference revision after committing a change.

```sh
mkdir "$d/before"
for file in c172.usdc c172s_airframe.usda c172s_detail.usdc n172sp.usda \
            n172sp_livery.usda n172sp_panel.usdc n642sp.usda n642sp_livery.usda \
            n642sp_panel.usdc LICENSE-BSD-3-Clause
do
  git show "HEAD:vehicles/c172s/usd/$file" > "$d/before/$file"
done
uv run --script vehicles/c172s/tools/check_detail.py "$d/candidate" --compare "$d/before"
```

The checker verifies digests and composed geometry, including normals,
contacts, stations and sight lines. It checks N172SP dials and radios,
and N642SP screen bounds, UVs, emission, controls and winding. The
cabin checks cover closed solids, control channels, fabric relief,
both ends of the fuel selector, visor transmission and horizon clearance.
Compare `cockpit_rear` with 0400, look up at the console from both seats,
then look down along both sides of the pedestal. Inspect the yoke and
loom at the limits of pitch and roll. The ignored test needs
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
After a new build of the detail or the glass panel, `tools/avionics_controls.py`
places the three switches of the buses, the two dimmers, the keys, knobs and
lamps of the glass panel's avionics and their switches on the pilot's wheel,
with the joints of the wheel, anew in `cockpit/controls.json`. The `pixels`
of a unit in `design/glass_panel.json` make its screen one that the avionics
can light. They have the proportions of `lit_mm`, since a picture fills it.
Include intentional assembly edits separately. Changes to the shared
instrument definitions require rehashing the instrument package and
both dependent vehicles. A geometry change also requires a fresh bake
of the occlusion, cabin light and directional reflections. Verify the
`.ao`, `.light` and `.gloss` tables for each of the two tails before the
next build. Check triangle cost after the loader adds dial geometry.
[Matched camera views](../../skills/vehicle-photo-fit/SKILL.md) use the
same flight renderer. The [service layers](../../skills/vehicle-inspection/SKILL.md)
remain separate from that package.

```sh
uv run --offline --script vehicles/c172s/tools/avionics_controls.py
python3 vehicles/tools/syspack_rehash.py vehicles/c172s
python3 vehicles/tools/syspack_rehash.py --check
cargo test -p sim-maplibre --lib regenerate_172s_tables -- --ignored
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
