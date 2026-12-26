# 172P visual model

## Configuration and ownership

Both 172P liveries share the same 1982–1987 Cessna 172P Skyhawk II / Reims F172P
bare-wheel airframe.

- Default tail: **D-ECJB**, 1985 Reims/Cessna F172P Skyhawk II, c/n `F17202087`,
  Aero-Club Hamburg e.V. (Uetersen EDHE), flown by Mathias Rust to Moscow on
  28 May 1987 and preserved in its original paint at Deutsches Technikmuseum
  Berlin. Glossy **Vestal White** (`CES1054-C53`) base coat with wide
  **Midnight Navy** lower fuselage cheatline, dark cowl anti-glare top,
  matching glossy Midnight Navy spinner, narrow warm metallic **Harvest Gold**
  upper accent stripe framing a white upper cowl panel, Midnight Navy dorsal
  fin leading-edge sweep, horizontal West German **Bundesflagge** (`5:3`,
  strictly forward of the rudder hinge), 30 cm upright Vestal White DIN 1451 /
  LuftVZO `D-ECJB` registration inside the wide aft Midnight Navy band, and
  50 cm upright black DIN 1451 `D-ECJB` underwing registration on the lower
  port wing outboard of the lift strut.
- Second tail: **N53295**, 1982 Cessna 172P Skyhawk II scheme in glossy
  **Vestal White** with **Royal Blue** and **Sky Blue** cheatlines, sweeping
  Royal Blue & Sky Blue tail curves cleanly crossing the fin/rudder hinge seam,
  glossy Sky Blue spinner, and 12-inch (`0.3048 m`) aft-slanted FAA
  registration (`14 CFR 45.29`). *(Provenance note: FAA registry audit found
  `N53295` historically belonged to a 1979 Cessna 152 c/n `15283529`, while
  1982 Cessna 172P s/n `17274810` originally flew as `N53732` / `RP-C2035`.
  The simulator retains tail ID `n53295` for compatibility and anchors the
  stripe geometry and white-balanced Royal/Sky Blue palette directly to
  photographed Cessna 172P Skyhawk II `PH-SEL`.)*
- The generic BSD-3-Clause `usd/c172.usdc` stays shared with traffic and the
  172S and is never modified. The 172P variant mounts `usd/c172p_detail.usdc`
  as a sublayer of `usd/c172p_airframe.usda`; each tail root (`d_ecjb.usda`
  and `n53295.usda`) composes its livery layer and sets the engraved panel
  registration placard (`D-ECJB` / `N53295`).

## 1982–1987 C172P / Reims F172P cockpit and panel architecture

The 172P is powered by the carbureted 160 BHP Lycoming O-320-D2J (2,700 RPM
redline, Marvel-Schebler MA-4SPA carburetor, standard 21.5 US gal/side wing
tanks, 30° maximum Fowler-slotted flap travel introduced on the 172P). The
instrument panel represents a period-authentic 1982–1987 Skyhawk II analog
cockpit rather than a later fuel-injected 172S:

- **Shared instrument pack**: `instruments/ga-analog-six-pack/instruments.json`
  owns the twelve calibrated gauge cases, scales, units, and MS33558 typeface
  (0–3,500 RPM tachometer with 2,100–2,700 RPM green arc and 2,700 RPM redline
  matching the O-320-D2J). The [172P installation](analog_panel.json) adds
  layered Indicate plates (`pictorial-attitude` with 0.73 aperture,
  `slaved-hsi` on `NAV1`, `turn-coordinator`, plus `vor-ils` on `NAV1` and
  `vor-loc` on `NAV2`) for 15 live 3D dials and 4 live radio readouts.
- **1980s C172P powerplant and flap hardware**:
  - **Carburetor heat (`CARB HEAT`)** push-pull knob immediately left of the
    throttle (absent on the fuel-injected 172S).
  - **Manual engine primer (`PRIMER`)** knurled plunger beside the keyed
    magneto/starter switch on the lower-left subpanel.
  - **Throttle** (push-pull with knurled friction-lock nut, `throttle_left`)
    and **Mixture** (fluted red vernier push-pull knob, `mixture_left`).
  - **Split-flap preselector (`FLAPS 0 / 10 / 20 / 30`)**: white airfoil-shaped
    preselector lever in a four-detent notched quadrant reflecting the 172P's
    30° flap limit (`flap_selector`).
  - **Vintage 1980s avionics stack**: top audio panel with live O/M/I marker
    lamps and toggle selectors, twin live NAV/COM heads (`NAV1` / `NAV2`) with
    dual-concentric knurled MHz/kHz tuning knobs and transfer buttons, live ADF
    receiver, KT-76A / RT-359A transponder with a live window, four mechanical
    squawk selector knobs and reply jewel, and live DME below. The ADF drives the
    bearing pointer under the two course indicators.
  - **Center pedestal and floor**: sculpted trim pedestal with knurled elevator
    trim wheel and `ELEV TRIM` takeoff-band indicator (`trim_elevator`), floor
    rotary fuel selector (`LEFT / BOTH / RIGHT`), and handheld mic hanger.
- **Smooth glare shield and fascia curvature**: The upper panel arch, Royalite
  fascia, padded vinyl glare shield, and rolled front brow lip are faired via
  cubic Hermite interpolation to 65 spanwise stations (64 spanwise segments)
  and 12 chordwise stations along Y, eliminating polyline faceting while
  terminating cleanly at `Y = 0.868 m` inside the contoured windscreen sill so
  no geometry pierces the outer cowl apron.
- **Daylight interior adaptation and moulded grain**: `sim:enclosedCabin = true`
  enables interior indirect daylight adaptation while preserving direct-sun
  shadow maps. `sim:grainPitchM` supplies physical moulded grain on the painted
  panel, instrument insert, vinyl brow, oatmeal door trim, leather bolsters,
  woven fabric inserts, and control yokes; neutral clay staging clears
  `sim:grainPitchM` independently of material colour overrides. `sim:relief`
  gives the bolsters, tweed, belts, carpet and panel a finish of their own.
- **Padded seats**: the cushions share
  [`c172_upholstery.py`](../../tools/c172_upholstery.py) with the 172S. Vinyl
  bolsters and head ends surround a tweed centre in two channels, on the front
  seats and in both rear places. Their layout and colours are assumed, not
  taken from photographs of `D-ECJB` or `N53295`.
- **Scope limits**: Exact historical avionics serial fits for `D-ECJB` (as
  configured in May 1987) and `N53295` (factory 1982 delivery) are represented
  by a standard period Skyhawk II IFR trainer layout. Upholstery weaves,
  subpanel fastener placement, and non-animated switches/breakers are visual
  estimates. The shared `ga-analog-six-pack` fuel gauge displays a 28-gallon
  scale while the 172P JSBSim FDM carries standard 21.5-gallon tanks (20.0 gal
  usable each).

## 1982–1987 C172P photorealistic exterior assemblies

All former raw `Cube` / `Cylinder` / `Cone` / `Sphere` primitives have been
eliminated from `usd/c172p_airframe.usda` and replaced by photo-referenced
sculpted geometry in `usd/c172p_detail.usdc`:

- **Lycoming O-320-D2J cowling, carb-air scoop, and port exhaust**: Rounded
  cowl shoulders joining seamlessly at `Y = 1.754 m` (hugging both `D-ECJB`
  and `N53295` nose cheatlines), twin rolled D-shaped cooling ducts with shaded
  baffle walls and cylinder fins, centered chin carburetor-air induction scoop
  with dark filter louvre mesh, flush starboard upper-cowl oil-dipstick access
  door (3D recessed perimeter groove, bevelled bezel, inboard multi-knuckle
  piano hinge barrel, and recessed Camloc latch pocket), upper/lower cowl seams
  and Camloc fasteners, cowl grab handles, nose-belly fuel-strainer (gascolator)
  drain, O-320 crankcase breather stub and oil quick-drain boss, and a
  port-side beveled stainless O-320 exhaust stack with recessed heat shroud
  (distinct from the later IO-360 C172S starboard exhaust).
- **McCauley 1C160/DTM7557 75×57 propeller and spinner**: Mounted at POH
  station FS −38.4 (`Y = 2.08264 m`, `Z = 0.055 m`), 64-segment parabolic
  spinner (glossy Midnight Navy on `D-ECJB`, glossy Sky Blue on `N53295`, white
  on the bare airframe layer) with dark backing plate and 10 screws, two
  twisted satin-black blades with white safety tips on a 57-inch constant-pitch
  helix, and scaled 75-inch (`0.9525 m` radius) spinning disc.
- **Exterior PBR finish calibration (`c172p_airframe.usda`, `surfaces.py`)**:
  Overrides `MatWhitePaint` to glossy Vestal White aircraft polyurethane
  (linear `(0.89, 0.89, 0.875)`, `metallic = 0.02`, `roughness = 0.19`), binds
  `WingStruts` and `CabinDark` to `MatWhitePaint` (removing stale `c172.usdc`
  exhaust-steel and dark-slate fin artifacts), refines `MatCabinGlass`
  (`roughness = 0.045`, `opacity = 0.22`, `metallic = 0.0`), calibrates
  O-320 heat-tinted stainless `MatExhaustSteel` (`metallic = 0.84`,
  `roughness = 0.38`), and tunes bare 6.00-6/5.00-5 vulcanized `Tread`, cast
  magnesium-alloy `Forging`/`MatWheelAlloy`, mirror-chrome hydraulic oleo rod
  `Chrome` (`metallic = 0.96`, `roughness = 0.08`), and swept steel
  `MatBrakeSteel` rotors. `usd/c172.usdc` remains bit-for-bit untouched.
- **Bare 6.00-6 main and 5.00-5 nose landing gear**: Placed at exact POH
  stations (`FS -6.8` and `FS 58.2`, 65.0 in wheelbase, 50.25 in half-track,
  unloaded tire bottoms at `Z = -1.245 m` matching `fdm/c172p.xml` BOGEY
  contacts). Includes ribbed bare tires, dished split alloy wheel hubs with
  radial ventilation webs, flexing tubular main spring legs (`spring_left` /
  `spring_right`), rotating steel brake discs, non-spinning Cleveland hydraulic
  brake calipers with pistons, bleeders and fittings (`brake_left` /
  `brake_right`), telescoping white nose oleo barrel with pleated rubber
  firewall boot and retaining flange, wiper seal, chrome piston, cast-alloy
  nose fork (`nose_fork`) with machined steel tow-bar lugs, upper/lower scissor
  torque links, and horizontal hydraulic shimmy damper.
- **1980s antennas, lights, probes, fuel hardware, and control surfaces**:
  Skin-fitted twin swept VHF roof whips with flared bases and 4 flange screws,
  dorsal stainless ELT whip on contoured teardrop base, fixed-fin VOR V-dipole
  with side boots and ferrules, sculpted belly transponder airfoil blade and
  streamlined marker-beacon canoe, aerodynamic wingtip nav/strobe housings and
  lenses, recessed left-wing landing/taxi light bay with twin chrome parabolic
  reflectors and clear acrylic cover, left & right wing-root fresh-air intake
  scoops, stall-warning inlet and vane, heated L-shaped pitot mast and stepped
  chrome probe mounted cleanly outboard of the left lift-strut cuff
  (`x = -2.685 m`, aligned with `syspack.json` `pitot_body_m`), curved
  brushed-aluminum left-wing fuel tank vent tube tucked behind the left
  lift-strut cuff, historically authentic 3-point carbureted C172P fuel drains
  (wing-root quick-drain sump under each wing + nose-belly gascolator drain),
  unpainted aluminum 1980s Cessna umbrella vented fuel caps (`C156003-0101`)
  with grounding jack holes, streamlined lift struts with flared cuffs and
  outboard bolted tie-down eyes, aft tailcone belly tie-down ring, exposed
  slotted-flap track rails and roller carriages (2 per flap), aileron/elevator/
  rudder hinge brackets and horns, elevator & rudder mass-balance horns,
  lower-rudder ground-adjustable trim tab, horizontal-stabilizer root fairing
  fillets, wing panel seams/inspection covers, chordwise flap/aileron pressings,
  sculpted static discharger wicks seated on trailing edges, rudder tail-light
  fairing, and a genuine cut-out trapezoidal bay in `Elevator/Surface` housing
  an articulated sculpted right-elevator `TrimTab` (`2.5 mm` gap, pressed ribs,
  swept piano hinge, underside horn/clevis/pushrod, driven via `sim:control0`
  `trim_elevator`).

## References and provenance

Reference documents and archival photographs are external references only; no
photographs, traced logos, or photo textures enter the package.

| Source | Applicability and features used |
|---|---|
| Cessna 172P Skyhawk Information Manual (`D1220-13PH`, 1982), Fig. 1-1, Sec. 6 Equipment List, Sec. 7 Fig. 7-1 | 65.0 in wheelbase (nose FS −6.8, main FS 58.2), LEMAC FS 25.90, McCauley 75×57 prop arm FS −38.4, 160 BHP O-320-D2J, 30° max flap selector, carb heat left of throttle, manual primer beside ignition, standard Skyhawk II panel zones and placards. |
| FAA TCDS `3A12` (Model 172P) & EASA/DGAC TCDS `A4EU` (Reims F172P) | 2,400 lb MTOW, Lycoming O-320-D2J (2,700 RPM max), McCauley 1C160/DTM7557 75 in diameter / 57 in pitch, static RPM 2,280–2,400 RPM. |
| Lycoming O-320 Operator's Manual (`60297-30`) | 160 BHP sea-level full-throttle rating at 2,700 RPM, carbureted MA-4SPA induction, primer and carb-heat operating notes. |
| `D-ECJB` archival museum photos (Deutsches Technikmuseum Berlin): [`PP1311945829.jpg`](https://commons.wikimedia.org/wiki/File:Reims-Cessna_F172P_Skyhawk_Private,_Berlin,_Technik_Museum,_Germany_PP1311945829.jpg) (2011-07-27, GFDL 1.2), [`ID_005527.jpg`](https://commons.wikimedia.org/wiki/File:Cessna_F172P_Skyhawk_II_(cn_2087,_D-ECJB)_2012-01-26_Andre_Gerwing_Collection_ID_005527.jpg) & [`ID_005528.jpg`](https://commons.wikimedia.org/wiki/File:Cessna_F172P_Skyhawk_II_(c-n_2087,_D-ECJB)_2012-01-26_Andre_Gerwing_Collection_ID_005528.jpg) (2012-01-26, CC BY-SA 4.0), [`33792333050.jpg`](https://commons.wikimedia.org/wiki/File:Mathias_Rust_Cessna_172_(33792333050).jpg) / [`34019399252.jpg`](https://commons.wikimedia.org/wiki/File:Mathias_Rust_Cessna_172_(34019399252).jpg) / [`34136330796.jpg`](https://commons.wikimedia.org/wiki/File:Mathias_Rust_Cessna_172_(34136330796)_(2).jpg) (2017-04-18, CC BY 2.0), [`Cessna_172_D-ECJB_of_Mathias_Rust.jpg`](https://commons.wikimedia.org/wiki/File:Cessna_172_D-ECJB_of_Mathias_Rust.jpg) (2010-12-30, CC BY 2.0) | Verified `D-ECJB` (`F17202087`, built 1985) Vestal White (`CES1054-C53`) + glossy Midnight Navy (WB linear approx. `0.014, 0.018, 0.028`) + metallic Harvest Gold (WB linear approx. `0.48, 0.31, 0.10`) scheme; 4 pixel anchors on `PP1311945829.jpg` (`1200×800`: spinner `(1165,456)`, beacon `(180,207)`, rudder top-aft `(126,224)`, windscreen base `(870,382)`); white upright DIN 1451 `D-ECJB` inside wide aft Midnight Navy band; black 50 cm underwing `D-ECJB` on lower port wing; horizontal `5:3` Bundesflagge forward of rudder hinge; glossy Midnight Navy spinner; white lift struts & gear legs; bare 6.00-6/5.00-5 tires; white prop tips. *(Scope note: `D-ECJB` carries twin nose-cowl landing lights, while the shared 172P exterior detail mesh models the 1985+ left-wing leading-edge light bay; the peeled Aero-Club Hamburg circular tail decal and Cessna soaring-hawk graphic are omitted per no-traced-logos policy.)* |
| 1982 Cessna 172P Skyhawk II Royal/Sky Blue photo anchors: [`Aeroview_AN1326638.jpg`](https://commons.wikimedia.org/wiki/File:Cessna_172P_Skyhawk_II,_Aeroview_AN1326638.jpg) (`PH-SEL`, 2008-02-03, GFDL 1.2, `1280×890` profile); cross-checked with [`OH-CMP_01.jpg`](https://commons.wikimedia.org/wiki/File:Cessna_172P_Skyhawk_II_(OH-CMP)_01.jpg) (c/n `17274422`, 2021-03-10, CC BY-SA 4.0) & [`N5459K.jpg`](https://commons.wikimedia.org/wiki/File:Cessna_172P_Skyhawk_P_II_(N5459K,_cn_17274125)_(4-20-2023).jpg) (2023-04-20, CC BY-SA 4.0) | Anchored `N53295` Royal Blue (WB linear approx. `0.018, 0.052, 0.175`) and Sky Blue (WB linear approx. `0.055, 0.220, 0.490`) fuselage cheatlines, Sky Blue upper cowl/spinner, and sweeping Royal/Sky Blue fin curves cleanly crossing the fin/rudder hinge seam; 4 pixel anchors on `Aeroview_AN1326638.jpg` (`1280×890`: spinner `(1140,406)`, beacon `(149,234)`, rudder top-aft `(75,248)`, windscreen base `(902,360)`, similarity fit `0.00798 m/px`, `−0.34°`, `0.156 m` RMS). Cockpit details cross-checked against 1982–1986 Skyhawk II reference interiors. |

## Datums and checks

The USD frame is `+X` starboard, `+Y` forward, `+Z` up in metres. The JSBSim
flight model (`fdm/c172p.xml`) uses structural inches aft (`FS + 78.8787`),
right, and up.

| Element | Source and position |
|---|---|
| Wing datum (LEMAC) | FS 25.90 at `Y = 0.44942 m` on the unswept leading edge (`wing_structure`), fixing the firewall datum at `Y = 1.10728 m`. |
| Propeller disc | FS −38.4 (`Y = 2.08264 m`, thrust `Z = 0.055 m`), McCauley 1C160/DTM7557 75×57 in (`0.9525 m` radius). |
| Axles | FS −6.8 and 58.2 (65.0 in wheelbase), half-track 50.25 in (`1.27635 m`), unloaded tyre bottoms at `Z = -1.245 m`. |
| Pilot eye | Model `(-0.260000, 0.106175, 0.513205) m`, shared across the C172 family camera contract. |

## Rebuild and inspect a change

Work from the Simulate repository root with `export CARGO_TARGET_DIR="$PWD/target"`:

```sh
set -e
export PYTHONDONTWRITEBYTECODE=1
export CARGO_TARGET_DIR="$PWD/target"
mkdir -p target
d=$(mktemp -d "$PWD/target/c172p-check.XXXXXX")
mkdir "$d/candidate"
cp -R vehicles/c172p/. "$d/candidate"
uv run --script vehicles/c172p/tools/build_detail.py "$d/candidate/usd/c172p_detail.usdc"
python3 vehicles/tools/syspack_rehash.py "$d/candidate"
uv run --script vehicles/c172p/tools/check_detail.py "$d/candidate" --clay "$d/clay"
uv run --script vehicles/c172p/tools/check_canopy.py "$d/candidate"

for pkg in clay candidate
do
  for tail in d-ecjb n53295
  do
    SIMULATE_C172P_PACKAGE="$d/$pkg" SIMULATE_C172P_TAIL="$tail" \
      SIMULATE_VERIFY_OUT="$d/$pkg-$tail" cargo test -p simulate-app \
      --bin simulate-app render_c172p_detail -- --ignored
  done
done
```

After visual review of both tails in neutral clay and lit PBR, copy the approved
`c172p_detail.usdc` into `vehicles/c172p/usd/c172p_detail.usdc`, rehash with
`python3 vehicles/tools/syspack_rehash.py vehicles/c172p`, verify
`python3 vehicles/tools/syspack_rehash.py --check`, and rebake `d_ecjb.ao` and `d_ecjb.light` via
`cargo test -p sim-maplibre --lib regenerate_light_tables -- --ignored` upon
landing on `main`.
