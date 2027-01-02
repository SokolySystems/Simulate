/// The same outcome for the cockpit prompt, transfer menu and confirmation.
public enum PanelSendResult: Equatable, Sendable {
    case failed(String)
    case confirmation(String)
    case sent
}

extension FlightDeckController {
    /// Check live delivery before either tap. Offline packet encoding is separate.
    public func attemptPanelSend(
        mode: PanelFlightPlanTransferMode? = nil, deviceName: String, confirming: Bool = false
    ) -> PanelSendResult {
        if isSimulatorWaitingForCode {
            return .failed("Not sent. Give the simulator its code first, in Connection details.")
        }
        let delivery = [
            "connected": isGarminAccessoryConnected || isConnextConnected,
            "accepted": panelStatus.panelAuthenticated,
            "has_route": !flightPlanWaypoints.isEmpty && celestialBody.isEarthWgs84,
        ]
        let invalid = PanelSendResult.failed("This route cannot be sent to the panel.")
        guard let eligibility = panelDecision(
            local: [], history: [], manual: false, automatic: false, options: ["delivery": delivery]
        ) else { return invalid }
        switch eligibility.failure {
        case .disconnected:
            return .failed("Not sent. Connect the panel and try again.")
        case .unaccepted:
            return .failed("The panel has not accepted this \(deviceName) yet. Reconnect and send again.")
        case .invalid:
            return invalid
        case nil:
            break
        }
        let packets = confirming ? confirmPanelSend() : sendPlanToPanel(mode: mode)
        if let warning = panelSendWarning { return .confirmation(warning) }
        guard !packets.isEmpty else { return invalid }
        if let prompt = activeCockpitFplPrompt, case .sendRouteToPanel = prompt {
            dismissCockpitFplPrompt(prompt)
        }
        return .sent
    }
}
