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

## 4. Volumetric Rendering & Windshield Optics

`EnvironmentFrame` (`crates/sim-render`) carries `WeatherRenderFrame` (including `WindshieldOpticsFrame`, `StormCellVisual`, `HurricaneVisual`, and `RunwayLightingVisual`) directly into `adapters/sim-maplibre/src/weather_pass.rs`:

- **Post-`TRANSLUCENT_PASS` Two-Pass Resolved-Target Pipeline**: Because `maplibre`'s `TRANSLUCENT_PASS` draws the sky/atmosphere and discards the MSAA color buffer (`StoreOp::Discard`), both `WEATHER_WORLD_PASS` and `WEATHER_COCKPIT_PASS` execute strictly **after `TRANSLUCENT_PASS`** onto the 1x resolved color target (`samples = 1`, `depth_stencil_attachment = None`), sampling the scene depth buffer (`depth_tex`, `load_scene_depth` with `d_val <= 1e-7` sky detection and `< 2.2 m` cabin exclusion) before `DEPTH_COPY`.
- **3D Perlin-Worley Volumetric Clouds, Supercells & Hurricane Eyewall (`world_clouds.wgsl`, `world_storms.wgsl`)**: `gpu/cloud_noise.rs` generates seamless tileable `64³` Perlin-Worley + 3-octave Worley FBM and `32³` Worley erosion + curl-warp 3D volume textures bound at `@group(2)`. Volumetric raymarchers compute 3-octave multi-scattering with dual-lobe Henyey-Greenstein silver lining, Nubis Beer-Powder edge illumination, directional 6-step sun-shadow raymarching, sky-dome + earth ground-bounce ambient, Rayleigh aerial perspective, multi-turret domain-warped cumulonimbus supercell anvils with rain shafts and lightning, and tight-shell Cat-4 stadium hurricane eyewalls surrounding a clear zenith sky.
- **3D Exterior Windshield-Mesh Pass & Stateful Windshield Optics (`usd_pass`, `rain_sim.rs`, `cockpit_windshield_mesh.wgsl`, `cockpit_windshield.wgsl`)**: Mechanical windshield wipers (`has_wiper`) and rotating **Clear View Screens** (`has_clear_view_screen`) are strictly gated per airframe via `WindshieldEquipment` (disabled on GA aircraft such as C172 and P-38G fighters; enabled on heavy transport/bomber airframes such as `tu-95ms` and `tu-160`). In cockpit/pilot views with ownship 3D exterior glazing (`PartRole::CabinGlass` excluding interior dial `CoverGlass` / `InstrumentPanel`), `WEATHER_COCKPIT_PASS` draws directly onto those 3D glass triangles (`vs_windshield_mesh` / `fs_windshield_mesh`), filters double-walled glazing to the outer weather-facing sheet (`dot(normal_enu, world_enu) > 0`), and tests exact per-pixel reversed-Z depth against `depth_tex` so all interior dials, bezels, glareshield, canopy frames, and gunsight remain 100% sharp and dry (falling back to fullscreen `vs_windshield` only when ownship has no cockpit glazing, such as `SlotCameraRole::HudForward`). `WindshieldRainSim` simulates a persistent `640×400` smooth $C^2$ metaball potential (`R`), swept clear-track wake (`G`), and canopy flow velocity (`BA`) field with 8-point meandering rivulet splines driven by `WindshieldPropulsionLayout` (`SingleNoseTractor` momentum-theory propwash + quadratic $V^2$ aerodynamic shear and helical swirl, `WingMountedProps`, or `NoneOrJet`), airspeed, bank/load-factor gravity, and engine vibration. `cockpit_windshield.wgsl` extracts native-pixel iso-surface silhouettes paired with two native analytical sessile/micro-bead octaves (`fwidth` anti-aliasing), chromatic converging Snell (`IOR = 1.333`) backdrop + wide-angle inverted sky-vs-ground lensing, crisp dark TIR meniscus contours, pinpoint GGX specular catchlights, stagnant-film-only mist blur, defroster clear cones, and perimeter Voronoi dendritic frost.
- **Zero-Cost Clear Bypass**: When `WeatherRenderFrame::is_clear()` is true, both GPU passes bypass cleanly.
- **No Bevy Upstream Scope**: `Simulate` has zero Bevy dependencies (rendering runs on `winit` + `wgpu` + `maplibre-rs-experimental` + `sim-render`), so these shaders and contracts remain native to `sim-render`, `adapters/sim-maplibre`, and `apps/simulate-app`.

## 5. Cockpit Controls, Icing Presets & Weather Showcases

Inside `apps/simulate-app` (`apps/simulate-app/src/weather_rig.rs`, `apps/simulate-app/src/esc_menu/view/weather_tab.rs`, and `apps/simulate-app/src/weather_rig/startup/`):

- **Flight Hub (`Esc` → `6 WEATHER` or `F6`)**:
  - 10 curated presets (`CLEAR ISA`, `FAIR CUMULUS`, `HOT HUMID HAZE`, `GUSTY CROSSWIND`, `OVERCAST RAIN`, `LOW IFR FOG`, `WINTER ICING`, `THUNDER SQUALL`, `HURRICANE EYE`, `SYNTH AWC/NWP`).
  - **Live Evolve** toggle, **Sync QNH**, interactive environmental steppers, live METAR readout, winds aloft & dead-reckoning triangle, runway GRF/RCR status, ice accretion readout, and anti-ice / equipment-gated wiper / Clear View switches.
- **Cockpit Hotkeys**: `;` cycles weather presets, `'` synchronizes QNH, and `` ` `` toggles anti-ice systems.
- **CLI Icing Failure Presets (`--icing-case <slug>`, `--list-icing-cases`)**:
  - `pitot-static-blocked`, `pitot-zero-drop`, `severe-airframe-sld`, `carb-ice-power-loss`, `icy-runway-braking`.
- **CLI Weather Showcases & Optical Controls (`--weather-showcase <slug>`, `--list-weather-showcases`)**:
  - Showcases: `fair-cumulus`, `distant-thunderstorm`, `hurricane-eye`, `ifr-day-snow-approach`, `ifr-day-snow-breakout`, `ifr-night-snow-approach`, `ifr-night-breakout`.
  - Combinable flags: `--vehicle <c172s|c172p|p38g|tu-160|tu-95ms|x500>`, `--sky-mode <auto|noon|dawn|dusk|night>`, `--wiper <off|int|slow|fast>` (ignored on airframes without wipers), `--clear-view`, `--rain-repellent`, `--render-weather-showcase <dir>`, plus direct numeric overrides (`--weather-preset`, `--oat-c`, `--visibility-m`, `--wing-ice-mm`, `--prop-ice`, `--carb-ice`, `--pitot-block`, `--static-block`, `--windshield-frost`, `--windshield-glaze`, `--windshield-wetness`, `--pitot-zero`, `--on-ground`).
