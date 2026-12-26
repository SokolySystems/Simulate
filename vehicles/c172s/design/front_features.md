# 172S exterior sheet survey

These tables cover portions of the fuselage, doors, wing and tail. The port
windscreen flange and the transition to the baggage stripes still disagree
across photographs. Neither tail has passed photographic acceptance.

## Coordinates and provenance

[front_features.csv](front_features.csv) is common to both tails. Each ID starts
with P for port or S for starboard. Preserve row order for perimeter curves and
the indexed groups of generated heads. The two coordinates are in millimetres,
in the neutral station frame with positive X right, Y forward and Z up.

| Chart | a_mm | b_mm | Placement |
| --- | --- | --- | --- |
| yz | Y | Z | Cast to the exterior on the indicated side of the body or moving door |
| xy | X | Y | Cast downward onto the upper deck. Oil ring seats use the fixed deck only |
| dy_dz | ΔY | ΔZ | Offset from the corresponding upper or lower hinge pin on the moving leaf |

The chart is a local projection of the sheet. The third coordinate comes from
the current triangles. A step uses its middle datum for contact checks and the
two end datums for its rigid axis. The table includes the final jamb offsets
and hatch positions. Apply the coordinates once, with no station correction
at generation time. The step widths and tilts are rounded fits. The head
radii, standoffs, ring clearance and lettering strokes are construction assumptions.
The small STATIC placard is assumed common to both tails.

The source column lists the fitting photographs, identified by the four digits
of IMG_NNNN.jpg. The rms_px column gives the fitting residual in the 2600 px
image, by centre or by assembly for a rigid tread. The locked jamb entries
retain their original survey metadata. A single ray may fit exactly.
Use additional views and the reprojected composed stage to assess accuracy.

## Other common hardware

Keep the following tables in the same directory as the front survey. A blank
residual means there was no direct fit at that point. Rows marked `pitch`
continue a measured run or interpolate a station with a withheld observation.

| Source table | Host and coordinates in millimetres |
| --- | --- |
| [Baggage](baggage_features.csv) | Port Y,Z. The jamb stays fixed and the six lock and release marks move with the baggage leaf. |
| [Cone](cone_features.csv) | Fixed tail Y,Z. The two sides have independent pitches. A negative side selects port. |
| [Fin](fin_features.csv) | Y,Z on the fixed fin or in the neutral local frame of the rudder. Keep the four lap drives before the upper return in each group. |
| [Cheek and quarter](supplemental_features.csv) | Y,Z on the exterior side selected by the ID. |
| [Fixed fuselage laps](fuselage_laps.csv) | Replaces Y,Z for named fixed rows at the inspection covers. Preserve the order of the original cone IDs. |
| [Cowling](cowl_openings.json) | Upper deck X,Y and side Y,Z tooling for the oil door, oval cover and split line. |
| [Fittings](fixture_features.json) | Wing X,Y, sleeve distances along and across the strut, cuff offsets, exhaust, fixed inspection covers and plate. |
| [Wing](wing.json) | Registered survey rows use WS in inches and Y in metres. The probe uses pitot_xy in metres and the four drives use pa through pd. The earlier pitot_features.csv is historical. |

Resolve seats on the finished meshes. The rudder chart origin is its hinge
mount, so the cap and lap rotate together. The outlying upper port screw
retains its earlier seat because the ray misses the fixed sheet. Recheck it
against the cap silhouette before changing the seam.

## Rebuilding and checking

Install the survey after transport and fairing in [skin.py](../tools/skin.py).
Keep the hinge pins fixed and pose the leaves with their doors for image checks.
The Frames attribute `sim:frontSurvey` selects the corresponding seat probes.
Keep the earlier probes for stages without this attribute.

For a station-frame model, [c172_livery.py](../../tools/c172_livery.py) looks
beside the USD directory for `design/<tail>_stripes.json`. Keep the design
directory with the source spec during a rebuild. Without the survey it uses
the original spec. [N642SP](n642sp_stripes.json) provides sampled upper and
lower Y,Z edges in **metres** for each side. Clip them directly to their sheets.
Applying the old station conversion again would move them twice. Each body
edge follows a single fit over all stations. Clip it separately on each
moving leaf and adjacent fixed panel. Keep the forward and aft tips coincident
where the two edges converge. Recheck the overlap in 0435 and 0446r after
changing the cabin. The source suffix r selects the local rear survey pose.
Use installed edge distances for acceptance. The fit RMS is in millimetres.

[N642SP marks](n642sp_marks.json) supplies a separate affine frame on each side
for every registration character and each existing fin word. The first two
columns map stencil X,Y or the fin template Y,Z into sheet Y,Z in metres.
The third column gives the offset in metres. The small two-colour sweep moves
with SP. Reuse the original word templates when correcting the placement.
N172SP retains its own paint and has no survey override.

Follow the [candidate rebuild](visual.md). Check both composed roots, the
clearance at each moving seam and the identity of any unchanged paint. Compare
held-out centres separately from dense edge samples. Report normal offsets with
ray disagreement and sensitivity to camera pose before requesting a skin change.
