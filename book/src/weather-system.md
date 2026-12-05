# Atmospheric & Weather System

Simulate implements a deterministic 4D spatial-temporal atmospheric and weather engine centered on `sim-weather` (`crates/sim-weather`) and `sim-atmosphere` (`crates/sim-atmosphere`). It models real-time evolving and operator-controllable meteorology offline inside the simulator—with zero live HTTP requests—while carrying typed ingestion contracts prepared for an external weather-gateway server.

## 1. Architecture & 4D Atmospheric Engine

`WeatherWorld` (`crates/sim-weather/src/lib.rs`) implements both `AtmosphereField` and `CloudField` for Earth (and `PlanetaryAtmosphereSpec` for non-Earth bodies such as Mars, Venus, and Titan):

- **4D Spatial-Temporal Synthesis**: Temperature, dewpoint, QNH/sea-level pressure, hypsometric geopotential, pressure/density altitude, ISA deviation, 3D winds aloft, gusts, visibility, precipitation phase/rate, NEXRAD reflectivity (`dBZ`), lightning strike cells, and up to four distinct cloud layers (`CloudField::sample_layers`) vary continuously with latitude, longitude, MSL altitude, and UTC time.
- **Convective & Mesoscale Hazard Kernels**: Dedicated analytical kernels model single-cell and multicell thunderstorms, wet and dry microbursts (radial outflow + downburst core), squall lines, tropical cyclones/hurricanes (eyewall + spiral rainbands), frontal transitions, and blowing dust/haboobs.
- **Earth + Planetary Extensibility**: Planetary atmospheric gas constants, molar mass, surface pressure, scale height, optical extinction, and cloud scattering parameters are parameterized cleanly via `PlanetaryAtmosphereSpec`, enabling future atmospheres beyond Earth on the same trait boundary.

## 2. Offline Gateway Schemas (AWC / NOTAMs / NEXRAD / NWP)

All external aviation-weather and NWP formats are parsed, indexed, and blended offline in `sim-weather` so flight runs remain deterministic without network access:

- **Aviation Weather Center (AWC)**: Typed METAR, TAF, SIGMET/AIRMET, and PIREP observation and forecast structures, plus synthetic live METAR generation for briefing and HUD/EFB displays.
- **FAA NOTAMs & Runway Surface Condition (ICAO GRF/RCR)**: NOTAM hazard volumes and runway contamination codes (`RunwaySurfaceCondition`, RCR `0–6`, braking-action multipliers, standing water/slush/compact snow/ice).
- **NEXRAD / MRMS**: Composite radar reflectivity grids (`dBZ`) driving precipitation core density, rain/hail attenuation, and convective turbulence/icing severity.
- **60-Layer NWP Forecast Cubes**: Multi-level vertical sounding cubes (altitude, temperature, dewpoint, U/V/W wind vectors, cloud liquid water, ice water, and eddy dissipation rate) supporting temporal interpolation between model cycles (on par with or beyond high-resolution multi-model soundings).

## 3. Flight Physics & Sensor Coupling

Weather affects every layer of flight dynamics (`crates/sim-core/src/weather.rs`, `crates/sim-core/src/turbulence.rs`) and onboard instrumentation (`apps/simulate-app`):

- **Barometric Altimetry & Performance**: True pressure/density altitude and ISA deviation drive aerodynamic density scaling, engine thrust/power lapse, and pitot-static altimeter error when aircraft Kollsman QNH differs from local sea-level pressure.
- **3D Winds Aloft & Dead Reckoning**: `sim-weather` provides full 3D NED wind vectors plus wind-triangle dead reckoning (true heading, TAS, WCA, magnetic/true track, groundspeed, and crosswind/headwind components).
- **MIL-HDBK-1797 Dryden Turbulence**: Continuous velocity and angular-rate gusts scaled by altitude AGL, airspeed, and spatial Eddy Dissipation Rate (`EDR`).
- **Structural, Propeller, Carburetor & Pitot/Static Icing**: Supercooled liquid water (`SLW`) and Supercooled Large Droplet (`SLD`) regimes accumulate ice as a function of LWC, droplet spectrum, ambient/ram temperature rise, and active `AntiIceControls` (`pitot_heat`, `carb_heat`, `airframe_deice`, `prop_deice`, `windshield_heat`), degrading lift/drag/propeller thrust/engine power and blocking unheated pitot/static air-data ports in `OnboardSensorBus`.
- **Contaminated Runway Friction**: GRF/RCR states reduce tire-to-runway braking and cornering friction during takeoff and rollout.

## 4. Volumetric Rendering & Windshield Effects

`EnvironmentFrame` (`crates/sim-render`) carries `WeatherRenderFrame` and atmospheric fog extinction straight into `adapters/sim-maplibre/src/weather_pass.rs`:

- Multi-layer procedural volumetric cloud decks synchronized with `WeatherWorld::sample_layers`.
- Distance fog extinction aligned with sampled horizontal visibility.
- 3D camera-relative precipitation streaks (rain, snow, hail), sheet/bolt lightning illumination pulses, and speed-dependent windshield raindrop advection/streaking plus frost/ice accumulation.
- Zero-cost pass bypass when the atmosphere is clear (`WeatherRenderFrame::is_clear()`).

## 5. Cockpit Controls & Flight Hub Weather Tab

Inside `apps/simulate-app` (`apps/simulate-app/src/weather_rig.rs`, `apps/simulate-app/src/esc_menu/view/weather_tab.rs`):

- **Flight Hub (`Esc` → `6 WEATHER` or `F6`)**:
  - 10 curated presets (`CLEAR ISA`, `FAIR CUMULUS`, `HOT HUMID HAZE`, `GUSTY CROSSWIND`, `OVERCAST RAIN`, `LOW IFR FOG`, `WINTER ICING`, `THUNDER SQUALL`, `HURRICANE EYE`, `SYNTH AWC/NWP`).
  - **Live Evolve** toggle (real-time storm advection and UTC evolution vs. frozen atmosphere) and one-click **Sync QNH**.
  - Interactive parameter steppers for QNH, OAT, wind direction, wind speed, cloud coverage, precipitation intensity, visibility, and turbulence (`EDR`).
  - Live METAR readout, winds aloft & dead-reckoning wind triangle, runway GRF/RCR status, ice accretion readout, and individual pitot/carb/de-ice switches.
- **Cockpit Hotkeys**: `;` cycles weather presets, `'` synchronizes the altimeter QNH to local sea-level pressure, and `` ` `` toggles all aircraft anti-ice systems.
- **CLI Icing Failure Startup Cases (`apps/simulate-app/src/weather_rig/startup.rs`)**:
  - Pass `--list-icing-cases` to list built-in failure presets, or launch directly with `--icing-case <slug>` (`pitot-static-blocked`, `pitot-zero-drop`, `severe-airframe-sld`, `carb-ice-power-loss`, `icy-runway-braking`).
  - Individual start-value flags (`--weather-preset`, `--oat-c`, `--visibility-m`, `--wing-ice-mm`, `--prop-ice`, `--carb-ice`, `--pitot-block`, `--static-block`, `--windshield-frost`, `--windshield-wetness`, `--pitot-zero`, `--on-ground`) can be combined to override any startup case directly for visual and instrument inspection.
