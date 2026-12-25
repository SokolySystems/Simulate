# 172S front sheet survey

This candidate covers the cheeks, door hardware, steps and part of the cowling.
The port windscreen flange and oil aperture still disagree across photographs.
The fitted rows are provisional. Neither tail has passed photographic acceptance.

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
two end datums for its rigid axis. At the firewall the port rivet line was fitted
5.5 mm aft of the joint. The step widths and tilts are rounded fits. The head
radii, standoffs, ring clearance and lettering strokes are construction assumptions.
The small STATIC placard is assumed common to both tails.

The source column lists the fitting photographs, identified by the four digits
of IMG_NNNN.jpg. The rms_px column gives the fitting residual in the 2600 px
image, by centre or by assembly for a rigid tread. A single ray may fit exactly.
Use additional views and the reprojected composed stage to assess accuracy.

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
Applying the old station conversion again would move them twice. The source
and RMS describe the observed front segment. A provisional cubic continuation
joins the maroon and navy edges to their old aft tips beyond Y = −1.12 m on
port and −1.61 m on starboard. Replace those spans when measuring the aft views.
N172SP retains its own paint and has no survey override.

Follow the [candidate rebuild](visual.md). Check both composed roots, the
clearance at each moving seam and the identity of any unchanged paint. Compare
held-out centres separately from dense edge samples. Report normal offsets with
ray disagreement and sensitivity to camera pose before requesting a skin change.
