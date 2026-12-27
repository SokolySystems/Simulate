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
- `protoc`, the Protocol Buffers compiler.
- Network access to GitHub on the first build: the sibling repositories
  (Navigate, Indicate, Aviate, and the others in `Cargo.toml`) are git
  dependencies pinned to a commit `rev`, and Cargo fetches them itself.
  [Getting Started](book/src/getting-started.md) covers building against local
  checkouts of them instead.
- For the browser build and `scripts/ci.sh`: [trunk](https://trunkrs.dev) and the
  `wasm32-unknown-unknown` target.
- For the browser build and the scripts in `scripts/`: Python 3.11 or later, as
  `python3`.

On Windows, first [install what the build needs](book/src/getting-started.md#windows).
Then run the commands in this README and in the book in Git Bash.

## Quick start

```sh
cargo run -p simulate --release                          # desktop cockpit, with avionics
cargo run -p simulate-app --release                      # the same without them, quicker to build
SIMULATE_OFFLINE_SCENERY=1 cargo run -p simulate-app --release   # no network
cargo run --release -p ironbird -- --mode tier0-c172 --duration-s 30   # headless Aviate loop
cargo run --release -p link-replay -- --preset zaragoza --duration-s 60   # native link flight
cargo run --locked -p sim-airspace --example airspace     # offline NY/NJ pad experiment
(cd apps/simulate-app && trunk serve --release)          # browser
```

`simulate` is `simulate-app` with the avionics of
[Sim1000](https://github.com/SokolySystems/Sim1000),
[Sim3X](https://github.com/luofang34/Sim3X) and
[Sim5000](https://github.com/luofang34/Sim5000) installed. The hangar in the Flight Hub
names them beside the aircraft that has them. It takes the same options.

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
cargo run -p simulate-app --release -- --render-hurricane-mission film --vehicle wp3d   # needs ffmpeg
cargo run -p simulate-app --release -- --flock-demo
cargo run -p simulate-app --release -- --render-flock-videos videos
cargo run -p simulate-app --release -- --flock-mission-clips clips
cargo run -p simulate-app --release -- --flock-bridge                 # HTTP/JSON on 127.0.0.1:17420
cargo run -p simulate-app --release -- --flock-bridge-stdio           # one JSON command per line
```

The flock bridge has no login. It answers programs and pages on this machine only, and writes
key clips to `SIMULATE_FLOCK_CLIP_DIR`, or to the system's temporary folder if that is not set.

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
| `great-circle` | `crates/great-circle` | Distance, course, destination, and offset from a leg on a sphere, for the simulator and the flight deck |
| `sim-atmosphere` | `crates/sim-atmosphere` | Atmosphere and cloud fields |
| `sim-avionics-bay` | `crates/sim-avionics-bay` | Where avionics are installed in an aircraft: what a set reads, what it asks of the servos and what it shares with the cockpit |
| `sim-aircraft-systems` | `crates/sim-aircraft-systems` | Where an aircraft's own systems are installed: the inventory of its cockpit, what its systems read and state at a step, and its checklists |
| `sim-cockpit-3d` | `crates/sim-cockpit-3d` | A cockpit worked in three dimensions, without graphics: which control a ray from the pointer meets, what press, drag and wheel ask of it, and where each moving part stands |
| `sim-cockpit-page` | `crates/sim-cockpit-page` | Every panel of an aircraft's cockpit as a flat page: its layout and drawing, mouse and fingers as crew actions, checklists, and an automatic crew that runs a checklist with the same hands |
| `sim-weather` | `crates/sim-weather` | 4D atmospheric weather world, offline AWC/NOTAM/NEXRAD/NWP schemas, storms, wind triangle, and planetary atmospheres |
| `sim-bodies` | `crates/sim-bodies` | Body catalog and the gravity and magnetic truth fields every tier reads |
| `sim-core` | `crates/sim-core` | Master clock, the `Block` contract, vehicle state, rigid-body and JSBSim dynamics, XIL bridges |
| `sim-devices` | `crates/sim-devices` | Sensor and bus models (IMU, barometer, ARINC 429) |
| `sim-flock` | `crates/sim-flock` | Deterministic bio-inspired bird flocking and fish schooling models (StarDisplay, ISM, Couzin 3-zone, predator evasion, hydrodynamic burst-and-coast) |
| `sim-xil` | `crates/sim-xil` | External SITL/HITL wire protocols: MAVLink v2 HIL and Betaflight SITL |
| `sim-pack` | `crates/sim-pack` | Binds verified vehicle packages to the simulator; calibration and performance estimation |
| `sim-input` | `crates/sim-input` | Gamepad, joystick, and yoke mapping |
| `sim-link` | `crates/sim-link` | The shareable simulation link: one URL fragment describing a navigation simulation, decoded and encoded with typed refusals |
| `sim-scenery` | `crates/sim-scenery` | Elevation, imagery, and airport data |
| `sim-render` | `crates/sim-render` | wgpu renderer and offscreen sensor apertures |
| `sim-scenario` | `crates/sim-scenario` | Deterministic scripted scenarios and the simulation supervisor |
| `sim-airspace` | `crates/sim-airspace` | [Forkable multi-aircraft research testbed](book/src/airspace.md) with shared pads, policy rollouts and replay |
| `sim-oms` | `crates/sim-oms` | [OMS Standard v2.5 state machines, UCI contracts, CAL bus, VCRM, and hardware-resource fabric](book/src/oms-and-hardware-fabric.md) |
| `sim-rf` | `crates/sim-rf` | Radio physics every set shares: antennas, paths over a bent Earth, rain, sea and land echoes, receiver noise, interference emitters, and passive direction finding / triangulation |
| `sim-radar` | `crates/sim-radar` | Airborne radars: rain, sea and terrain echoes painted one ray at a time, wind from a two-beam tail Doppler radar, the screens that show them, and a radio altimeter |
| `sim-navaids` | `crates/sim-navaids` | Navigation receivers: VOR, localizer, glide slope, DME, direction finder and marker beacons, over real terrain and a fixed list of stations |
| `sim-transponder` | `crates/sim-transponder` | Radars that interrogate, the transponder that answers them, and the receiver that hears the positions other aircraft broadcast |
| `sim-gnss` | `crates/sim-gnss` | Satellite navigation receiver tracking the published 27 GPS slots under interference, with loss, reacquisition, accuracy and protection limits |
| `sim-emso` | `crates/sim-emso` | Sans-IO radar, ESM, jamming, SAIF aperture arbitration, and GNSS impairment hooks |
| `sim-effects` | `crates/sim-effects` | Deterministic engagement kinematics, subsystem damage mapped to OMS state machines, and BDA reports |
| `sim-logistics` | `crates/sim-logistics` | Sans-IO fuel, battery, ordnance, electrical power, and thermal-budget resource ledger |
| `sim-apollo` | `vehicles/apollo-11` | Apollo 11 LM and CSM packages and their sensors |
| `sim-hst` | `vehicles/hst` | Post-SM4 Hubble Space Telescope package and Soft Capture Mechanism (`SCM`) |
| `sim-p38g` | `vehicles/p38g` | Lockheed P-38G Lightning package |
| `sim-wp3d` | `vehicles/wp3d` | Lockheed WP-3D Orion hurricane hunter package (NOAA N42RF and N43RF) |
| `sim-raketa` | `vehicles/raketa` | Raketa test rocket |
| `sim-x500` | `vehicles/x500` | Holybro X500 V2 quadrotor package with a three-axis gimbal |
| `sim-aviate` | `adapters/sim-aviate` | Aviate flight controller, in-process (Tier 0) and shared-memory (Tier 1) |
| `sim-avionics-panel` | `adapters/sim-avionics-panel` | What a maker's avionics implement to be seen and worked in the cockpit, without the app itself; maps of their own are the feature `maps` |
| `sim-chain-trial` | `adapters/sim-chain-trial` | A navigation trial on the vehicle's own control chain, stepped by its host: Navigate's sets navigate on the devices the flight controller reads |
| `sim-flight-chain` | `adapters/sim-flight-chain` | The vehicle's own control chain: Pilotage's host core commands the Aviate flight controller of a simulated C172 in MAVLink |
| `flightdeck-briefing` | `flightdeck/crates/flightdeck-briefing` | Deterministic NGB weather briefing parser, §5.7 severity grader, runway/GeoJSON anchoring, and tour validation |
| `aircraft-registry` | `flightdeck/crates/aircraft-registry` | Aircraft tail-number prefix classification (US N-numbers, German civil/Bundeswehr, ICAO Annex 7) and FAA registry parsing |
| `icao-fpl` | `flightdeck/crates/icao-fpl` | Standalone AGPL-3.0-or-later ICAO flight plan model, user-bound pilot/vehicle store, lifecycle state machine, exchange codecs, and headless EFB ViewModels |
| `flightdeck-link` | `flightdeck/crates/flightdeck-link` | Garmin Connext, GDL-90, ForeFlight UDP/TCP panel links, the sky over a planetary body, and world-surveillance traffic fusion |
| `flightdeck-map` | `flightdeck/crates/flightdeck-map` | EFB aeronautical navdata symbology, SDF sprites, runway GeoJSON/markings, 3D airspace extrusion, terrain overlays, and route editing |
| `flightdeck-ownship` | `flightdeck/crates/flightdeck-ownship` | The planet under the aircraft, the state of the own ship over it, and the error type of the flight deck crates |
| `flightdeck-notam` | `flightdeck/crates/flightdeck-notam` | Pure-Rust NOTAM/TFR/Briefing deduplication, multi-source fusion, tombstones, sync planner, and 2D/3D projections |
| `flightdeck-pilotage` | `flightdeck/crates/flightdeck-pilotage` | Thin EFB-to-Pilotage GCS adapter for multi-vehicle monitoring and fenced single-vehicle control leases |
| `flightdeck-planning` | `flightdeck/crates/flightdeck-planning` | Preflight planning: winds aloft from GRIB2, wind-corrected nav log and fuel, terminal forecasts and advisories at ETA, airspace and terrain checks, and weather requests |
| `flightdeck-store` | `flightdeck/crates/flightdeck-store` | Unified cross-platform ACID persistence (`redb` on native, memory/snapshot on WASM) for EFB caches and Loro-ready user data |
| `flightdeck-core` | `flightdeck/crates/flightdeck-core` | FlightDeck EFB/SVS runtime session, sensor fusion, KML replay, Indicate HWD/HUD/panels, and FDKF/FDKG wire codecs |
| `sim-indicate` | `adapters/sim-indicate` | Indicate instruments, PFD/HSI, and HUD |
| `sim-link-host` | `adapters/sim-link-host` | Hosts a simulation link: maps it to the trial request, summarises the plan with the Sun along the route, words it for a page or a terminal |
| `sim-maplibre` | `adapters/sim-maplibre` | `maplibre-rs` out-the-window scene and instrument maps |
| `sim-navdata` | `adapters/sim-navdata` | Host side of Navigate's data ports: tile sources, persistent tile cache, package plan and budget, prefetch with progress, sealing through Navigate's `prepare`; browser fetch and OPFS bindings |
| `sim-navigate` | `adapters/sim-navigate` | Navigate visual navigation and fusion |
| `sim-pilotage` | `adapters/sim-pilotage` | Pilotage vehicle and camera bridge |
| `ironbird` | `apps/ironbird` | Headless XIL, calibration, and design-estimation runner |
| `link-replay` | `apps/link-replay` | Native headless simulation-link runner with persistent tile cache, offscreen wgpu terrain camera, and NEES/RNP telemetry recorder |
| `nav-trial` | `apps/nav-trial` | Headless route navigation trial: Navigate's filter scored per sensor set |
| `simulate` | `apps/simulate` | The desktop cockpit with the avionics of Sim1000, Sim3X and Sim5000 in their aircraft |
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
