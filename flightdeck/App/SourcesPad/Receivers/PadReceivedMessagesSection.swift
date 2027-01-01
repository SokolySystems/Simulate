import FlightDeckKit
import SwiftUI

/// Counts of what arrived, and the last route messages as they were sent.
struct PadReceivedMessagesSection: View {
    let controller: FlightDeckController
    @AppStorage("sokoly.efb.altimeterUnit") private var unit: AltimeterUnit = .inHg

    var body: some View {
        let status = controller.panelStatus
        PadSection("Panel messages") {
            PadValueRow(label: "Panel", value: identity(status))
            PadDivider()
            PadValueRow(label: "Connection", value: Self.words(forPhase: status.panelPhase))
            PadDivider()
            PadValueRow(label: "Asked for its messages", value: status.panelRegistrationSent ? "Yes" : "No")
            PadDivider()
            PadValueRow(label: "Messages", value: "\(status.panelConnextRecords)")
            PadDivider()
            PadValueRow(label: "Position", value: "\(status.panelNmeaRxCount)")
            if let cabin = status.cabinPressureAltitudeFt {
                PadDivider()
                PadCabinRow(height: cabin, details: status.cabin)
            }
            if let tape = status.altimetry {
                PadDivider()
                PadValueRow(label: tape.altitudeLabel(unit: unit, device: PadDevice.name), value: tape.feet.map(PadFormat.feet) ?? "–")
            }
            PadDivider()
            PadValueRow(
                label: "Attitude", value: "\(status.panelAhrsRxCount)",
                detail: status.panelAhrsFormatHex.isEmpty ? nil : "Format \(status.panelAhrsFormatHex)"
            )
            PadDivider()
            PadValueRow(label: "Traffic", value: "\(status.panelTrafficRxCount)")
            PadDivider()
            PadValueRow(label: "Routes received", value: "\(status.panelRouteRxCount)")
            PadDivider()
            PadValueRow(label: "Routes sent", value: "\(status.panelRouteTxCount)")
            ForEach(status.receiver.issues) { issue in
                PadDivider()
                PadValueRow(label: issue.id, value: String(issue.count))
            }
            if let reason = status.panelRouteError {
                PadDivider()
                PadValueRow(label: "Unreadable routes", value: "\(status.panelUnreadableCount)", detail: reason)
            }
            if !status.panelLastFpnRaw.isEmpty {
                PadDivider()
                PadCodeRow(label: "Last route received", code: status.panelLastFpnRaw)
            }
            if !status.panelLastTxFpnRaw.isEmpty {
                PadDivider()
                PadCodeRow(label: "Last route sent", code: status.panelLastTxFpnRaw)
            }
        }
        PadSection("Traffic received") {
            PadValueRow(label: "From more than one source", value: "\(status.multiSourceTracks)")
            PadDivider()
            PadValueRow(label: "Duplicates left out", value: "\(status.dedupedGhostTracks)")
            PadDivider()
            PadValueRow(label: "This aircraft, left out", value: "\(status.omittedOwnshipTracks)")
            PadDivider()
            PadValueRow(label: "ADS-B receiver listens on port", value: String(controller.gdl90Port))
            PadDivider()
            PadValueRow(label: "Messages sent to Apple Vision Pro", value: "\(controller.cockpitFeedSummary.txPackets)")
        }
    }

    private func identity(_ status: PanelAndSurveillanceStatus) -> String {
        guard !status.panelModel.isEmpty else { return "Not identified" }
        return status.panelFirmware.isEmpty ? status.panelModel : "\(status.panelModel), version \(status.panelFirmware)"
    }

    /// Steps in which a panel accepts a device. A connection that does not come about stops at one.
    private static func words(forPhase phase: String) -> String {
        switch phase {
        case "disconnected": "Not connected"
        case "await_greeting": "Waiting for the panel to answer"
        case "await_handshake": "The panel answered"
        case "await_authorization": "Waiting for its question"
        case "await_acceptance": "Waiting to be accepted"
        case "await_capabilities": "Accepted, starting"
        case "authenticated": "Accepted"
        default: phase
        }
    }
}
