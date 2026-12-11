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

    /// Parses a Garmin / ForeFlight `.fpl` v1 XML document (`<waypoint-table>` + `<route><route-point>`).
    public static func parseGarminFplXml(_ data: Data) -> (routeName: String, waypoints: [ExternalRawWaypoint])? {
        let delegate = GarminFplXmlDelegate()
        let parser = XMLParser(data: data)
        parser.shouldProcessNamespaces = false
        parser.delegate = delegate
        guard parser.parse() || !delegate.tableWaypoints.isEmpty else {
            return nil
        }

        var ordered: [ExternalRawWaypoint] = []
        if !delegate.routePoints.isEmpty {
            for rp in delegate.routePoints {
                let exact = delegate.tableWaypoints.first { wp in
                    wp.identifier.caseInsensitiveCompare(rp.ident) == .orderedSame
                        && (rp.type.isEmpty || wp.garminType.caseInsensitiveCompare(rp.type) == .orderedSame)
                        && (rp.country.isEmpty || wp.countryCode.caseInsensitiveCompare(rp.country) == .orderedSame)
                } ?? delegate.tableWaypoints.first { wp in
                    wp.identifier.caseInsensitiveCompare(rp.ident) == .orderedSame
                }
                if let matched = exact {
                    ordered.append(matched)
                } else {
                    ordered.append(ExternalRawWaypoint(identifier: rp.ident.uppercased(), garminType: rp.type))
                }
            }
        } else {
            ordered = delegate.tableWaypoints
        }

        guard !ordered.isEmpty else { return nil }
        return (delegate.routeName, ordered)
    }

    /// Parses a ForeFlight / Garmin GPX `<rte><rtept>` (or `<wpt>`) route document.
    public static func parseGpxRoute(_ data: Data) -> (routeName: String, waypoints: [ExternalRawWaypoint])? {
        let delegate = GpxRouteXmlDelegate()
        let parser = XMLParser(data: data)
        parser.shouldProcessNamespaces = false
        parser.delegate = delegate
        guard parser.parse() || !delegate.routeWaypoints.isEmpty || !delegate.standaloneWaypoints.isEmpty else {
            return nil
        }
        let chosen = !delegate.routeWaypoints.isEmpty ? delegate.routeWaypoints : delegate.standaloneWaypoints
        guard !chosen.isEmpty else { return nil }
        return (delegate.routeName, chosen)
    }

    /// Parses a ForeFlight URL (`foreflightmobile://maps/search?q=...`), Garmin Pilot URL (`garminpilot://...`),
    /// `sokolyefb://fpl?q=...`, Garmin Connext `FPN/RI:...` string, or free-form ICAO route string.
    public static func parseRouteStringOrUrl(_ raw: String) -> (formatLabel: String, tokens: [String], explicitWaypoints: [ExternalRawWaypoint]?)? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }

        // 1. Check inline XML paste (`.fpl` or `.gpx` copied to clipboard).
        if trimmed.hasPrefix("<"), let xmlData = trimmed.data(using: .utf8) {
            if let fpl = parseGarminFplXml(xmlData) {
                return ("Garmin/ForeFlight .fpl", [], fpl.waypoints)
            }
            if let gpx = parseGpxRoute(xmlData) {
                return ("GPX Route", [], gpx.waypoints)
            }
        }

        // 2. Check URL schemes (`foreflightmobile://`, `garminpilot://`, `sokolyefb://`).
        if let url = URL(string: trimmed),
           let scheme = url.scheme?.lowercased(),
           ["foreflightmobile", "garminpilot", "sokolyefb"].contains(scheme) {
            let comps = URLComponents(url: url, resolvingAgainstBaseURL: false)
            let qVal = comps?.queryItems?.first(where: {
                ["q", "route", "fpl", "plan", "waypoints"].contains($0.name.lowercased())
            })?.value ?? url.path.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            let decoded = (qVal.removingPercentEncoding ?? qVal)
                .replacingOccurrences(of: "+", with: " ")
            let tokens = tokenizeIcaoRouteText(decoded)
            guard !tokens.isEmpty else { return nil }
            let label = scheme == "foreflightmobile" ? "ForeFlight Link" : (scheme == "garminpilot" ? "Garmin Pilot Link" : "Sokoly FPL Link")
            return (label, tokens, nil)
        }

        // 3. Check Garmin Connext `FPN/RI` or `FPN/RP` text format (`FPN/RI:F:KEWR,N40416W074101:F:SBJ:F:N51`).
        let upper = trimmed.uppercased()
        if upper.hasPrefix("FPN/") {
            let wps = parseGarminConnextFpnString(upper)
            if !wps.isEmpty {
                return ("Garmin Connext FPN", [], wps)
            }
        }

        // 4. Standard ForeFlight / SkyVector / ATC ICAO route string (`KEWR DCT SBJ V3 N51`, `KEWR..SBJ..N51`).
        let tokens = tokenizeIcaoRouteText(trimmed)
        guard !tokens.isEmpty else { return nil }
        return ("ICAO / ForeFlight Route", tokens, nil)
    }

    /// Exports ordered `FlightPlanWaypoint`s into a standards-compliant Garmin / ForeFlight `.fpl` v1 XML document.
    public static func exportGarminFplXml(waypoints: [FlightPlanWaypoint], routeName: String? = nil) -> Data? {
        guard !waypoints.isEmpty else { return nil }
        let effectiveName = routeName ?? "\(waypoints.first?.ident ?? "ORIGIN") TO \(waypoints.last?.ident ?? "DEST")"
        let isoFmt = ISO8601DateFormatter()
        let createdUtc = isoFmt.string(from: Date())

        func garminTypeString(for kind: WaypointKind) -> String {
            switch kind {
            case .airport: "AIRPORT"
            case .vor, .vortac, .vorDme, .tacan: "VOR"
            case .ndb: "NDB"
            case .fix: "INT"
            case .vfrWaypoint: "INT-VRP"
            case .coordinate, .planetarySite: "USER WPT"
            }
        }

        var uniqueTable: [FlightPlanWaypoint] = []
        var seen = Set<String>()
        for wp in waypoints {
            let key = "\(wp.ident.uppercased())|\(garminTypeString(for: wp.kind))"
            if seen.insert(key).inserted {
                uniqueTable.append(wp)
            }
        }

        var xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
        xml += "<flight-plan xmlns=\"http://www8.garmin.com/xmlschemas/FlightPlan/v1\">\n"
        xml += "  <created>\(xmlEscape(createdUtc))</created>\n"
        xml += "  <waypoint-table>\n"
        for wp in uniqueTable {
            let gType = garminTypeString(for: wp.kind)
            var commentParts: [String] = [wp.name]
            let altLbl = wp.effectiveAltitudeDisplayTag
            if !altLbl.isEmpty {
                commentParts.append("ALT:\(altLbl)")
            }
            if !wp.turnBadgeText.isEmpty {
                commentParts.append("TURN:\(wp.turnBadgeText)")
            }
            xml += "    <waypoint>\n"
            xml += "      <identifier>\(xmlEscape(wp.ident.uppercased()))</identifier>\n"
            xml += "      <type>\(gType)</type>\n"
            xml += "      <country-code>\(xmlEscape(wp.region))</country-code>\n"
            xml += String(format: "      <lat>%.6f</lat>\n", wp.latitudeDeg)
            xml += String(format: "      <lon>%.6f</lon>\n", wp.longitudeDeg)
            xml += "      <comment>\(xmlEscape(commentParts.joined(separator: " | ")))</comment>\n"
            if abs(wp.altitudeDatumM) > 0.1 {
                xml += String(format: "      <elevation>%.1f</elevation>\n", wp.altitudeDatumM)
            }
            xml += "    </waypoint>\n"
        }
        xml += "  </waypoint-table>\n"
        xml += "  <route>\n"
        xml += "    <route-name>\(xmlEscape(effectiveName))</route-name>\n"
        xml += "    <flight-plan-index>1</flight-plan-index>\n"
        for wp in waypoints {
            let gType = garminTypeString(for: wp.kind)
            xml += "    <route-point>\n"
            xml += "      <waypoint-identifier>\(xmlEscape(wp.ident.uppercased()))</waypoint-identifier>\n"
            xml += "      <waypoint-type>\(gType)</waypoint-type>\n"
            xml += "      <waypoint-country-code>\(xmlEscape(wp.region))</waypoint-country-code>\n"
            xml += "    </route-point>\n"
        }
        xml += "  </route>\n"
        xml += "</flight-plan>\n"
        return xml.data(using: .utf8)
    }

    // MARK: - Helpers

    static func parseFplCommentMetadata(_ rawComment: String) -> (
        cleanName: String,
        altitudeConstraint: WaypointAltitudeConstraint?,
        turnType: WaypointTurnType?,
        turnDirection: WaypointTurnDirection?
    ) {
        let parts = rawComment
            .split(separator: "|")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        var nameParts: [String] = []
        var alt: WaypointAltitudeConstraint?
        var turnType: WaypointTurnType?
        var turnDir: WaypointTurnDirection?

        for part in parts {
            let upper = part.uppercased()
            if upper.hasPrefix("ALT:") {
                let rawAlt = String(part.dropFirst(4)).trimmingCharacters(in: .whitespaces)
                if let parsed = WaypointAltitudeConstraint.parse(rawAlt) {
                    alt = parsed
                }
            } else if upper.hasPrefix("TURN:") {
                let rawTurn = String(part.dropFirst(5)).trimmingCharacters(in: .whitespaces).uppercased()
                if rawTurn.contains("FO") || rawTurn.contains("OVER") || rawTurn.contains("◎") {
                    turnType = .flyOver
                } else if rawTurn.contains("BY") {
                    turnType = .flyBy
                }
                if rawTurn.hasSuffix("·L") || rawTurn == "L" || rawTurn.contains("LEFT") {
                    turnDir = .left
                } else if rawTurn.hasSuffix("·R") || rawTurn == "R" || rawTurn.contains("RIGHT") {
                    turnDir = .right
                }
            } else {
                nameParts.append(part)
            }
        }
        return (nameParts.joined(separator: " | "), alt, turnType, turnDir)
    }

    private static func tokenizeIcaoRouteText(_ raw: String) -> [String] {
        let cleaned = raw
            .uppercased()
            .replacingOccurrences(of: "→", with: " ")
            .replacingOccurrences(of: "->", with: " ")
            .replacingOccurrences(of: "..", with: " ")
            .replacingOccurrences(of: ",", with: " ")
            .replacingOccurrences(of: ";", with: " ")
        return cleaned
            .components(separatedBy: .whitespacesAndNewlines)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty && $0 != "DCT" && $0 != "DIRECT" && $0 != "TO" }
    }

    private static func parseGarminConnextFpnString(_ upper: String) -> [ExternalRawWaypoint] {
        var out: [ExternalRawWaypoint] = []
        let segments = upper.split(separator: ":").map(String.init)
        var idx = 0
        while idx < segments.count {
            let seg = segments[idx]
            if ["F", "ON", "OF"].contains(seg), idx + 1 < segments.count {
                let body = segments[idx + 1]
                let fields = body.split(separator: ",").map(String.init)
                if let ident = fields.first, !ident.isEmpty {
                    var lat: Double?
                    var lon: Double?
                    if fields.count >= 2, let (la, lo) = decodeGarminPackedCoord(fields[1]) {
                        lat = la
                        lon = lo
                    }
                    out.append(ExternalRawWaypoint(identifier: ident, garminType: "INT", latitudeDeg: lat, longitudeDeg: lon))
                }
                idx += 2
            } else {
                idx += 1
            }
        }
        return out
    }

    /// Decodes Garmin Connext packed coordinate `N40416W074101` (`N40°41.6' W074°10.1'`).
    private static func decodeGarminPackedCoord(_ s: String) -> (Double, Double)? {
        let chars = Array(s)
        guard chars.count == 13,
              (chars[0] == "N" || chars[0] == "S"),
              (chars[6] == "E" || chars[6] == "W"),
              let latDeg = Double(String(chars[1...2])),
              let latTenthsMin = Double(String(chars[3...5])),
              let lonDeg = Double(String(chars[7...9])),
              let lonTenthsMin = Double(String(chars[10...12])) else {
            return nil
        }
        let lat = (latDeg + (latTenthsMin * 0.1) / 60.0) * (chars[0] == "S" ? -1.0 : 1.0)
        let lon = (lonDeg + (lonTenthsMin * 0.1) / 60.0) * (chars[6] == "W" ? -1.0 : 1.0)
        return (lat, lon)
    }

    private static func xmlEscape(_ s: String) -> String {
        s.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
    }
}

// MARK: - XML Delegates

private final class GarminFplXmlDelegate: NSObject, XMLParserDelegate {
    struct RouteRef {
        var ident: String = ""
        var type: String = ""
        var country: String = ""
    }

    var routeName: String = ""
    var tableWaypoints: [ExternalRawWaypoint] = []
    var routePoints: [RouteRef] = []

    private var inWaypoint = false
    private var inRoutePoint = false
    private var curWp = ExternalRawWaypoint(identifier: "")
    private var curRp = RouteRef()
    private var textBuf = ""

    func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
        let local = elementName.split(separator: ":").last.map(String.init)?.lowercased() ?? elementName.lowercased()
        textBuf = ""
        if local == "waypoint" {
            inWaypoint = true
            curWp = ExternalRawWaypoint(identifier: "")
        } else if local == "route-point" {
            inRoutePoint = true
            curRp = RouteRef()
        }
    }

    func parser(_ parser: XMLParser, foundCharacters string: String) {
        textBuf += string
    }

    func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
        let local = elementName.split(separator: ":").last.map(String.init)?.lowercased() ?? elementName.lowercased()
        let val = textBuf.trimmingCharacters(in: .whitespacesAndNewlines)

        if inWaypoint {
            switch local {
            case "identifier": curWp.identifier = val.uppercased()
            case "type": curWp.garminType = val.uppercased()
            case "country-code": curWp.countryCode = val.uppercased()
            case "lat": curWp.latitudeDeg = Double(val)
            case "lon": curWp.longitudeDeg = Double(val)
            case "elevation": curWp.elevationM = Double(val) ?? 0.0
            case "comment": curWp.comment = val
            case "waypoint":
                if !curWp.identifier.isEmpty {
                    tableWaypoints.append(curWp)
                }
                inWaypoint = false
            default: break
            }
        } else if inRoutePoint {
            switch local {
            case "waypoint-identifier": curRp.ident = val.uppercased()
            case "waypoint-type": curRp.type = val.uppercased()
            case "waypoint-country-code": curRp.country = val.uppercased()
            case "route-point":
                if !curRp.ident.isEmpty {
                    routePoints.append(curRp)
                }
                inRoutePoint = false
            default: break
            }
        } else if local == "route-name", !val.isEmpty {
            routeName = val
        }
        textBuf = ""
    }
}

private final class GpxRouteXmlDelegate: NSObject, XMLParserDelegate {
    var routeName: String = ""
    var routeWaypoints: [ExternalRawWaypoint] = []
    var standaloneWaypoints: [ExternalRawWaypoint] = []

    private var inRte = false
    private var activeTag: String?
    private var curWp = ExternalRawWaypoint(identifier: "")
    private var textBuf = ""

    func parser(_ parser: XMLParser, didStartElement elementName: String, namespaceURI: String?, qualifiedName qName: String?, attributes attributeDict: [String: String] = [:]) {
        let local = elementName.split(separator: ":").last.map(String.init)?.lowercased() ?? elementName.lowercased()
        textBuf = ""
        if local == "rte" {
            inRte = true
        } else if local == "rtept" || local == "wpt" {
            activeTag = local
            let lat = attributeDict["lat"].flatMap(Double.init)
            let lon = attributeDict["lon"].flatMap(Double.init)
            curWp = ExternalRawWaypoint(identifier: "", garminType: "USER WPT", latitudeDeg: lat, longitudeDeg: lon)
        }
    }

    func parser(_ parser: XMLParser, foundCharacters string: String) {
        textBuf += string
    }

    func parser(_ parser: XMLParser, didEndElement elementName: String, namespaceURI: String?, qualifiedName qName: String?) {
        let local = elementName.split(separator: ":").last.map(String.init)?.lowercased() ?? elementName.lowercased()
        let val = textBuf.trimmingCharacters(in: .whitespacesAndNewlines)

        if activeTag != nil {
            switch local {
            case "name":
                curWp.identifier = val.uppercased()
            case "desc", "cmt":
                if curWp.comment.isEmpty { curWp.comment = val }
            case "ele":
                curWp.elevationM = Double(val) ?? 0.0
            case "type":
                curWp.garminType = val.uppercased()
            case "rtept", "wpt":
                if curWp.identifier.isEmpty, let la = curWp.latitudeDeg, let lo = curWp.longitudeDeg {
                    curWp.identifier = String(format: "%.2f/%.2f", la, lo)
                }
                if !curWp.identifier.isEmpty {
                    if local == "rtept" {
                        routeWaypoints.append(curWp)
                    } else {
                        standaloneWaypoints.append(curWp)
                    }
                }
                activeTag = nil
            default: break
            }
        } else if inRte, local == "name", routeName.isEmpty, !val.isEmpty {
            routeName = val
        } else if local == "rte" {
            inRte = false
        }
        textBuf = ""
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
