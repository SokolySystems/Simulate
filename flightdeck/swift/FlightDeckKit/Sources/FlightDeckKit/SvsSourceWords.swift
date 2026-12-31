import Foundation

/// Says where position and attitude come from, and whether one of them is missing.
public struct SvsSourceSummary: Equatable, Sendable {
    public let text: String
    /// Synthetic vision still renders without position or attitude, but not from where the aircraft is.
    public let isIncomplete: Bool
}

extension PanelAndSurveillanceStatus {
    public var svsSources: SvsSourceSummary { svsSources(device: "device") }

    /// Use the name of the device when it supplies both sensors.
    public func svsSources(device: String) -> SvsSourceSummary {
        if navSource == "OWN GPS", attitudeSource == "OWN IMU" {
            return SvsSourceSummary(text: "Position and attitude from this \(device)", isIncomplete: false)
        }
        return switch (Self.sourceWords(navSource), Self.sourceWords(attitudeSource)) {
        case (nil, nil):
            SvsSourceSummary(text: "No position or attitude", isIncomplete: true)
        case (nil, let attitude?):
            SvsSourceSummary(text: "No position, attitude from \(attitude)", isIncomplete: true)
        case (let position?, nil):
            SvsSourceSummary(text: "No attitude, position from \(position)", isIncomplete: true)
        case (let position?, let attitude?) where position == attitude:
            SvsSourceSummary(text: "Position and attitude from \(position)", isIncomplete: false)
        case (let position?, let attitude?):
            SvsSourceSummary(text: "Position from \(position), attitude from \(attitude)", isIncomplete: false)
        }
    }

    /// Words for a source that the sensor fusion names, `nil` when it says that there is none.
    private static func sourceWords(_ source: String) -> String? {
        switch source {
        case "PANEL GNSS", "PANEL AHRS", "PANEL FALLBACK": "the panel"
        case "PANEL AHRS+IMU": "the panel and this device"
        case "GDL-90 WAAS", "GDL-90 GNSS", "GDL-90 AHRS": "the ADS-B receiver"
        case "OWN GPS", "OWN GPS+BARO", "OWN IMU", "PANEL GNSS+IMU": "this device"
        case "GNSS KINEMATIC": "the GPS track"
        case "COCKPIT LINK GNSS", "COCKPIT LINK IMU", "COCKPIT LINK AHRS": "the cockpit link"
        case "SIM": "the simulation"
        case "KML": "the recording"
        case "PANEL (NO FIX)": nil
        case _ where source.hasPrefix("NO "): nil
        default: nil
        }
    }
}

extension SvsViewpoint {
    /// Where the view stands when that is not the aircraft's position.
    public var substituteWords: String? {
        switch source {
        case .gnss: nil
        case .staleOwnship: "Seen from the last known position"
        case .departure(let ident): "Seen from \(ident) along the first leg"
        case .mapCenter: "Seen from the middle of the map"
        }
    }
}
