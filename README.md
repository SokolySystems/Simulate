# Simulate

> [!WARNING]
> Work in progress. APIs, file formats, and vehicle packages change without
> notice, and nothing here is fit for real-world flight or navigation use.

Simulate is a deterministic 6-DoF flight and spaceflight simulator in Rust. One
code base runs natively (Metal, Vulkan, DX12) and in the browser (WebGPU, with a
WebGL2 fallback). It has two front ends. `simulate-app` is an interactive
cockpit. `ironbird` is a headless bench that flies vehicle packages against
flight controllers: Aviate in-process, or PX4 and Betaflight SITL over sockets.
Everything steps on one integer master clock, so scripted and lockstep runs replay
bit for bit.

## Prerequisites

- The Rust toolchain named in `rust-toolchain.toml`.
- Network access to GitHub on the first build: the sibling repositories
  (Navigate, Indicate, Aviate, and the others in `Cargo.toml`) are git
  dependencies pinned to a commit `rev`, and Cargo fetches them itself.
  [Getting Started](book/src/getting-started.md) covers building against local
  checkouts of them instead.
- For the browser build: [trunk](https://trunkrs.dev) and the
  `wasm32-unknown-unknown` target.

## Quick start

```sh
cargo run -p simulate-app --release                      # desktop cockpit
SIMULATE_OFFLINE_SCENERY=1 cargo run -p simulate-app --release   # no network
cargo run --release -p ironbird -- --mode tier0-c172 --duration-s 30   # headless Aviate loop
cargo run --release -p link-replay -- --preset zaragoza --duration-s 60   # native link flight
cargo run --locked -p sim-airspace --example airspace     # offline NY/NJ pad experiment
(cd apps/simulate-app && trunk serve --release)          # browser
```

Press `Esc` in the cockpit to open the Flight Hub. There you can pick an
aircraft, an aerodrome, a scenario, and your controls, and rewind the flight.

Open **Weather** in the Flight Hub to select a preset or turn on **LIVE WX**.
Live weather uses the nearest recent [Aviation Weather Center METAR](https://aviationweather.gov/data/api/)
at the simulated aircraft. For a repeatable flight, select **SYNTH AWC/NWP**
or one of the [weather showcases](book/src/weather-system.md).

```sh
cargo run -p simulate-app --release -- --live-wx
cargo run -p simulate-app --release -- --weather-showcase hurricane-eye
cargo run -p simulate-app --release -- --weather-preset hurricane
cargo run -p simulate-app --release -- --flock-demo
cargo run -p simulate-app --release -- --render-flock-videos videos
```

## Workspace

| Package | Path | Role |
|---|---|---|
| `sim-spacetime` | `crates/sim-spacetime` | Clock, time scales, frames, and trajectory contracts shared by the spaceflight crates |
| `sim-orbital` | `crates/sim-orbital` | Multi-body orbital dynamics, ephemerides, and spaceflight GNC |
| `sim-rpo` | `crates/sim-rpo` | Autonomous rendezvous and docking (AR&D) LVLH/CW guidance, safety-corridor controller, and reusable OpenUSD docking ports |
| `sim-analysis-contract` | `crates/sim-analysis-contract` | Versioned analysis request and result types |
| `sim-analysis` | `crates/sim-analysis` | Geometric relations, constraints, and access windows |
| `sim-mission` | `crates/sim-mission` | Spaceflight mission plans and segment propagation |
| `ccsds-ndm` | `crates/ccsds-ndm` | Standalone CCSDS Navigation Data Message reader and writer (OEM, OPM, OMM in KVN, XML, and JSON OMM) |
| `sim-universe` | `crates/sim-universe` | Vessels on one clock across flight and orbital tiers, and the handoff between them |
| `spice-kernels` | `crates/spice-kernels` | Standalone NAIF SPICE binary kernel writer, reader, and evaluator; depends on no other workspace crate |
| `sim-geo` | `crates/sim-geo` | WGS84 and lunar geodesy, local frames, floating origin, pinhole intrinsics |
| `sim-atmosphere` | `crates/sim-atmosphere` | Atmosphere and cloud fields |
| `sim-weather` | `crates/sim-weather` | 4D atmospheric weather world, offline AWC/NOTAM/NEXRAD/NWP schemas, storms, wind triangle, and planetary atmospheres |
| `sim-bodies` | `crates/sim-bodies` | Body catalog and the gravity and magnetic truth fields every tier reads |
| `sim-core` | `crates/sim-core` | Master clock, the `Block` contract, vehicle state, rigid-body and JSBSim dynamics, XIL bridges |
| `sim-devices` | `crates/sim-devices` | Sensor and bus models (IMU, barometer, ARINC 429) |
| `sim-flock` | `crates/sim-flock` | Deterministic bio-inspired bird flocking and fish schooling models (StarDisplay, ISM, Couzin 3-zone, predator evasion, hydrodynamic burst-and-coast) |
| `sim-xil` | `crates/sim-xil` | External SITL/HITL wire protocols: MAVLink v2 HIL and Betaflight SITL |
| `sim-pack` | `crates/sim-pack` | Binds verified vehicle packages to the simulator; calibration and performance estimation |
| `sim-glass` | `crates/sim-glass` | Touch display units: anti-aliased lettering, widgets, touch gestures and map windows, drawn as Indicate scenes |
| `sim3x` | `crates/sim3x` | Sim3X integrated flight deck: the pages and touch controls of its 10.6-inch display, drawn from a copy of the avionics |
| `sim3x-avionics` | `crates/sim3x-avionics` | The avionics of Sim3X: flight plan, navigation, flight director, engine monitor and alerts, without a display, a clock or an operating system |
| `sim3x-sound` | `crates/sim3x-sound` | The voices and tones of Sim3X, worked out without a recording: a formant speech synthesizer, the alert tones, and what is heard first |
| `sim-input` | `crates/sim-input` | Gamepad, joystick, and yoke mapping |
| `sim-link` | `crates/sim-link` | The shareable simulation link: one URL fragment describing a navigation simulation, decoded and encoded with typed refusals |
| `sim-scenery` | `crates/sim-scenery` | Elevation, imagery, and airport data |
| `sim-render` | `crates/sim-render` | wgpu renderer and offscreen sensor apertures |
| `sim-scenario` | `crates/sim-scenario` | Deterministic scripted scenarios and the simulation supervisor |
| `sim-airspace` | `crates/sim-airspace` | [Forkable multi-aircraft research testbed](book/src/airspace.md) with shared pads, policy rollouts and replay |
| `sim-oms` | `crates/sim-oms` | [OMS Standard v2.5 state machines, UCI contracts, CAL bus, VCRM, and hardware-resource fabric](book/src/oms-and-hardware-fabric.md) |
| `sim-emso` | `crates/sim-emso` | Sans-IO radar, ESM, jamming, SAIF aperture arbitration, and GNSS impairment hooks |
| `sim-effects` | `crates/sim-effects` | Deterministic engagement kinematics, subsystem damage mapped to OMS state machines, and BDA reports |
| `sim-logistics` | `crates/sim-logistics` | Sans-IO fuel, battery, ordnance, electrical power, and thermal-budget resource ledger |
| `sim-apollo` | `vehicles/apollo-11` | Apollo 11 LM and CSM packages and their sensors |
| `sim-hst` | `vehicles/hst` | Post-SM4 Hubble Space Telescope package and Soft Capture Mechanism (`SCM`) |
| `sim-p38g` | `vehicles/p38g` | Lockheed P-38G Lightning package |
| `sim-raketa` | `vehicles/raketa` | Raketa test rocket |
| `sim-x500` | `vehicles/x500` | Holybro X500 V2 quadrotor package with a three-axis gimbal |
| `sim-aviate` | `adapters/sim-aviate` | Aviate flight controller, in-process (Tier 0) and shared-memory (Tier 1) |
| `sim-chain-trial` | `adapters/sim-chain-trial` | A navigation trial on the vehicle's own control chain, stepped by its host: Navigate's sets navigate on the devices the flight controller reads |
| `sim-flight-chain` | `adapters/sim-flight-chain` | The vehicle's own control chain: Pilotage's host core commands the Aviate flight controller of a simulated C172 in MAVLink |
| `flightdeck-briefing` | `flightdeck/crates/flightdeck-briefing` | Deterministic NGB weather briefing parser, §5.7 severity grader, runway/GeoJSON anchoring, and tour validation |
| `aircraft-registry` | `flightdeck/crates/aircraft-registry` | Aircraft tail-number prefix classification (US N-numbers, German civil/Bundeswehr, ICAO Annex 7) and FAA registry parsing |
| `icao-fpl` | `flightdeck/crates/icao-fpl` | Standalone AGPL-3.0-or-later ICAO flight plan model, user-bound pilot/vehicle store, lifecycle state machine, exchange codecs, and headless EFB ViewModels |
| `flightdeck-link` | `flightdeck/crates/flightdeck-link` | Garmin Connext, GDL-90, ForeFlight UDP/TCP panel links, multi-body geodesy/sky, and world-surveillance traffic fusion |
| `flightdeck-map` | `flightdeck/crates/flightdeck-map` | EFB aeronautical navdata symbology, SDF sprites, runway GeoJSON/markings, 3D airspace extrusion, terrain overlays, and route editing |
| `flightdeck-notam` | `flightdeck/crates/flightdeck-notam` | Pure-Rust NOTAM/TFR/Briefing deduplication, multi-source fusion, tombstones, sync planner, and 2D/3D projections |
| `flightdeck-pilotage` | `flightdeck/crates/flightdeck-pilotage` | Thin EFB-to-Pilotage GCS adapter for multi-vehicle monitoring and fenced single-vehicle control leases |
| `flightdeck-store` | `flightdeck/crates/flightdeck-store` | Unified cross-platform ACID persistence (`redb` on native, memory/snapshot on WASM) for EFB caches and Loro-ready user data |
| `flightdeck-core` | `flightdeck/crates/flightdeck-core` | FlightDeck EFB/SVS runtime session, sensor fusion, KML replay, Indicate HWD/HUD/panels, and FDKF/FDKG wire codecs |
| `sim-glass-link` | `adapters/sim-glass-link` | Shows the panels of a running simulator on other devices of the network and brings back what is done on them |
| `sim-glass-maps` | `adapters/sim-glass-maps` | Draws the maps a display unit asks for with the map engine: a moving map from above and terrain through the windscreen, one texture per map |
| `sim-glass-view` | `adapters/sim-glass-view` | Draws a touch display unit's frame on the GPU: map pictures beneath, scenes above, one texture per unit |
| `sim-indicate` | `adapters/sim-indicate` | Indicate instruments, PFD/HSI, and HUD |
| `sim-link-host` | `adapters/sim-link-host` | Hosts a simulation link: maps it to the trial request, summarises the plan with the Sun along the route, words it for a page or a terminal |
| `sim-maplibre` | `adapters/sim-maplibre` | `maplibre-rs` out-the-window scene and instrument maps |
| `sim-navdata` | `adapters/sim-navdata` | Host side of Navigate's data ports: tile sources, persistent tile cache, package plan and budget, prefetch with progress, sealing through Navigate's `prepare`; browser fetch and OPFS bindings |
| `sim-navigate` | `adapters/sim-navigate` | Navigate visual navigation and fusion |
| `sim-pilotage` | `adapters/sim-pilotage` | Pilotage vehicle and camera bridge |
| `sim3x-aircraft` | `adapters/sim3x-aircraft` | Installs the Sim3X flight deck in a simulated aircraft: sensors, engine probes and radio receivers into the avionics, the flight director's attitude into the flight controller's servos |
| `sim3x-flightgear` | `adapters/sim3x-flightgear` | Installs the Sim3X flight deck in an aircraft FlightGear flies: its properties into the avionics, the servos and radio settings back; `flightgear` holds the protocol files, named to FlightGear with `--data` |
| `sim3x-navdata` | `adapters/sim3x-navdata` | Navigation database of the Sim3X flight deck: the embedded airports with the compiled FAA waypoint, procedure and airspace packs, obstacles, terrain and magnetic variation behind `sim3x-avionics`'s `NavDb` |
| `sim3x-panel` | `adapters/sim3x-panel` | The Sim3X panel for a window: display, bezel and mode controller with their maps, worked by touch, in the simulator and on other devices |
| `sim3x-speaker` | `adapters/sim3x-speaker` | Plays `sim3x-sound` on the system's sound device, in step with the avionics it is shown |
| `ironbird` | `apps/ironbird` | Headless XIL, calibration, and design-estimation runner |
| `link-replay` | `apps/link-replay` | Native headless simulation-link runner with persistent tile cache, offscreen wgpu terrain camera, and NEES/RNP telemetry recorder |
| `nav-trial` | `apps/nav-trial` | Headless route navigation trial: Navigate's filter scored per sensor set |
| `sim3x-display` | `apps/sim3x-display` | The Sim3X panel on a tablet or a screen of its own, beside the simulator or flying its demonstration; `ios/install-device.sh` puts it on an iPad or an iPhone |
| `simulate-app` | `apps/simulate-app` | Interactive cockpit for desktop and browser |
| `wargame-harness` | `apps/wargame-harness` | Pure-Rust OMS VCRM checker, hardware-fabric benchmark, and multi-branch deterministic rollout harness |

The [FlightDeck C bridge](flightdeck/crates/flightdeck-ffi) uses
[`aircraft-registry`](flightdeck/crates/aircraft-registry) to classify aircraft
registrations offline and parse FAA registry responses.

The independent [`sim-py` workspace](adapters/sim-py/README.md) exposes the same
airspace engine and training windows to Python.

`vehicles/c172s` and `vehicles/c172p` are data-only packages with no crates of
their own. A vehicle package is a `syspack`: a `syspack.json` manifest plus the
assets it lists with their SHA-256 and size, and one that does not verify will
not load.

## Documentation

The book in `book/` is the user guide and engineering manual. Build or serve it
with `mdbook build book` or `mdbook serve book`. `scripts/ci.sh` runs every gate:
formatting, Clippy, tests, docs, release build, web bundle, book, and the
`scripts/check-*.sh` structure checks. `scripts/check-docs.sh` among them keeps
this README and the book consistent with the code.
