import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("Cross-Platform Wi-Fi Simulator Panel Discovery (Rust FFI)")
struct SimulatorPanelDiscoveryTests {
    @Test("Valid Simulate UDP beacon normalizes ::ffff:/zone host via Rust and populates discoveredSimulators")
    func ingestsValidSimulateBeaconViaRustFfi() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = false

        let beacon = """
        {"App":"Simulate","Protocol":"simulate-panel-v1","Host":"Mac-Studio","Vehicle":"C172SP","Connext":{"port":4500},"GDL90":{"port":4000},"Clients":1}
        """
        let accepted = controller.ingestDiscoveryBeacon(
            Data(beacon.utf8),
            senderAddress: "::ffff:192.168.1.24%en0",
            nowMs: 1_000
        )
        #expect(accepted)
        #expect(controller.discoveredSimulators.count == 1)

        let sim = controller.discoveredSimulators.first
        #expect(sim?.host == "Mac-Studio")
        #expect(sim?.vehicle == "C172SP")
        #expect(sim?.address == "192.168.1.24")
        #expect(sim?.connextPort == 4500)
        #expect(sim?.gdl90Port == 4000)
        #expect(sim?.clients == 1)
    }

    @Test("Non-Simulate or malformed beacons are rejected cleanly by Rust FFI")
    func rejectsInvalidAndForeignBeacons() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = false

        let other = #"{"App":"ForeFlight","Connext":{"port":4500}}"#
        #expect(!controller.ingestDiscoveryBeacon(Data(other.utf8), senderAddress: "192.168.1.50", nowMs: 2_000))
        #expect(!controller.ingestDiscoveryBeacon(Data("not-json".utf8), senderAddress: "192.168.1.50", nowMs: 2_100))
        #expect(controller.discoveredSimulators.isEmpty)
    }

    @Test("Stale discovered simulators expire via Rust TTL when refreshed")
    func expiresStaleSimulatorsViaRustTtl() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = false

        let beacon = #"{"App":"Simulate","Protocol":"simulate-panel-v1","Host":"SimHost","Vehicle":"DA40","Connext":{"port":4500},"GDL90":{"port":4000},"Clients":0}"#
        #expect(controller.ingestDiscoveryBeacon(Data(beacon.utf8), senderAddress: "192.168.1.24", nowMs: 1_000))
        #expect(controller.discoveredSimulators.count == 1)

        controller.refreshDiscoveredSimulators(nowMs: 16_000)
        #expect(controller.discoveredSimulators.isEmpty)
    }

    @Test("Auto-connect does not recursively storm reconnects across repeated beacons or session resets")
    func autoConnectRespectsInFlightAndCooldownGuards() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = true
        let initialRx = controller.panelStatus.panelRouteRxCount

        let beacon = #"{"App":"Simulate","Protocol":"simulate-panel-v1","Host":"SimHost","Vehicle":"C172SP","Connext":{"port":4500},"GDL90":{"port":4000},"Clients":0}"#
        // Repeatedly ingesting beacons and invoking reset/refresh must not recurse or stack-overflow
        // even when connecting to a black-hole / unroutable host.
        for step in 0..<10 {
            let nowMs = UInt64(10_000 + step * 100)
            #expect(controller.ingestDiscoveryBeacon(Data(beacon.utf8), senderAddress: "127.0.0.1", nowMs: nowMs))
            controller.resetConnextSession()
            controller.refreshPanelAndSurveillanceStatus()
        }

        #expect(controller.discoveredSimulators.count == 1)
        #expect(controller.connectedSimulatorLabel == "SimHost (C172SP)")
        #expect(controller.panelStatus.panelRouteRxCount == initialRx)
        controller.toggleConnextConnection()
    }

    @Test("X-Plane / MSFS ForeFlight UDP (:49002) drives ownship, attitude, traffic, and UDP-only discovery")
    func xplaneMsfsUdpInteropViaRustFfi() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = true

        let msfsBeacon = #"{"App":"MSFS","Host":"Desktop-PC","Vehicle":"A320neo","GDL90":{"port":4000}}"#
        #expect(controller.ingestDiscoveryBeacon(Data(msfsBeacon.utf8), senderAddress: "192.168.1.44", nowMs: 1_000))
        #expect(controller.discoveredSimulators.count == 1)
        #expect(controller.discoveredSimulators.first?.connextPort == 0)
        #expect(!controller.isConnextConnecting)

        let datagram = """
        XGPSX-Plane 12,-74.16870,40.69250,1524.0,36.0,61.733
        XATTX-Plane 12,38.0,4.5,-8.0
        XTRAX-Plane 12,0xA8FCAA,40.70000,-74.16000,5100,-200,1,218,140,JBU1990
        """
        let accepted = controller.ingestXPlaneUdpBytes(Data(datagram.utf8), nowMs: 2_000)
        #expect(accepted == 3)
        #expect(controller.externalSimLabel == "X-Plane 12")
        #expect(controller.externalSimPacketsReceived >= 3)
        #expect(controller.sourceMode == .gdl90LiveUdp)

        let frame = try #require(controller.stepFrame(nowMs: 2_050))
        let lat = try #require(frame.ownship.latitudeDeg)
        let pitch = try #require(frame.ownship.pitchDeg)
        #expect(abs(lat - 40.6925) < 1e-3)
        #expect(abs(pitch - 4.5) < 0.2)
        #expect(frame.traffic.contains { $0.callsign == "JBU1990" })
    }
}
