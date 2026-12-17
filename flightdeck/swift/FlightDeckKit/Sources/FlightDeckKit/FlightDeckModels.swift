import Foundation
@_exported import IndicateAppleDisplay
import simd

/// Distinct physical celestial bodies supported by `FlightDeckKit` (never duplicating Earth across vertical datums).
public enum PrimaryCelestialBody: String, Codable, CaseIterable, Identifiable, Sendable {
    /// Earth (`WGS-84` reference ellipsoid, `a = 6,378.137 km`, `g = 9.81 m/s²`).
    case earth = "Earth"
    /// The Moon (`IAU` mean sphere, `R = 1,737.400 km`, `g = 1.62 m/s²`, vacuum sky).
    case moon = "Moon"
    /// Mars (`IAU` oblate spheroid, `a = 3,396.190 km`, `b = 3,376.200 km`, `g = 3.72 m/s²`).
    case mars = "Mars"

    public var id: String { rawValue }

    /// Explicit reference figure & surface gravity summary.
    public var figureSummary: String {
        switch self {
        case .earth: "WGS-84 Ellipsoid · a=6378.137 km · g=9.81 m/s²"
        case .moon: "IAU Sphere · R=1737.400 km · g=1.62 m/s² · Vacuum"
        case .mars: "IAU Spheroid · a=3396.190 km · g=3.72 m/s²"
        }
    }

    /// SF Symbol icon representing the celestial body.
    public var symbolName: String {
        switch self {
        case .earth: "globe.americas.fill"
        case .moon: "moon.stars.fill"
        case .mars: "circle.hexagongrid.fill"
        }
    }
}

/// Vertical height datum on `WGS-84` Earth (`MSL` orthometric geoid height vs. `HAE` geometric ellipsoidal height).
public enum EarthVerticalDatum: String, CaseIterable, Identifiable, Sendable {
    /// Orthometric height above the `EGM96` geoid (`MSL` — standard FAA charts, baro & GNSS aviation altimetry).
    case egm96Msl = "MSL"
    /// Pure geometric height above the `WGS-84` reference ellipsoid (`HAE` — raw GNSS / INS sensor output).
    case wgs84Hae = "HAE"

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .egm96Msl: "MSL (EGM96 Geoid)"
        case .wgs84Hae: "HAE (WGS-84 Ellipsoid)"
        }
    }

    public var subtitle: String {
        switch self {
        case .egm96Msl: "Orthometric altitude above mean sea level"
        case .wgs84Hae: "Geometric height above WGS-84 ellipsoid"
        }
    }
}

/// Explicitly declared celestial body, reference ellipsoid/spheroid, and vertical datum wire code.
///
/// Nothing in `FlightDeckKit` assumes Earth or `WGS-84` implicitly: callers must select and pass
/// an explicit `CelestialBody` when constructing or reconfiguring an `FlightDeckController`.
public enum CelestialBody: UInt8, CaseIterable, Identifiable, Sendable {
    /// Earth on the `WGS-84` ellipsoid with orthometric heights above the `EGM96` geoid (`MSL`).
    case earthWgs84Egm96 = 0
    /// Earth on the `WGS-84` ellipsoid with pure ellipsoidal (`HAE`) heights.
    case earthWgs84Ellipsoid = 1
    /// The Moon on the `IAU` mean sphere (`R = 1,737.4 km`, `GRAIL` `g = 1.62 m/s²`, vacuum sky).
    case moonIauSphere = 2
    /// Mars on the `IAU` oblate spheroid (`a = 3,396.19 km`, `b = 3,376.20 km`, `g = 3.72 m/s²`).
    case marsIauSpheroid = 3

    public var id: UInt8 { rawValue }

    /// Resolves a distinct celestial body + Earth vertical datum into its explicit `CelestialBody`.
    public static func resolve(
        primary: PrimaryCelestialBody,
        earthVerticalDatum: EarthVerticalDatum = .egm96Msl
    ) -> CelestialBody {
        switch primary {
        case .earth:
            earthVerticalDatum == .wgs84Hae ? .earthWgs84Ellipsoid : .earthWgs84Egm96
        case .moon:
            .moonIauSphere
        case .mars:
            .marsIauSpheroid
        }
    }

    /// Primary celestial body without duplicating Earth across vertical datums.
    public var primaryBody: PrimaryCelestialBody {
        switch self {
        case .earthWgs84Egm96, .earthWgs84Ellipsoid: .earth
        case .moonIauSphere: .moon
        case .marsIauSpheroid: .mars
        }
    }

    /// Active Earth vertical datum when `primaryBody == .earth` (`.egm96Msl` fallback otherwise).
    public var earthVerticalDatum: EarthVerticalDatum {
        switch self {
        case .earthWgs84Ellipsoid: .wgs84Hae
        case .earthWgs84Egm96, .moonIauSphere, .marsIauSpheroid: .egm96Msl
        }
    }

    /// Compact body abbreviation.
    public var abbrevLabel: String {
        switch self {
        case .earthWgs84Egm96, .earthWgs84Ellipsoid: "EARTH"
        case .moonIauSphere: "MOON"
        case .marsIauSpheroid: "MARS"
        }
    }

    /// Explicit aviation/astronautics badge text declaring both body and vertical datum.
    public var badgeLabel: String {
        switch self {
        case .earthWgs84Egm96: "EARTH · WGS-84 / EGM96 MSL"
        case .earthWgs84Ellipsoid: "EARTH · WGS-84 HAE"
        case .moonIauSphere: "MOON · IAU 1737.4 KM"
        case .marsIauSpheroid: "MARS · IAU SPHEROID"
        }
    }

    /// Physical geodesy and gravity summary shown in the body selector menu.
    public var geodesySummary: String {
        switch self {
        case .earthWgs84Egm96: "a=6378.137 km · EGM96 Geoid · g=9.81 m/s²"
        case .earthWgs84Ellipsoid: "a=6378.137 km · Ellipsoidal HAE · g=9.81 m/s²"
        case .moonIauSphere: "R=1737.400 km · GRAIL J2 · g=1.62 m/s² · No Atm"
        case .marsIauSpheroid: "a=3396.190 km · IAU Spheroid · g=3.72 m/s²"
        }
    }

    /// Altitude datum tag used in English UI telemetry readouts.
    public var altitudeDatumTag: String {
        switch self {
        case .earthWgs84Egm96: "MSL"
        case .earthWgs84Ellipsoid: "HAE"
        case .moonIauSphere: "IAU"
        case .marsIauSpheroid: "IAU"
        }
    }

    /// Whether this body is `WGS-84` Earth (where `FAA NASR`, `VFR` charts, `WMM2025`, and `ADS-B` apply).
    public var isEarthWgs84: Bool {
        switch self {
        case .earthWgs84Egm96, .earthWgs84Ellipsoid: true
        case .moonIauSphere, .marsIauSpheroid: false
        }
    }
}

/// Physical ellipsoid, render-sphere bounds, and gravity parameters queried from `sim-geo`.
public struct CelestialBodyParameters: Equatable, Sendable {
    public let body: CelestialBody
    public let renderRadiusMeters: Double
    public let highestGroundMeters: Double
    public let lowestGroundMeters: Double
    public let semiMajorMeters: Double
    public let semiMinorMeters: Double
    public let surfaceGravityMps2: Double
    public let hasAtmosphere: Bool
    public let isEarthWgs84: Bool

    public init(
        body: CelestialBody,
        renderRadiusMeters: Double,
        highestGroundMeters: Double,
        lowestGroundMeters: Double,
        semiMajorMeters: Double,
        semiMinorMeters: Double,
        surfaceGravityMps2: Double,
        hasAtmosphere: Bool,
        isEarthWgs84: Bool
    ) {
        self.body = body
        self.renderRadiusMeters = renderRadiusMeters
        self.highestGroundMeters = highestGroundMeters
        self.lowestGroundMeters = lowestGroundMeters
        self.semiMajorMeters = semiMajorMeters
        self.semiMinorMeters = semiMinorMeters
        self.surfaceGravityMps2 = surfaceGravityMps2
        self.hasAtmosphere = hasAtmosphere
        self.isEarthWgs84 = isEarthWgs84
    }
}

/// Ephemeris-driven Sun, Moon, atmosphere, and starfield snapshot for the declared body.
public struct CelestialSkySnapshot: Equatable, Sendable {
    public let hasSun: Bool
    public let sunDirectionFixed: SIMD3<Double>
    public let sunAngularRadiusDeg: Double
    public let hasMoon: Bool
    public let moonDirectionFixed: SIMD3<Double>
    public let moonAngularRadiusDeg: Double
    public let nightBrightness: Float
    public let atmosphere: Bool
    public let starsUpdated: Bool
    public let starCount: UInt32
}

/// Telemetry source modes supported by the flight deck.
public enum TelemetrySourceMode: UInt8, CaseIterable, Identifiable, Sendable {
    /// Live Connext TCP relay / cockpit accessory stream (`avionics-link` protocol).
    case connextLiveTcp = 4
    /// Live Wi-Fi GDL-90 UDP (`:4000`) stream (ForeFlight / Sentry / Stratux / Garmin / Simulate).
    case gdl90LiveUdp = 5
    /// FlightAware / Google Earth KML (`<gx:Track>`) or GPX flight track preview.
    case kmlReplay = 6

    public var id: UInt8 { rawValue }

    public var title: String {
        switch self {
        case .connextLiveTcp: "Live · Garmin / ADS-B / iPad GPS"
        case .gdl90LiveUdp: "Live · GDL-90 UDP :4000"
        case .kmlReplay: "KML Track Preview"
        }
    }

    public var subtitle: String {
        switch self {
        case .connextLiveTcp: "avionics-link TCP bridge (GNSS + AHRS + ADS-B + FPN)"
        case .gdl90LiveUdp: "Waiting for GDL-90 / Simulate telemetry on UDP port 4000"
        case .kmlReplay: "AirDrop / Open-In KML & GPX 6-DoF track preview"
        }
    }
}

/// Decoded KML / GPX track summary and preview playback status.
public struct TrackPlaybackState: Equatable, Sendable {
    public var hasTrack: Bool
    public var paused: Bool
    public var speedMultiplier: Float
    public var elapsedSeconds: Double
    public var durationSeconds: Double
    public var pointCount: Int
    public var callsign: String
    public var route: String
    public var title: String
    /// A partial height profile is draped so gaps cannot draw a descent to zero MSL.
    public internal(set) var hasAltitudeProfile: Bool
    /// Longitude, latitude, and metres above the declared datum when the profile is complete.
    public var coordinates: [SIMD3<Double>]

    public init(
        hasTrack: Bool = false,
        paused: Bool = true,
        speedMultiplier: Float = 1.0,
        elapsedSeconds: Double = 0.0,
        durationSeconds: Double = 0.0,
        pointCount: Int = 0,
        callsign: String = "",
        route: String = "",
        title: String = "",
        coordinates: [SIMD3<Double>] = []
    ) {
        self.hasTrack = hasTrack
        self.paused = paused
        self.speedMultiplier = speedMultiplier
        self.elapsedSeconds = elapsedSeconds
        self.durationSeconds = durationSeconds
        self.pointCount = pointCount
        self.callsign = callsign
        self.route = route
        self.title = title
        self.hasAltitudeProfile = !coordinates.isEmpty
        self.coordinates = coordinates
    }

    public var progressFraction: Double {
        guard durationSeconds > 0.0 else { return 0.0 }
        return min(max(elapsedSeconds / durationSeconds, 0.0), 1.0)
    }
}

/// Digital Crown virtual/reality opacity blend weights enforcing a minimum `15%` real-world passthrough floor.
public struct SvsBlendWeights: Equatable, Sendable {
    public static let minPassthroughFraction: Float = 0.15
    public static let maxVirtualOpacity: Float = 0.85

    public let crownTurn: Float
    public let virtualTerrainOpacity: Float
    public let passthroughFraction: Float
    public let airspaceFillOpacity: Float
    public let airspaceRimOpacity: Float
    public let symbologyOpacity: Float

    public init(
        crownTurn: Float = 0.55,
        virtualTerrainOpacity: Float = 0.55 * 0.85,
        passthroughFraction: Float = 1.0 - 0.55 * 0.85,
        airspaceFillOpacity: Float = 0.22,
        airspaceRimOpacity: Float = 0.72,
        symbologyOpacity: Float = 0.96
    ) {
        self.crownTurn = crownTurn
        self.virtualTerrainOpacity = min(max(virtualTerrainOpacity, 0), Self.maxVirtualOpacity)
        self.passthroughFraction = max(passthroughFraction, Self.minPassthroughFraction)
        self.airspaceFillOpacity = airspaceFillOpacity
        self.airspaceRimOpacity = airspaceRimOpacity
        self.symbologyOpacity = symbologyOpacity
    }
}

/// Decoded ownship GNSS, AHRS, air-data, and active flight-plan leg snapshot.
public struct OwnshipSnapshot: Equatable, Sendable {
    public let gnssValid: Bool
    public let groundVectorValid: Bool
    public let latitudeDeg: Double?
    public let longitudeDeg: Double?
    public let altitudeMslM: Double?
    public let pressureAltitudeFt: Double?

    private var navigationHeightM: Double? {
        guard gnssValid, let altitudeMslM, altitudeMslM.isFinite else { return nil }
        return altitudeMslM
    }

    /// Keep a pressure-only feed usable for the camera without claiming it measures MSL.
    public var cameraHeightM: Double? {
        if let navigationHeightM { return navigationHeightM }
        guard let pressureAltitudeFt, pressureAltitudeFt.isFinite else { return nil }
        return pressureAltitudeFt * 0.3048
    }

    /// Tag for the projected aircraft marker, including the pressure-only fallback.
    public var mapAltitudeLabel: String? {
        guard let height = cameraHeightM else { return nil }
        return String(format: "%.0fFT", height / 0.3048) + (navigationHeightM == nil ? " PA" : "")
    }

    /// Published MSL floors are integral feet. No MSL solution leaves all floors visible.
    public func airspaceCapFt(aboveFt: Int) -> Double? {
        guard let navigationHeightM else { return nil }
        return floor(navigationHeightM / 0.3048 + Double(aboveFt) + 1e-8)
    }

    public let groundSpeedKt: Double?
    public let indicatedAirspeedKt: Double?
    public let verticalSpeedFpm: Double?
    public let magneticHeadingDeg: Double?
    public let trueHeadingDeg: Double?
    public let groundTrackTrueDeg: Double?
    public let pitchDeg: Double?
    public let rollDeg: Double?
    public let aglFt: Double?
    public let callsign: String
    public let activeLeg: String
    public let connextRecords: UInt64
    public let gdl90Frames: UInt64

    public init(
        gnssValid: Bool = true,
        groundVectorValid: Bool = true,
        latitudeDeg: Double? = nil,
        longitudeDeg: Double? = nil,
        altitudeMslM: Double? = nil,
        pressureAltitudeFt: Double? = nil,
        groundSpeedKt: Double? = nil,
        indicatedAirspeedKt: Double? = nil,
        verticalSpeedFpm: Double? = nil,
        magneticHeadingDeg: Double? = nil,
        trueHeadingDeg: Double? = nil,
        groundTrackTrueDeg: Double? = nil,
        pitchDeg: Double? = nil,
        rollDeg: Double? = nil,
        aglFt: Double? = nil,
        callsign: String = "",
        activeLeg: String = "",
        connextRecords: UInt64 = 0,
        gdl90Frames: UInt64 = 0
    ) {
        self.gnssValid = gnssValid
        self.groundVectorValid = groundVectorValid
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.altitudeMslM = altitudeMslM
        self.pressureAltitudeFt = pressureAltitudeFt
        self.groundSpeedKt = groundSpeedKt
        self.indicatedAirspeedKt = indicatedAirspeedKt
        self.verticalSpeedFpm = verticalSpeedFpm
        self.magneticHeadingDeg = magneticHeadingDeg
        self.trueHeadingDeg = trueHeadingDeg
        self.groundTrackTrueDeg = groundTrackTrueDeg
        self.pitchDeg = pitchDeg
        self.rollDeg = rollDeg
        self.aglFt = aglFt
        self.callsign = callsign
        self.activeLeg = activeLeg
        self.connextRecords = connextRecords
        self.gdl90Frames = gdl90Frames
    }
}

/// 3D airport/landing runway surface and `3°` Highway-in-the-Sky approach gates in local ENU metres.
public struct RunwayOverlay3D: Equatable, Sendable {
    public let label: String
    public let cornersEnuM: [SIMD3<Float>]
    public let centerlineEnuM: [SIMD3<Float>]
    public let glideslopeGatesEnuM: [[SIMD3<Float>]]
}

/// 3D synthetic terrain mesh in ownship-centered local East-North-Up metres.
public struct TerrainSurfaceMesh: Equatable, Sendable {
    public let positionsEnuM: [SIMD3<Float>]
    public let normalsEnu: [SIMD3<Float>]
    public let colorsRgba: [SIMD4<UInt8>]
    public let indices: [UInt32]
    public let runways: [RunwayOverlay3D]
}

/// Portrayal style of a 3D airspace volume.
public enum AirspaceClassStyle: UInt8, Equatable, Sendable {
    case classB = 0
    case classC = 1
    case classD = 2
    case classE = 3
    case suaActive = 4
    case suaInactive = 5
    case tfr = 6
}

/// Ownship airspace alert tier.
public enum AirspaceAlertLevel: UInt8, Comparable, Equatable, Sendable {
    case clear = 0
    case proximity = 1
    case insideControlled = 2
    case restrictedOrTfrPenetration = 3

    public static func < (lhs: Self, rhs: Self) -> Bool {
        lhs.rawValue < rhs.rawValue
    }
}

/// Extruded 3D airspace curtain and perimeter rims in ownship-centered local ENU metres.
public struct AirspaceVolumeMesh: Equatable, Identifiable, Sendable {
    public var id: String { airspaceKey }
    public let airspaceKey: String
    public let label: String
    public let style: AirspaceClassStyle
    public let active: Bool
    public let ownshipInside: Bool
    public let rgb: SIMD3<Float>
    public let labelAnchorEnuM: SIMD3<Float>
    public let wallPositionsEnuM: [SIMD3<Float>]
    public let wallIndices: [UInt32]
    public let rimSegmentsEnuM: [(SIMD3<Float>, SIMD3<Float>)]

    public static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.airspaceKey == rhs.airspaceKey
            && lhs.label == rhs.label
            && lhs.style == rhs.style
            && lhs.active == rhs.active
            && lhs.ownshipInside == rhs.ownshipInside
            && lhs.wallPositionsEnuM.count == rhs.wallPositionsEnuM.count
    }
}

/// ADS-B traffic threat level following TCAS II / GDL-90 conventions.
public enum TrafficThreatLevel: UInt8, Comparable, Equatable, Sendable {
    case other = 0
    case proximate = 1
    case trafficAdvisory = 2
    case resolutionAdvisory = 3

    public static func < (lhs: Self, rhs: Self) -> Bool {
        lhs.rawValue < rhs.rawValue
    }

    public var badgeText: String {
        switch self {
        case .other: "OTHER"
        case .proximate: "PROX"
        case .trafficAdvisory: "TA"
        case .resolutionAdvisory: "RA"
        }
    }
}

/// Traffic vertical trend indicator.
public enum TrafficVerticalTrend: UInt8, Equatable, Sendable {
    case level = 0
    case climbing = 1
    case descending = 2

    public var arrow: String {
        switch self {
        case .level: "→"
        case .climbing: "↑"
        case .descending: "↓"
        }
    }
}

/// Authoritative delivery link of a fused `world-surveillance` traffic target.
public enum TrafficDeliverySource: UInt8, Equatable, Sendable {
    case unspecified = 0
    case hardwareGdl90 = 1
    case garminPanel = 2
    case internetAdsb = 3
    case replay = 4
    case simulator = 5

    public var shortBadge: String {
        switch self {
        case .unspecified: "TRFC"
        case .hardwareGdl90: "GDL"
        case .garminPanel: "PNL"
        case .internetAdsb: "NET"
        case .replay: "RPL"
        case .simulator: "SIM"
        }
    }
}

/// Clutter-control filter for 3D XR / Synthetic Vision traffic symbology (`RTCA DO-317B`).
public enum TrafficXrDeclutterMode: String, CaseIterable, Identifiable, Sendable {
    /// Show all tracked airborne & surface targets within sensor range.
    case all = "All"
    /// Hide distant (`> 12 NM` / `> ±3,500 ft`) non-threatening and surface targets.
    case relevant = "Relevant"
    /// Show only `Proximate`, `TA`, `RA`, and operator-designated targets.
    case threatsOnly = "Threats"

    public var id: String { rawValue }
}

/// Pilot head gaze orientation relative to aircraft forward cockpit axes (`radians`).
public struct PilotHeadPose: Equatable, Sendable {
    public var yawRad: Float
    public var pitchRad: Float
    public var rollRad: Float

    public init(yawRad: Float = 0, pitchRad: Float = 0, rollRad: Float = 0) {
        self.yawRad = yawRad
        self.pitchRad = pitchRad
        self.rollRad = rollRad
    }
}

/// Ownship operational flight phase classified in Rust (`flightdeck-link::traffic::phase`).
public enum OwnshipFlightPhase: UInt8, Equatable, Sendable {
    case noOwnshipFix = 0
    case onGround = 1
    case takeoffClimb = 2
    case enroute = 3
    case terminalApproach = 4
    case shortFinal = 5

    public var badgeText: String {
        switch self {
        case .noOwnshipFix: "NO FIX"
        case .onGround: "GND"
        case .takeoffClimb: "CLIMB"
        case .enroute: "ENRT"
        case .terminalApproach: "APCH"
        case .shortFinal: "FINAL"
        }
    }
}

/// Tactical display priority tier computed in Rust for each traffic contact.
public enum TrafficDisplayTier: UInt8, Comparable, Equatable, Sendable {
    case collisionThreat = 0
    case runwayOccupancyCandidate = 1
    case proximateAirborne = 2
    case relevantBand = 3
    case backgroundTraffic = 4

    public static func < (lhs: Self, rhs: Self) -> Bool {
        lhs.rawValue < rhs.rawValue
    }
}

/// User-selectable traffic clutter policy (`Smart` is default).
public enum TrafficFilterMode: UInt8, CaseIterable, Identifiable, Equatable, Sendable {
    case smart = 0
    case verticalBand = 1
    case all = 2

    public var id: UInt8 { rawValue }

    public var label: String {
        switch self {
        case .smart: "Smart"
        case .verticalBand: "±3500'"
        case .all: "All"
        }
    }
}

/// Fused 2D & 3D `world-surveillance` ADS-B / TIS-B / MLAT traffic target with WGS-84 coordinates,
/// ENU kinematics, multi-source provenance bitmask, ownship-shadow flag, phase tiering, and CPA threat metrics.
public struct TrafficTarget: Equatable, Identifiable, Sendable {
    public static let sourceMaskGdl90: UInt8 = 1 << 0
    public static let sourceMaskPanel: UInt8 = 1 << 1
    public static let sourceMaskInternet: UInt8 = 1 << 2
    public static let sourceMaskReplaySim: UInt8 = 1 << 3

    public var id: UInt64 { trackId }
    public let trackId: UInt64
    public let addressHex: String
    public let callsign: String
    public let placard: String
    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let altitudeMslM: Float
    public let groundSpeedKt: Float
    public let offsetEnuM: SIMD3<Float>
    public let velocityEnuMps: SIMD3<Float>
    public let trackTrueDeg: Float?
    public let slantRangeNm: Float
    public let relAltitudeHundredsFt: Int32
    public let verticalTrend: TrafficVerticalTrend
    public let threat: TrafficThreatLevel
    public let onGround: Bool
    public let active: Bool
    public let delivery: TrafficDeliverySource
    public let sourceMask: UInt8
    public let ownshipShadow: Bool
    public let timeToCpaS: Float
    public let cpaHorizontalM: Float
    public let displayTier: TrafficDisplayTier
    public let visibleInFilter: Bool
    public let altitudeTag: String

    /// Whether `>= 2` independent live surveillance links corroborate this target.
    public var isMultiSourceCorroborated: Bool {
        sourceMask.nonzeroBitCount >= 2
    }

    /// Compact multi-source provenance badge (e.g. `"PNL+GDL+NET"`, `"PNL+GDL"`, or `"NET"`).
    public var combinedSourceBadge: String {
        var parts: [String] = []
        if (sourceMask & Self.sourceMaskPanel) != 0 {
            parts.append("PNL")
        }
        if (sourceMask & Self.sourceMaskGdl90) != 0 {
            parts.append("GDL")
        }
        if (sourceMask & Self.sourceMaskInternet) != 0 {
            parts.append("NET")
        }
        if parts.isEmpty, (sourceMask & Self.sourceMaskReplaySim) != 0 {
            return delivery == .replay ? "RPL" : "SIM"
        }
        return parts.isEmpty ? delivery.shortBadge : parts.joined(separator: "+")
    }
}

/// Waypoint entry reported by a connected Garmin panel (`FPN/RP:F:...` or GFP `:DA:/:AA:`).
public struct PanelWaypointSummary: Equatable, Sendable {
    public let ident: String
    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let hasCoords: Bool
    public let altitudeConstraintRaw: String?

    public init(
        ident: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        hasCoords: Bool = true,
        altitudeConstraintRaw: String? = nil
    ) {
        self.ident = ident
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.hasCoords = hasCoords
        self.altitudeConstraintRaw = altitudeConstraintRaw
    }
}

/// Summary of active `Airmass` weather products held in Rust `WeatherStore`.
public struct AirmassSummaryModel: Equatable, Sendable {
    public var productCount: Int = 0
    public var stationReportCount: Int = 0
    public var advisoryCount: Int = 0
    public var lastUpdatedUtcS: Int64 = 0
    public var primarySource: String = "Planned"

    public init(
        productCount: Int = 0,
        stationReportCount: Int = 0,
        advisoryCount: Int = 0,
        lastUpdatedUtcS: Int64 = 0,
        primarySource: String = "Planned"
    ) {
        self.productCount = productCount
        self.stationReportCount = stationReportCount
        self.advisoryCount = advisoryCount
        self.lastUpdatedUtcS = lastUpdatedUtcS
        self.primarySource = primarySource
    }
}

/// Persistent first-class `Flight` record (`1 Flight ↔ 1 Briefing`).
public struct FlightRecordModel: Codable, Equatable, Identifiable, Sendable {
    public var id: String
    public var departure: String?
    public var destination: String?
    public var routeString: String
    public var etdUtcS: Int64?
    public var cruiseAltitudeFt: Int?
    public var aircraftId: String?
    public var briefingId: String?
    public var status: String
    public var logbookRef: String?
    public var updatedUtcS: Int64

    enum CodingKeys: String, CodingKey {
        case id
        case departure
        case destination
        case routeString = "route_string"
        case etdUtcS = "etd_utc_s"
        case cruiseAltitudeFt = "cruise_altitude_ft"
        case aircraftId = "aircraft_id"
        case briefingId = "briefing_id"
        case status
        case logbookRef = "logbook_ref"
        case updatedUtcS = "updated_utc_s"
    }

    public init(
        id: String = UUID().uuidString.lowercased(),
        departure: String? = nil,
        destination: String? = nil,
        routeString: String = "",
        etdUtcS: Int64? = nil,
        cruiseAltitudeFt: Int? = nil,
        aircraftId: String? = nil,
        briefingId: String? = nil,
        status: String = "planned",
        logbookRef: String? = nil,
        updatedUtcS: Int64 = Int64(Date().timeIntervalSince1970)
    ) {
        self.id = id
        self.departure = departure
        self.destination = destination
        self.routeString = routeString
        self.etdUtcS = etdUtcS
        self.cruiseAltitudeFt = cruiseAltitudeFt
        self.aircraftId = aircraftId
        self.briefingId = briefingId
        self.status = status
        self.logbookRef = logbookRef
        self.updatedUtcS = updatedUtcS
    }
}

/// Live multi-source `world-surveillance` statistics, ownship ADS-B identity/omission state,
/// and Garmin panel CXP handshake + `FPN` flight-plan status.
public struct PanelAndSurveillanceStatus: Equatable, Sendable {
    public var omitOwnshipAdsb: Bool = true
    public var ownshipIcaoHex: String = ""
    public var ownshipCallsign: String = ""
    public var ownshipSource: String = "None"
    public var totalTracks: Int = 0
    public var visibleTracks: Int = 0
    public var ownshipPhase: String = "NO FIX"
    public var panelTracks: Int = 0
    public var hardwareAdsbTracks: Int = 0
    public var internetAdsbTracks: Int = 0
    public var simulatedTracks: Int = 0
    public var omittedOwnshipTracks: Int = 0
    public var dedupedGhostTracks: Int = 0
    public var multiSourceTracks: Int = 0
    public var internetAdsbRecords: UInt64 = 0
    public var panelPhase: String = "disconnected"
    public var panelAuthenticated: Bool = false
    public var panelModel: String = ""
    public var panelSerial: String = ""
    public var panelFirmware: String = ""
    public var panelPart: String = ""
    public var panelRouteRxCount: UInt64 = 0
    public var panelActiveLegRxCount: UInt64 = 0
    public var panelRouteTxCount: UInt64 = 0
    public var panelConnextRecords: UInt64 = 0
    public var panelRegistrationSent: Bool = false
    public var panelNmeaRxCount: UInt64 = 0
    public var panelAhrsRxCount: UInt64 = 0
    public var panelAhrsFormatHex: String = ""
    public var panelTrafficRxCount: UInt64 = 0
    public var panelLastFpnRaw: String = ""
    public var panelLastTxFpnRaw: String = ""
    public var panelDepartureTag: String?
    public var panelArrivalTag: String?
    public var panelApproachTag: String?
    public var panelWaypoints: [PanelWaypointSummary] = []
    public var panelActiveLegFrom: String?
    public var panelActiveLegFromLat: Double?
    public var panelActiveLegFromLon: Double?
    public var panelActiveLegTo: String?
    public var panelActiveLegToLat: Double?
    public var panelActiveLegToLon: Double?
    public var navSource: String = "SIM"
    public var attitudeSource: String = "SIM"
    public var fusionMode: String = "auto"
    public var mountCaged: Bool = false
    public var imuActive: Bool = false
    public var allowDeviceGnssFallback: Bool = true
    public var airmassSummary: AirmassSummaryModel = AirmassSummaryModel()

    public init() {}

    /// Compact sensor-fusion badge for SVS PFD / XR (`"GARMIN GNSS+IMU · CAGED"`, `"GARMIN AHRS"`, etc.).
    public var svsSensorBadgeText: String {
        if attitudeSource == navSource {
            return mountCaged && imuActive ? "\(attitudeSource) · CAGED" : attitudeSource
        }
        if attitudeSource.hasPrefix("GARMIN") || attitudeSource.hasPrefix("GDL-90") {
            return mountCaged && imuActive ? "\(attitudeSource) · CAGED" : attitudeSource
        }
        let combined = "\(navSource) · \(attitudeSource)"
        return mountCaged && imuActive ? "\(combined) · CAGED" : combined
    }

    /// Concise identity badge (`"N9758H · AD99B0 (Garmin Panel)"` or `"Auto (Waiting)"`).
    public var ownshipBadgeText: String {
        if !ownshipCallsign.isEmpty && !ownshipIcaoHex.isEmpty {
            return "\(ownshipCallsign) · \(ownshipIcaoHex) (\(ownshipSource))"
        }
        if !ownshipIcaoHex.isEmpty {
            return "\(ownshipIcaoHex) (\(ownshipSource))"
        }
        if !ownshipCallsign.isEmpty {
            return "\(ownshipCallsign) (\(ownshipSource))"
        }
        return "Auto (Panel / GDL-90)"
    }

    /// Concise panel route preview (`"KISP → BDR → KHFD"`).
    public var panelRoutePreview: String {
        guard !panelWaypoints.isEmpty else { return "No panel flight plan received yet" }
        if panelWaypoints.count <= 5 {
            return panelWaypoints.map(\.ident).joined(separator: " → ")
        }
        let first = panelWaypoints.first?.ident ?? ""
        let last = panelWaypoints.last?.ident ?? ""
        return "\(first) → ··· (\(panelWaypoints.count)) → \(last)"
    }
}

/// `Indicate` HWD, HUD, PFD, HSI, and 3D Terrain Volume command buffers for one frame.
public struct InstrumentSceneSet: Equatable, Sendable {
    public let hwdCompactMode: Bool
    public let hwd3dStrokesEnu: [(SIMD3<Float>, SIMD3<Float>)]
    public let hwdOverlayScene: [UInt8]
    public let hudScene: [UInt8]
    public let pfdScene: [UInt8]
    public let hsiScene: [UInt8]
    public let terrainVolumeScene: [UInt8]

    public static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.hwdCompactMode == rhs.hwdCompactMode
            && lhs.hwd3dStrokesEnu.count == rhs.hwd3dStrokesEnu.count
            && lhs.hwdOverlayScene == rhs.hwdOverlayScene
            && lhs.hudScene == rhs.hudScene
            && lhs.pfdScene == rhs.pfdScene
            && lhs.hsiScene == rhs.hsiScene
            && lhs.terrainVolumeScene == rhs.terrainVolumeScene
    }
}

/// Complete decoded Synthetic Vision System frame snapshot (`FDKF` v1..v4).
public struct FlightDeckFrame: Equatable, Sendable {
    public let generation: UInt32
    public let sourceMode: TelemetrySourceMode
    public let blend: SvsBlendWeights
    public let ownship: OwnshipSnapshot
    public let terrain: TerrainSurfaceMesh
    public let airspaceAlertLevel: AirspaceAlertLevel
    public let airspaceAlertMessage: String
    public let airspaces: [AirspaceVolumeMesh]
    public let traffic: [TrafficTarget]
    public let ownshipPhase: OwnshipFlightPhase
    public let instruments: InstrumentSceneSet
}

/// Single verified bitmap glyph from `Indicate`'s `PANEL_GLYPHS`.
public struct InstrumentGlyph: Equatable, Sendable {
    public let scalar: UInt32
    public let advance: UInt8
    public let rows: [UInt8]
}

/// Verified `Indicate` glyph pack (`FDKG` v1).
public struct InstrumentGlyphPack: Equatable, Sendable {
    public let cellWidth: UInt8
    public let cellHeight: UInt8
    public let contentHash: [UInt8]
    public let glyphs: [InstrumentGlyph]
}

/// `IndicateAppleDisplay.GlyphAtlas` backed by the verified Rust `PANEL_GLYPHS` pack.
public struct InstrumentGlyphAtlas: GlyphAtlas, Sendable {
    public let cellWidth: Int
    public let cellHeight: Int
    public let advance: Int
    public let contentHashHex: String
    private let table: [UInt32: [UInt8]]

    public init(pack: InstrumentGlyphPack) {
        self.cellWidth = Int(pack.cellWidth)
        self.cellHeight = Int(pack.cellHeight)
        self.advance = Int(pack.glyphs.first?.advance ?? 6)
        self.table = Dictionary(
            pack.glyphs.map { ($0.scalar, $0.rows) },
            uniquingKeysWith: { first, _ in first }
        )
        self.contentHashHex = pack.contentHash.map { String(format: "%02x", $0) }.joined()
    }

    public func rows(for scalar: UInt32) -> [UInt8]? {
        table[scalar]
    }
}

/// Where the SVS camera is placed, so the pilot can tell a real ownship view from a fallback one.
public struct SvsViewpoint: Equatable, Sendable {
    public enum Source: Equatable, Sendable {
        /// Ownship position with a valid GNSS fix.
        case gnss
        /// Last reported ownship position while GNSS is not valid.
        case staleOwnship
        /// No ownship position, but a flight plan: the camera sits over the departure airport,
        /// facing the first leg.
        case departure(ident: String)
        /// No ownship position and no flight plan: the camera sits at the 2D map center.
        case mapCenter
    }

    public let latitudeDeg: Double
    public let longitudeDeg: Double
    public let headingDeg: Double
    public let source: Source

    public init(latitudeDeg: Double, longitudeDeg: Double, headingDeg: Double, source: Source) {
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.headingDeg = headingDeg
        self.source = source
    }

    /// Rounded to what the label shows (0.01° position, 1° heading), so per-frame jitter
    /// does not republish observable state.
    public var displayRounded: SvsViewpoint {
        SvsViewpoint(
            latitudeDeg: (latitudeDeg * 100).rounded() / 100,
            longitudeDeg: (longitudeDeg * 100).rounded() / 100,
            headingDeg: headingDeg.rounded(),
            source: source
        )
    }

    /// `40.69N 74.17W`.
    public var coordinateText: String {
        let lat = String(format: "%.2f%@", abs(latitudeDeg), latitudeDeg >= 0 ? "N" : "S")
        let lon = String(format: "%.2f%@", abs(longitudeDeg), longitudeDeg >= 0 ? "E" : "W")
        return "\(lat) \(lon)"
    }

    /// Short label for the SVS chip, empty for a normal GNSS view.
    public var fallbackLabel: String? {
        let hdg = String(format: "%03d°", Int(headingDeg.rounded()) % 360)
        switch source {
        case .gnss:
            return nil
        case .staleOwnship:
            return "View: last position \(coordinateText) \(hdg) · no GNSS"
        case .departure(let ident):
            return "View: departure \(ident) \(hdg) · no GNSS"
        case .mapCenter:
            return "View: map center \(coordinateText) \(hdg) · no GNSS"
        }
    }
}

/// Where the SVS camera stands when there is no ownship position: over the departure airport,
/// facing the first leg of the flight plan, which is what a pilot would see before take-off.
public enum SvsDepartureViewpoint {
    /// Legs shorter than this (a runway threshold next to its airport) do not define a course.
    static let minLegMeters = 900.0

    /// `nil` without a flight plan of at least two separated points.
    public static func make(waypoints: [FlightPlanWaypoint]) -> (latitudeDeg: Double, longitudeDeg: Double, courseDeg: Double, ident: String)? {
        guard let dep = waypoints.first else { return nil }
        for next in waypoints.dropFirst()
        where distanceMeters(dep.latitudeDeg, dep.longitudeDeg, next.latitudeDeg, next.longitudeDeg) >= minLegMeters {
            return (
                dep.latitudeDeg,
                dep.longitudeDeg,
                initialCourseDeg(dep.latitudeDeg, dep.longitudeDeg, next.latitudeDeg, next.longitudeDeg),
                dep.ident
            )
        }
        return nil
    }

    /// Great-circle initial true course, 0..<360.
    static func initialCourseDeg(_ lat1: Double, _ lon1: Double, _ lat2: Double, _ lon2: Double) -> Double {
        let p1 = lat1 * .pi / 180, p2 = lat2 * .pi / 180, dl = (lon2 - lon1) * .pi / 180
        let y = sin(dl) * cos(p2)
        let x = cos(p1) * sin(p2) - sin(p1) * cos(p2) * cos(dl)
        let deg = atan2(y, x) * 180 / .pi
        return (deg + 360).truncatingRemainder(dividingBy: 360)
    }

    static func distanceMeters(_ lat1: Double, _ lon1: Double, _ lat2: Double, _ lon2: Double) -> Double {
        let p1 = lat1 * .pi / 180, p2 = lat2 * .pi / 180
        let dp = p2 - p1, dl = (lon2 - lon1) * .pi / 180
        let a = sin(dp / 2) * sin(dp / 2) + cos(p1) * cos(p2) * sin(dl / 2) * sin(dl / 2)
        return 2 * 6_371_000 * asin(min(1, sqrt(a)))
    }
}
