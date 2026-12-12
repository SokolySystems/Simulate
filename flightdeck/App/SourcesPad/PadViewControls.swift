import SwiftUI
import FlightDeckKit

/// Top-trailing view-mode switcher (`Map | SVS`) and context-specific perspective / orientation stack.
///
/// Design rationale:
/// - `Map` is the exocentric EFB/GCS situational globe (`Free` / `North Up` / `Track Up` follow lock,
///   dynamic `CompassRose`, and `2D/3D` tilt). Conformal boresight HUD never appears in `Map`.
/// - `SVS` is the egocentric vehicle viewport (`FPV` 1st-person cockpit camera vs. `Chase` 3rd-person
///   trail camera). Conformal `HUD` is strictly a 1st-person boresight instrument (`FPV` only);
///   Glance returns the first-person camera after touch release. Chase keeps its orbit.
struct PadViewControlsCluster: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var svsSubMode: SvsSubMode
    @Binding var svsLookOffset: SvsLookOffset
    @Binding var followMode: MapFollowMode
    @Binding var preferredFollowOrientation: MapFollowMode
    @Binding var northLocked: Bool
    @Binding var orbit: OrbitCameraState
    @Binding var showHudOverlay: Bool
    let layers: PadLayerConfiguration
    let effectiveZoom: Double

    @Namespace private var controlsNamespace
    @State private var levelLabelShown: Bool = false

    var body: some View {
        PadGlassContainer(spacing: PadMetrics.controlSpacing) {
            VStack(alignment: .trailing, spacing: 10) {
                primaryModeCapsule

                if primaryMode == .map {
                    mapControlsGroup
                } else {
                    svsPerspectivePill
                }
            }
        }
        .animation(.easeInOut(duration: 0.25), value: orbit.is3DPerspective)
        .animation(.easeInOut(duration: 0.25), value: followMode)
    }

    // MARK: - Top `Map | SVS` Switcher

    private var primaryModeCapsule: some View {
        HStack(spacing: 3) {
            ForEach(PadPrimaryViewMode.allCases) { mode in
                let active = (primaryMode == mode)
                Button {
                    withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) {
                        switchPrimaryMode(to: mode)
                    }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: mode == .map ? "map" : "viewfinder")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(active ? PadTheme.commanded : PadTheme.label)
                        Text(mode.rawValue)
                            .font(.caption.weight(.bold))
                            .foregroundStyle(active ? PadTheme.value : PadTheme.label)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .background(
                        active ? PadTheme.commanded.opacity(0.20) : Color.clear,
                        in: Capsule()
                    )
                    .overlay(
                        Capsule()
                            .strokeBorder(active ? PadTheme.commanded.opacity(0.65) : Color.clear, lineWidth: 1)
                    )
                }
                .buttonStyle(.plain)
            }
        }
        .padding(3)
        .padClearGlassCapsule()
        .padGlassEffectID("flightdeck.view.switcher", in: controlsNamespace)
    }

    // MARK: - `Map` Controls (`Back-Homing` / `North Up <-> Track Up` + contextual `2D` level + `CompassRose`)

    private var mapControlsGroup: some View {
        let is3DPitched = orbit.is3DPerspective
        let isOffOwnship = (followMode == .free)
        let isRotated = abs(orbit.bearingDeg) > 0.5 || followMode == .trackUp
        let homeSubTag = (preferredFollowOrientation == .trackUp) ? "TRK" : "N-UP"

        return VStack(spacing: PadMetrics.controlSpacing) {
            VStack(spacing: 0) {
                Button {
                    handleFollowOrHomeTap()
                } label: {
                    VStack(spacing: 1) {
                        Image(systemName: isOffOwnship ? "location.viewfinder" : followMode.symbolName)
                            .font(.system(size: 15, weight: .semibold))
                        Text(isOffOwnship ? "HOME" : followMode.shortTag)
                            .font(.system(size: 7.5, weight: .heavy, design: .monospaced))
                        if isOffOwnship {
                            Text(homeSubTag)
                                .font(.system(size: 6.5, weight: .bold, design: .monospaced))
                                .foregroundStyle(PadTheme.label)
                        }
                    }
                    .foregroundStyle(isOffOwnship ? PadTheme.commanded : followTint)
                    .frame(width: PadMetrics.buttonSize, height: isOffOwnship ? 48 : PadMetrics.buttonSize)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(isOffOwnship ? "Home Back to Ownship" : "Toggle North Up or Track Up")

                if !is3DPitched {
                    pillDivider

                    Button {
                        NotificationCenter.default.post(
                            name: .flightDeckAnimatePitch,
                            object: nil,
                            userInfo: [
                                "pitchDeg": 58.0,
                                "zoom": max(orbit.zoom, 6.5),
                            ]
                        )
                    } label: {
                        Text("3D")
                            .font(.system(size: 13, weight: .heavy, design: .monospaced))
                            .foregroundStyle(PadTheme.value)
                            .frame(width: PadMetrics.buttonSize, height: 38)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Tilt Map to 3D Perspective")
                }
            }
            .padding(3)
            .padClearGlassCapsule()
            .padGlassEffectID("flightdeck.map.pill", in: controlsNamespace)

            if is3DPitched {
                // Rising `2D` level badge clipped to its circle (`Pilotage` MapControlsView pattern).
                Button {
                    NotificationCenter.default.post(
                        name: .flightDeckAnimatePitch,
                        object: nil,
                        userInfo: [
                            "pitchDeg": 0.0,
                            "zoom": orbit.zoom,
                        ]
                    )
                } label: {
                    Color.clear
                        .frame(width: PadMetrics.buttonSize, height: PadMetrics.buttonSize)
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .overlay {
                    risingLevelLabel
                }
                .padClearGlassCircle()
                .padGlassEffectID("flightdeck.map.level", in: controlsNamespace)
                .padGlassMatchedGeometryTransition()
                .accessibilityLabel("Look straight down, return to 2D")
                .task(id: is3DPitched) {
                    levelLabelShown = false
                    try? await Task.sleep(for: .milliseconds(180))
                    withAnimation(.easeOut(duration: 0.25)) {
                        levelLabelShown = true
                    }
                }
            }

            Button {
                if abs(orbit.bearingDeg) > 0.5 && followMode == .free {
                    orbit.bearingDeg = 0.0
                    orbit.globePose = nil
                    northLocked = true
                } else if followMode == .trackUp {
                    preferredFollowOrientation = .northUp
                    followMode = .northUp
                    northLocked = true
                    orbit.bearingDeg = 0.0
                    orbit.globePose = nil
                    centerOrbitOnOwnshipIfValid()
                } else {
                    preferredFollowOrientation = .trackUp
                    followMode = .trackUp
                    northLocked = false
                    orbit.globePose = nil
                    applyTrackUpBearingFromOwnship()
                    centerOrbitOnOwnshipIfValid()
                }
            } label: {
                CompassRose(
                    headingDegrees: orbit.bearingDeg,
                    northLocked: northLocked || followMode == .northUp,
                    diameter: PadMetrics.buttonSize
                )
                .frame(width: PadMetrics.buttonSize, height: PadMetrics.buttonSize)
                .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .padClearGlassCircle()
            .padGlassEffectID("flightdeck.map.compass", in: controlsNamespace)
            .padGlassMatchedGeometryTransition()
            .accessibilityLabel(
                isRotated
                    ? "Facing \(CompassHeading.spokenHeading(orbit.bearingDeg)), turn back to north"
                    : "Map facing north, switch to track up"
            )
        }
    }

    private var risingLevelLabel: some View {
        ZStack {
            if levelLabelShown {
                Text("2D")
                    .font(.system(size: 13, weight: .heavy, design: .monospaced))
                    .foregroundStyle(PadTheme.commanded)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .frame(width: PadMetrics.buttonSize, height: PadMetrics.buttonSize)
        .clipShape(.circle)
        .allowsHitTesting(false)
    }

    // MARK: - `SVS` Controls (`FPV | Chase` + `HUD` in `FPV` + `Recenter` when offset)

    private var svsPerspectivePill: some View {
        VStack(spacing: 2) {
            ForEach(SvsSubMode.allCases) { sub in
                let selected = (svsSubMode == sub)
                Button {
                    withAnimation(.easeInOut(duration: 0.16)) {
                        svsSubMode = sub
                    }
                } label: {
                    VStack(spacing: 1) {
                        Image(systemName: sub == .fpv ? "airplane.circle" : "camera.metering.center.weighted")
                            .font(.system(size: 12, weight: .semibold))
                        Text(sub.rawValue)
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                    }
                    .foregroundStyle(selected ? PadTheme.commanded : PadTheme.label)
                    .frame(width: 54, height: 40)
                    .background(
                        selected ? PadTheme.commanded.opacity(0.18) : Color.clear,
                        in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                    )
                }
                .buttonStyle(.plain)
            }

            if svsSubMode == .fpv {
                pillDivider

                Button {
                    showHudOverlay.toggle()
                } label: {
                    VStack(spacing: 1) {
                        Image(systemName: showHudOverlay ? "scope" : "eye.slash")
                            .font(.system(size: 11, weight: .semibold))
                        Text("HUD")
                            .font(.system(size: 10, weight: .heavy, design: .monospaced))
                    }
                    .foregroundStyle(showHudOverlay ? PadTheme.active : PadTheme.label)
                    .frame(width: 54, height: 38)
                    .background(
                        showHudOverlay ? PadTheme.active.opacity(0.18) : Color.clear,
                        in: RoundedRectangle(cornerRadius: 14, style: .continuous)
                    )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Toggle Conformal Boresight HUD")

                if controller.panelStatus.imuActive
                    || controller.attitudeFusionMode != .autoPanelThenImu
                    || controller.sourceMode == .connextLiveTcp
                    || controller.sourceMode == .gdl90LiveUdp {
                    pillDivider

                    Button {
                        _ = controller.cageAttitudeZero()
                    } label: {
                        VStack(spacing: 1) {
                            Image(systemName: "level")
                                .font(.system(size: 11, weight: .semibold))
                            Text(controller.panelStatus.mountCaged ? "CAGED" : "CAGE 0°")
                                .font(.system(size: 8.5, weight: .heavy, design: .monospaced))
                        }
                        .foregroundStyle(controller.panelStatus.mountCaged ? PadTheme.active : PadTheme.commanded)
                        .frame(width: 54, height: 36)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Zero Pitch and Roll Mount Cage")
                }
            }

            if svsSubMode == .fpv && showHudOverlay {
                pillDivider
                Button {
                    svsLookOffset.automaticReturn.toggle()
                    svsLookOffset.reset()
                } label: {
                    VStack(spacing: 1) {
                        Image(systemName: "arrow.uturn.backward.circle")
                        Text("GLANCE").font(.system(size: 9, weight: .bold, design: .monospaced))
                    }
                    .foregroundStyle(svsLookOffset.automaticReturn ? PadTheme.active : PadTheme.label)
                    .frame(width: 54, height: 40)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Return to forward view after a glance")
                .accessibilityValue(svsLookOffset.automaticReturn ? "On" : "Off")
            }

            if svsLookOffset.isNonDefault {
                pillDivider

                Button {
                    withAnimation(.spring(response: 0.24, dampingFraction: 0.86)) {
                        svsLookOffset.reset()
                    }
                } label: {
                    VStack(spacing: 1) {
                        Image(systemName: "dot.scope")
                            .font(.system(size: 12, weight: .semibold))
                        Text("ALIGN")
                            .font(.system(size: 8.5, weight: .heavy, design: .monospaced))
                    }
                    .foregroundStyle(PadTheme.caution)
                    .frame(width: 54, height: 36)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Recenter Camera Boresight")
            }
        }
        .padding(4)
        .padClearGlassRounded(cornerRadius: 20)
        .padGlassEffectID("flightdeck.svs.pill", in: controlsNamespace)
    }

    private var pillDivider: some View {
        Rectangle()
            .fill(PadTheme.separator)
            .frame(width: 28, height: 1)
    }

    private var followTint: Color {
        switch followMode {
        case .free: PadTheme.value
        case .northUp: PadTheme.commanded
        case .trackUp: PadTheme.caution
        }
    }

    private func switchPrimaryMode(to next: PadPrimaryViewMode) {
        guard next != primaryMode else { return }
        if next == .svs {
            svsLookOffset.reset()
            primaryMode = .svs
        } else {
            let dev = controller.deviceSensors.latestDeviceHeading
            if let own = controller.latestFrame?.ownship,
               let lat = own.latitudeDeg,
               let lon = own.longitudeDeg {
                orbit.latitude = lat
                orbit.longitude = lon
                orbit.zoom = max(orbit.zoom, 9.2)
                orbit.pitchDeg = 0.0
                orbit.bearingDeg = northLocked
                    ? 0.0
                    : (OwnshipHeadingPolicy.headingForMapRotation(
                        ownship: own,
                        deviceHeadingDeg: dev?.degrees,
                        deviceHeadingIsTrue: dev?.isTrue ?? true
                    )?.degrees ?? 0.0)
            }
            primaryMode = .map
        }
    }

    /// ForeFlight / Garmin Pilot back-homing ergonomics:
    /// - When panned away (`followMode == .free`), 1 tap **homes straight back to Ownship** in the pilot's
    ///   remembered `preferredFollowOrientation` (`North Up` or `Track Up`).
    /// - When already homed on Ownship, tapping toggles cleanly between **`North Up`** and **`Track Up`**.
    private func handleFollowOrHomeTap() {
        if controller.latestFrame?.ownship.gnssValid != true,
           (controller.sourceMode == .connextLiveTcp || controller.sourceMode == .gdl90LiveUdp) {
            controller.allowDeviceGnssFallback = true
            controller.syncDeviceSensorsActivation()
        }

        let targetMode: MapFollowMode
        if followMode == .free {
            targetMode = (preferredFollowOrientation == .trackUp) ? .trackUp : .northUp
        } else {
            targetMode = (followMode == .northUp) ? .trackUp : .northUp
            preferredFollowOrientation = targetMode
        }

        followMode = targetMode
        switch targetMode {
        case .northUp:
            northLocked = true
            orbit.bearingDeg = 0.0
            centerOrbitOnOwnshipIfValid()
        case .trackUp:
            northLocked = false
            applyTrackUpBearingFromOwnship()
            centerOrbitOnOwnshipIfValid()
        case .free:
            break
        }
    }

    private func applyTrackUpBearingFromOwnship() {
        let dev = controller.deviceSensors.latestDeviceHeading
        if let resolved = OwnshipHeadingPolicy.headingForMapRotation(
            ownship: controller.latestFrame?.ownship,
            deviceHeadingDeg: dev?.degrees,
            deviceHeadingIsTrue: dev?.isTrue ?? true
        ) {
            orbit.bearingDeg = resolved.degrees
        }
    }

    private func centerOrbitOnOwnshipIfValid() {
        guard let own = controller.latestFrame?.ownship,
              let lat = own.latitudeDeg,
              let lon = own.longitudeDeg,
              abs(lat) > 1e-4 || abs(lon) > 1e-4 else {
            return
        }
        orbit.latitude = lat
        orbit.longitude = lon
        if orbit.zoom < 8.0 {
            orbit.zoom = 10.2
        }
    }
}

/// Sixteen-tick rotating compass rose with red north needle and upright rounded cardinal letter
/// (`N`, `NE`, ..., `NW`), ported from `Pilotage`'s `CompassRose`.
private struct CompassRose: View {
    let headingDegrees: Double
    let northLocked: Bool
    var diameter: CGFloat = PadMetrics.buttonSize

    private var radius: CGFloat { diameter / 2 }

    var body: some View {
        ZStack {
            ZStack {
                ForEach(0..<16, id: \.self) { tick in
                    Capsule()
                        .fill(
                            (northLocked && tick == 0 ? PadTheme.commanded : PadTheme.value)
                                .opacity(tick.isMultiple(of: 4) ? 0.85 : 0.42)
                        )
                        .frame(
                            width: diameter * 0.03,
                            height: diameter * (tick.isMultiple(of: 4) ? 0.13 : 0.08)
                        )
                        .offset(y: -radius * 0.74)
                        .rotationEffect(.degrees(Double(tick) * 22.5))
                }
                TrianglePointer()
                    .fill(PadTheme.warning)
                    .frame(width: diameter * 0.13, height: diameter * 0.11)
                    .offset(y: -radius * 0.78)
            }
            .rotationEffect(.degrees(-headingDegrees))

            Text(CompassHeading.cardinal(headingDegrees))
                .font(.system(size: diameter * 0.32, weight: .semibold, design: .rounded))
                .foregroundStyle(northLocked ? PadTheme.commanded : PadTheme.value)
        }
        .frame(width: diameter, height: diameter)
    }
}

private struct TrianglePointer: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: rect.midX, y: rect.minY))
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
        path.addLine(to: CGPoint(x: rect.minX, y: rect.maxY))
        path.closeSubpath()
        return path
    }
}
