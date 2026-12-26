# 172S glazing and antennas

Both 172S liveries share the same modeled glazing and aerials. The historical
N642SP installation is the visual target. The [vehicle overview](visual.md)
describes the panel, livery split and limits of the historical reconstruction.
All model coordinates here are metres, X starboard, Y forward and Z up.

## Installation evidence

The [Cessna 172S Information Manual, revision 5](https://longislandaviators.com/wp-content/uploads/2017/10/Cessna-Information-Manual-C172S-Skyhawk-172SIM05.pdf#page=154),
figure 6-9, pages 6-18 and 6-19, gives the antenna arms under 23-02-S and
23-03-A. These are weight and balance arms. We use them as nominal
stations. The handbook gives no drilling coordinates. With the
[wing datum](../tools/stations.py), Y = 1.10728 − 0.0254 × FS in inches.

| Part | Cessna 172 Illustrated Parts Catalog, 1996 and on | Model interpretation |
|---|---|---|
| Windscreen | [56-10-00, fig. 01, PDF pp. 998–999](https://mxdocs.thrustinstitute.com/wp-content/uploads/2025/06/172RPC-compressed-1.pdf#page=998) | One tinted curved sheet, upper cover and retainer, side seals and an external lower retainer. The listed felt lengths of 46.5, 18.5 and 76.5 in describe seal stock. The modeled upper, side and lower glass edges measure about 50.5, 19.1 and 74.2 in including hidden returns. |
| VHF COMM | [23-10-00, fig. 01, items 1A–3A, PDF pp. 384–385](https://mxdocs.thrustinstitute.com/wp-content/uploads/2025/06/172RPC-compressed-1.pdf#page=384) | The CI-128A pair applies to 172S8001–9544, including [N642SP, 172S8050](https://registry.faa.gov/AircraftInquiry/Search/NNumberResult?nNumberTxt=642SP). Both feet are at FS 61.2, Y −0.44720. Each flange carries four screw heads over a gasket fitted to the local wing-root camber. |
| VOR | [34-50-00, fig. 01, sheet 2, items 75–77, PDF pp. 822–823](https://mxdocs.thrustinstitute.com/wp-content/uploads/2025/06/172RPC-compressed-1.pdf#page=822) | The early package lists one C598504-0201 antenna and two side boots. Its two elements emerge through the **fixed fin** below the beacon. The forward boot fixing is at FS 253.4, Y −5.32908. Each boot follows its own side of the slightly asymmetric fin. |

The [wiring manual designator index, p. 36](https://mxdocs.thrustinstitute.com/wp-content/uploads/2025/06/172RWD_unlocked-compressed.pdf#page=89)
places UC1007 below the cabin and UF1002 on the tail. This conflicts with
the illustrated parts catalog, the antenna arms and the N642SP photograph
showing both whips above the wing. The model follows the latter three.
The existing starboard `Com1Whip` and port `Com2Whip` names are stable asset
identifiers. Actual receiver-to-side wiring and later retrofits are unconfirmed.

## Photographic checks

Coordinates are approximate original-image pixels from the upper left, X
right, Y down. Allow several pixels on diffuse edges and thin rods. The
photographs are external references. No photo textures enter the package.

| Source | Observations |
|---|---|
| [Sam Andrews, N642SP at FDK, 2006](https://image.airport-data.com/aircraft/24252.jpg) | 1920 × 1440, starboard front quarter. The two COMM tips at (1066,517) and (1191,519) disappear behind the wing near (1081,528) and (1209,531). Screen post from (1190,563) to (1211,624), lower bend near (1252,606), cowl handle from (1271,596) to (1289,596). |
| [Todd Royer, N642SP at KOSH, 2012](https://image.airport-data.com/aircraft/820598.jpg) | 1920 × 1120, port. Post from (644,483) to (621,545). The lower edge sweeps to the cowl near (535,518). The wing obscures most of the roof. |
| [BSAA, N642SP](https://www.blueskyaa.com/wp-content/uploads/2021/02/IMG_1014-e1685987888459.jpg) | 750 × 496, starboard. The separate operator camera fit projects the lower screen corner at (437,250), near the visible (433,251). The beacon at (47,149) helps locate the fin cap. The NAV tips are unresolved. |
| [2001 N51387](https://www.aircraft.com/aircraft/201188989/n51387-2001-cessna-172s-skyhawk-sp) and [2001 N5082W](https://www.aircraft.com/aircraft/217057587/n5082w-2001-cessna-172s-skyhawk-sp) | 614 × 435 cabin. Lower outlets near (43,179) and (569,180), upper pair near (68,10) and (546,7). The light post returns meet the ledge beside the dark brow. A 614 × 409 exterior view shows the small raised handle near (316,179). |
| [SP-MIR](https://www.plane4you.eu/public/upload/offer/840/images/38855/cessna-172s-centurion-sp-mir-for-sale-by-plane4you-aircraft-sales-center-27.jpg) and [SP-KGB](https://www.plane4you.eu/public/upload/offer/730/images/32589/cessna-172s-sp-kgb-for-sale-by-plane4you-aircraft-sales-center-053.jpg) | 1918 × 1280 and 1920 × 1277, looking forward from above the tail. SP-MIR feet near (1124,469) and (1364,473), tips (1092,362) and (1347,359). SP-KGB feet near (797,373) and (1018,383), tips (774,292) and (1012,300). These views show the two swept whips and their flared bases. |
| [2018 N20MV](https://www.controller.com/listing/for-sale/248157501/2018-cessna-172s-skyhawk-sp-piston-single-aircraft) | 1440 × 1080. In one view a rod projects from the fin boot near (1147,164) toward (1340,146). In another it extends from (530,94) toward (359,108). This later airframe informs the aft-opening V and the boot shape only. |

### COMM silhouette

The FDK pinhole fit assumes square pixels, principal point (960,720) and
zero distortion. The camera in [check_canopy.py](../tools/check_canopy.py)
has a focal length of 1813.04 px. The 20 registration landmarks below
exclude the antenna tips. The fit used a soft L1 loss with scale 5 px.
Stabilizer and screen-centre residuals were weighted 0.75 and the door
lever 1.2. The unweighted RMS distance is about 10.3 px. Wheel fairings,
the estimated wing profile, exposure and lens distortion limit precision.

| Features in the FDK image | Original pixels in order |
|---|---|
| Starboard and port nav lights, landing lamp, spinner | (310,530), (1791,527), (1586,538), (1554,594) |
| Lift strut top and foot, near stabilizer leading and aft corners | (905,550), (1230,753), (655,746), (632,764) |
| Lever, door glass forward lower and upper, aft lower and upper | (1127,663), (1190,628), (1177,574), (1112,651), (1104,599) |
| Screen corner, pillar, bend, centre and roof edge | (1210,624), (1193,563), (1252,608), (1320,578), (1200,547) |
| Near main and nose wheel fairing centres | (1049,844), (1410,837) |

Matching the absolute tip pixels alone hides most of each rod behind the
model's leading edge. The earlier fitted span was ±0.515 m. A second fit weights
the absolute coordinates at 7.27 px per component and the locally visible
segments at 3 px per component. It gives approximately 0.46 m aft and
0.34 m up from each foot. The two coupled checks allow 15 px radial tip
error and 5 px error per visible component. The tip fit and visibility
test use the same photograph. They measure agreement with that view.

The parked views keep the COMM feet at FS 61.2 and X ±0.543 m.
Measure aft reach, rise and outboard offset to the nominal end of the
shaft from the flange centre. The rounded end adds 1 mm along the axis.

| View | Side | Reach, rise, offset in mm | Tip error (u, v) in px |
|---|---|---|---|
| 0445 | Port | 392.45, 437.5, 1.4 | −0.17, −2.52 |
| 0454 | Starboard | 457.1, 347.7, 4.55 | +0.02, +1.05 |

The starboard shoulder is 38% along the shaft. The port boot ends
just above its foot. Fit the slight bow above each ferrule against
the shaft centres. The two close views constrain rake well, but splay
depends on the more distant 0452 tip. Its radial error is 14.68 px.

Pass the installed exterior survey to `check_canopy.py` with
`--outside <path-to-cameras_outside.json>` to check both parked tips
and 0452 within 15 px and each of the 18 shaft samples within 5 px.
The default FDK test remains unresolved. In that projection the wing
hides the starboard rod near row 508, about 20 px above the observed
intersection. Within the 15 px tip disk and 5 px horizontal component
limit the largest possible vertical exposure is 5.84 px. The FDK test
requires more than 6 px. Retain the original limits for comparison.

In 0448 and 0452 the NAV tips project from approximately
(±0.4949, −5.7791, 1.2890) m with boot centres 21 mm aft of the
forward fixing at Z 1.324 m. The rods slope slightly down towards their
tips. These measurements supersede the earlier estimated horizontal rods.
The parts illustrations give no calibrated dimensions for the rods,
boots, vents or grab handles.

## Rebuild and check

The S-only [detail generator](../tools/build_detail.py) owns the replacement
meshes. Keep the eight former COMM and NAV primitives out of the stronger
`c172s_airframe.usda` layer. The generic `c172.usdc`, other aircraft and
livery layers retain their original geometry. [canopy.py](../tools/canopy.py)
uses the same glare-shield stations and profile as the panel. It joins the
post returns, brow and header to the glass, while [cabin.py](../tools/cabin.py)
traces the other openings. The front posts and panel share the bevelled
screw head and cross slot. The exterior retaining strips, interior reveals
and seals are separate from the single double-sided glazing surface.

After staging the candidate as in [the visual audit](visual.md#rebuild-and-inspect-a-change),
run both checks from the repository root.

```sh
uv run --script vehicles/c172s/tools/check_detail.py "$d/candidate"
uv run --script vehicles/c172s/tools/check_canopy.py "$d/candidate"
```

The second check probes the retaining strip along the normal at every
boundary vertex and edge midpoint. It casts rays 4 and 22 mm below the
lower edge from the pilot eye and its mirror. Another 333 vertical rays
run across the outer apron from X −0.36 to 0.36 m and Y 0.918 to 0.94 m.
Check the outer skin against the panel separately. A glare shield that
reaches the cowling can pass the interior test while piercing the white
strip at both shoulders. The final shield ends at Y 0.868 m within the
contoured inner return. The checker also verifies both handle
feet on each side, the centre and four quadrants of each antenna mount,
and the overlap of each rod with its boot or ferrule. These are geometric
regression limits. Also inspect the rendered forward, scan, left, right,
header, doors, windscreen, comm and vor views, including the assembled panel and the
intended flight camera. Repeat installed-package acceptance after baking
materials or changing the panel, glare shield or base skin.

## Windscreen and wing junction

Import the matched openings and cabin crown with
`tools/cabin_grid.py <handoff-directory>` before generating detail.
[station_openings.json](station_openings.json) stores the glass curves
in metres. Revision 14 has 65 sill points, 14 per post, 21 per notch
and 33 along the header. At Y 267 mm the header rises from Z 840 mm
on centre to Z 845 mm at the ends. Keep the bend inboard of the notch
clear. The outer retainer follows the bead.

The visor channel ends at Y 265 mm, Z 812 mm in this revision.
The upright fold and felt end below the inner face of the live glass.
Trace from 0403, 0404 and 0405 across the strip to the first clear
sightline. Check the returned flange below each wing nose from both
pilot positions. Run `tools/check_upper_cabin.py` with the installed
layers to test the seals, rail, headliner, door sweep and 3 mm
clearance at the wing junction. Repeat with the visors posed for the
reference images, then restore parked visors and rehash the package.

Preserve all perimeter vertices when simplifying the pressed liner.
Use the same triangles on both faces of the 2 mm sheet. Inspect the
rolls in a shaded upward view as well as the flash comparisons.
Check both shoulder webs through the slotted plate at each end of
seat travel. At the quarter light, follow the supplied rear window
curve around the front radius and tuck the apron behind the sidewall.
Inspect the gasket from both rear seats and the sill joint in 0400.
Count the light receivers on each assembled tail after restoring the
seat and door poses. The two instrument panels have different costs.

The lower corners at Y 394 mm turn up onto the posts. The deck
bridges the curved foot and the panel at FS 16.66. Trace the inner ledge, outer lip and panel shroud separately
in 0393 and 0403. A ray along the glass edge can meet all three.
When isolating the upper curve in 0404 and 0405, compare the joined
render with the same view hiding the cabin lining and window reveals.

## Door assembly

[The door generator](../tools/skin_doors.py) cuts both leaves in the
finished side sheets. POH 6-10 gives the clear dimensions at the webs.
The leaf overlaps the flange on all four sides. A 2.5 mm reveal separates
the closed leaf from the fixed cut. The exterior owns the hinges,
latches, glass and outer surrounds. The cabin generator owns any
door-mounted lining under `/C172/Airframe/Doors/{Left,Right}/Cabin`.
Keep the cabin reveals in register with the exported loops. Never
copy their meshes or cut the trim from the exterior generator.

The fixed shell retains the windscreen, rear glazing, posts, jambs,
weatherstrip and the recessed baggage bay. The quarter light has a
single grey moulding extending 13 mm inboard of the aperture and
1 mm outside it. The rear seal extends 10 mm inboard of its cut.
Omit the extra metal return used on the
front doors. Keep the inner reveal in the cabin layer. At the join of
the three sheet meshes, average the nearby normals over the curved
shoulder only. Leave the cut vertices, raised lap, glass and seal
independent. Check 0467 with the baggage door ajar and 0399 with the
left door hidden. A dark line behind the glass may belong to the
interior reveal. Identify it by its mesh path before changing the rim.

The communication and VOR rods have two intermediate rings along each
long taper. Interpolate radii along the centreline, including the small
bow in each stainless COMM shaft. The whip and VOR rod limit is 400 and the tapered
swoosh limit is 512. The ordinary sheet limit stays at 225.

Under `/C172/Airframe/Doors`, hide `Left` for 0399 and `Oil` for 0460.
Set `Left.xformOp:rotateZ` to −0.95° in 0435. The entry pins are at
X ±582, Y 379 mm. Use negative rotation for port and positive for
starboard. Keep the pivot and inverse translations in the layer.
The exterior was checked in steps out to 60° on each side. The lower
corner meets the strut beyond this range. The limit is an estimate.
In 0467 the new baggage pressing is
about 3.70° open, estimated from the cut, leaf, rows and glass.
Retract `Baggage/LatchTongue` by setting its translation in metres to
(−0.00135, 0.01193, 0), then set `Baggage.xformOp:rotateZ` to −3.70°.
The two named translations put the hinge at X −493, Y −1207 mm.
A viewer overriding the transform order must use the same pivot.
The moving release is shown stowed. The fixed well ends at the cabin lining.
The fixed oil flange and pin stay in `CowlHardware`. Resample the inner face of the lid on
the curved deck at a 3.2 mm offset. A flat fan between the boundary
points can break through at the cam. These are visibility groups without
an opening animation. Hiding the oil leaf exposes the simplified engine
compartment. Compare only the hinge, flange and opening in that view.

Pass `--inside /path/to/skin_inside.json` to `skin.py` for a handoff
outside the package. The numeric Y keys hold rows of Z and X values
in metres. The first sample at Y −1.80 carries an `openings` dictionary
of ordered XYZ arrays for the windscreen, adjoining glass, outer cuts,
leaves and flanges. The header, sill and posts are open runs. Use
the final XYZ values after the section correction.

For revision 8, close each cabin `opening`, `leaf` and `flange` loop
separately on the named side. The flange gives the clear throat 25 mm
inboard. Seat the outer window trim at `frame`, the pane at `door`
and the inboard reveal at `seal`. The frame and seal use the same
start corner. The glass uses opposite winding on the two sides.

For the rear handoff, close `rearLeft` and `rearRight`
individually. Join `backLeft[:-1] + backRight[:-1]` as one perimeter.
The port run goes from the centre of the upper retainer down the
post to the centre of the sill. The starboard run returns from the
sill to the upper retainer. Never bridge either half across the clear
field. The cabin owner must update the inner reveal and headliner when
adopting the new aperture. The exported metres convert to millimetres
only at the cabin survey boundary.

Close `openingBaggage`, `leafBaggage` and `flangeBaggage` separately.
All three start at the forward tangency of the upper forward radius.
The first ring is the stationary cut, the second is the closed leaf edge
and the third gives the clear opening 21 mm inboard. The well continues
19 mm farther inboard. Use the last ring to fit the cabin lining.

Run `uv run --offline --script vehicles/c172s/tools/check_rear.py`
with the composed aircraft path and either the inside grid or the
revision 8 handoff. Repeat on both tails. The check verifies
the authored edge order, symmetry, centre joint, hatch rim seating
and sampled outward movement past the fixed jambs. It cannot establish
photo agreement or cabin clearance.

For interior clearance intersect the assembled outer skin with rays
parallel to X on a 10 mm YZ grid from Y −1.80 to 1.00 m
and Z −0.66 to 0.60 m. Use the smaller half-width of the
two sides less 3 mm and report zero outside the section. Exclude
attached fittings and all cabin surfaces. At Y 0.96 m and Z −0.54 m
this gives 0.41747 m. A firewall corner at X 0.475 m projects below
the lower contour in 0436 and 0457. A shared static port in 0435 and
0436 constrains the wall farther up. Neither silhouette determines
the hidden cross-section by itself. Inspect the toe boards from both
sides after the interior is refitted. Compare the open port frame in
0399 with the rear-seat view in 0400 and the small rear window in 0451.

The loaded wheel and strut in 0441 and 0442 constrain the keel near
the gear. Use 0457 and 0435 for the curved shoulders. At Y −1.00,
0.00 and +1.00 m the centre of the pan reaches below Z −620 mm. This leaves room below the carpet at Z −591 to −583 mm.
The width diminishes at the toe boards. The near sill is outside 0399
and the opposite sill is partly occluded, so the carpet-to-sill step
is still unverified.
