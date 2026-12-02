import Foundation

/// Persistent pilot-defined custom waypoint (`ForeFlight` User Waypoints parity).
public struct SavedUserWaypoint: Codable, Equatable, Identifiable, Sendable {
    public var id: String { "\(primaryBody.rawValue):\(identifier)" }
    public var identifier: String
    public var name: String
    public var latitudeDeg: Double
    public var longitudeDeg: Double
    public var elevationDatumM: Double
    public var primaryBody: PrimaryCelestialBody
    public var createdAtEpochSec: Double

    public init(
        identifier: String,
        name: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        elevationDatumM: Double = 0.0,
        primaryBody: PrimaryCelestialBody = .earth,
        createdAtEpochSec: Double = Date().timeIntervalSince1970
    ) {
        self.identifier = identifier
        self.name = name
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.elevationDatumM = elevationDatumM
        self.primaryBody = primaryBody
        self.createdAtEpochSec = createdAtEpochSec
    }

    public var asNavigationPoint: NavigationPoint {
        NavigationPoint(
            key: "usr:\(primaryBody.rawValue):\(identifier)",
            identifier: identifier,
            kind: .coordinate,
            name: name.isEmpty ? "User Waypoint" : name,
            region: "USER",
            latitudeDeg: latitudeDeg,
            longitudeDeg: longitudeDeg,
            elevationDatumM: elevationDatumM
        )
    }
}

/// Thread-safe persistent store for pilot-saved User Waypoints (`Application Support/FlightDeck/user_waypoints.json`).
public final class UserWaypointStore: @unchecked Sendable {
    public static let shared = UserWaypointStore()

    private let lock = NSLock()
    private var entries: [SavedUserWaypoint] = []
    private let fileUrl: URL?

    public init(storageUrl: URL? = nil) {
        if let storageUrl {
            self.fileUrl = storageUrl
        } else {
            let appSup = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            let dir = appSup?.appendingPathComponent("FlightDeck", isDirectory: true)
            if let dir {
                try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            }
            self.fileUrl = dir?.appendingPathComponent("user_waypoints.json")
        }
        if let url = self.fileUrl,
           let data = try? Data(contentsOf: url),
           let decoded = try? JSONDecoder().decode([SavedUserWaypoint].self, from: data) {
            self.entries = decoded
        }
    }

    /// Sanitizes an arbitrary user-entered identifier to `2...12` uppercase ASCII characters (`A-Z`, `0-9`, `_`, `-`).
    public static func sanitizeIdentifier(_ raw: String) -> String? {
        var chars: [Character] = []
        for scalar in raw.trimmingCharacters(in: .whitespacesAndNewlines).uppercased().unicodeScalars {
            switch scalar.value {
            case 65...90, 48...57, 45, 95:
                chars.append(Character(scalar))
            case 32:
                if chars.last != "_" && !chars.isEmpty {
                    chars.append("_")
                }
            default:
                break
            }
            if chars.count >= 12 { break }
        }
        let result = String(chars)
        return result.count >= 2 ? result : nil
    }

    public func waypoints(for body: PrimaryCelestialBody) -> [SavedUserWaypoint] {
        lock.lock()
        defer { lock.unlock() }
        return entries.filter { $0.primaryBody == body }
    }

    public func lookup(identifier: String, body: PrimaryCelestialBody) -> SavedUserWaypoint? {
        let key = identifier.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        lock.lock()
        defer { lock.unlock() }
        return entries.first { $0.primaryBody == body && $0.identifier == key }
    }

    @discardableResult
    public func upsert(_ waypoint: SavedUserWaypoint) -> SavedUserWaypoint? {
        guard let cleanIdent = Self.sanitizeIdentifier(waypoint.identifier) else { return nil }
        var normalized = waypoint
        normalized.identifier = cleanIdent
        normalized.name = waypoint.name.trimmingCharacters(in: .whitespacesAndNewlines)

        lock.lock()
        if let idx = entries.firstIndex(where: {
            $0.primaryBody == normalized.primaryBody && $0.identifier == cleanIdent
        }) {
            entries[idx] = normalized
        } else {
            entries.insert(normalized, at: 0)
        }
        let snapshot = entries
        lock.unlock()
        persist(snapshot)
        return normalized
    }

    @discardableResult
    public func remove(identifier: String, body: PrimaryCelestialBody) -> Bool {
        let clean = identifier.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        lock.lock()
        let before = entries.count
        entries.removeAll { $0.primaryBody == body && $0.identifier == clean }
        let removed = entries.count < before
        let snapshot = entries
        lock.unlock()
        if removed {
            persist(snapshot)
        }
        return removed
    }

    private func persist(_ snapshot: [SavedUserWaypoint]) {
        guard let url = fileUrl,
              let data = try? JSONEncoder().encode(snapshot) else {
            return
        }
        try? data.write(to: url, options: .atomic)
    }
}

/// ForeFlight Touch-Planning popover section filter (`All`, `Airports`, `Nav`, `Waypoints`).
public enum NearbyNavigationCategory: String, CaseIterable, Identifiable, Sendable {
    case all = "All"
    case airports = "Airports"
    case navaids = "Nav"
    case waypoints = "Waypoints"

    public var id: String { rawValue }

    public static func category(for kind: WaypointKind) -> NearbyNavigationCategory {
        switch kind {
        case .airport:
            return .airports
        case .vortac, .vorDme, .vor, .tacan, .ndb:
            return .navaids
        case .fix, .vfrWaypoint, .coordinate, .planetarySite:
            return .waypoints
        }
    }
}

/// Spatial proximity match returned when holding a finger on the map (`ForeFlight` Touch-Planning list item).
public struct NearbyNavigationCandidate: Equatable, Identifiable, Sendable {
    public var id: String { point.key }
    public let point: NavigationPoint
    public let distanceMeters: Double
    public let bearingFromTouchDeg: Double

    public var distanceNm: Double { distanceMeters / 1_852.0 }
    public var category: NearbyNavigationCategory { NearbyNavigationCategory.category(for: point.kind) }
    public var isUserWaypoint: Bool { point.key.hasPrefix("usr:") || point.region == "USER" }
}

extension NavigationDatabaseIndex {
    /// Finds nearby airports, VOR/VORTAC/NDB navaids, RNAV/VFR fixes, User Waypoints, or planetary landmarks
    /// within `maxRadiusMeters` of `(latitudeDeg, longitudeDeg)`, sorted by exact distance.
    public func nearbyPoints(
        latitudeDeg: Double,
        longitudeDeg: Double,
        primaryBody: PrimaryCelestialBody,
        allowEarthDatabase: Bool = true,
        maxRadiusMeters: Double,
        bodyRadiusMeters: Double,
        airportLookup: (String) -> ResolvedAirport?,
        limit: Int = 32
    ) -> [NearbyNavigationCandidate] {
        var rawCandidates: [NearbyNavigationCandidate] = []
        var seenKeys: Set<String> = []
        let effBodyR = max(bodyRadiusMeters, 1_000.0)

        let consider = { (pt: NavigationPoint) in
            guard seenKeys.insert(pt.key).inserted else { return }
            let leg = RouteLegMetrics.between(
                lat1Deg: latitudeDeg,
                lon1Deg: longitudeDeg,
                lat2Deg: pt.latitudeDeg,
                lon2Deg: pt.longitudeDeg,
                radiusMeters: effBodyR
            )
            guard leg.distanceMeters <= maxRadiusMeters else { return }
            rawCandidates.append(
                NearbyNavigationCandidate(
                    point: pt,
                    distanceMeters: leg.distanceMeters,
                    bearingFromTouchDeg: leg.initialBearingTrueDeg
                )
            )
        }

        // 1. Saved User Waypoints on this body.
        for usr in UserWaypointStore.shared.waypoints(for: primaryBody) {
            consider(usr.asNavigationPoint)
        }

        // 2. Body-specific aeronautical or planetary points.
        switch primaryBody {
        case .moon:
            for pt in Self.lunarGazetteer { consider(pt) }
        case .mars:
            for pt in Self.martianGazetteer { consider(pt) }
        case .earth:
            guard allowEarthDatabase else { break }
            if let data = mappedData, recordCount > 0 {
                let dLatDeg = (maxRadiusMeters / effBodyR) * (180.0 / .pi)
                let cosLat = max(cos(latitudeDeg * .pi / 180.0), 0.08)
                let dLonDeg = min((maxRadiusMeters / (effBodyR * cosLat)) * (180.0 / .pi), 180.0)

                let qLatE6 = Int32((latitudeDeg * 1_000_000.0).rounded())
                let qLonE6 = Int32((longitudeDeg * 1_000_000.0).rounded())
                let tolLatE6 = Int32(ceil(dLatDeg * 1_000_000.0)) + 2_000
                let tolLonE6 = Int32(ceil(dLonDeg * 1_000_000.0)) + 2_000

                for idx in 0..<recordCount {
                    let base = tableOffset + idx * recordStride
                    let recLat = Self.readInt32LE(data, at: base + 12)
                    if abs(recLat &- qLatE6) > tolLatE6 { continue }
                    let recLon = Self.readInt32LE(data, at: base + 16)
                    if abs(recLon &- qLonE6) > tolLonE6 { continue }
                    guard let ident = readIdent(data: data, index: idx),
                          let pt = decodeRecord(data: data, index: idx, ident: ident, airportLookup: airportLookup) else {
                        continue
                    }
                    consider(pt)
                }
            } else {
                for pt in Self.fallbackEarthPoints { consider(pt) }
                for code in ["KEWR", "KLDJ", "KMMU", "KTEB", "N51", "KJFK", "KLGA", "KHSV"] {
                    if let apt = airportLookup(code) {
                        consider(
                            NavigationPoint(
                                key: "apt:\(apt.code)",
                                identifier: apt.code,
                                kind: .airport,
                                name: apt.municipality.isEmpty ? apt.name : "\(apt.name) · \(apt.municipality)",
                                region: "",
                                latitudeDeg: apt.latitudeDeg,
                                longitudeDeg: apt.longitudeDeg,
                                elevationDatumM: apt.elevationDatumM,
                                runways: apt.runways
                            )
                        )
                    }
                }
            }
        }

        rawCandidates.sort { a, b in
            if abs(a.distanceMeters - b.distanceMeters) < 460.0,
               a.point.kind.prominenceRank != b.point.kind.prominenceRank {
                return a.point.kind.prominenceRank < b.point.kind.prominenceRank
            }
            return a.distanceMeters < b.distanceMeters
        }

        // Guarantee balanced per-category representation (`Airports`, `Nav`, `Waypoints`) so dense terminal
        // RNAV approach fixes (200+ around NYC/KEWR) never crowd out nearby Airports or VORs!
        let perCatCap = max(limit / 2, 10)
        var airports: [NearbyNavigationCandidate] = []
        var navaids: [NearbyNavigationCandidate] = []
        var waypoints: [NearbyNavigationCandidate] = []
        for c in rawCandidates {
            switch c.category {
            case .airports:
                if airports.count < perCatCap { airports.append(c) }
            case .navaids:
                if navaids.count < perCatCap { navaids.append(c) }
            case .waypoints, .all:
                if c.isUserWaypoint || waypoints.count < perCatCap { waypoints.append(c) }
            }
        }

        var balanced = airports + navaids + waypoints
        balanced.sort { a, b in
            if abs(a.distanceMeters - b.distanceMeters) < 460.0,
               a.point.kind.prominenceRank != b.point.kind.prominenceRank {
                return a.point.kind.prominenceRank < b.point.kind.prominenceRank
            }
            return a.distanceMeters < b.distanceMeters
        }
        return balanced
    }
}

/// Aviation coordinate & astronomical sunrise/sunset formatter for Waypoint & Airport Details.
public enum AviationAlmanac {
    /// Formats `(lat, lon)` in ICAO degrees & decimal minutes (`40°41.55'N  074°10.12'W`).
    public static func formatDmsMinutes(latitudeDeg: Double, longitudeDeg: Double) -> String {
        let ns = latitudeDeg >= 0 ? "N" : "S"
        let ew = longitudeDeg >= 0 ? "E" : "W"
        let absLat = abs(latitudeDeg)
        let absLon = abs(longitudeDeg)
        let latDegInt = Int(floor(absLat))
        let latMin = (absLat - Double(latDegInt)) * 60.0
        let lonDegInt = Int(floor(absLon))
        let lonMin = (absLon - Double(lonDegInt)) * 60.0
        return String(format: "%02d°%05.2f'%@  %03d°%05.2f'%@", latDegInt, latMin, ns, lonDegInt, lonMin, ew)
    }

    /// Computes approximate NOAA astronomical sunrise & sunset (`UTC`, `"HH:MMZ"`) for Earth `(lat, lon)` on `date`.
    public static func sunriseSunsetUtc(
        latitudeDeg: Double,
        longitudeDeg: Double,
        on date: Date = Date()
    ) -> (sunriseUtc: String, sunsetUtc: String)? {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(secondsFromGMT: 0) ?? .current
        guard let dayOfYear = cal.ordinality(of: .day, in: .year, for: date) else { return nil }

        let gamma = (2.0 * .pi / 365.0) * (Double(dayOfYear - 1))
        let eqTimeMin = 229.18 * (
            0.000075
                + 0.001868 * cos(gamma)
                - 0.032077 * sin(gamma)
                - 0.014615 * cos(2.0 * gamma)
                - 0.040849 * sin(2.0 * gamma)
        )
        let declRad = 0.006918
            - 0.399912 * cos(gamma)
            + 0.070257 * sin(gamma)
            - 0.006758 * cos(2.0 * gamma)
            + 0.000907 * sin(2.0 * gamma)
            - 0.002697 * cos(3.0 * gamma)
            + 0.00148 * sin(3.0 * gamma)

        let latRad = latitudeDeg * .pi / 180.0
        let zenithRad = 90.833 * .pi / 180.0
        let denom = cos(latRad) * cos(declRad)
        guard abs(denom) > 1e-5 else { return nil }
        let cosHa = (cos(zenithRad) / denom) - tan(latRad) * tan(declRad)
        guard (-1.0...1.0).contains(cosHa) else { return nil }

        let haDeg = acos(cosHa) * 180.0 / .pi
        let sunriseMinUtc = (720.0 - 4.0 * (longitudeDeg + haDeg) - eqTimeMin)
            .truncatingRemainder(dividingBy: 1_440.0)
        let sunsetMinUtc = (720.0 - 4.0 * (longitudeDeg - haDeg) - eqTimeMin)
            .truncatingRemainder(dividingBy: 1_440.0)

        func fmt(_ rawMin: Double) -> String {
            let norm = rawMin < 0 ? rawMin + 1_440.0 : rawMin
            let total = Int(norm.rounded()) % 1_440
            return String(format: "%02d:%02dZ", total / 60, total % 60)
        }
        return (fmt(sunriseMinUtc), fmt(sunsetMinUtc))
    }
}

/// Live aviation weather (`METAR` / `TAF`) snapshot fetched from FAA `AviationWeather.gov`.
public struct AirportWeatherSnapshot: Equatable, Sendable {
    public let stationId: String
    public let flightCategory: String
    public let rawMetar: String
    public let rawTaf: String?
    public let windDirDeg: Int?
    public let windSpeedKt: Int?
    public let windGustKt: Int?
    public let visibilitySm: String?
    public let altimeterInHg: Double?
    public let tempC: Double?
    public let dewpointC: Double?

    /// Computes headwind (`+` into wind, `-` tailwind) and crosswind (`KT`, `"L"`/`"R"`) for a runway designator (`"22L"` -> `220°`).
    public func windComponents(forRunway designator: String) -> (headwindKt: Int, crosswindKt: Int, crossFrom: String)? {
        guard let wDir = windDirDeg, let wSpd = windSpeedKt, wSpd > 0 else { return nil }
        let digits = designator.prefix { $0.isNumber }
        guard let rwyTens = Int(digits), (1...36).contains(rwyTens) else { return nil }
        let rwyDeg = Double(rwyTens * 10)
        let diffRad = (Double(wDir) - rwyDeg) * .pi / 180.0
        let hw = Int((Double(wSpd) * cos(diffRad)).rounded())
        let xwSigned = Double(wSpd) * sin(diffRad)
        let xw = Int(abs(xwSigned).rounded())
        let side = xw < 1 ? "" : (xwSigned > 0 ? "R" : "L")
        return (hw, xw, side)
    }

    public static func fetch(stationCode: String) async -> AirportWeatherSnapshot? {
        let upper = stationCode.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let queryIds = upper.count == 3 ? "K\(upper),\(upper)" : upper
        guard let encoded = queryIds.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
              let url = URL(string: "https://aviationweather.gov/api/data/metar?ids=\(encoded)&format=json&taf=true") else {
            return nil
        }
        var req = URLRequest(url: url)
        req.timeoutInterval = 4.5
        req.setValue("SokolyEFB/1.0", forHTTPHeaderField: "User-Agent")
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              let http = resp as? HTTPURLResponse,
              http.statusCode == 200,
              let arr = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]],
              let first = arr.first,
              let rawOb = first["rawOb"] as? String,
              !rawOb.isEmpty else {
            return nil
        }
        let icao = (first["icaoId"] as? String) ?? upper
        let fltCat = ((first["fltCat"] as? String) ?? "VFR").uppercased()
        let rawTaf = first["rawTaf"] as? String
        let wdir = (first["wdir"] as? NSNumber)?.intValue
        let wspd = (first["wspd"] as? NSNumber)?.intValue
        let wgst = (first["wgst"] as? NSNumber)?.intValue
        let visib: String? = if let vStr = first["visib"] as? String {
            "\(vStr) SM"
        } else if let vNum = (first["visib"] as? NSNumber)?.doubleValue {
            String(format: "%.1f SM", vNum)
        } else {
            nil
        }
        let altimHpa = (first["altim"] as? NSNumber)?.doubleValue
        let altimInHg = altimHpa.map { $0 * 0.02953 }
        let temp = (first["temp"] as? NSNumber)?.doubleValue
        let dewp = (first["dewp"] as? NSNumber)?.doubleValue
        return AirportWeatherSnapshot(
            stationId: icao,
            flightCategory: fltCat,
            rawMetar: rawOb,
            rawTaf: rawTaf,
            windDirDeg: wdir,
            windSpeedKt: wspd,
            windGustKt: wgst,
            visibilitySm: visib,
            altimeterInHg: altimInHg,
            tempC: temp,
            dewpointC: dewp
        )
    }
}

extension FlightDeckController {
    /// Builds a `NavigationPoint` representing an arbitrary map-held planetographic coordinate & ground elevation.
    public func makeHeldCoordinatePoint(
        latitudeDeg: Double,
        longitudeDeg: Double,
        groundElevationMeters: Double
    ) -> NavigationPoint {
        RouteAsciiInput.makeCoordinatePoint(
            lat: latitudeDeg,
            lon: longitudeDeg,
            elevationDatumM: groundElevationMeters.isFinite ? groundElevationMeters : 0.0
        )
    }

    /// Queries nearby airports, navaids, fixes, user waypoints, or planetary sites around `(latitudeDeg, longitudeDeg)`.
    public func nearbyNavigationCandidates(
        latitudeDeg: Double,
        longitudeDeg: Double,
        maxRadiusNm: Double? = nil,
        limit: Int = 28
    ) -> [NearbyNavigationCandidate] {
        let defaultNm = primaryBody == .earth ? 24.0 : 420.0
        let maxMeters = max(maxRadiusNm ?? defaultNm, 2.0) * 1_852.0
        let allowEarthDb = isEarthNavdataUsable
        return NavigationDatabaseIndex.shared.nearbyPoints(
            latitudeDeg: latitudeDeg,
            longitudeDeg: longitudeDeg,
            primaryBody: primaryBody,
            allowEarthDatabase: allowEarthDb,
            maxRadiusMeters: maxMeters,
            bodyRadiusMeters: bodyParameters.renderRadiusMeters,
            airportLookup: { [weak self] code in
                guard allowEarthDb else { return nil }
                return self?.lookupAirport(code)
            },
            limit: limit
        )
    }

    /// ForeFlight-style smart route insertion:
    /// - When `< 2` waypoints exist, appends `point`.
    /// - When `>= 2` waypoints exist, evaluates every unsequenced leg `(i, i + 1)` plus tail append and inserts `point`
    ///   into the minimum-detour great-circle segment (`d(A, P) + d(P, B) - d(A, B)`), preserving existing destination!
    @discardableResult
    public func insertFlightPlanPointOptimally(_ point: NavigationPoint) -> (insertedIndex: Int, note: String) {
        let wp = FlightPlanWaypoint(point: point)
        var current = flightPlanWaypoints
        if current.count < 2 {
            if current.last?.ident != wp.ident {
                current.append(wp)
            }
            replaceFlightPlanWaypoints(current)
            let idx = max(current.count - 1, 0)
            return (idx, "Added \(wp.ident) to route")
        }

        let rMeters = bodyParameters.renderRadiusMeters
        let startLeg = min(max(activeWaypointIndex - 1, 0), current.count - 2)
        var bestInsertIndex = current.count - 1
        var bestDetourMeters = Double.greatestFiniteMagnitude

        for i in startLeg..<(current.count - 1) {
            let a = current[i]
            let b = current[i + 1]
            let ab = RouteLegMetrics.between(
                lat1Deg: a.latitudeDeg, lon1Deg: a.longitudeDeg,
                lat2Deg: b.latitudeDeg, lon2Deg: b.longitudeDeg,
                radiusMeters: rMeters
            ).distanceMeters
            let ap = RouteLegMetrics.between(
                lat1Deg: a.latitudeDeg, lon1Deg: a.longitudeDeg,
                lat2Deg: wp.latitudeDeg, lon2Deg: wp.longitudeDeg,
                radiusMeters: rMeters
            ).distanceMeters
            let pb = RouteLegMetrics.between(
                lat1Deg: wp.latitudeDeg, lon1Deg: wp.longitudeDeg,
                lat2Deg: b.latitudeDeg, lon2Deg: b.longitudeDeg,
                radiusMeters: rMeters
            ).distanceMeters
            let detour = (ap + pb) - ab
            if detour < bestDetourMeters {
                bestDetourMeters = detour
                bestInsertIndex = i + 1
            }
        }

        // Compare against appending after current final waypoint when `point` is far beyond the current destination.
        if let tail = current.last {
            let tailDist = RouteLegMetrics.between(
                lat1Deg: tail.latitudeDeg, lon1Deg: tail.longitudeDeg,
                lat2Deg: wp.latitudeDeg, lon2Deg: wp.longitudeDeg,
                radiusMeters: rMeters
            ).distanceMeters
            if point.kind == .airport && tailDist < bestDetourMeters * 0.72 {
                current.append(wp)
                replaceFlightPlanWaypoints(current)
                return (current.count - 1, "Appended \(wp.ident) after \(tail.ident)")
            }
        }

        let beforeIdent = current[bestInsertIndex - 1].ident
        let afterIdent = current[bestInsertIndex].ident
        current.insert(wp, at: bestInsertIndex)
        replaceFlightPlanWaypoints(current)
        return (bestInsertIndex, "Inserted \(wp.ident) (\(beforeIdent) → \(wp.ident) → \(afterIdent))")
    }

    /// Activates immediate `Direct To` (`Ð`) guidance to `point` (reusing existing route entry or inserting at `activeWaypointIndex`).
    @discardableResult
    public func directToNavigationPoint(_ point: NavigationPoint) -> String {
        if let existingIdx = flightPlanWaypoints.firstIndex(where: {
            $0.ident == point.identifier && abs($0.latitudeDeg - point.latitudeDeg) < 0.02
        }) {
            activateDirectTo(index: existingIdx)
            return "Direct To \(point.identifier)"
        }

        var current = flightPlanWaypoints
        let wp = FlightPlanWaypoint(point: point)
        if current.isEmpty {
            if let own = latestFrame?.ownship,
               let ownLat = own.latitudeDeg,
               let ownLon = own.longitudeDeg {
                let ppos = NavigationPoint(
                    key: String(format: "ppos:%.5f,%.5f", ownLat, ownLon),
                    identifier: "PPOS",
                    kind: .coordinate,
                    name: "Present Position",
                    region: "GPS",
                    latitudeDeg: ownLat,
                    longitudeDeg: ownLon,
                    elevationDatumM: own.altitudeMslM ?? 0.0
                )
                current = [FlightPlanWaypoint(point: ppos), wp]
                replaceFlightPlanWaypoints(current)
                activateDirectTo(index: 1)
            } else {
                current = [wp]
                replaceFlightPlanWaypoints(current)
                activateDirectTo(index: 0)
            }
        } else {
            let insertAt = min(max(activeWaypointIndex, 0), current.count)
            current.insert(wp, at: insertAt)
            replaceFlightPlanWaypoints(current)
            activateDirectTo(index: insertAt)
        }
        return "Direct To \(point.identifier)"
    }

    /// Sets `point` as the departure / origin (`index 0`) of the active flight plan.
    public func setOriginPoint(_ point: NavigationPoint) {
        var current = flightPlanWaypoints
        let wp = FlightPlanWaypoint(point: point)
        if let first = current.first, first.kind == .airport {
            current[0] = wp
        } else {
            current.insert(wp, at: 0)
        }
        replaceFlightPlanWaypoints(current)
    }

    /// Sets `point` as the final destination of the active flight plan.
    public func setDestinationPoint(_ point: NavigationPoint) {
        var current = flightPlanWaypoints
        let wp = FlightPlanWaypoint(point: point)
        if current.count >= 2, current.last?.kind == .airport {
            current[current.count - 1] = wp
        } else {
            current.append(wp)
        }
        replaceFlightPlanWaypoints(current)
    }

    /// Saves or updates a persistent custom User Waypoint on the active `primaryBody`.
    @discardableResult
    public func saveUserWaypoint(
        identifier: String,
        name: String,
        latitudeDeg: Double,
        longitudeDeg: Double,
        elevationDatumM: Double = 0.0
    ) -> SavedUserWaypoint? {
        let saved = UserWaypointStore.shared.upsert(
            SavedUserWaypoint(
                identifier: identifier,
                name: name,
                latitudeDeg: latitudeDeg,
                longitudeDeg: longitudeDeg,
                elevationDatumM: elevationDatumM,
                primaryBody: primaryBody
            )
        )
        if let saved {
            // Update any matching coordinate waypoint already in `flightPlanWaypoints` to reflect its new User Waypoint ident.
            var modified = false
            var current = flightPlanWaypoints
            for i in current.indices {
                if abs(current[i].latitudeDeg - saved.latitudeDeg) < 0.0005,
                   abs(current[i].longitudeDeg - saved.longitudeDeg) < 0.0005 {
                    current[i] = FlightPlanWaypoint(point: saved.asNavigationPoint)
                    modified = true
                }
            }
            if modified {
                replaceFlightPlanWaypoints(current)
            }
        }
        return saved
    }

    /// Deletes a saved User Waypoint on the active `primaryBody`.
    @discardableResult
    public func deleteUserWaypoint(identifier: String) -> Bool {
        UserWaypointStore.shared.remove(identifier: identifier, body: primaryBody)
    }
}
