import IndicateAppleDisplay
import SwiftUI
import FlightDeckKit

@main
struct FlightDeckXRApp: App {
    private static let crownProgressiveStyle = ProgressiveImmersionStyle(
        immersion: 0.10...Double(SvsBlendWeights.maxVirtualOpacity),
        initialAmount: 0.55
    )

    @State private var controller: FlightDeckController = {
        let c = FlightDeckController(body: .earthWgs84Egm96)
        // Default to Natural See-Through (`14%` subtle terrain contour grid, `86%` pure outside passthrough).
        c.crownTurn = 0.16
        return c
    }()
    @State private var isImmersiveOpen = false
    /// Default `.mixed` keeps 100% undimmed camera passthrough of the real cockpit & sky;
    /// `ProgressiveImmersionStyle` is opt-in only when the pilot wants simulated IMC environment dimming.
    @State private var useProgressiveCrownStyle = false
    @State private var immersionStyle: ImmersionStyle = .mixed

    var body: some Scene {
        WindowGroup("Sokoly Flight Deck", id: "cockpit-deck") {
            CockpitControlView(
                controller: controller,
                isImmersiveOpen: $isImmersiveOpen,
                useProgressiveCrownStyle: $useProgressiveCrownStyle
            )
            .onChange(of: useProgressiveCrownStyle) { _, progressive in
                immersionStyle = progressive ? Self.crownProgressiveStyle : .mixed
            }
        }
        .windowResizability(.contentSize)
        .defaultSize(width: 1320, height: 880)
        .defaultWindowPlacement { _, _ in
            // Place cockpit control window in the lower glare-shield / lap utility zone so the
            // forward horizon and sky remain 100% unobstructed in natural see-through SVS.
            WindowPlacement(.utilityPanel)
        }

        WindowGroup("3D Terrain Situation Volume", id: "terrain-volume") {
            InstrumentVolume(display: controller.terrainVolumeDisplay)
        }
        .windowStyle(.volumetric)
        .defaultSize(width: 0.46, height: 0.32, depth: 0.46, in: .meters)

        ImmersiveSpace(id: "svs-mixed") {
            SvsImmersiveView(
                controller: controller,
                isImmersiveOpen: $isImmersiveOpen
            )
        }
        .immersionStyle(
            selection: $immersionStyle,
            in: .mixed,
            Self.crownProgressiveStyle
        )
    }
}
