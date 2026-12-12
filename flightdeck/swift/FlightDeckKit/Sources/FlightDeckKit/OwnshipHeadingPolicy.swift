import Foundation

/// Compass cardinal naming ported from `Pilotage`'s `CompassRose` ergonomics:
/// pairs upright cardinal abbreviations with spoken full directions for VoiceOver.
public enum CompassHeading {
    private static let points = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
    private static let spokenNames: [String: String] = [
        "N": "north",
        "NE": "north east",
        "E": "east",
        "SE": "south east",
        "S": "south",
        "SW": "south west",
        "W": "west",
        "NW": "north west",
    ]

    /// Eight-point cardinal label (`N`, `NE`, ..., `NW`) for a true heading/bearing in degrees.
    public static func cardinal(_ headingDegrees: Double) -> String {
        guard headingDegrees.isFinite else { return "N" }
        let normalised = (headingDegrees.truncatingRemainder(dividingBy: 360.0) + 360.0)
            .truncatingRemainder(dividingBy: 360.0)
        let index = Int((normalised / 45.0).rounded()) % points.count
        return points[index]
    }

    /// Full spoken cardinal phrase (`north`, `north east`, ..., `north west`) for VoiceOver.
    public static func spokenHeading(_ headingDegrees: Double) -> String {
        spokenNames[cardinal(headingDegrees)] ?? "north"
    }
}

/// Source that supplied the plotted ownship position.
public enum OwnshipPositionSource: String, Equatable, Sendable {
    /// Aircraft fuselage position from panel, Connext, GDL-90, or ADS-B.
    case aircraft
    /// This iPad / device's own CoreLocation receiver.
    case device
}

/// Physical reference behind a resolved heading value (strictly separated per `Pilotage` one-lane rule).
public enum OwnshipHeadingSource: String, Equatable, Sendable {
    /// Aircraft true nose heading from panel / AHRS / magnetometer.
    case aircraft
    /// Device magnetometer corrected for true north by the OS.
    case deviceTrue
    /// Uncorrected device magnetic magnetometer reading.
    case deviceMagnetic
    /// GNSS course over ground (direction of travel, never aircraft nose attitude).
    case courseOverGround
}

/// Resolved heading coupled with the physical lane that produced it.
public struct OwnshipResolvedHeading: Equatable, Sendable {
    /// Clockwise degrees from north (`0..<360` when normalized, finite).
    public let degrees: Double
    /// Physical reference lane.
    public let source: OwnshipHeadingSource

    public init(degrees: Double, source: OwnshipHeadingSource) {
        self.degrees = degrees
        self.source = source
    }
}

/// Enforces `Pilotage`'s strict separation between aircraft heading, device compass heading,
/// and GNSS course-over-ground:
/// - **Map rotation (`Track Up` / `Heading Up`)** uses aircraft true heading first, then
///   device compass heading, then GNSS ground track (`>= 3 kt`).
/// - **Ownship symbol rotation (`headingForOwnshipMark`)** obeys the one-lane rule: an
///   aircraft-positioned symbol turns **only** with aircraft heading (never rotated by a tablet
///   compass held on a kneeboard, and never faked from crabbed ground track when heading is withheld);
///   a device-positioned symbol turns **only** with device compass heading.
public enum OwnshipHeadingPolicy {
    /// Best heading reference for rotating a heading/track-up chart (`aircraft` -> `device` -> `COG >= 3 kt`).
    public static func headingForMapRotation(
        ownship: OwnshipSnapshot?,
        deviceHeadingDeg: Double?,
        deviceHeadingIsTrue: Bool
    ) -> OwnshipResolvedHeading? {
        if let hdg = ownship?.trueHeadingDeg, hdg.isFinite {
            return OwnshipResolvedHeading(degrees: hdg, source: .aircraft)
        }
        if let devHdg = deviceHeadingDeg, devHdg.isFinite {
            return OwnshipResolvedHeading(
                degrees: devHdg,
                source: deviceHeadingIsTrue ? .deviceTrue : .deviceMagnetic
            )
        }
        if let own = ownship,
           let trk = own.groundTrackTrueDeg,
           trk.isFinite,
           (own.groundSpeedKt ?? 0.0) >= 3.0 {
            return OwnshipResolvedHeading(degrees: trk, source: .courseOverGround)
        }
        return nil
    }

    /// Strict one-lane nose heading for drawing the ownship icon (`nil` when heading is withheld).
    public static func headingForOwnshipMark(
        ownship: OwnshipSnapshot,
        positionSource: OwnshipPositionSource,
        deviceHeadingDeg: Double?,
        deviceHeadingIsTrue: Bool
    ) -> OwnshipResolvedHeading? {
        switch positionSource {
        case .aircraft:
            guard let hdg = ownship.trueHeadingDeg, hdg.isFinite else { return nil }
            return OwnshipResolvedHeading(degrees: hdg, source: .aircraft)
        case .device:
            guard let devHdg = deviceHeadingDeg, devHdg.isFinite else { return nil }
            return OwnshipResolvedHeading(
                degrees: devHdg,
                source: deviceHeadingIsTrue ? .deviceTrue : .deviceMagnetic
            )
        }
    }
}
