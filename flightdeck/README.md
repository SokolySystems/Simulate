# Sokoly FlightDeck (`FlightDeckPad` & `FlightDeckXR`) — Multi-Body EFB, GCS & Synthetic Vision

`FlightDeckXR` is an Apple Vision Pro (`visionOS` 2.0) Mixed-Reality Synthetic Vision System (`SVS`) application built on top of `Simulate`, `avionics-link`, `world` / `Flightbag`, and `Indicate` / `IndicateAppleDisplay`.

## Architecture

1. **Rust Crates (`flightdeck/crates/{flightdeck-link,flightdeck-map,flightdeck-core}`)**:
   - **Ownship GNSS, AHRS & ADS-B (`flightdeck-link`: `avionics-link` + GDL-90)**:
     - Decodes Garmin Connext framed streams (`AccessoryLink`, `TelemetryDecoder`, `TelemetryClock`), preserving honest missing-sensor semantics (`IAS` and `VSI` stay `None` when absent on the bus).
     - Decodes FAA GDL-90 (`0x0A` Ownship, `0x0B` Geo Alt, `0x14` Traffic, `0x65` ForeFlight AHRS) over UDP `:4000` with verified CRC-CCITT (`0x8BB3`).
   - **Aeronautical Map Symbology & 3D Airspace (`flightdeck-map`: `world` / `Flightbag`)**:
     - Renders vector navdata sprites, FAA CUG airport/waypoint layers, and extrudes 3D airspace boundaries/curtains (`Class B/C/D/E`, `SUA`, `TFR`) from `PMTiles` v3 / MVT 2.1 vector tiles fused with `world-notices` live operational TFR/SUA activations.
     - Fuses multi-source ADS-B traffic via `world-surveillance` (`TrafficFuser`) and computes CPA threat tiers (`OTHER`, `PROX`, `TA`, `RA`) with callsign, relative altitude (`±hundreds ft`), and vertical trend (`↑`/`↓`).
   - **Flight Instruments & Session (`flightdeck-core`: `Indicate`)**:
     - Drives 3D unit-sphere Apple Vision Pro HWD symbology (`indicate-instrument-hmd` with `35°/28°` off-axis glance hysteresis), conformal 2D HUD (`indicate-instrument-hud`), PFD & HSI (`indicate-instrument-panels`), and 3D Volumetric Terrain (`indicate-instrument-volumes`).
2. **C-ABI Bridge (`flightdeck/crates/flightdeck-ffi`)**:
   - Compiles `libflightdeck_ffi.a` into `target/flightdeck-ffi/FlightDeckFFI.xcframework` (`aarch64-apple-visionos`, `aarch64-apple-visionos-sim`, and `aarch64-apple-darwin`).
3. **Shared Swift Package (`flightdeck/swift/FlightDeckKit`)**:
   - Cross-platform (`visionOS 2.0`, `iOS 17.0`, `macOS 14.0`) controller, wire decoder (`FDKF`/`FDKG`), TCP/UDP transports, `IndicateAppleDisplay` producers, and `RealityKit` conformal 3D scene builder (`SvsRealityScene`).
   - Keeps iPadOS UI cleanly **deferred** while sharing 100% of the Rust/Swift core when an iPad SwiftUI target is added later.
4. **Apple Vision Pro & iPad App (`flightdeck/App`)**:
   - **Digital Crown Virtual / Reality Blend**: Binds the hardware Digital Crown (`ProgressiveImmersionStyle(immersion: 0.10...0.85)` + `.onImmersionChange`) and cockpit rotary knob (`RotaryBlendKnob`) to `CrownBlendConfig`, strictly enforcing **`>= 15%` real-world outside passthrough** (`virtualTerrainOpacity <= 0.85`) at all times.

## Build & Verify

Run these commands from the repository root. Resource staging needs authenticated `gh` access to Flightbag. After `cargo clean`, stage the resources again before running Swift tests or building the iPad app. Trunk uses the same staged NASR archive for the browser EFB when present.

```bash
# 1. Stage the iPad resources, then build the Apple FFI and pinned iPad renderer.
./flightdeck/scripts/fetch-bundle-resources.sh --with-generated
./flightdeck/build-xcframework.sh

# 2. Run FlightDeckKit end-to-end Swift tests (FFI + Connext + RealityKit + Indicate)
swift test --package-path flightdeck/swift/FlightDeckKit --scratch-path target/swift-build

# 3. Generate the shared Xcode project and build FlightDeckPad for iPad Simulator.
(cd flightdeck/App && xcodegen generate)
xcodebuild \
  -project flightdeck/App/FlightDeck.xcodeproj \
  -scheme FlightDeckPad -configuration Release \
  -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath target/xcode-derived \
  CODE_SIGNING_ALLOWED=NO \
  build
```

For the Vision Pro simulator, use `-scheme FlightDeckXR` and `-destination 'generic/platform=visionOS Simulator'`.
