import FlightDeckKit
import SwiftUI

/// The buttons beside the view from the aircraft on a small screen, as large as those of the map. The choices
/// are in a menu, since a column of them would cover the altitude.
struct PadAircraftViewButtons: View {
    let controller: FlightDeckController
    let layers: PadLayerConfiguration
    let ground: MapGround
    @Binding var isLayersPanelExpanded: Bool
    @Binding var viewpoint: SvsSubMode
    @Binding var look: SvsLookOffset
    @Binding var showsHud: Bool

    @Namespace private var glass

    /// Glass closer than this flows together. The buttons at rest are just far enough apart.
    private static let spacing: CGFloat = 8

    var body: some View {
        PadGlassContainer(spacing: Self.spacing) {
            VStack(spacing: Self.spacing) {
                VStack(spacing: 0) {
                    PadLayersButton(
                        controller: controller, layers: layers, ground: ground, isExpanded: $isLayersPanelExpanded
                    )
                    viewMenu
                }
                .padMapGlass(.capsule, id: "always", in: glass, neighbour: look.isNonDefault ? "center" : nil)

                if look.isNonDefault {
                    centerButton.padMapGlass(.circle, id: "center", in: glass)
                }
            }
        }
        .animation(.smooth(duration: 0.4), value: look.isNonDefault)
    }

    private var viewMenu: some View {
        Menu {
            Picker("View", selection: $viewpoint) {
                ForEach(SvsSubMode.allCases) { Label($0.name, systemImage: $0.symbol).tag($0) }
            }
            .pickerStyle(.inline)
            if viewpoint == .fpv {
                Toggle("Head-up display", systemImage: "scope", isOn: $showsHud)
                if showsHud {
                    Toggle("Return after a glance", systemImage: "arrow.uturn.backward.circle", isOn: $look.returnsByItself)
                }
                if controller.panelStatus.imuActive && controller.panelStatus.mountCaged && controller.latestFrame?.readings.offerLevel != true {
                    Button("Set level as mounted now", systemImage: "level") { _ = controller.cageAttitudeZero() }
                }
            }
        } label: {
            Image(systemName: viewpoint.symbol)
                .font(.headline)
                .foregroundStyle(.primary)
                .contentTransition(.symbolEffect(.replace))
                .padMapButtonSize()
        }
        .buttonStyle(.plain)
        .accessibilityLabel("View")
        .accessibilityValue(viewpoint.name)
    }

    private var centerButton: some View {
        Button { withAnimation(.snappy) { look.reset() } } label: {
            Image(systemName: "dot.scope").font(.headline).padMapButtonSize()
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Look straight ahead again")
    }
}

extension SvsLookOffset {
    /// Whether the view turns forward again after a glance. Switched on, it does so at once.
    var returnsByItself: Bool {
        get { automaticReturn }
        set {
            automaticReturn = newValue
            if newValue { reset() }
        }
    }
}
