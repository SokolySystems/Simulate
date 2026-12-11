import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("ForeFlight Beacon & fs2ff Compatibility")
struct ForeFlightFs2ffCompatTests {
    @Test("extractExternalSimPrefix strips XTRAFFIC before XTRA and parses MSFS / X-Plane cleanly")
    func extractsExternalSimPrefixesAccurately() {
        #expect(
            FlightDeckController.extractExternalSimPrefix(
                from: Data("XGPSMSFS,-74.1687,40.6925,850.5,45.2,61.7".utf8)
            ) == "MSFS"
        )
        #expect(
            FlightDeckController.extractExternalSimPrefix(
                from: Data("XATTMSFS,44.5,2.3,-12.5,,,,,,,,,".utf8)
            ) == "MSFS"
        )
        #expect(
            FlightDeckController.extractExternalSimPrefix(
                from: Data("XTRAFFICMSFS,1234,40.7100,-74.1500,3200,450,1,210,145,UAL123".utf8)
            ) == "MSFS"
        )
        #expect(
            FlightDeckController.extractExternalSimPrefix(
                from: Data("XTRAX-Plane 12,0xA8FCAA,40.70,-74.16,5100,-200,1,218,140,JBU1990".utf8)
            ) == "X-Plane 12"
        )
    }

    @Test("fs2ff MSFS XGPS + XATT + XTRAFFIC wire format drives FlightDeckController cleanly")
    func ingestsFs2ffMsfsDatagrams() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        controller.autoConnectSimulator = false

        let datagram = """
        XGPSMSFS,-74.16870,40.69250,850.5,45.2,61.733
        XATTMSFS,44.5,2.3,-12.5,,,,,,,,,
        XTRAFFICMSFS,1234,40.71000,-74.15000,3200,450,1,210,145,UAL123
        """
        let accepted = controller.ingestXPlaneUdpBytes(Data(datagram.utf8), nowMs: 2_000)
        #expect(accepted == 3)
        #expect(controller.externalSimLabel == "MSFS")
        #expect(controller.sourceMode == .gdl90LiveUdp)

        let frame = try #require(controller.stepFrame(nowMs: 2_050))
        #expect(abs((frame.ownship.pitchDeg ?? 0) - 2.3) < 0.25)
        #expect(abs((frame.ownship.rollDeg ?? 0) + 12.5) < 0.25)
        #expect(frame.traffic.contains { $0.callsign == "UAL123" })
    }
}
