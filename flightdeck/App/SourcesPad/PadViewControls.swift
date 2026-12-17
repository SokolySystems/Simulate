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
    let liveOrientation: PadLiveMapOrientation
    @Binding var showHudOverlay: Bool
    let layers: PadLayerConfiguration
    let effectiveZoom: Double

    private static let mapCircleSize: CGFloat = 48
    private static let mapCircleSpacing: CGFloat = 8

    @Namespace private var controlsNamespace
    @State private var levelTransitionState: LevelPillState = .idle
    @State private var levelResetTask: Task<Void, Never>?

    private enum LevelPillState {
        case idle
        case flippingTo3D
        case hidingWhileFlattening
    }

    var body: some View {
        VStack(alignment: .trailing, spacing: 12) {
            primaryModeCapsule

            if primaryMode == .map {
                mapControlsGroup
            } else {
                PadGlassContainer(spacing: PadMetrics.controlSpacing) {
                    svsPerspectivePill
                }
            }
        }
        .onChange(of: liveOrientation.is3DPerspective) { _, is3D in
            if !is3D {
                levelResetTask?.cancel()
                levelResetTask = nil
                levelTransitionState = .idle
            }
        }
        .onChange(of: liveOrientation.pitchDeg) { oldPitch, newPitch in
            if levelTransitionState == .hidingWhileFlattening, newPitch > oldPitch + 0.8 {
                levelResetTask?.cancel()
                levelResetTask = nil
                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                    levelTransitionState = .idle
                }
            }
        }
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
                            .foregroundStyle(active ? PadTheme.accent : PadTheme.label)
                        Text(mode.rawValue)
                            .font(.caption.weight(.bold))
                            .foregroundStyle(active ? PadTheme.value : PadTheme.label)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .background(
                        active ? PadTheme.accent.opacity(0.20) : Color.clear,
                        in: Capsule()
                    )
                    .overlay(
                        Capsule()
                            .strokeBorder(active ? PadTheme.accent.opacity(0.65) : Color.clear, lineWidth: 1)
                    )
                }
                .buttonStyle(.plain)
            }
        }
        .padding(3)
        .padClearGlassCapsule()
        .padGlassEffectID("flightdeck.view.switcher", in: controlsNamespace)
    }

    // MARK: - `Map` Controls (Apple Maps iOS 26: isolated Liquid Glass circles + animated emergence)

    private var mapControlsScheme: ColorScheme {
        (controller.primaryBody == .earth && layers.aeroChart != .none) ? .light : .dark
    }

    private var mapControlsGroup: some View {
        let is3DPitched = liveOrientation.is3DPerspective
        let showLevelCircle = (is3DPitched && levelTransitionState != .hidingWhileFlattening)
            || levelTransitionState == .flippingTo3D
        let isRotated = abs(PadLiveMapOrientation.shortestSignedAngleToNorth(liveOrientation.bearingDeg)) > 0.5
            || followMode == .trackUp
        let scheme = mapControlsScheme

        return PadGlassContainer(spacing: 4) {
            VStack(spacing: Self.mapCircleSpacing) {
                Button {
                    handleFollowOrHomeTap()
                } label: {
                    Image(systemName: followMode.symbolName)
                        .font(.system(size: 19, weight: .medium))
                        .foregroundStyle(followMode == .free ? AnyShapeStyle(.primary) : AnyShapeStyle(Color.blue))
                        .contentTransition(.symbolEffect(.replace.downUp))
                        .frame(width: Self.mapCircleSize, height: Self.mapCircleSize)
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .padAppleMapGlassCircle(id: "flightdeck.map.location", in: controlsNamespace, colorScheme: scheme)
                .accessibilityLabel(followAccessibilityLabel)

                if showLevelCircle {
                    Button {
                        triggerFlattenTo2D()
                    } label: {
                        Text(levelTransitionState == .flippingTo3D ? "3D" : "2D")
                            .font(.system(size: 15, weight: .semibold, design: .rounded))
                            .foregroundStyle(.primary)
                            .contentTransition(.numericText())
                            .rotation3DEffect(
                                .degrees(levelTransitionState == .flippingTo3D ? 360 : 0),
                                axis: (x: 0, y: 1, z: 0),
                                perspective: 0.45
                            )
                            .frame(width: Self.mapCircleSize, height: Self.mapCircleSize)
                            .contentShape(Circle())
                    }
                    .buttonStyle(.plain)
                    .padAppleMapGlassCircle(id: "flightdeck.map.level", in: controlsNamespace, colorScheme: scheme)
                    .transition(.offset(y: -56).combined(with: .scale(scale: 0.72)).combined(with: .opacity))
                    .accessibilityLabel("Look straight down, return to 2D")
                }

                if isRotated {
                    Button {
                        triggerResetToNorth()
                    } label: {
                        CompassRose(
                            headingDegrees: liveOrientation.bearingDeg,
                            diameter: Self.mapCircleSize
                        )
                        .frame(width: Self.mapCircleSize, height: Self.mapCircleSize)
                        .contentShape(Circle())
                    }
                    .buttonStyle(.plain)
                    .padAppleMapGlassCircle(id: "flightdeck.map.compass", in: controlsNamespace, colorScheme: scheme)
                    .transition(.offset(y: -56).combined(with: .scale(scale: 0.72)).combined(with: .opacity))
                    .accessibilityLabel("Facing \(CompassHeading.spokenHeading(liveOrientation.bearingDeg)), turn back to north")
                }
            }
        }
        .animation(.spring(response: 0.34, dampingFraction: 0.82), value: showLevelCircle)
        .animation(.spring(response: 0.34, dampingFraction: 0.82), value: isRotated)
        .animation(.spring(response: 0.32, dampingFraction: 0.84), value: followMode)
    }

    private func triggerFlattenTo2D() {
        levelResetTask?.cancel()
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        withAnimation(.spring(response: 0.22, dampingFraction: 0.80)) {
            levelTransitionState = .flippingTo3D
        }
        NotificationCenter.default.post(
            name: .flightDeckAnimatePitch,
            object: nil,
            userInfo: [
                "pitchDeg": 0.0,
                "zoom": orbit.zoom,
            ]
        )
        levelResetTask = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(170))
            guard !Task.isCancelled else { return }
            withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                levelTransitionState = .hidingWhileFlattening
            }
        }
    }

    private func triggerResetToNorth() {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
            if followMode == .trackUp {
                followMode = .northUp
                preferredFollowOrientation = .northUp
                northLocked = true
                orbit.bearingDeg = 0.0
                orbit.globePose = nil
                liveOrientation.update(bearingDeg: orbit.bearingDeg, pitchDeg: orbit.pitchDeg)
                centerOrbitOnOwnshipIfValid()
            } else {
                NotificationCenter.default.post(
                    name: .flightDeckAnimateBearing,
                    object: nil,
                    userInfo: [
                        "bearingDeg": 0.0,
                        "lockNorth": true,
                        "duration": 0.34,
                    ]
                )
            }
        }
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
                    if svsLookOffset.automaticReturn {
                        svsLookOffset.reset()
                    }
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

    private var followAccessibilityLabel: String {
        switch followMode {
        case .free: "Center Map on Ownship (North Up)"
        case .northUp: "Lock Map Orientation to Track Up"
        case .trackUp: "Switch Map Orientation to North Up"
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
            liveOrientation.update(bearingDeg: orbit.bearingDeg, pitchDeg: orbit.pitchDeg)
            primaryMode = .map
        }
    }

    /// Apple Maps location & heading tracking cycle:
    /// - Off ownship (`free`) -> Center on ownship in `North Up` (`location.fill`).
    /// - Centered (`northUp`) -> `Track / Heading Up` (`location.north.line.fill`).
    /// - `Track / Heading Up` -> `North Up` (`location.fill`).
    private func handleFollowOrHomeTap() {
        if controller.latestFrame?.ownship.gnssValid != true,
           (controller.sourceMode == .connextLiveTcp || controller.sourceMode == .gdl90LiveUdp) {
            controller.allowDeviceGnssFallback = true
            controller.syncDeviceSensorsActivation()
        }

        let targetMode: MapFollowMode = switch followMode {
        case .free, .trackUp: .northUp
        case .northUp: .trackUp
        }
        preferredFollowOrientation = targetMode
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
        liveOrientation.update(bearingDeg: orbit.bearingDeg, pitchDeg: orbit.pitchDeg)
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

/// Apple Maps-inspired subtle rotating compass rose with crisp red north needle and upright cardinal label.
private struct CompassRose: View {
    let headingDegrees: Double
    var diameter: CGFloat = 48

    var body: some View {
        let label = CompassHeading.cardinal(headingDegrees)
        let isSingleChar = label.count <= 1
        return ZStack {
            ZStack {
                ForEach(1..<16, id: \.self) { tick in
                    let isCardinal = tick.isMultiple(of: 4)
                    Capsule()
                        .fill(Color.primary.opacity(isCardinal ? 0.95 : 0.32))
                        .frame(
                            width: isCardinal ? 2.0 : 1.4,
                            height: isCardinal ? 5.5 : 4.0
                        )
                        .offset(y: -diameter * 0.39)
                        .rotationEffect(.degrees(Double(tick) * 22.5))
                }
                TrianglePointer()
                    .fill(Color(red: 1.0, green: 0.231, blue: 0.188))
                    .frame(width: 5.5, height: 5.0)
                    .offset(y: -diameter * 0.39)
            }
            .rotationEffect(.degrees(-headingDegrees))

            Text(label)
                .font(.system(size: isSingleChar ? 19.0 : 13.5, weight: isSingleChar ? .regular : .medium))
                .foregroundStyle(.primary)
        }
        .frame(width: diameter, height: diameter)
        .transaction { $0.animation = nil }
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
