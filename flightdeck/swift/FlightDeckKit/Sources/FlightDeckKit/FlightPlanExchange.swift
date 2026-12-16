import Foundation

/// Summary returned when importing an external **ForeFlight** or **Garmin** flight plan
/// (`.fpl` XML v1, `.gpx` `<rte>`/`<wpt>` route, `foreflightmobile://` / `garminpilot://` URL,
/// Garmin Connext `FPN/RI` string, or ICAO text route).
public struct ExternalFlightPlanImportResult: Equatable, Sendable {
    public let succeeded: Bool
    public let formatLabel: String
    public let routeName: String
    public let waypointCount: Int
    public let unresolvedTokens: [String]
    public let message: String

    public init(
        succeeded: Bool,
        formatLabel: String,
        routeName: String,
        waypointCount: Int,
        unresolvedTokens: [String] = [],
        message: String
    ) {
        self.succeeded = succeeded
        self.formatLabel = formatLabel
        self.routeName = routeName
        self.waypointCount = waypointCount
        self.unresolvedTokens = unresolvedTokens
        self.message = message
    }
}

/// Raw waypoint parsed from a Garmin/ForeFlight `.fpl` or `.gpx` document before NASR enrichment.
public struct ExternalRawWaypoint: Equatable, Sendable {
    public var identifier: String
    public var garminType: String
    public var countryCode: String
    public var latitudeDeg: Double?
    public var longitudeDeg: Double?
    public var elevationM: Double
    public var comment: String

    public init(
        identifier: String,
        garminType: String = "USER WPT",
        countryCode: String = "",
        latitudeDeg: Double? = nil,
        longitudeDeg: Double? = nil,
        elevationM: Double = 0.0,
        comment: String = ""
    ) {
        self.identifier = identifier
        self.garminType = garminType
        self.countryCode = countryCode
        self.latitudeDeg = latitudeDeg
        self.longitudeDeg = longitudeDeg
        self.elevationM = elevationM
        self.comment = comment
    }

    var mappedKind: WaypointKind {
        switch garminType.uppercased().trimmingCharacters(in: .whitespacesAndNewlines) {
        case "AIRPORT": .airport
        case "VOR": .vor
        case "NDB": .ndb
        case "INT", "FIX": .fix
        case "INT-VRP", "VRP": .vfrWaypoint
        default: .coordinate
        }
    }
}

/// Stateless parser & serializer for **Garmin FlightPlan v1 XML (`.fpl`)**, **ForeFlight / Garmin GPX routes**,
/// **ForeFlight / Garmin URL schemes**, **Garmin Connext `FPN/RI` strings**, and **ICAO text routes**.
public enum FlightPlanExchange {
    /// Returns `true` when `data` is a GPX route/waypoint flight plan (`<rtept>` or `<wpt>` without `<trkpt>`),
    /// distinguishing editable flight plans from recorded `<trkpt>` flight track logs.
    public static func isGpxFlightPlanRoute(_ data: Data) -> Bool {
        guard let prefix = String(data: data.prefix(65_536), encoding: .utf8)?.lowercased() else {
            return false
        }
        guard prefix.contains("<gpx") else { return false }
        if prefix.contains("<trkpt") {
            return false
        }
        return prefix.contains("<rtept") || prefix.contains("<wpt")
    }

    /// Returns `true` when `data` looks like a Garmin / ForeFlight `.fpl` XML flight plan.
    public static func isGarminFplXml(_ data: Data) -> Bool {
        guard let prefix = String(data: data.prefix(8_192), encoding: .utf8)?.lowercased() else {
            return false
        }
        return prefix.contains("<flight-plan") || prefix.contains("garmin.com/xmlschemas/flightplan")
    }

    /// Parses a Garmin / ForeFlight `.fpl` v1 XML document via Rust `icao-fpl`.
    public static func parseGarminFplXml(_ data: Data) -> (routeName: String, waypoints: [ExternalRawWaypoint])? {
        guard isGarminFplXml(data), let parsed = try? FplBridge.importExchange(data: data),
              let wps = parsed.explicitWaypoints, !wps.isEmpty else {
            return nil
        }
        return (parsed.routeName, wps.map(Self.toExternalRawWaypoint))
    }

    /// Parses a ForeFlight / Garmin GPX `<rte><rtept>` (or `<wpt>`) route document via Rust `icao-fpl`.
    public static func parseGpxRoute(_ data: Data) -> (routeName: String, waypoints: [ExternalRawWaypoint])? {
        guard isGpxFlightPlanRoute(data), let parsed = try? FplBridge.importExchange(data: data),
              let wps = parsed.explicitWaypoints, !wps.isEmpty else {
            return nil
        }
        return (parsed.routeName, wps.map(Self.toExternalRawWaypoint))
    }

    /// Parses a ForeFlight URL, Garmin Pilot URL, `sokolyefb://fpl`, Garmin Connext `FPN/RI:...`, or ICAO route via Rust `icao-fpl`.
    public static func parseRouteStringOrUrl(_ raw: String) -> (formatLabel: String, tokens: [String], explicitWaypoints: [ExternalRawWaypoint]?)? {
        guard let data = raw.data(using: .utf8), let parsed = try? FplBridge.importExchange(data: data) else {
            return nil
        }
        return (
            parsed.formatLabel,
            parsed.tokens,
            parsed.explicitWaypoints?.map(Self.toExternalRawWaypoint)
        )
    }

    /// Exports ordered `FlightPlanWaypoint`s into a Garmin / ForeFlight `.fpl` v1 XML document via Rust `icao-fpl`.
    public static func exportGarminFplXml(waypoints: [FlightPlanWaypoint], routeName: String? = nil) -> Data? {
        guard !waypoints.isEmpty else { return nil }
        let createdUtc = ISO8601DateFormatter().string(from: Date())
        let dtos = waypoints.map { wp in
            let gType: String = switch wp.kind {
            case .airport: "AIRPORT"
            case .vor, .vortac, .vorDme, .tacan: "VOR"
            case .ndb: "NDB"
            case .fix: "INT"
            case .vfrWaypoint: "INT-VRP"
            case .coordinate, .planetarySite: "USER WPT"
            }
            let alt = wp.effectiveAltitudeDisplayTag
            let turn = wp.turnBadgeText
            return ExportWaypointDto(
                ident: wp.ident,
                garminType: gType,
                region: wp.region,
                name: wp.name,
                latitudeDeg: wp.latitudeDeg,
                longitudeDeg: wp.longitudeDeg,
                altitudeDatumM: wp.altitudeDatumM,
                altitudeLabel: alt.isEmpty ? nil : alt,
                turnBadge: turn.isEmpty ? nil : turn
            )
        }
        return try? FplBridge.exportFplXml(waypoints: dtos, routeName: routeName, createdIsoUtc: createdUtc)
    }

    private static func toExternalRawWaypoint(_ dto: ExchangeWaypointDto) -> ExternalRawWaypoint {
        ExternalRawWaypoint(
            identifier: dto.identifier,
            garminType: dto.garminType,
            countryCode: dto.countryCode,
            latitudeDeg: dto.latitudeDeg,
            longitudeDeg: dto.longitudeDeg,
            elevationM: dto.elevationM,
            comment: dto.comment
        )
    }

    /// Builds a `foreflightmobile://maps/search?q=...` deep link from ordered waypoints.
    public static func foreFlightLaunchURL(
        waypoints: [FlightPlanWaypoint],
        cruiseKtas: Double? = nil,
        cruiseAltitudeFt: Int? = nil
    ) -> URL? {
        guard !waypoints.isEmpty else { return nil }
        var tokens: [String] = waypoints.compactMap { wp in
            if wp.kind == .coordinate || wp.kind == .planetarySite {
                return String(format: "%.4f/%.4f", wp.latitudeDeg, wp.longitudeDeg)
            }
            let cleaned = wp.ident
                .trimmingCharacters(in: .whitespacesAndNewlines)
                .uppercased()
                .filter { $0.isLetter || $0.isNumber }
            if cleaned.isEmpty || wp.ident.contains("/") {
                return String(format: "%.4f/%.4f", wp.latitudeDeg, wp.longitudeDeg)
            }
            return cleaned
        }
        guard !tokens.isEmpty else { return nil }
        if let ktas = cruiseKtas, ktas.isFinite, ktas >= 25.0 {
            tokens.append("\(Int(ktas.rounded()))kts")
        }
        if let altFt = cruiseAltitudeFt, altFt >= 500 {
            tokens.append("\(altFt)ft")
        }
        var comps = URLComponents()
        comps.scheme = "foreflightmobile"
        comps.host = "maps"
        comps.path = "/search"
        let encodedQuery = tokens
            .map { $0.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? $0 }
            .joined(separator: "+")
        guard !encodedQuery.isEmpty else { return nil }
        let urlString = "foreflightmobile://maps/search?q=\(encodedQuery)"
        if let url = URL(string: urlString) {
            return url
        }
        comps.queryItems = [URLQueryItem(name: "q", value: tokens.joined(separator: " "))]
        return comps.url
    }

    // MARK: - Helpers

    static func parseFplCommentMetadata(_ rawComment: String) -> (
        cleanName: String,
        altitudeConstraint: WaypointAltitudeConstraint?,
        turnType: WaypointTurnType?,
        turnDirection: WaypointTurnDirection?
    ) {
        guard let dto = try? FplBridge.parseCommentMetadata(rawComment) else {
            return (rawComment.trimmingCharacters(in: .whitespacesAndNewlines), nil, nil, nil)
        }
        let alt = dto.altitudeRaw.flatMap(WaypointAltitudeConstraint.parse)
        let turnType: WaypointTurnType? = switch dto.turnType {
        case "fly_over": .flyOver
        case "fly_by": .flyBy
        default: nil
        }
        let turnDir: WaypointTurnDirection? = switch dto.turnDirection {
        case "left": .left
        case "right": .right
        default: nil
        }
        return (dto.cleanName, alt, turnType, turnDir)
    }

}

// MARK: - `FlightDeckController` ForeFlight & Garmin Import / Export API

extension FlightDeckController {
    /// Imports a ForeFlight or Garmin `.fpl` XML file, `.gpx` route file, `foreflightmobile://` / `garminpilot://` URL,
    /// or security-scoped file URL into the active `FlightDeckController` flight plan.
    @discardableResult
    public func importExternalFlightPlan(from url: URL) -> ExternalFlightPlanImportResult {
        if let scheme = url.scheme?.lowercased(), !scheme.isEmpty, scheme != "file" {
            return importExternalFlightPlan(textOrUrlString: url.absoluteString)
        }
        let scoped = url.startAccessingSecurityScopedResource()
        defer {
            if scoped {
                url.stopAccessingSecurityScopedResource()
            }
        }
        guard let data = try? Data(contentsOf: url) else {
            return ExternalFlightPlanImportResult(
                succeeded: false,
                formatLabel: "File",
                routeName: "",
                waypointCount: 0,
                message: "Unable to read \(url.lastPathComponent)"
            )
        }
        return importExternalFlightPlan(data: data, sourceName: url.lastPathComponent)
    }

    /// Imports raw `.fpl` XML, `.gpx` route XML, or UTF-8 route text bytes into `flightPlanWaypoints`.
    @discardableResult
    public func importExternalFlightPlan(data: Data, sourceName: String = "Flight Plan") -> ExternalFlightPlanImportResult {
        if FlightPlanExchange.isGarminFplXml(data), let parsed = FlightPlanExchange.parseGarminFplXml(data) {
            return applyExternalRawWaypoints(
                parsed.waypoints,
                formatLabel: "ForeFlight / Garmin .fpl",
                routeName: parsed.routeName.isEmpty ? sourceName : parsed.routeName
            )
        }
        if FlightPlanExchange.isGpxFlightPlanRoute(data), let parsed = FlightPlanExchange.parseGpxRoute(data) {
            return applyExternalRawWaypoints(
                parsed.waypoints,
                formatLabel: "GPX Flight Plan",
                routeName: parsed.routeName.isEmpty ? sourceName : parsed.routeName
            )
        }
        if let text = String(data: data, encoding: .utf8) {
            return importExternalFlightPlan(textOrUrlString: text)
        }
        return ExternalFlightPlanImportResult(
            succeeded: false,
            formatLabel: "Unknown",
            routeName: "",
            waypointCount: 0,
            message: "Unrecognized flight plan format in \(sourceName)"
        )
    }

    /// Imports a ForeFlight/Garmin URL (`foreflightmobile://`, `garminpilot://`), Connext `FPN/RI` string,
    /// pasted `.fpl` XML, or space/dot-separated ICAO route (`KEWR DCT SBJ V3 MXE N51`).
    @discardableResult
    public func importExternalFlightPlan(textOrUrlString: String) -> ExternalFlightPlanImportResult {
        guard let parsed = FlightPlanExchange.parseRouteStringOrUrl(textOrUrlString) else {
            return ExternalFlightPlanImportResult(
                succeeded: false,
                formatLabel: "Text",
                routeName: "",
                waypointCount: 0,
                message: "No valid ForeFlight / Garmin waypoints found"
            )
        }
        if let explicit = parsed.explicitWaypoints {
            return applyExternalRawWaypoints(explicit, formatLabel: parsed.formatLabel, routeName: "")
        }
        let appended = appendRouteTokensWithCifp(parsed.tokens, onto: [])
        guard !appended.updated.isEmpty else {
            return ExternalFlightPlanImportResult(
                succeeded: false,
                formatLabel: parsed.formatLabel,
                routeName: "",
                waypointCount: 0,
                unresolvedTokens: appended.unresolved,
                message: "Could not resolve waypoints: \(appended.unresolved.joined(separator: ", "))"
            )
        }
        replaceFlightPlanWaypoints(appended.updated)
        let warnSuffix = appended.unresolved.isEmpty ? "" : " (skipped: \(appended.unresolved.joined(separator: ", ")))"
        let msg = "Imported \(appended.updated.count) wpts (\(flightPlanRouteSummary)) via \(parsed.formatLabel)\(warnSuffix)"
        panelSyncNote = msg
        return ExternalFlightPlanImportResult(
            succeeded: true,
            formatLabel: parsed.formatLabel,
            routeName: flightPlanRouteSummary,
            waypointCount: appended.updated.count,
            unresolvedTokens: appended.unresolved,
            message: msg
        )
    }

    /// Exports the active route to a temporary `.fpl` file URL suitable for `ShareLink` / AirDrop to ForeFlight or Garmin Pilot.
    public func exportGarminFplTemporaryFile() -> URL? {
        guard let xmlData = FlightPlanExchange.exportGarminFplXml(waypoints: flightPlanWaypoints) else {
            return nil
        }
        let first = flightPlanWaypoints.first?.ident ?? "ROUTE"
        let last = flightPlanWaypoints.last?.ident ?? "FPL"
        let safeName = "\(first)-\(last).fpl"
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: ":", with: "_")
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(safeName)
        try? xmlData.write(to: url, options: .atomic)
        return url
    }

    private func applyExternalRawWaypoints(
        _ rawList: [ExternalRawWaypoint],
        formatLabel: String,
        routeName: String
    ) -> ExternalFlightPlanImportResult {
        var resolved: [FlightPlanWaypoint] = []
        var unresolved: [String] = []

        for raw in rawList {
            let ident = raw.identifier.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
            guard !ident.isEmpty else { continue }
            let commentMeta = FlightPlanExchange.parseFplCommentMetadata(raw.comment)

            func applyCommentMetadata(_ wp: inout FlightPlanWaypoint) {
                if let alt = commentMeta.altitudeConstraint {
                    wp.altitudeConstraint = alt
                    wp.altitudeConstraintTag = alt.conciseLabel
                }
                if let tt = commentMeta.turnType {
                    wp.turnType = tt
                }
                if let td = commentMeta.turnDirection {
                    wp.turnDirection = td
                }
            }

            // 1. Enrich airports from `AirportDatabase` so surveyed runways (`RWY 22`, etc.) attach automatically.
            if isEarthNavdataUsable,
               (raw.mappedKind == .airport || raw.latitudeDeg == nil),
               let apt = lookupAirport(ident) {
                let distOk: Bool = if let la = raw.latitudeDeg, let lo = raw.longitudeDeg {
                    hypot(la - apt.latitudeDeg, lo - apt.longitudeDeg) < 0.25
                } else {
                    true
                }
                if distOk {
                    var wp = FlightPlanWaypoint(
                        pointKey: "apt:\(apt.code)",
                        ident: apt.code,
                        kind: .airport,
                        name: apt.municipality.isEmpty ? apt.name : "\(apt.name) · \(apt.municipality)",
                        region: raw.countryCode,
                        latitudeDeg: apt.latitudeDeg,
                        longitudeDeg: apt.longitudeDeg,
                        altitudeDatumM: apt.elevationDatumM,
                        runways: apt.runways
                    )
                    applyCommentMetadata(&wp)
                    resolved.append(wp)
                    continue
                }
            }

            // 2. Match against NASR / user waypoints if within `0.15°` (or if raw entry omitted lat/lon).
            if let navMatch = resolveNavigationIdentifier(ident, near: resolved.last) {
                let closeEnough: Bool = if let la = raw.latitudeDeg, let lo = raw.longitudeDeg {
                    hypot(la - navMatch.latitudeDeg, lo - navMatch.longitudeDeg) < 0.15
                } else {
                    true
                }
                if closeEnough {
                    var wp = FlightPlanWaypoint(point: navMatch)
                    applyCommentMetadata(&wp)
                    resolved.append(wp)
                    continue
                }
            }

            // 3. Preserve custom ForeFlight / Garmin `USER WPT` or coordinate-backed `.fpl` waypoint directly!
            if let la = raw.latitudeDeg, let lo = raw.longitudeDeg, la.isFinite, lo.isFinite {
                let kind = raw.mappedKind == .airport ? .coordinate : raw.mappedKind
                let displayName = commentMeta.cleanName.isEmpty ? "Imported \(formatLabel) Waypoint" : commentMeta.cleanName
                var wp = FlightPlanWaypoint(
                    pointKey: "fpl:\(ident):\(String(format: "%.4f,%.4f", la, lo))",
                    ident: ident,
                    kind: kind,
                    name: displayName,
                    region: raw.countryCode,
                    latitudeDeg: la,
                    longitudeDeg: lo,
                    altitudeDatumM: raw.elevationM
                )
                applyCommentMetadata(&wp)
                resolved.append(wp)
            } else {
                unresolved.append(ident)
            }
        }

        guard !resolved.isEmpty else {
            return ExternalFlightPlanImportResult(
                succeeded: false,
                formatLabel: formatLabel,
                routeName: routeName,
                waypointCount: 0,
                unresolvedTokens: unresolved,
                message: "No valid coordinates or identifiers in \(formatLabel)"
            )
        }

        replaceFlightPlanWaypoints(resolved)
        let summary = flightPlanRouteSummary
        let msg = "Imported \(resolved.count) wpts (\(summary)) from \(formatLabel)"
        panelSyncNote = msg
        return ExternalFlightPlanImportResult(
            succeeded: true,
            formatLabel: formatLabel,
            routeName: routeName.isEmpty ? summary : routeName,
            waypointCount: resolved.count,
            unresolvedTokens: unresolved,
            message: msg
        )
    }
}
