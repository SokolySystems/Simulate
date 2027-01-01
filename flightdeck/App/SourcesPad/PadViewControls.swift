import SwiftUI
import FlightDeckKit

/// Standalone `Map | SVS` primary view-mode capsule for placement in the coordinated top chrome row.
struct PadPrimaryModeSwitcher: View {
    @Bindable var controller: FlightDeckController
    @Binding var primaryMode: PadPrimaryViewMode
    @Binding var svsLookOffset: SvsLookOffset
    @Binding var northLocked: Bool
    @Binding var orbit: OrbitCameraState
    let camera: PadMapCamera

    @Environment(\.padLayoutContext) private var layoutContext
    @Namespace private var switcherNamespace

    var body: some View {
        HStack(spacing: 2) {
            ForEach(PadPrimaryViewMode.allCases) { mode in
                let isActive = primaryMode == mode
                Button {
                    withAnimation(.snappy) { switchPrimaryMode(to: mode) }
                } label: {
                    Label(mode == .map ? "Map" : "3D view", systemImage: mode == .map ? "map" : "viewfinder")
                        .font(.padDetail.weight(.semibold))
                        .foregroundStyle(PadTheme.value)
                        .lineLimit(1)
                        .fixedSize()
                        .padding(.horizontal, PadStyle.Space.medium)
                        .frame(minHeight: PadMetrics.buttonSize - 6)
                        .background(
                            isActive ? Color.padWell : Color.clear, in: .capsule
                        )
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .padMapBarButton()
                .accessibilityHint(mode == .svs ? "Synthetic vision from the aircraft" : "")
                .accessibilityAddTraits(isActive ? .isSelected : [])
            }
        }
        .padding(3)
        .padGlass()
        .padGlassEffectID("flightdeck.view.switcher", in: switcherNamespace)
        .fixedSize()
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
            camera.show(orbit, movingTo: nil, following: .free)
            primaryMode = .map
        }
    }
}

/// The buttons at the trailing edge: those of the map, or those of the view from the aircraft.
///
/// Design rationale:
/// - `Map` is the exocentric EFB/GCS situational globe (`PadMapButtons`). Conformal boresight HUD never
///   appears in `Map`.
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
    let camera: PadMapCamera
    @Binding var showHudOverlay: Bool
    let layers: PadLayerConfiguration
    @Binding var isLayersPanelExpanded: Bool

    @Environment(\.padLayoutContext) private var layoutContext
    @Namespace private var controlsNamespace

    var body: some View {
        if primaryMode == .map {
            PadMapButtons(
                controller: controller, camera: camera, layers: layers, isLayersPanelExpanded: $isLayersPanelExpanded,
                followMode: $followMode, preferredFollowOrientation: $preferredFollowOrientation
            )
        } else if layoutContext.isCompact || layoutContext.sideColumn != nil {
            PadAircraftViewButtons(
                controller: controller, layers: layers, ground: camera.ground, isLayersPanelExpanded: $isLayersPanelExpanded,
                viewpoint: $svsSubMode, look: $svsLookOffset, showsHud: $showHudOverlay
            )
        } else {
            PadGlassContainer(spacing: PadMetrics.controlSpacing) {
                VStack(alignment: .trailing, spacing: PadMetrics.controlSpacing) {
                    PadLayersButton(
                        controller: controller, layers: layers, ground: camera.ground, isExpanded: $isLayersPanelExpanded
                    )
                    .padGlass(.circle)
                    svsPerspectivePill
                }
            }
        }
    }

    // MARK: - `SVS` Controls (`FPV | Chase` + `HUD` in `FPV` + `Recenter` when offset)

    private var svsPerspectivePill: some View {
        VStack(spacing: 2) {
            ForEach(SvsSubMode.allCases) { mode in
                svsButton(mode.name, symbol: mode.symbol, isOn: svsSubMode == mode) {
                    withAnimation(.snappy) { svsSubMode = mode }
                }
            }
            if svsSubMode == .fpv {
                pillDivider
                svsButton("HUD", symbol: "scope", isOn: showHudOverlay) { showHudOverlay.toggle() }
                    .accessibilityLabel("Head-up display")
                if controller.panelStatus.imuActive && controller.panelStatus.mountCaged && controller.latestFrame?.readings.offerLevel != true {
                    svsButton("Zero", symbol: "level", isOn: controller.panelStatus.mountCaged) {
                        _ = controller.cageAttitudeZero()
                    }
                    .accessibilityLabel("Set pitch and roll to zero as mounted now")
                }
                if showHudOverlay {
                    svsButton("Return", symbol: "arrow.uturn.backward.circle", isOn: svsLookOffset.automaticReturn) {
                        svsLookOffset.returnsByItself.toggle()
                    }
                    .accessibilityLabel("Return to the forward view after a glance")
                }
            }
            if svsLookOffset.isNonDefault {
                pillDivider
                svsButton("Center", symbol: "dot.scope", isOn: false) {
                    withAnimation(.snappy) { svsLookOffset.reset() }
                }
                .accessibilityLabel("Look straight ahead again")
            }
        }
        .padding(PadStyle.Space.tight)
        .padGlass(.rect(cornerRadius: PadStyle.buttonStackRadius, style: .continuous))
        .padGlassEffectID("flightdeck.svs.pill", in: controlsNamespace)
    }

    private func svsButton(_ name: String, symbol: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 2) {
                Image(systemName: symbol).font(.padDetail)
                Text(name).font(.caption2.weight(.semibold)).lineLimit(1)
            }
            .foregroundStyle(PadTheme.value)
            .padding(.horizontal, PadStyle.Space.small)
            .frame(minWidth: 60, minHeight: PadStyle.target)
            .background(
                isOn ? Color.padWell : Color.clear,
                in: RoundedRectangle(cornerRadius: PadStyle.buttonRadius, style: .continuous)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private var pillDivider: some View {
        Rectangle()
            .fill(PadTheme.separator)
            .frame(width: 28, height: 1)
    }
}
