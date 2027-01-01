import Foundation

/// Display preference only. The selected pressure belongs to the Rust session.
public enum AltimeterUnit: String, Sendable {
    case inHg
    case hpa

    /// Format the current selection or the initial preview.
    public func text(_ setting: HudAltimetry.Setting) -> String {
        pressure(setting.inHg, setting.hpa)
    }

    /// The offer and the station row always display the same detent.
    public func text(_ station: HudAltimetry.Station) -> String {
        pressure(station.inHg, station.hpa)
    }

    /// Format the field-elevation reference without changing the dial.
    public func text(_ field: HudAltimetry.Field) -> String {
        pressure(field.inHg, field.hpa)
    }

    /// Send the pilot's displayed detent in the chosen unit.
    public func accept(_ station: HudAltimetry.Station) -> (action: AltimeterAction, value: Int32)? {
        if let token = station.token { return (reportAction, token) }
        let detent = self == .hpa ? station.hpa : station.inHg * 100
        guard let value = Int32(exactly: detent.rounded()) else { return nil }
        return (self == .hpa ? .hectopascals : .inches, value)
    }

    /// Rust resolves the exact observation again when tapped.
    public var reportAction: AltimeterAction { self == .hpa ? .reportHpa : .reportInches }

    private func pressure(_ inches: Double, _ hectopascals: Double) -> String {
        switch self {
        case .inHg: String(format: "%.2f inHg", inches)
        case .hpa: String(format: "%.0f hPa", hectopascals)
        }
    }
}

public extension HudAltimetry {
    /// Keep the label and height together when the selected setting outlives its source.
    func altitudeLabel(unit: AltimeterUnit, device: String) -> String {
        let suffix = source == .device ? " \(device)" : ""
        switch reference {
        case .msl: return "GPS altitude"
        case .standard: return "STD" + suffix
        case .baro:
            guard let setting else { return "–" }
            let pressure = unit == .hpa ? unit.text(setting) : String(format: "%.2f", setting.inHg)
            return "Baro \(pressure)" + suffix
        }
    }

    /// Full text for VoiceOver and for the altimeter page.
    func note(device: String) -> String? {
        guard let notice else { return nil }
        switch notice {
        case .panelLost: return "Panel altitude lost, using \(device)"
        case .pressureDifference:
            guard let differenceFt else { return nil }
            let feet = String(format: "%.0f ft", differenceFt)
            if offsetChange == true {
                return "Panel and \(device) altitude difference changed by \(feet). Check altimeter and static system."
            }
            return "Panel and \(device) altitude differ by \(feet). Check altimeter and static system."
        default: return notice.rawValue
        }
    }
}
