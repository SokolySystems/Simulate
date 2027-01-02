import FlightDeckKit
import SwiftUI

/// The code of the connected simulator, which it asks for before it takes a route.
struct PadSimulatorCodeRows: View {
    let controller: FlightDeckController

    @State private var code = ""

    var body: some View {
        switch controller.simulatorPairing {
        case .notAsked:
            EmptyView()
        case .paired:
            PadDivider()
            PadStatusLabel(status: .good, text: "Takes routes from this \(PadDevice.name)").padRow()
        case .givingCode:
            entry(problem: nil, isGiving: true)
        case let .needsCode(problem):
            entry(problem: problem, isGiving: false)
        }
    }

    @ViewBuilder
    private func entry(problem: SimulatorCodeProblem?, isGiving: Bool) -> some View {
        PadDivider()
        PadTextRow(
            label: "Code of the simulator", detail: "Six figures on the tablet in its cockpit",
            prompt: "000000", text: $code
        )
        .keyboardType(.numberPad)
        PadDivider()
        PadActionRow(
            title: isGiving ? "Pairing" : "Pair",
            detail: "The simulator takes routes from this \(PadDevice.name) once it has the code"
        ) {
            Task { await controller.pairWithSimulator(code: code) }
        }
        .disabled(isGiving || !FlightDeckController.isSimulatorCode(code))
        if let problem {
            PadDivider()
            PadStatusLabel(status: .caution, text: problem.words).padRow()
        }
    }
}

private extension SimulatorCodeProblem {
    var words: String {
        switch self {
        case .wrongCode: "This is not the code that the simulator shows."
        case .tooManyWrongCodes: "Too many wrong codes. Try again in a minute."
        case .noAnswer: "The simulator did not answer. Try again."
        }
    }
}
