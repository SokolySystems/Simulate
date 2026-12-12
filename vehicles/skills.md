---
name: vehicle-engineering-and-modeling
description: >-
  Reusable model-based pipeline for adding or refining a historically accurate
  vehicle in the Simulate workspace: batch/serial lock and source verification
  with per-value provenance, package naming and layout, drawing digitisation and
  drawing-frame geometry, JSBSim flight model calibrated sourced-physics-first
  (powerplant, measured and BEM propeller maps, governors, mass), air-data,
  instrument packs and cockpit, closed-loop test flying against the source test
  card with a validation record, per-vehicle camera views, and photo alignment
  by camera resection for exterior and cockpit. Worked examples: vehicles/p38g,
  vehicles/c172s, vehicles/c172p, vehicles/apollo-11, vehicles/hst.
---

# `vehicles/` vehicle engineering and modeling workflow (`skills.md`)

This is the standard workflow for adding or refining a vehicle in `Simulate`. [`vehicles/p38g`](p38g/Cargo.toml) (Lockheed P-38G-13-LO) is the complete example. [`vehicles/c172s`](c172s/syspack.json) (N642SP, serial 172S8050) and [`vehicles/c172p`](c172p/syspack.json) (D-ECJB, Reims F172P) illustrate the separation between a single-engine subtype and an individual aircraft's livery. [`vehicles/apollo-11`](apollo-11/Cargo.toml) and [`vehicles/hst`](hst/Cargo.toml) (Hubble Space Telescope after SM4) illustrate spacecraft and complex orbital assemblies. Select the stages required by the task and inspect their actual dependencies. **A model-only refinement may iterate through Stages 1, 2, 3 and 7 without completing the FDM, cockpit or flight tests.** Accept external shape, mechanical animation preparation and flight performance separately.

| Stage | Deliverables | Acceptance gate |
|---|---|---|
| 1. Source research | Values with source locations, units, datums and configuration. Performance values also include operating conditions and limits | Unsourced numbers cannot enter the FDM or flight-test card. Verify transcriptions against each source page |
| 2. Naming and packaging | `vehicles/<id>/`, crate and `syspack.json` | `cargo check`, `syspack_rehash.py` and built-in loading tests |
| 3. Geometry | Digitized drawings, meshes and `geometry/landmarks.json` | Exported contours, sections, dimensions and structural datums, plus ground-contact points when the FDM is in scope |
| 4. Flight dynamics | `fdm/<id>.xml` and `design/*.json` inputs | Engine probes and measured/BEM propeller maps reproducible from design files |
| 5. Air data, instruments and cockpit | Pitot-static system, PEC, instrument-pack references and cockpit contract | Pitot-static/instrument loading and indicated-airspeed tests |
| 6. Closed-loop flight tests | `performance/poh_benchmarks.json` and `performance/validation.json` | Every flight-card result agrees with the validation record |
| 7. Visuals | Surfaces, `views/cameras.json` and photo alignment | Individual visual inspection and reprojection-residual checks from aligned cameras |

## Handoff and incremental delivery

Every deliverable step must let another agent continue. Read this skill, the relevant tools and the task scope before making the change. Run the applicable checks, read their results and deliver reproducible outputs. At the end of each step, compare this skill with the actual workflow. Update reusable guidance or broken instructions in place when necessary. Retain the text when the method has not changed.

- **Identify the work target.** Distinguish configuration/livery, original generator, installed package and candidate versions. Read existing changes and authorization boundaries. Model checks, simulator changes, scene launches and external publication each require task authorization. This skill does not grant additional permission.
- **Provide executable evidence.** In the task conversation, PR or existing validation output, give actual paths, required tool versions/dependencies, working directory, rebuild/check commands, source links and pages/raw-image pixel coordinates, units, datums and uncertainty. State each deliverable's applicable gates and uncovered scope. Bind results to hashes of inputs, generators, checkers and outputs, with corresponding screenshots. Include observed command output, exit codes, the scope that passed and unresolved failures. A claim of verification or an attractive screenshot alone is insufficient.
- **Separate candidates from installed assets.** A candidate without complete acceptance must not overwrite production assets. Recheck hashes and scope when taking over. Report separate conclusions for isolated parts, the full assembly, each LOD, materials and motion in the target simulator. Screenshots, GLB, USD, generators and tested binaries must refer to the same candidate. Cached results or another worktree's success do not substitute for it.
- **Leave rebuildable work.** Once accepted, integrate the required generation logic and effective checks into the existing tools and packaging workflow, and confirm that the delivered sources rebuild the output. Package indirect imports and required assets. A temporary directory must not be the only source of a delivery dependency. Keep this skill focused on stable methods and usage. Leave dated progress, temporary paths and task-specific test counts in the task handoff. Handoffs must name unfinished work and the next executable check without relabeling unverified scope as complete.

---

## 1. Source research (Stage 1)

Identify the **specific production block, subtype or serial number** first, such as P-38G-13-LO. The G has no dive-recovery flaps or hydraulic aileron boost and uses leading-edge intercoolers. Do not mix propulsion, aerodynamic or system data from different configurations.

### 1.1 Source priority

1. **Official flight-test reports**, including test conditions, take priority. For example, AAF Air Materiel Center Memorandum Report FS-M-19-1538-A covers P-38G-1 42-12687 (level speed, climb, manifold pressure, rpm, BHP per engine and limiting factors by altitude). FS-M-19-1492-A covers 42-12690 (stall speeds and pitot-static location/error tables). Inspect every relevant page of a scanned PDF visually.
2. **Flight manuals, T.O.s and POHs** establish limits, procedures and performance tables.
3. **Manufacturer specifications and engineering drawings** establish guaranteed performance, design weights, layouts and stations. Distinguish manufacturing/maintenance drawings with drawing numbers, applicable configurations and dimensions from modeling three-views, redrawings and kit instructions. The latter can guide shape with stated uncertainty, but cannot establish manufacturing tolerances.
4. **NACA reports** provide airfoil, propeller-test and compressibility evidence.
5. Use **game or simulator community material** without original provenance as a cross-checking lead. Find and verify its original evidence before using it as an FDM data source. Classify evidence by its original author, purpose and verifiability. Its hosting website alone does not determine source quality. An attributed drawing hosted by a community site can still be a qualified modeling reference.

### 1.2 Applicability of data

Record units, datum, configuration/individual vehicle, source location and uncertainty for geometry measurements. Performance data additionally requires weight, CG, configuration (flaps, gear, cooling doors), altitude, power setting (manifold pressure in inHg and rpm, including for full-throttle points), mixture and **limiting factors**. Pure shape measurements do not require unrelated engine operating conditions. For example, 42-12687 reached 404 mph at 22,600 ft and 44.7 inHg, its turbo critical altitude. Carburetor-air temperature limits apply from 24,400 ft and turbo-speed limits from 30,000 ft. These limits directly constrain the boost model (§4.2).

### 1.3 Separate indicated, manometer and calibrated airspeed

Reports often distinguish indicated airspeed, manometer airspeed (instrument error removed), calibrated airspeed and installation error. **Instrument error belongs to the instrument pack. Position error belongs to the aircraft pitot-static installation and PEC.** For 42-12690, IAS 115 → manometer 113 → CAS 127 mph corresponds to instrument error +2 mph and position error −14 mph.

### 1.4 Coordinate systems

| Frame | +X | +Y | +Z | Units | Use |
|---|---|---|---|---|---|
| Factory `FS`/`BL`/`WL` | `FS` aft | `BL` right | `WL` up | in | Engineering drawings, frame tables and the JSBSim structural frame (§3) |
| Modeling / OpenUSD | Right | Forward | Up | m | `vehicles/<id>` meshes and `.usda` |
| `syspack.json` body frame and `views/cameras.json` | Forward | Right | Down | m | Masses, device mounts and cameras |

### 1.5 Verify sources

- **Manual applicability.** Match the manual revision and serial range to the vehicle. For N642SP, serial 172S8050, use the 172S Information Manual Rev 5, applicable from 172S8001. Do not combine incompatible serial ranges. Represent differences from the handbook configuration, such as absent wheel fairings, as FDM properties. Apply `handbook_configuration` only to the corresponding flight-card points.
- **Per-value provenance and page checks.** Every transcribed value needs its drawing/report, page and column, checked against the original before submission. For images, retain the original URL, author/attribution, license, vehicle identity/configuration, file hash, original dimensions and raw pixel picks. Record cropping, resampling, mirroring, registration and other transformations so a reviewer can reconstruct the evidence. Keep source pixels and observations separate from model-derived values.
- **Read the item identity as well as its number.** Check whether a weight-list arm refers to the brake assembly or the axle. A drawing's “ground line (static)” and propeller-arc height do not automatically establish the aircraft's parked attitude or overall height.
- **Conflicting evidence.** Check aircraft identity, date, modifications, loaded attitude, drawing applicability and scan/lens distortion first. Use reliable dimensions for scale and photographs of the same configuration from several directions for appearance. Neither photographs nor drawings automatically prevail. Preserve unresolved conflicts and uncertainty. Resolve them through evidence before making aesthetic adjustments.
- **Generated images and other models.** AI images, reconstructions and kit diagrams can suggest features to investigate, but are not independent evidence of dimensions, sections or mechanisms. Before using an external workflow, inspect its code, license, dependencies, service cost and actual outputs. Reproducible modeling methods may be useful. Their demonstrations, measurements and success messages still require independent verification against applicable sources and project checks.
- **Measured versus qualitative comparisons.** Identify measurements by their coordinate frame, units, registration, sampled extent, uncertainty and whether the evidence was used for fitting or held out. Label uncalibrated visual resemblance, shading observations and cross-variant comparisons as qualitative. Do not convert approximate image observations into physical dimensions or factory-accuracy claims without sufficient independent constraints.
- **Admissible flight recordings.** Score a recording in `empirical_segments` only when its date, wind, rpm and aircraft identity are known. Sample RAP/HRRR reanalysis along the track for wind. Blade-passage frequency in recorded audio can constrain rpm. For two blades, rpm = 30 × Hz. Otherwise place it in `excluded_empirical_segments` and record the reason and evidence in `excluded_because`.

---

## 2. Naming and package structure (Stage 2)

### 2.1 Names, subtype families and imported liveries/variants

- Directory, package ID and crate names use a **lowercase type designation plus the relevant subtype**, as in `vehicles/p38g`, `"id": "p38g"`, `sim-p38g`, `fdm/p38g.xml`. Include a subtype when it changes propulsion, aerodynamics or systems. For example, `vehicles/c172s` has a 180 BHP IO-360-L2A, 76×60 propeller and 2,550 lb MTOW. `vehicles/c172p` has a 160 BHP O-320-D2J, 75×57 propeller and 2,400 lb MTOW.
- **Variant families.** `sim_pack::VariantRegistry` groups related subtypes under one `family`, such as `family: "c172"` containing `c172s` and `c172p`, with the compatibility alias `"c172"` → `"c172s"`. Each subtype has its own `Liveries/catalog.json`. `default_livery` selects the default registration (`"n642sp"` for `c172s`, `"d-ecjb"` for `c172p`).
- **Represent an individual airframe with a livery or per-aircraft OpenUSD override.** Serial number, registration, unit and aircraft name do not belong in the crate name. Share an unpainted base stage, `usd/c172s_airframe.usda` or `usd/c172p_airframe.usda`. Use `subLayers` in `usd/<tail>_livery.usda` and `usd/<tail>.usda` for base colors, projected stripe meshes, registration lettering and fin insignia. Regenerate these from `usd/<tail>_livery.json` with `vehicles/tools/c172_livery.py`. Do not duplicate the base geometry.
- **Runtime livery/variant imports.** `sim_pack::LiverySpec` describes registration style, base paint, stripe paths and tail bands. It and `ExternalLiveryBundle` support native and `wasm32` livery imports, including optional `.usda` overrides or runtime ray projection onto the base airframe through `sim_maplibre::usd_aircraft::compose_livery_stage`. Native imports also support external `syspack.json` variant directories and liveries through `VariantRegistry::import_variant_dir`, `SIMULATE_IMPORT_LIVERY` and `SIMULATE_IMPORT_VARIANT`.
- When renaming, update the directory, crate, workspace member/dependency aliases, `syspack.json` `id`/`name`, JSBSim `fdm_config name` and `dynamics.JsbsimXml`, livery `aircraft_id`/`dlc_mount_point`, `include_bytes!` paths in `sim-pack/src/builtin.rs`, and symbols in `simulate-app`/`sim-maplibre`. Search with `rg` for remaining old identifiers and run `cargo check` on downstream crates.

### 2.2 Dependencies

Vehicle crates **must not depend on** `sim-maplibre`, `sim-render`, `wgpu` or a window system. Rendering adapters consume their meshes and animation state. Math, serialization, `openusd`, `mbd-core`, `sim-core`, `sim-pack`, `sim-geo` and `sim-atmosphere` dependencies are allowed. Inspect `Cargo.toml` before submission.

### 2.3 Layout

```text
vehicles/<id>/
├── Cargo.toml / src/          # Geometry crate, when present
├── syspack.json               # Trust root: each asset's sha256 and size
├── fdm/<id>.xml               # JSBSim model
├── design/*.json              # Digitized drawings and propeller designs with provenance
├── geometry/landmarks.json    # Structural datums (§3)
├── performance/
│   ├── poh_benchmarks.json        # Flight-test card (§6)
│   ├── validation.json            # Passing/failing rows (§4.5)
│   ├── airspeed_envelope.json     # V speeds for PFD/HUD markings
│   └── pitot_static_calibration.json  # Position error (§5.2)
├── views/cameras.json         # Default views (§7.2)
└── Liveries/catalog.json + Models/Liveries/*.xml
vehicles/tools/
├── propeller_bem.py           # BEM tables and governor inversion maps
├── propeller_measured.py      # Measured tables + tip Mach + BEM blend
├── propeller_check.py         # TR 640 comparison and table regeneration checks
└── syspack_rehash.py          # Asset sha256/size and instrument-pack pins
```

- `syspack.json` fails closed. **After any asset change, run** `python3 vehicles/tools/syspack_rehash.py vehicles/<id>`. Add new assets to `assets` before rehashing. Register built-in assets with `include_bytes!` in `sim-pack/src/builtin.rs` as well.
- **Reusable parts**, such as engines and propellers, have separate static syspacks with `kind: Engine` / `Propeller`, `dynamics: None`, and `engine.json` / `propeller.json` document assets. The vehicle pins each part through top-level `parts` entries `{role, id, version, manifest_sha256}`. Each `role` must be unique. Extract shared parts so aircraft reuse one definition.
- `./scripts/check-structure.sh` prohibits `mod.rs`, `utils.rs`, `helpers.rs` and `common.rs`. It limits files to 500 lines, `lib.rs` to 100 lines beginning with `//!`, and functions to 80 lines. It also forbids `+= 1` outside tests.

---

## 3. Geometry (Stage 3)

1. **Digitize drawings.** Keep scans out of the repository. Trace contours without dimension, extension or center lines, and save them with explicit units in `design/<drawing>.json`. `vehicles/p38g/design/an01-75f-2_general_arrangement.json` uses inches. Calibrate scale and demonstrated scan anisotropy from dimension-extension lines. Register against the drawn datum, such as the FRL. Use the nose tip only when the source establishes it as a datum. Do not stretch a drawing to make the model fit. Retain the value and source pixels for each dimension. Mark features narrower than the source strokes as resolution-limited and exclude metrics that cannot measure them reliably. Treat scan stair-steps as image artifacts unless other evidence establishes manufactured corners. Keep smooth fits within recorded uncertainty, then remeasure the actual exported boundary against the drawing and recheck adjacent skin/interior joins. State each view's observing direction and image right/up axes, and compare exported contours through the same projection. A front image's horizontal axis is not automatically the body transverse axis. Measure mirrored sides and distinct stations separately. One nacelle trace does not validate every engine position.
2. **Sections and lofting.** Track width, height, height of maximum width, shoulders, lower contours and curvature changes at each station. A stretched circle/ellipse is insufficient for a non-elliptical section. Measure width-to-height ratio using drawn datums and justified scale, including demonstrated anisotropic correction. Agreement after independently normalizing width and height does not establish shape accuracy. Distinguish bare skin from envelopes that include fairings, ducts or other attachments. Preserve uncertainty where surfaces are obscured or undrawn. A combined envelope does not establish the skin. Preserve sourced stations during interpolation and distinguish traced/measured sections from projected or estimated guides. Guides are not additional measurements. Inspect between stations from oblique/top views with neutral reflective materials for dents, bulges and curvature changes. For every windshield pane, verify corners, angles, dimensions, frame intersections and whether the real pane is flat or curved. For flat panes, check planarity, sourced straight/curved boundaries, inner/outer frame edges and skin contact. Use front, side, top and oblique views to establish pane counts and connectivity. Do not invent panes or pillars from one projection. Opaque skin must not remain behind an opening and block the glass. Floating strips do not replace a joined frame. Source wing planform, airfoil, thickness, twist, dihedral and root fairing separately. P-38G NACA 23016 → 4412 data applies only to that configuration. Its `cockpit_reservation.rs` exposes `CockpitInteriorContract` (panel frame, slots, design eye point, controls and seat). Preserve this cockpit contract during exterior refinement.
3. **Test actual exports.** Reload composed-livery USD/GLB and every LOD, cut sections and orthographic contours, and measure dimensions, propeller planes, wing roots, axles and window corners. Check closure, face winding, self-intersection, material boundaries and surface gaps on the reloaded geometry. Generator constants alone cannot establish these properties. Shared edges must use the same vertex subdivisions. Smooth normals cannot conceal folds or overlapping faces. Check non-rigid deformations for local singularities and folds. Transform normals with the inverse transpose of the local Jacobian, normalize them, and recheck degenerate faces/seams in the target format's encoded coordinates. Inspect surface and normal continuity with neutral materials and reflective lighting. For unevenly spaced lofts, compare normals at symmetric points to detect triangle-area or diagonal bias. After export, remeasure normals against the composed source, including livery overrides. Preserve other vertex attributes and hard edges when transferring normals. Check baked atlases for uncovered dark texels on narrow parts such as window frames. Refitting the same trace proves construction/export agreement only. Independent shape validation needs unused features, views or sources. Report IoU, maximum/95th-percentile boundary errors and per-feature residuals. Set limits from source resolution and intended viewing distance before assessing the current error. Example tests include `mesh_silhouettes_match_the_an01_75f_2_general_arrangement` and `built_mesh_measures_to_the_an01_75f_2_callouts`.
4. **FDM datums when applicable.** JSBSim structural coordinates are x = FS, y = BL, z = height above FRL, in inches. Locate thrusters on the propeller plane/thrust line and BOGEY points at the drawn unloaded tire bottoms. Choose spring rates so static compression matches the drawn tire deflection. Derive parked height from the drawing's ground line and loaded CG. `apps/simulate-app/src/vehicles/tests/gear_datum.rs` checks wheel bottoms against contact points, propeller disks against thrusters and parked height.
5. **Structural landmarks.** `geometry/landmarks.json` records sourced stations such as propeller disks, axles and wing leading edges, each with `source` and mesh-feature rules in `feature.rule`. Place the model using a least-squares fit at load time. Residuals identify displaced features. Bound them in tests such as `the_c172_is_placed_by_its_poh_landmarks_within_bounds`. Do not move the model origin with the CG.
6. **Details and moving parts.** Locate access panels, hinges, latches, vents, wheel wells, doors, struts, torque links, brakes and lines from photographs and maintenance drawings. Do not fill unknown areas with uniform panel grids, rivets or invented plumbing. Separate loaded and extended gear states. Check axles, tire sections, doors and retraction envelopes. Verify propeller blade count, rotation, front/rear pitch, chord, thickness, twist and de-icing regions. Each blade's pitch axis, center and reference angle are distinct from the rotor spin axis. A counter-rotating pair's parked phase is not a fixed mechanical constraint. Preserve separate moving meshes and required pivots. Cut control surfaces out of the airfoil and remove the skin beneath them. Wheel wells and doors need real openings. Sample neutral, intermediate and endpoint states for skin/door/strut/tire interference, and label unknown travel or sequencing as unverified. After reloading, check that the renderer actually applies the intended pivot, rotation direction and zero state, including protection against name matching that animates another vehicle's parts. Metadata and preview rotation do not prove runtime behavior. Model preparation does not validate governors, feathering systems, hydraulics or the FDM.
7. **Size budgets.** Set triangle, material, texture and file-size budgets from expected viewing distances, simultaneous vehicle count, animation and target platform. Preserve silhouettes, sections, frames and mechanical axes first. LOD simplification may remove invisible detail, but must not turn hubs into crude blocks, tear liveries or move ground-contact surfaces. Remeasure actual exports after simplification and accept detailed/game LODs separately.

### 3.1 Datum changes and mechanism acceptance

- **Local view registration.** When views lack shared labeled datums, use independently identified matching physical features separate from the contour being evaluated. Solve only sufficiently constrained degrees of freedom. Record original pixels, residuals and uncertainty. Do not retune registration from model/target-contour residuals or extrapolate it into a whole-aircraft datum. Preserve source conflicts that remain after registration.
- **Identify physical features first.** Name drawing anchors, panel edges, hole centers, rotor planes and fixed-housing end faces separately. Correcting one axis does not justify translating the entire host envelope. Follow the dependencies and recheck adjacent housings, fairing rings, intakes, openings and pivots. Use other views to distinguish skin, reinforcement plates, hole rims and background parts. Overlapping lines do not establish a recessed section. Before comparing an exposed joint, use visible surfaces or ray hits on the actual export to establish which parts own its sides. A hidden part's projected envelope is not the visible boundary. Shared ink locates a seam but does not establish zero motion clearance. Label estimated clearances and wall thicknesses independently.
- **Check actual interfaces.** Pins must pass through real bores with verified radial clearance, axial engagement and end retention. A disk, washer or obscured penetration does not establish a joint. Static fitting needs continuous bounds on face-interior gaps and complete, unique projected coverage. Vertex checks alone leave facet interiors untested. For single-valued triangulated height surfaces under the same projection, subdivide both meshes into common triangle intersections and evaluate gap extrema at each intersection polygon's vertices. Split neighboring rim faces consistently to preserve shared edges. After Boolean operations, recheck closure, winding, slivers, normals and material boundaries. Preserve unaffected shape stations. Smooth shading cannot conceal intersections or cracks.
- **Drive motion through mechanism constraints.** Both ends of a linkage remain attached to their joints and a rigid link keeps its length. Actuator endpoints, rod/barrel separation, extension and limits must agree simultaneously. Gear retraction, oleo compression, wheel spin, brake reaction structures and doors need appropriate parent/child relationships. Blade pitch axes remain distinct from rotor spin. Remeasure actual axes and angles after converting USD/Blender Z-up to GLB Y-up. Arbitrary metadata vectors do not automatically follow the mesh's basis change.
- **Sweep the assembly.** Test parked/zero states first, then intermediate states, endpoints and simultaneous motions, including moving parts against fixed skin, hatches, intake lips and other assemblies. A shared skeleton or an initially intersecting pose does not create an exemption. Intentional contacts need specific mechanical evidence. List included parts, selection rules and motion ranges. A named local check is not whole-aircraft collision validation. State which states discrete samples cover. Use conservative continuous-sweep bounds where feasible. A positive clearance lower bound can prove non-intersection for that model and range. A negative conservative bound means separation remains unproven. Locate actual interference before calling it penetration depth.
- **Failures block acceptance.** Invalid actuator/linkage solutions, overtravel, detached joints and unauthorized intersections must fail the check. Do not merely print them, clamp values or bypass assertions with an invalid-solution label. Where applicable, inject a known failing pose to verify defect detection. Recheck the full exported assembly and each LOD after isolated parts pass. Local success does not excuse surrounding fixed-part interference. Run Blender scripts with `--python-exit-code 1` and read the output. Blender's default exit behavior is insufficient to establish Python-script success.
- **Validate in the target application when required.** Drive the same exported package through the simulator's actual loading and command paths. Measure vertices, hinge axes, pin holes, axles and door edges against the constraints. Format checks, Blender previews and the presence of a skeleton or metadata do not establish execution by the target application. Model-only tasks may deliver a clearly bounded model-validation result.

### 3.2 Spacecraft and complex mechanisms (HST SM4 example)

- **Decompose by real subsystem and hardware.** Orbital vehicles need more than a coarse envelope. [`vehicles/hst`](hst/Cargo.toml), built by `vehicles/hst/tools/build_hst_usd.py` into `vehicles/hst/assets/hst_sm4.usda`, illustrates `AftShroud` equipment bays and opening access doors (radiators, `FhstBaffles` star-tracker baffles, `GrFixtures` grapple fixtures and `EvaHandrails`), the ten-bay `SSM` equipment ring, `ForwardShell`/`LightShield` (tapered neck, internal optical baffles and magnetic torquer rods), hinged `ApertureDoor`, two `SA3` solar-array wings (`SolarArrays/Port` and `Starboard`), twin `HGA` booms/dishes (`HGA/PlusZ`, `MinusZ`), and detailed mechanical docking interfaces. Interface examples include `54"` `LIDS`/`SCM` or `APAS-95` outer/capture rings, `GuidePetals`, docking latches, reflectors and optical targets. Establish which interface applies to the modeled configuration.
- **Reusable interfaces and USD contracts.** Make docking collars, capture rings, guide petals, striker plates and robotic end effectors shared parametric assemblies where applicable. Set `metersPerUnit = 1.0` and `upAxis` explicitly in the stage header. Use datum prims such as `/HST/SCM/DockingReference`, plus `Shoulder`/`Elbow`/`Wrist` pivots and fixed `xformOpOrder`, to define frames and axes. Rust contract tests such as `vehicles/hst/src/usd_contract.rs` verify SHA-256, required prims, dimensional envelopes and joint `DMat4` transforms.
- **Motion envelopes and interference.** Check opening, intermediate and stowed/parked states for access doors, aperture doors, guide petals, solar-array drive axes and robotic links. Verify their full motion envelopes against the main body, handrails and neighboring hardware for mesh penetration.

---

## 4. Flight dynamics (Stage 4)

### 4.1 Mass

Use basic empty weight, including fixed armament, for `emptywt`. Represent other loads as separate point masses. `pointmass[0]` is the **payload slot** (pilot). The flight-test tool adjusts it to reach card weight. Represent real fuel tanks separately with the appropriate `<feed>` entries. Manifest component masses must agree with JSBSim weights.

### 4.2 Turbocharged piston engines

JSBSim's piston model represents boost as a fixed pressure ratio per gear, multiplied by throttle. The regulator limit is `ratedboost`.

1. `ratedboost = MAP_rated − 29.92 inHg`. Use `takeoffboost` for takeoff/combat pressure, enabled only above throttle 0.98.
2. **Approximate the continuous wastegate with multiple boost gears.** The P-38G example uses three gears with automatic shifts at 6,000 / 15,000 / 24,700 ft, allowing continuous low-altitude throttle control from idle to rated power.
3. Infer the **top gear's rated altitude** from manifold-pressure decay above critical altitude. The P-38G reaches 36 inHg at 30,000 ft. Reduce `ram-air-factor` to 0.2 for the turbo-speed-limited region above critical altitude.
4. **Model charge heating.** Compute compressor-outlet temperature in the FCS with compressor efficiency η_c = 0.65 and intercooler effectiveness 0.5. Scale `volumetric-efficiency` by `T_amb/T_charge`. Use the same temperature for the carburetor-air-temperature gauge. Omitting this step adds more than 30% excess altitude power at the same manifold pressure.
5. **Automatic mixture.** JSBSim equivalence ratio is `1.3 × mixture × p0/p_amb`. The FCS writes `mixture-pos = φ/1.3 × p_amb/p0` for the selected mixture-lever setting.
6. Finally, scale absolute power with `bsfc` (actually indicated specific fuel consumption) to match measured BHP per engine.

### 4.3 Propellers

- `vehicles/tools/propeller_bem.py` generates `C_THRUST`/`C_POWER(J, β_0.75R)` from the blade count, diameter, chord/thickness distributions and design advance ratio in `design/<prop>.json`. Check peak efficiency from `eta`. WWII metal propellers are approximately 0.82–0.86.
- **BEM limits.** Low advance ratios (J < 0.3, including the takeoff roll) are unreliable. Static Cp is only 40–75% of the NACA TR 640 5868-9 measurements (`STATIC_CP_RATIO` in `propeller_check.py`). For fixed-pitch props, `propeller_measured.py` uses TR 640 below J = 0.3 with the tip-Mach correction from TR 684 Fig. 18 (test tip Mach ≈0.5, C172 static ≈0.7), BEM above the design's `bem_above`, and a linear transition between them. `scripts/check-propellers.sh` verifies regeneration of every shipped table.
- Convert blade angles reported at other radii to 0.75R using twist. 42-12687 reports 22.7–57.7° at 42 in. Apply `CT_MACH`/`CP_MACH` for high-speed tip-Mach losses.
- **Put constant-speed control in the FCS.** The built-in `pitch -= ΔRPM·dt` oscillates during trim iteration. Retain propeller `minrpm`/`maxrpm` so the built-in governor can act during the spawn-time steady-state solve. In the FCS, feed forward pitch from the inverted β(J, Cp) table generated by `propeller_bem.py ... beta`, using the greater of shaft power and manifold-pressure-available power. Add slow RPM integral correction and write `propulsion/engine[n]/blade-angle`. **Expose `propulsion/engine[n]/governor-rpm-req`** so the flight-test tool identifies a constant-speed propeller.
- Drive feathering to 87° with an FCS integrator. Let the propeller model produce windmilling drag and asymmetric yaw. Do not add a separate drag table.

### 4.4 Aerodynamics

- Infer stall CLmax from measured stall CAS and weight. Correct IAS to CAS before using it in this calculation. Fit flap increments separately.
- Count only cooling-door drag **beyond the test's neutral cooling-door position**.
- Use propeller-induced velocity for slipstream drag on downstream body parts (TR 640 p. 23, `propulsion/engine[n]/prop-induced-velocity_fps`). Free-stream dynamic pressure alone omits the slipstream contribution.
- Aircraft without dive-recovery flaps need Mach tuck and reduced tail effectiveness. Unboosted aileron authority decreases with dynamic pressure.

### 4.5 Calibration

1. **Add sourced physics before fitting.** Apply measured propeller maps and tip Mach, then slipstream drag, then two-point engine calibration against the manufacturer's full-throttle curve (for example, Lycoming at 2,300 and 2,700 rpm). Fly the handbook technique, including a slightly tail-low takeoff, liftoff at VLOF, and the specified full-rich/best-power/EGT-leaning procedures. Only then fit a small parameter set such as CD0, induced-drag factor or chord scale. Refit all rows affected by the same correction together.
2. **Label every value sourced / fitted / assumed** in design-file `provenance`. See `vehicles/c172s/design/mccauley_1a170e_jha7660.json` and `vehicles/c172p/design/mccauley_1c160_dtm7557.json` for examples that also use `stand_in` and `not_met`. A row used to fit a parameter is not independent validation of it.
3. **Do not relax tolerances or add unsourced correction factors.** Record jointly unsatisfied rows in `performance/validation.json` using `passing`, `failing`, `failing_checks` and `known_table_steps`. Tests compare every row to that record and fail when outcomes change without a corresponding record update.
4. Before changing the model, use measurements to test hypotheses about liftoff speed, friction, handbook margins and defects in the test tool itself.

---

## 5. Air data, instrument packs and cockpit (Stage 5)

### 5.1 Layers

| Layer | Location | Responsibility |
|---|---|---|
| Physics and mechanisms | `mbd-airdata` (`no_std`) in the mbd repository | ISA, compressible pitot relations, line lag, static-position error, instrument mechanisms and second-order needle dynamics |
| Contracts and trust | `syspack` in the mbd repository | `PitotStatic` devices, `instrument_pack` references, `kind: InstrumentPack`, `instruments.json` validation and part pins |
| Vehicle | `vehicles/<id>` | Pitot/static positions, PEC, instrument-pack selection and cockpit panel frame |
| Shared instrument pack | `instruments/<pack-id>/` | Actual models, ranges, nonlinear scales, colored arcs, mechanism constants, instrument errors and default layout shared by vehicles |
| Display | Indicate repository / 3D mechanical instrument geometry | Consume state (needle angle/readout). Do not calculate physics |
| Design | ace-rs repository | Estimate PEC for new designs, select an instrument pack and export these assets |

### 5.2 Position-error correction (PEC)

Each flap curve in `performance/pitot_static_calibration.json` contains `{kias, kcas}` points. `kias` means **manometer airspeed**, with position error but no instrument error. Label points outside the tested range as assumptions in `reference_document`.

### 5.3 Instrument packs

An instrument pack is a syspack with `kind: "InstrumentPack"`, `dynamics: "None"`, `devices: []`, one `panel` component and `instruments.json`. Its schema is in `syspack::instrument_pack` and uses `deny_unknown_fields`.

```json
{ "instruments": [
    { "id": "airspeed", "name": "AAF airspeed indicator, 0-700 mph",
      "bezel": "ThreeAndOneEighthInch", "source": "pitot_static.pitot_static",
      "needle": { "natural_frequency_rad_s": 12.0, "damping_ratio": 0.7 },
      "markings": [ { "Radial": { "at": 420.0, "colour": "Red" } } ],
      "kind": { "Airspeed": { "units": "MilesPerHour",
                "scale": [ { "value": 0, "angle_deg": 0 }, { "value": 700, "angle_deg": 345 } ],
                "instrument_error": [ [95.0, 2.0], [115.0, 2.0] ] } } } ],
  "layout": [ { "slot": "flight_left", "instrument": "airspeed", "offset_m": [-0.10, 0.05] } ] }
```

- `kind` supports `Airspeed`, `Altimeter`, `VerticalSpeed`, `PressureGauge` and `Tachometer`. Use a monotonic nonlinear `scale`, and `markings` for colored arcs/lines.
- The permitted `source` bindings are `pitot_static.<device-id>`, `engine[n].<quantity>` and `system.<path>`. Misspellings fail loading.
- Use a verifiable model in `name`. When the model is unknown, state its function and range and leave its designation unresolved. Examples include `ga-analog-six-pack` for C172 and `usaaf-1943-fighter` for P-38G.

### 5.4 Vehicle bindings

- Add a `PitotStatic` entry to `syspack.json` `devices`, with `pitot_body_m`/`static_body_m` in forward-right-down coordinates, `probe` and `total_line_tau_s`/`static_line_tau_s`.
- Pin the pack with top-level `instrument_pack: { "id", "version", "manifest_sha256" }`. `LoadedSyspack::load` checks the pin and that every `pitot_static.<id>` refers to a device on that vehicle.
- Rehash `instruments/<pack>` first, then each referencing vehicle. `syspack_rehash.py` updates pins.
- For an acceptance example, `crates/sim-pack/src/instruments/tests.rs` reproduces 42-12690's 115 mph indication at 127 mph CAS. Add an equivalent source-row-to-indication test for a new type.

### 5.5 Cockpit and instrument rules

- **Do not filter twice.** Mechanism lag and instrument error belong in the mbd mechanism model. Value-to-angle conversion belongs in the display layer. Needles consume angles. With no signal, display OFF. Reserve zero for a valid zero measurement.
- **Dials and fonts belong to the instrument pack.** Declare scales, markings, needles and dial lettering there. Reference fonts as hashed instrument-pack assets so the vehicle and renderer use the same declared lettering.
- **Panel layout** comes from measured holes in a real panel or photographs using backprojection (§7.3). Reference source images by URL. Mark unresolved instruments as unknown.
- **Controls** use joint axes and per-unit travel driven by FDM **commands**. Keep their input separate from control-surface position feedback. Put unsourced travel in a named, documented assumption constant.

---

## 6. Closed-loop flight testing (Stage 6)

### 6.1 Flight card (`performance/poh_benchmarks.json`)

- `stalls` includes `target_kcas`, `target_kias` (manometer IAS, consistent with PEC), weight, flap setting and bank angle.
- `climb_points` includes altitude, weight, `climb_kcas`, `target_fpm`. Add `target_map_inhg` for boosted engines.
- `cruise_points` includes altitude, weight, `target_rpm` (crankshaft rpm), `target_ktas`. Add `target_map_inhg` for boosted engines.
- Also include `takeoff_points` (handbook short-field distances), `static_runup`, `empirical_segments` (§1.5) and `handbook_configuration`.
- `rated_bhp` is total rated power for the aircraft. Record report number, revision and applicable serial range in `reference_document`.

### 6.2 Flight-test tool behavior (`crates/sim-pack/src/calibration`)

- **Load a fresh model for every powered test point.** Do not carry engine, governor or fuel state between points.
- Write throttle, mixture and propeller controls to **every engine**, using `fcs/*-cmd-norm[n]`. Unindexed names affect only engine 0.
- For constant-speed propellers, hold `target_rpm` with the propeller lever and `target_map_inhg` with throttle. For fixed-pitch props, hold rpm with throttle.
- Climb for 60 s and measure the rate of change of **energy height**, `h + V²/2g`, over the last 15 s.
- For level flight, continue in 6 s blocks until successive mean true airspeeds differ by less than 0.05 kt, after at least 30 s and no more than 600 s. Use the last block. Fixed-duration tests otherwise depend on initial speed (`tests/level_speed.rs`).
- For takeoff (`takeoff.rs`), apply full power against the brakes, release, rotate using the handbook short-field technique, and measure ground roll and distance to 50 ft. Protect liftoff speed with regression checks.

### 6.3 Commands

```sh
# Complete card as a Markdown report
cargo run -p ironbird -- --mode calibrate-dir --package-dir vehicles/<id>
# Print every card row for comparison after FDM changes
cargo test --release -p sim-pack --test card_report -- --ignored --nocapture
# Regression tests
cargo test --release -p sim-pack --test p38g_flight_test
cargo test --release -p sim-pack --test n642sp_calibration_workflow
# Engine operating-point probe for calibration
cargo test -p sim-pack --test p38g_flight_test engine_operating_points -- --ignored --nocapture
```

First match power per engine and manifold pressure with the probes (§4.2), then level speed (drag and propeller efficiency), then climb, takeoff and stall. Rehash after every FDM change before testing.

---

## 7. Visuals (Stage 7)

### 7.1 Exterior surfaces

- Position liveries and markings with **drawing stations or measured mesh anchors**, such as the nose, wing leading/trailing edges and tail-boom stations. Prefer material partitions or baked textures on the actual skin. Patterns must remain attached across sections and seams. Before intersecting masks from several views, distinguish material boundaries from the host silhouette. A silhouette constrains geometry. Trace error must not cut false notches into continuous paint. Create material partitions by intersecting actual triangles. Assigning whole faces by centroid leaves boundaries tied to tessellation. Check both target coverage and retention of the complementary surface. Apply numerical tolerances to the intended boundary. Thin residual slivers do not substitute for a positional-error measure. If the renderer needs decal offset, use the minimum required by depth precision and inspect close views for floating surfaces, penetration, false shadows and flicker. A radome's shape is structural. Its color boundary must not be modeled with an approximate overlaid solid.
- **Verify lettering for the individual aircraft and period.** Record capitalization, stroke/serif forms, numeral variants, spacing, distortion over curvature and side differences. One generic military font is insufficient. Correct perspective before comparing outlines. Trace vector glyphs from clear photographs when available fonts do not match, retaining provenance and uncertain regions. Keep font/graphic and side choices in replaceable livery data and verify redistribution rights. Check reading direction on both sides. Do not mirror text.
- Use **specification color names**, such as OD 41 or Neutral Gray 43, and label RGB values approximate. Omit unknown markings and record them for research.
- Trace panel lines and access openings from applicable drawings and photographs from several directions. Generate them with repeatable tools and verify stations. Panels differ in seam widths, hinges and latches. A generic grid is not a substitute. Separate metal, paint, dielectric covers, glass, rubber and heat-affected regions into materials. Use photographs to constrain roughness, transmission, brushing and wear. Monochrome photos constrain contrast and outlines. Use color evidence to establish hue. Reload the baked output and check that shared materials and moving parts omitted from the texture bake have not retained temporary emissive bake materials.
- When adding local materials or textures, read the host base color, metallic and roughness from **each composed livery** and preserve appearance outside the marked region. Do not copy one aircraft GLB's values into every USD variant. After importing, inspect the renderer's actual bound materials and parameters. Material names alone do not establish their values.
- Keep original reference photographs outside the repository. Include textures required by the final model only with redistribution rights, retaining license and attribution. Generate procedural surfaces at build time.

### 7.2 Default views (`views/cameras.json`)

- List the file in `syspack.json` assets. `sim_pack::CameraViewSet` parses it. If absent, views are generated from JSBSim wingspan. Each view has `id`, `title`, `fov_y_deg`, `airframe` (`external` / `pilot_eye` / `cabin_window` / `hidden`) and `placement`. The placement variants are `chase {back_m, up_m}`, `look_at {eye_frd_m, target_frd_m, up_frd}`, `cockpit_look {yaw_deg, pitch_deg, eye_shift_frd_m}` or `spotter {grid_step_m, lateral_m, height_m, lead_time_s, frame_span_m}`.
- Positions use forward-right-down meters relative to the drawn model origin. Cockpit views add offsets to the cockpit contract's design eye point. **do not copy the eye point into JSON**.
- A fighter's basic set includes chase, wingman rear-quarter, low front-side flyby, side, top, ground-observer and wingtip-inward views. Cockpit views include forward, gunsight, each engine, rearward and panel closeups. Add cabin-window views for passenger aircraft.
- Set `lead_time_s` to 0 for close `spotter` views so prediction does not move the aircraft out of frame.

### 7.3 Photo alignment for exterior and cockpit

The implementation is in `apps/simulate-app/src/cockpit_rig/verify_shots/photomatch`. Its `photos.json` records URLs, licenses, dimensions, gear states, estimated sun direction and pixel landmarks.

1. **Solve the camera before fitting the model to the photograph.** Use at least six, preferably 9–11, independently verified, non-coplanar structural landmarks spanning depth, such as wing tips, fin top, propeller-hub tips and axles, or cockpit frame joints and panel corners. Keep the window corners, nose sections or other features being edited as held-out validation points. Fitting the camera to them is not independent agreement. Solve a pinhole model from multiple starting views. Constrain focal length, principal point and distortion when lens/crop evidence supports them. Do not free those parameters without evidence. Check original dimensions, EXIF and crop/stitch history first. Resampled or stitched imagery with unknown projection cannot use EXIF directly to establish pixel focal length, and not every pinhole-fit residual is a model error. Check handedness, camera height, viewing direction and field of view. Cockpit starts may lie in the head-motion region around the design eye point (`cockpit_starts`). Record per-point errors for fitting and held-out points. Existing diagonal-RMS thresholds of 1.6%/4% reject gross misalignment. They do not establish close-view windshield or section accuracy.
2. **Identify each visible instrument or component** from legible faces, dimensions, scale layouts and research. Record its ID and confidence.
3. **Backproject into the model** with `backproject.rs`. Intersect solved camera rays with planes for panel/symmetry features or with actual meshes for attached markings/parts. Triangulate off-surface parts from at least two sufficiently different viewing directions. Constrain the solution jointly from front, side and oblique views. Do not move an entire wing or engine to fit one photograph. After changing a layout, recheck held-out landmarks and sections. Compare 3D offsets with camera/pixel-pick uncertainty before classifying shape errors. A fixed 0.15 m threshold is not appropriate for every part.
4. **Compare mechanical outlines.** Overlay aligned silhouettes for control wheels, sticks, seats, switch boxes, landing gear and similar parts. Refine each against its evidence and retain dimension provenance. For narrow seams and fastener rows, record the first visible mesh and material at each original photo pixel separately from the nearest visible sample on the intended feature. If several picks collapse onto one exposed endpoint, flag occlusion and inspect another view before using the distances to change the geometry.
5. **Compare tone only from aligned views.** Render the solved camera with corresponding direct/diffuse light and compare matching regions. Exposure, white balance, sky reflections and lens differences cannot excuse geometric errors. Check shape with neutral materials before judging full materials. For a dark patch that might be a hole or intersection, first locate the actual exported surface through same-view ray hits and material/object IDs. Use neutral materials and controlled lighting to distinguish missing geometry, material partitions, shadows and reflections.
6. Cite photograph sources and licenses and retain reference images outside the repository. Deliver artwork/textures only with redistribution rights. Match the reference's loaded attitude, gear-door state, propeller pitch and phase. Flight and feathered states apply only when supported by that reference. If the solved camera enters terrain, check ground datum, units and the solution. Terrain may be isolated for pure shape comparison, but that rendering cannot establish real apron ground contact.

### 7.4 Rendering and scene validation

Use `--release` and a separate `CARGO_TARGET_DIR` for each worktree. Before launching, check the actual binary and launcher for supported modes, loading path, spawn point and terrain-elevation source. Explicitly identify default/synthetic parking positions and elevation fallbacks. These cannot validate parking at a specified airport.

For desktop batch loading, use the [interactive ground-scene workflow](../book/src/cli-and-schema-reference.md#4-interactive-ground-scenes). Point `SIMULATE_HANGAR_DIR` at an isolated candidate directory containing all participating types. First run `simulate-app --scene scene.json --check-scene` and compare player/aircraft IDs, liveries, positions, headings and models. Then remove `--check-scene` to enter the real window. Restart with `--player ID` to switch the controlled vehicle and verify that its former position has no duplicate. Let simulation and rendering advance together during terrain streaming. Record ground elevations and datums, then fix the camera for fleet and before/after-control images. Confirm all intended vehicles are visible and distinguish loaded models from aircraft painted into aerial imagery.

For moving-part validation, reload every LOD and composed livery, inspect fixed and moving components, and report static intersections separately from motion interference. Claims of a clear full range require coverage between sampled angles and a defect control that intersects only at an intermediate angle. Compare endpoint and neutral views from the same camera, and compare a return-to-neutral frame with its original neutral frame. Measure repeated-render pixel differences and verify motion from actual inputs and vertex transforms.

Track disconnected pieces within each moving mesh. A parked contact between two meshes can hide a new collision between a different pair of pieces during travel. Test each composite for self-intersections, including brackets against their own bushings. Compare both new contacts and separations by piece across the sweep. Confirm that a fitted pin centre is also the animation pivot and that the seated end of a flexible part follows its host. Keep drawing residuals, held-out photo errors and motion checks separate. A virtual load test on a keyed path only evaluates the animation assumptions.

For comparisons across poses, LODs or visibility modes, keep camera extrinsics, intrinsics, resolution, lighting and deterministic settings fixed. At the **same pose**, compare the normal camera visibility mask with a full-airframe or explicit diagnostic mask. Record which objects each mask excludes. A hidden exterior shell, missing moving part or camera-specific cutaway can expose internal surfaces without a geometric hole. Bind mask/mode and pose to each image, use object-ID/depth or ray-hit checks where needed, and label diagnostic overrides. Also inspect relevant parts from other cameras. A clear view or a non-contact result does not establish that the ordinary runtime camera renders the complete assembly.

The following commands include P-38G examples. Before using one, confirm that the test loads the target vehicle, current exported package and applicable references. Another aircraft's passing test does not validate this vehicle. If no applicable test exists, measure and render the target exports directly without expanding the task just to run an example.

```sh
# Contours and dimensions: red = drawing only, blue = mesh only
SIMULATE_VERIFY_OUT=<dir> cargo test --release -p sim-p38g
# Drawing-aligned orthographic overlays, audits, context shots and every declared view
SIMULATE_VERIFY_OUT=<dir> cargo test --release -p simulate-app --bin simulate-app render_fidelity_audit_ortho_overlays -- --ignored
SIMULATE_VERIFY_OUT=<dir> cargo test --release -p simulate-app --bin simulate-app render_fidelity_audit_shots -- --ignored
SIMULATE_VERIFY_OUT=<dir> cargo test --release -p simulate-app --bin simulate-app render_p38_third_person_verification_shots -- --ignored
SIMULATE_VERIFY_OUT=<dir> cargo test --release -p simulate-app --bin simulate-app render_vehicle_view_sets -- --ignored
# Photo camera solve; render side-by-side, overlay, difference images and solutions.json
cargo test --release -p simulate-app photomatch
SIMULATE_PHOTOMATCH_DIR=<images> SIMULATE_VERIFY_OUT=<dir> cargo test --release -p simulate-app render_photo_matches -- --ignored
```

Inspect every image. Confirm the intended vehicle, version, placement and camera before assessing contours, sections, frames, moving parts, surface contact and materials. A successful render command, PNG file or loading test does not constitute visual acceptance. Correct empty scenes, unintended occlusion, wrong terrain height and close-view penetration. When scene validation is requested, verify coordinates, parking position and wheel contact against the actual rendered terrain at the specified airport. Deliver real screenshots and remaining uncertainty. When changing one aircraft's surfaces, check other aircraft for unintended changes under identical camera, lighting and deterministic rendering conditions, for example with `magick compare -metric AE`.

### 7.5 Photorealistic surfaces, materials and multi-view acceptance

- **Linear PBR and distinct surface types.** Work in the appropriate linear material space with separate metallic/roughness channels. Avoid saturated diffuse colors and uniformly plastic highlights. Use the following aerospace appearance ranges as initial estimates. Verify them against the actual material stack and lighting before treating them as material measurements.
  - **Gold Kapton/MLI blankets** use an amber-gold appearance, high metallic response (`metallic ~0.85–0.95`), medium-low roughness (`roughness ~0.22–0.35`) and directional micro-wrinkles.
  - **Silver Teflon/aluminized tape** uses cool silver, high metallic response (`metallic ~0.88–0.95`) and low-to-medium roughness (`roughness ~0.20–0.32`). Distinguish exposed metal from a dielectric outer layer.
  - **Anodized/machined titanium and aluminum docking rings** have machined surfaces with high metallic response and medium roughness (`roughness ~0.30–0.40`). Darker anodized structures need lower albedo and greater roughness to reveal bevels.
  - **Matte white Beta cloth and thermal-control radiator louvers** use a nonmetallic diffuse response (`metallic ~0.0–0.05`) and medium-high roughness (`roughness ~0.50–0.70`). Avoid clipped white surfaces.
  - **Carbon-composite booms** use dark charcoal with low metallic response. Fine weave-scale roughness modulates directional highlights.
  - **GaAs/Si solar arrays** have deep indigo cells, fine silver busbar grids and coverglass highlights (`roughness ~0.14–0.22`).
- **Baking and physical lighting.** Once geometry and UVs are stable, unwrap non-overlapping UVs and bake `ORM` (`Occlusion / Roughness / Metallic`) and tangent-space normals where they resolve useful MLI wrinkles, riveted seams or insulation embossing. Apply plaques, registrations and COAS optical targets through the renderer's baked livery pipeline (`SkinTextures` / `KIND_SKIN`) so they remain attached and switch with the correct variant. Calibrate under appropriate orbital/sky lighting, with directional sunlight and Earthshine/hemisphere fill. Check that the lighting reveals seam shadows and roughness contrast.
- **Acceptance at several scales.** In addition to whole-vehicle three-quarter and orthographic views, include closeups of the relevant detail, such as `scm_closeup`, docking latches/capture rings, robotic wrists, access-door hinges and cockpit corners. Inspect bevels, fastener interference and texture resolution at those distances. First accept geometry, silhouettes, bevels and joins under **neutral clay shading**. Then restore full PBR under **strong directional sunlight** to inspect highlight rolloff, albedo range and occlusion shadows. Both passes are required for visual acceptance of the requested scope.

---

## 8. Submission gates and known pitfalls

```sh
./scripts/ci.sh
```

Run full CI according to repository instructions. This script is authoritative for gates and their order. Also run applicable model rebuilds, export measurements and visual inspections. Report actual errors from any required failing gate. Documentation changes or isolated model checks cannot establish that full CI passed.

- **`cargo fmt --all` can format sibling repositories referenced by path**, changing another working tree.
- **Give each worktree its own `CARGO_TARGET_DIR`.** Shared targets can overwrite identically named crates while Cargo reports Fresh, causing tests/screenshots to use another worktree's binary. Check `df -h ~` before building and clean your own target with `cargo clean` when finished.
- **Version control only the changes you own.** Follow the applicable version-control tool workflow. Do not reset other branches or uncommitted work in a shared checkout. When a sibling repository drifts, inspect the authoritative dependency pin. Do not bypass it with temporary snapshots or path overrides.
- **A jsbsim-rs piston engine does not restart after a second `run_ic` on the same model**. `propulsion/set-running` is ineffective. Load a fresh model per flight-test point.
- **Spawn-time pitch.** `EngineStartMode::Running` runs JSBSim's engine steady-state solve without executing the FCS. FCS-governed propellers must retain the built-in governor, or they can spawn at fine pitch and taxi away.
- **JSBSim trim**, `do_trim(Full)`, does not converge with FCS-driven pitch, and the boost regulator's flat region gives a zero throttle-axis derivative. A failed trim does not corrupt state. Use a short closed-loop settling flight when a test needs a steady condition.
- **JSBSim treats full rich (φ = 1.3) as best-power mixture**, and fuel flow equals indicated power × `bsfc`. Fly and compare full-rich climb/fuel-consumption points using the handbook procedure. Raw readings from an unqualified model state cannot establish agreement.
- Positive JSBSim rudder turns the nose left. Positive nosewheel steering turns it right. The pedal-to-nosewheel linkage gain is −1.
- `cp` is an interactive alias on this machine. Use `\cp -f` when scripts must overwrite files.
