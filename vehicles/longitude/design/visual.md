# Citation Longitude visual model

The model is generated. `tools/shape.py` holds the exterior, `tools/cockpit.py` the
flight deck and cabin, and `tools/airframe.py` writes `usd/longitude_airframe.usda` from
them. No photograph, mesh or texture is shipped or copied. Sources, photograph licences and
every estimate are in [sources.json](sources.json).

To rebuild the package with Python 3, which needs no other software:

```sh
python3 vehicles/longitude/tools/flight_model.py
python3 vehicles/longitude/tools/airframe.py
python3 vehicles/longitude/tools/package.py
```

## Exterior

Drawn length, span, height, wing area and mean chord match the type certificate data sheet
to 2 cm and 0.01 m². Shapes between those dimensions were judged from photographs, not
surveyed. The livery is a plain white demonstrator without a registration or an operator's
marks.

The landing gear moves with the flight model's gear position. The wheels do not turn, and
the struts do not compress. The nose-gear drag brace folds by itself, so it leaves the leg
while the gear travels.

## Flight deck

The arrangement follows a published labelled photograph. All positions and sizes are
estimates. The control wheels, pedals, thrust levers, flap handle, gear handle and tiller
move with the controls. The speedbrake handle is fixed.

Eleven screens stand ready for avionics. A host draws one with
`TruthSceneMap::redraw_ownship_screen(name, size, picture)`:

| Name | Unit | Size (m) | Picture (px) |
|---|---|---|---|
| `pfd_left`, `mfd_center`, `pfd_right` | main displays | 0.3024 × 0.189 | 1152 × 720 |
| `standby` | standby display | 0.110 × 0.072 | 1100 × 720 |
| `controller_pedestal_left`, `controller_pedestal_right` | pedestal touch controllers | 0.090 × 0.150 | 432 × 720 |
| `controller_outboard_left`, `controller_outboard_right` | outboard touch controllers | 0.090 × 0.150 | 432 × 720 |
| `guidance_panel` | flight guidance panel | 0.420 × 0.045 | 1400 × 150 |
| `pfd_controller_left`, `pfd_controller_right` | display controllers | 0.150 × 0.042 | 1000 × 280 |

Picture sizes are set in `PIXELS` in `tools/cockpit.py`. Any size works, such as 1920 × 1200
for a main display, at the cost of graphics memory.

**None of them shows avionics yet.** They are dark until an avionics suite draws them. Until
then the head-up and glass overlays give the flight data.
