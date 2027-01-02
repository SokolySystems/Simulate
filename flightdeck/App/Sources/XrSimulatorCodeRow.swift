import FlightDeckKit
import SwiftUI

/// Asks for the code of the connected simulator, which it needs before it takes a route.
struct XrSimulatorCodeRow: View {
    let controller: FlightDeckController

    @State private var code = ""

    var body: some View {
        if controller.isSimulatorWaitingForCode {
            HStack(spacing: 8) {
                TextField("Code on the simulator's EFB", text: $code)
                    .textFieldStyle(.roundedBorder)
                    .keyboardType(.numberPad)
                    .font(.caption)
                Button("Pair") {
                    Task { await controller.pairWithSimulator(code: code) }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.mini)
                .disabled(
                    controller.simulatorPairing == .givingCode || !FlightDeckController.isSimulatorCode(code)
                )
            }
            if let problem {
                Text(problem)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var problem: String? {
        switch controller.simulatorPairing {
        case .needsCode(.wrongCode): "This is not the code that the simulator shows."
        case .needsCode(.tooManyWrongCodes): "Too many wrong codes. Try again in a minute."
        case .needsCode(.noAnswer): "The simulator did not answer. Try again."
        case .needsCode(nil), .givingCode, .notAsked, .paired: nil
        }
    }
}
