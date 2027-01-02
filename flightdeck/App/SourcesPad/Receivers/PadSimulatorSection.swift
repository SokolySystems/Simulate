import FlightDeckKit
import SwiftUI

/// Flight simulators on the same Wi-Fi.
struct PadSimulatorSection: View {
    @Bindable var controller: FlightDeckController

    var body: some View {
        PadSection("Simulators on Wi-Fi") {
            PadSwitchRow(label: "Connect by itself", isOn: $controller.autoConnectSimulator)
            if let name = controller.externalSimLabel, controller.externalSimPacketsReceived > 0 {
                PadDivider()
                PadStatusLabel(status: .good, text: "Receiving from \(name)").padRow()
            }
            PadDivider()
            if controller.discoveredSimulators.isEmpty {
                PadPlaceholder(
                    kind: .empty, title: "None found",
                    message: "Simulate, X-Plane and Microsoft Flight Simulator appear here. "
                        + "X-Plane sends to port \(String(controller.xplaneUdpPort))."
                )
            }
            ForEach(Array(controller.discoveredSimulators.enumerated()), id: \.element.id) { index, simulator in
                if index > 0 { PadDivider() }
                row(for: simulator)
                if isConnected(to: simulator) { PadSimulatorCodeRows(controller: controller) }
            }
        }
    }

    private func row(for simulator: DiscoveredSimulatorPanel) -> some View {
        let ports = simulator.connextPort > 0
            ? "panel port \(String(simulator.connextPort)), traffic port \(String(simulator.gdl90Port))"
            : "ports \(String(simulator.gdl90Port)) and \(String(controller.xplaneUdpPort))"
        return PadControlRow(
            label: "\(simulator.host), \(simulator.vehicle)", detail: "\(simulator.address), \(ports)"
        ) {
            if isConnected(to: simulator) {
                PadStatusLabel(status: .good, text: "Connected")
            } else {
                Button("Connect") { controller.connectDiscoveredSimulator(simulator) }
                    .buttonStyle(.bordered)
                    .frame(minHeight: PadStyle.target)
                    .accessibilityLabel("Connect to \(simulator.host)")
            }
        }
    }

    private func isConnected(to simulator: DiscoveredSimulatorPanel) -> Bool {
        guard simulator.connextPort > 0 else {
            return controller.sourceMode == .gdl90LiveUdp
                && (controller.connectedSimulatorLabel ?? "").hasPrefix(simulator.host)
        }
        return controller.isConnextConnected && controller.connextHost == simulator.address
            && controller.connextPort == simulator.connextPort
    }
}
