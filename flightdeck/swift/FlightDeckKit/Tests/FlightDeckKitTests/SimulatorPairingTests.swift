import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("Pairing with a simulator")
struct SimulatorPairingTests {
    /// A simulator that knows one code.
    private actor Simulator {
        private(set) var isPaired = false
        private(set) var requests: [URLRequest] = []

        func answer(_ request: URLRequest) throws -> (Data, URLResponse) {
            requests.append(request)
            var status = 200
            if request.httpMethod == "POST" {
                switch request.value(forHTTPHeaderField: "X-Pairing-Code") {
                case "040917": isPaired = true
                case "999999": status = 429
                default: status = 403
                }
            }
            let url = try #require(request.url)
            let response = try #require(
                HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)
            )
            return (Data("{\"paired\":\(isPaired)}".utf8), response)
        }
    }

    private func makeController(_ simulator: Simulator, pairingPort: Int = 4501) -> FlightDeckController {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = false
        controller.simulatorPairingClient = SimulatorPairingClient { try await simulator.answer($0) }
        let beacon = """
        {"App":"Simulate","Host":"PC","Vehicle":"C172SP","Connext":{"port":4500},"GDL90":{"port":4000},\
        "Pairing":{"port":\(pairingPort)},"Clients":0}
        """
        #expect(controller.ingestDiscoveryBeacon(Data(beacon.utf8), senderAddress: "192.0.2.7", nowMs: 1_000))
        controller.connextHost = "192.0.2.7"
        controller.connextPort = 4500
        return controller
    }

    @Test("A simulator that has not paired this device is given the code, and routes wait for it")
    func codeIsAskedForAndGiven() async throws {
        let simulator = Simulator()
        let controller = makeController(simulator)
        #expect(controller.simulatorPairing == .notAsked)

        controller.isConnextConnected = true
        await controller.simulatorPairingTask?.value
        #expect(controller.simulatorPairing == .needsCode(nil))
        #expect(controller.isSimulatorWaitingForCode)

        controller.flightPlanWaypoints = [
            FlightPlanWaypoint(ident: "KDOV", name: "Dover", latitudeDeg: 39.13, longitudeDeg: -75.466),
            FlightPlanWaypoint(ident: "KEWR", name: "Newark", latitudeDeg: 40.6925, longitudeDeg: -74.1687),
        ]
        #expect(controller.sendPlanToPanel().isEmpty)
        let attempt = controller.attemptPanelSend(deviceName: "iPad")
        #expect(attempt == .failed("Not sent. Give the simulator its code first, in Connection details."))

        await controller.pairWithSimulator(code: "123456")
        #expect(controller.simulatorPairing == .needsCode(.wrongCode))
        await controller.pairWithSimulator(code: "999999")
        #expect(controller.simulatorPairing == .needsCode(.tooManyWrongCodes))
        await controller.pairWithSimulator(code: " 040917 ")
        #expect(controller.simulatorPairing == .paired)
        #expect(!controller.isSimulatorWaitingForCode)
        #expect(!controller.sendPlanToPanel().isEmpty)

        let asked = await simulator.requests
        #expect(asked.allSatisfy { $0.url?.absoluteString == "http://192.0.2.7:4501/api/pair" })

        controller.isConnextConnected = false
        #expect(controller.simulatorPairing == .notAsked)
        controller.isConnextConnected = true
        await controller.simulatorPairingTask?.value
        #expect(controller.simulatorPairing == .paired)
    }

    @Test("An older simulator is not asked")
    func olderSimulatorIsNotAsked() async {
        let simulator = Simulator()
        let controller = makeController(simulator, pairingPort: 0)
        controller.isConnextConnected = true
        #expect(controller.simulatorPairingTask == nil)
        #expect(!controller.isSimulatorWaitingForCode)
        #expect(await simulator.requests.isEmpty)
    }

    @Test("A code has six figures")
    func codeHasSixFigures() {
        #expect(FlightDeckController.isSimulatorCode("040917 "))
        #expect(!FlightDeckController.isSimulatorCode("40917"))
        #expect(!FlightDeckController.isSimulatorCode("04091a"))
    }

    @Test("An IPv6 address is written in brackets")
    func addressOfVersionSix() {
        let simulator = DiscoveredSimulatorPanel(
            id: "s", address: "fd00::7", host: "PC", connextPort: 4500, pairingPort: 4501
        )
        let url = SimulatorPairingClient.request(to: simulator)?.url
        #expect(url?.absoluteString == "http://[fd00::7]:4501/api/pair")
    }
}
