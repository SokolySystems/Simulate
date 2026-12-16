import Foundation
import flightdeck_ffiFFI

extension FlightDeckController {
    /// Resolves an airport identifier (`"KHSV"`, `"KMEM"`, `"N51"`, `"KEWR"`, `"EGLL"`, etc.) from `AirportDatabase`
    /// on `WGS-84` Earth (`nil` when unknown or when a non-Earth body is active).
    public func lookupAirport(_ code: String) -> ResolvedAirport? {
        let trimmed = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, celestialBody.isEarthWgs84 else { return nil }
        let rawJson: Data? = sessionHandle.withSession { session in
            let utf8 = Array(trimmed.utf8)
            return utf8.withUnsafeBufferPointer { bufPtr in
                let out = flightdeck_session_lookup_airport_json(session, bufPtr.baseAddress, bufPtr.count)
                defer { flightdeck_byte_buffer_free(out) }
                guard let ptr = out.ptr, out.len > 2 else { return nil }
                return Data(bytes: ptr, count: out.len)
            }
        } ?? nil
        guard let data = rawJson,
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let primary = obj["code"] as? String,
              let lat = obj["latitude"] as? Double,
              let lon = obj["longitude"] as? Double else {
            return nil
        }
        let name = (obj["name"] as? String) ?? primary
        let city = (obj["municipality"] as? String) ?? ""
        let elev = (obj["elevation_m"] as? Double) ?? 0.0
        let towered = (obj["towered"] as? Bool) ?? false
        let longest = (obj["longest_runway_m"] as? Double) ?? 0.0
        let runways = (obj["runways"] as? [String]) ?? []
        let rawSegments = (obj["runway_segments"] as? [[String: Any]]) ?? []
        let runwaySegments: [SurveyedRunwaySegment] = rawSegments.compactMap { seg in
            guard let endA = seg["end_a"] as? String,
                  let aLon = seg["a_lon"] as? Double,
                  let aLat = seg["a_lat"] as? Double,
                  let endB = seg["end_b"] as? String,
                  let bLon = seg["b_lon"] as? Double,
                  let bLat = seg["b_lat"] as? Double,
                  let lenM = seg["length_m"] as? Double,
                  let widM = seg["width_m"] as? Double else {
                return nil
            }
            return SurveyedRunwaySegment(
                endA: endA,
                lonA: aLon,
                latA: aLat,
                endB: endB,
                lonB: bLon,
                latB: bLat,
                thrLonA: seg["thr_a_lon"] as? Double,
                thrLatA: seg["thr_a_lat"] as? Double,
                thrLonB: seg["thr_b_lon"] as? Double,
                thrLatB: seg["thr_b_lat"] as? Double,
                lengthM: lenM,
                widthM: widM,
                displacedAM: (seg["disp_a_m"] as? Double) ?? 0.0,
                displacedBM: (seg["disp_b_m"] as? Double) ?? 0.0
            )
        }
        let rawFreqs = (obj["frequencies"] as? [[String: Any]]) ?? []
        let frequencies: [CommFrequencyItem] = rawFreqs.compactMap { row in
            guard let role = row["role"] as? String,
                  let label = row["label"] as? String,
                  let mhz = row["freq_mhz"] as? String else {
                return nil
            }
            let khz = (row["freq_khz"] as? Int) ?? (row["freq_khz"] as? NSNumber)?.intValue ?? 0
            return CommFrequencyItem(
                role: role,
                label: label,
                freqMhz: mhz,
                freqKhz: khz,
                callsign: (row["callsign"] as? String) ?? "",
                sector: (row["sector"] as? String) ?? "",
                hours: (row["hours"] as? String) ?? "",
                remark: (row["remark"] as? String) ?? ""
            )
        }
        return ResolvedAirport(
            code: primary,
            name: name,
            municipality: city,
            latitudeDeg: lat,
            longitudeDeg: lon,
            elevationDatumM: elev,
            towered: towered,
            longestRunwayM: longest,
            runways: runways,
            runwaySegments: runwaySegments,
            frequencies: frequencies
        )
    }

    /// Cycle validity of the offline FAA NASR navigation database (`nasr_waypoints.bin`).
    public var earthNavdataValidity: AeroPackValidity {
        dataPackStore.validity(for: .faaNasrWaypoints)
    }

    /// Whether Earth NASR airport/navaid/fix lookups are permitted (`false` when expired or offloaded).
    public var isEarthNavdataUsable: Bool {
        let hasInstalledSeedOrPack = dataPackStore.installedPacks.contains { $0.authority == .faaNasrWaypoints }
        if hasInstalledSeedOrPack || dataPackStore.disabledSeedAuthorities.contains(.faaNasrWaypoints) {
            return earthNavdataValidity.isValidForUse
        }
        return true
    }

    /// Cycle validity of the offline FAA 28-day CIFP database (`cifp_procedures.bin`).
    public var cifpValidity: AeroPackValidity {
        dataPackStore.validity(for: .faaCifp)
    }

    /// Whether FAA CIFP airways, SIDs, STARs, and approaches are permitted (`false` when expired or offloaded).
    public var isCifpUsable: Bool {
        guard primaryBody == .earth else { return false }
        let hasInstalledSeedOrPack = dataPackStore.installedPacks.contains { $0.authority == .faaCifp }
        if hasInstalledSeedOrPack || dataPackStore.disabledSeedAuthorities.contains(.faaCifp) {
            return cifpValidity.isValidForUse
        }
        return CifpProcedureDatabase.shared.isLoaded
    }

    /// Active memory-mapped `CifpProcedureDatabase` when `isCifpUsable` holds (`nil` when expired, offloaded, or off-world).
    public var activeCifpDatabase: CifpProcedureDatabase? {
        guard isCifpUsable else { return nil }
        let db = CifpProcedureDatabase.reader(forPackPath: cifpValidity.activePack?.filePath)
        return db.isLoaded ? db : nil
    }

    /// Searches airports, VOR/VORTAC/NDB navaids, RNAV/VFR fixes, multi-format `LAT/LON`, PBD, or planetary sites.
    public func searchNavigationPoints(
        _ query: String,
        near reference: FlightPlanWaypoint? = nil,
        viewportBbox: (minLat: Double, minLon: Double, maxLat: Double, maxLon: Double)? = nil,
        limit: Int = 24
    ) -> [NavigationPoint] {
        let refLat = reference?.latitudeDeg ?? flightPlanWaypoints.last?.latitudeDeg ?? latestFrame?.ownship.latitudeDeg
        let refLon = reference?.longitudeDeg ?? flightPlanWaypoints.last?.longitudeDeg ?? latestFrame?.ownship.longitudeDeg
        let allowEarthDb = isEarthNavdataUsable

        if primaryBody == .earth,
           allowEarthDb,
           let normalized = RouteAsciiInput.normalized(query)?.trimmingCharacters(in: .whitespaces),
           !normalized.isEmpty,
           let rustResults = rustSearchNavigationPoints(
               query: normalized,
               nearLatDeg: refLat,
               nearLonDeg: refLon,
               viewportBbox: viewportBbox,
               limit: max(limit, 24)
           ) {
            var merged: [NavigationPoint] = []
            var seenKeys = Set<String>()
            var seenIdentKind = Set<String>()
            let appendUnique = { (pt: NavigationPoint) in
                let identKindKey = "\(pt.identifier)|\(pt.kind.rawValue)"
                if seenKeys.insert(pt.key).inserted && seenIdentKind.insert(identKindKey).inserted {
                    merged.append(pt)
                }
            }
            if let coordPt = RouteAsciiInput.parseCoordinate(normalized) {
                appendUnique(coordPt)
            }
            for usr in UserWaypointStore.shared.waypoints(for: primaryBody)
                where usr.identifier.hasPrefix(normalized) || usr.name.uppercased().contains(normalized) {
                appendUnique(usr.asNavigationPoint)
            }
            for pt in rustResults {
                appendUnique(pt)
            }
            if let apt = lookupAirport(normalized) {
                appendUnique(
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
            let ranked = NavigationDatabaseIndex.sortSearchCandidates(
                merged,
                query: normalized,
                nearLatDeg: refLat,
                nearLonDeg: refLon,
                radiusMeters: bodyParameters.renderRadiusMeters,
                viewportBbox: viewportBbox
            )
            return Array(ranked.prefix(max(limit, 1)))
        }

        return NavigationDatabaseIndex.shared.search(
            query: query,
            primaryBody: primaryBody,
            allowEarthDatabase: allowEarthDb,
            nearLatDeg: refLat,
            nearLonDeg: refLon,
            radiusMeters: bodyParameters.renderRadiusMeters,
            airportLookup: { [weak self] code in
                guard allowEarthDb else { return nil }
                return self?.lookupAirport(code)
            },
            limit: limit
        )
    }

    /// Resolves a single route token (`"KEWR"`, `"SBJ"`, `"CUTOP"`, `"38.85N/77.04W"`, etc.) to its best match.
    public func resolveNavigationIdentifier(
        _ rawToken: String,
        near reference: FlightPlanWaypoint? = nil
    ) -> NavigationPoint? {
        let matches = searchNavigationPoints(rawToken, near: reference, limit: 8)
        guard let normalized = RouteAsciiInput.normalized(rawToken)?
            .trimmingCharacters(in: .whitespaces),
              !normalized.isEmpty else {
            return nil
        }
        if let coord = RouteAsciiInput.parseCoordinate(normalized) {
            return coord
        }
        if let exact = matches.first(where: { $0.identifier == normalized }) {
            return exact
        }
        if normalized.count == 3,
           let kExact = matches.first(where: { $0.identifier == "K" + normalized && $0.kind == .airport }) {
            return kExact
        }
        return nil
    }

    /// Replaces the entire ordered waypoint array (used by drag-reorder, backspace-delete, and inline insert/edit).
    /// Captures the current flight-plan state onto the undo stack before a user mutation.
    internal func captureFlightPlanUndoSnapshot() {
        guard !isApplyingFlightPlanUndoRedo else { return }
        let snap = flightPlanState.undoSnapshot()
        if flightPlanUndoStack.last != snap {
            flightPlanUndoStack.append(snap)
            if flightPlanUndoStack.count > 50 {
                flightPlanUndoStack.removeFirst(flightPlanUndoStack.count - 50)
            }
            flightPlanRedoStack.removeAll()
        }
    }

    /// Applies an atomic [`FlightPlanAction`] through [`FlightPlanReducer`], synchronizing all published
    /// controller state, optional undo history, and FFI/overlay revisions in one transaction.
    @discardableResult
    public func applyFlightPlanAction(_ action: FlightPlanAction, recordUndo: Bool = true) -> Bool {
        if flightPlanState.bodyRadiusMeters != bodyParameters.renderRadiusMeters {
            flightPlanState.bodyRadiusMeters = max(bodyParameters.renderRadiusMeters, 1_000.0)
        }
        let result = FlightPlanReducer.reduce(flightPlanState, action: action)
        guard result.mutated else { return false }
        if recordUndo {
            captureFlightPlanUndoSnapshot()
        }
        flightPlanState = result.state
        flightPlanWaypoints = result.state.waypoints
        activeWaypointIndex = result.state.activeWaypointIndex
        destinationRunway = result.state.destinationRunway
        activeDepartureProcedure = result.state.activeDepartureProcedure
        activeArrivalProcedure = result.state.activeArrivalProcedure
        activeApproachProcedure = result.state.activeApproachProcedure
        syncFlightPlanToSession()
        return true
    }

    /// Reverts the most recent flight-plan edit (`Ctrl-Z` / `Cmd-Z`).
    @discardableResult
    public func undoFlightPlanEdit() -> Bool {
        guard let previous = flightPlanUndoStack.popLast() else { return false }
        flightPlanRedoStack.append(flightPlanState.undoSnapshot())
        isApplyingFlightPlanUndoRedo = true
        defer { isApplyingFlightPlanUndoRedo = false }
        return applyFlightPlanAction(.restoreSnapshot(previous), recordUndo: false)
    }

    /// Re-applies the most recently undone flight-plan edit (`Ctrl-Shift-Z` / `Cmd-Shift-Z` / `Ctrl-Y`).
    @discardableResult
    public func redoFlightPlanEdit() -> Bool {
        guard let next = flightPlanRedoStack.popLast() else { return false }
        flightPlanUndoStack.append(flightPlanState.undoSnapshot())
        isApplyingFlightPlanUndoRedo = true
        defer { isApplyingFlightPlanUndoRedo = false }
        return applyFlightPlanAction(.restoreSnapshot(next), recordUndo: false)
    }

    public func replaceFlightPlanWaypoints(
        _ updated: [FlightPlanWaypoint],
        destinationRunway: String? = nil
    ) {
        let previousActiveId: UUID? = (activeWaypointIndex >= 0 && activeWaypointIndex < flightPlanWaypoints.count)
            ? flightPlanWaypoints[activeWaypointIndex].id
            : nil
        _ = applyFlightPlanAction(
            .setWaypoints(
                updated,
                destinationRunway: destinationRunway,
                preferredActiveId: previousActiveId,
                preferredActiveIndex: nil,
                resetProcedures: false
            )
        )
    }

    /// Replaces the active flight plan with an ordered sequence of identifiers or airway tokens
    /// (`"KEWR"`, `"SBJ"`, `"V3"`, `"MXE"`, `"SBJ.V3.MXE"`, `"38.85N/77.04W"`, etc.).
    public func setFlightPlanCodes(_ codes: [String], destinationRunway: String? = nil) {
        let result = appendRouteTokensWithCifp(codes, onto: [])
        _ = applyFlightPlanAction(
            .setWaypoints(
                result.updated,
                destinationRunway: destinationRunway,
                preferredActiveId: nil,
                preferredActiveIndex: result.updated.count >= 2 ? 1 : 0,
                resetProcedures: true
            )
        )
    }

    /// Resolves and appends an ordered token stream onto `existing`, expanding CIFP airways in both
    /// space-separated (`SBJ V3 MXE`) and dot-separated (`SBJ.V3.MXE`) ICAO/ForeFlight syntax.
    public func appendRouteTokensWithCifp(
        _ rawTokens: [String],
        onto existing: [FlightPlanWaypoint]
    ) -> (updated: [FlightPlanWaypoint], unresolved: [String], expandedNote: String?) {
        // Normalize and split dot-chained airway expressions (`SBJ.V3.MXE` -> `["SBJ", "V3", "MXE"]`) while
        // keeping decimal coordinates (`40.58/-74.70` or `38.85N/77.04W`) intact.
        var flatTokens: [String] = []
        for raw in rawTokens {
            guard let norm = RouteAsciiInput.normalized(raw)?.trimmingCharacters(in: .whitespaces),
                  !norm.isEmpty else {
                continue
            }
            for word in RouteAsciiInput.words(from: norm) {
                if !word.contains("/"),
                   word.contains("."),
                   RouteAsciiInput.parseCoordinate(word) == nil {
                    let dotParts = word.split(separator: ".").map(String.init).filter { !$0.isEmpty && $0 != "DCT" }
                    if dotParts.count >= 3 {
                        flatTokens.append(contentsOf: dotParts)
                        continue
                    }
                }
                flatTokens.append(word)
            }
        }

        var updated = existing
        var unresolved: [String] = []
        var expandedSummaries: [String] = []
        let cifpDb = activeCifpDatabase

        var idx = 0
        while idx < flatTokens.count {
            let token = flatTokens[idx]

            // Check if `token` is a CIFP airway linking `updated.last` -> `flatTokens[idx + 1]`.
            if let db = cifpDb,
               let entryIdent = updated.last?.ident,
               idx + 1 < flatTokens.count,
               db.lookupAirway(token) != nil {
                let exitToken = flatTokens[idx + 1]
                if let expanded = db.expandAirway(routeIdent: token, from: entryIdent, to: exitToken, includeEntry: false),
                   !expanded.isEmpty {
                    let enriched = expanded.map { enrichCifpWaypoint($0) }
                    updated.append(contentsOf: enriched)
                    expandedSummaries.append("\(token) (\(enriched.count) fixes → \(exitToken))")
                    idx += 2
                    continue
                }
            }

            let ref = updated.last
            if let pt = resolveSingleWaypointToken(token, near: ref) {
                if updated.last?.ident != pt.ident {
                    updated.append(pt)
                }
            } else {
                unresolved.append(token)
            }
            idx += 1
        }

        let note = expandedSummaries.isEmpty ? nil : "Expanded " + expandedSummaries.joined(separator: ", ")
        return (updated, unresolved, note)
    }

    private func resolveSingleWaypointToken(
        _ rawToken: String,
        near reference: FlightPlanWaypoint?
    ) -> FlightPlanWaypoint? {
        let split = RouteAsciiInput.splitWaypointAndAltitude(rawToken)
        let token = split.baseIdent
        var resolvedWp: FlightPlanWaypoint?

        if let pt = resolveNavigationIdentifier(token, near: reference)
            ?? searchNavigationPoints(token, near: reference, limit: 1).first(where: { $0.identifier == token }) {
            resolvedWp = FlightPlanWaypoint(point: pt)
        } else if isEarthNavdataUsable, let apt = lookupAirport(token) {
            resolvedWp = FlightPlanWaypoint(
                pointKey: "apt:\(apt.code)",
                ident: apt.code,
                kind: .airport,
                name: apt.municipality.isEmpty ? apt.name : "\(apt.name) · \(apt.municipality)",
                region: "",
                latitudeDeg: apt.latitudeDeg,
                longitudeDeg: apt.longitudeDeg,
                altitudeDatumM: apt.elevationDatumM,
                runways: apt.runways
            )
        }
        if var wp = resolvedWp, let alt = split.constraint {
            wp.altitudeConstraint = alt
            wp.altitudeConstraintTag = alt.conciseLabel
            recordPanelWaypointMetadata(wp)
            return wp
        }
        return resolvedWp
    }

    private func enrichCifpWaypoint(_ wp: FlightPlanWaypoint) -> FlightPlanWaypoint {
        guard isEarthNavdataUsable,
              let resolved = resolveNavigationIdentifier(wp.ident, near: wp) else {
            return wp
        }
        let distM = RouteLegMetrics.between(
            lat1Deg: wp.latitudeDeg,
            lon1Deg: wp.longitudeDeg,
            lat2Deg: resolved.latitudeDeg,
            lon2Deg: resolved.longitudeDeg,
            radiusMeters: bodyParameters.renderRadiusMeters
        ).distanceMeters
        guard distM <= 5_000.0 else { return wp }
        var enriched = wp
        enriched.kind = resolved.kind
        if wp.airwayOrProcedureTag.isEmpty || wp.name.hasPrefix("Airway ") {
            enriched.name = resolved.name
        }
        if enriched.region.isEmpty {
            enriched.region = resolved.region
        }
        return enriched
    }

    // MARK: - CIFP Terminal Procedures (`SID` / `STAR` / `Approach`)

    /// First airport waypoint in the active flight plan (`nil` when route has no origin airport).
    public var departureAirportWaypoint: FlightPlanWaypoint? {
        flightPlanWaypoints.first(where: { $0.kind == .airport })
    }

    /// Queries CIFP procedures (`SID`, `STAR`, or `Approach`) at `airportCode` when `isCifpUsable` holds.
    public func availableCifpProcedures(
        forAirport airportCode: String,
        kind: CifpProcedureKind? = nil
    ) -> [CifpProcedureSummary] {
        guard let db = activeCifpDatabase else { return [] }
        return db.procedures(forAirport: airportCode, kind: kind)
    }

    /// Inserts assembled CIFP `SID`, `STAR`, or `Approach` legs into the active flight plan (including
    /// `Vectors-to-Final` trimming and partial-departure slices) and aligns the destination 3D runway.
    @discardableResult
    public func applyCifpProcedure(
        _ procedure: CifpProcedureSummary,
        runwayTransitionIdent: String? = nil,
        enrouteOrFeederTransitionIdent: String? = nil,
        isVectorsToFinal: Bool = false,
        partialStartFixIdent: String? = nil,
        partialExitFixIdent: String? = nil,
        includeMissedApproach: Bool = false
    ) -> Int {
        guard let db = activeCifpDatabase else { return 0 }
        let assembled = db.assembleProcedure(
            for: procedure,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: enrouteOrFeederTransitionIdent,
            isVectorsToFinal: isVectorsToFinal,
            partialStartFixIdent: partialStartFixIdent,
            partialExitFixIdent: partialExitFixIdent,
            includeMissedApproach: includeMissedApproach
        )
        let rawLegs = assembled.waypoints
        guard !rawLegs.isEmpty else { return 0 }

        var current = flightPlanWaypoints
        var explicitRwy: String?

        switch procedure.kind {
        case .sid:
            current.removeAll { $0.airwayOrProcedureTag.hasPrefix("SID ") }
            let insertAt: Int
            if let depIdx = current.firstIndex(where: { $0.kind == .airport }) {
                insertAt = depIdx + 1
            } else {
                if let aptPt = resolveSingleWaypointToken(procedure.airportIdent, near: nil) {
                    current.insert(aptPt, at: 0)
                    insertAt = 1
                } else {
                    insertAt = 0
                }
            }
            var toInsert = rawLegs
            if insertAt > 0, current[insertAt - 1].ident == toInsert.first?.ident {
                toInsert.removeFirst()
            }
            if insertAt < current.count, current[insertAt].ident == toInsert.last?.ident {
                current[insertAt].airwayOrProcedureTag = procedure.shortBadge
                if current[insertAt].altitudeConstraintTag.isEmpty, let lastTag = toInsert.last?.altitudeConstraintTag {
                    current[insertAt].altitudeConstraintTag = lastTag
                }
                if current[insertAt].altitudeConstraint == .none, let lastAlt = toInsert.last?.altitudeConstraint {
                    current[insertAt].altitudeConstraint = lastAlt
                }
                toInsert.removeLast()
            }
            current.insert(contentsOf: toInsert, at: insertAt)

        case .star:
            current.removeAll { $0.airwayOrProcedureTag.hasPrefix("STAR ") }
            let insertAt: Int
            if let firstIap = current.firstIndex(where: {
                !$0.airwayOrProcedureTag.isEmpty
                    && !$0.airwayOrProcedureTag.hasPrefix("SID ")
                    && !$0.airwayOrProcedureTag.hasPrefix("STAR ")
                    && $0.pointKey.hasPrefix("cifp:")
            }) {
                insertAt = firstIap
            } else if let destIdx = current.lastIndex(where: { $0.kind == .airport }), destIdx > 0 {
                insertAt = destIdx
            } else {
                insertAt = current.count
            }
            var toInsert = rawLegs
            if insertAt > 0, current[insertAt - 1].ident == toInsert.first?.ident {
                current[insertAt - 1].airwayOrProcedureTag = procedure.shortBadge
                toInsert.removeFirst()
            }
            if insertAt < current.count, current[insertAt].ident == toInsert.last?.ident {
                toInsert.removeLast()
            }
            current.insert(contentsOf: toInsert, at: insertAt)

        case .approach:
            current.removeAll {
                $0.isMissedApproach || (
                    $0.pointKey.hasPrefix("cifp:")
                        && !$0.airwayOrProcedureTag.hasPrefix("SID ")
                        && !$0.airwayOrProcedureTag.hasPrefix("STAR ")
                )
            }
            let destIdx: Int
            if let existingDest = current.lastIndex(where: {
                $0.kind == .airport && ($0.ident == procedure.airportIdent || "K" + $0.ident == procedure.airportIdent)
            }) {
                destIdx = existingDest
            } else if let aptPt = resolveSingleWaypointToken(procedure.airportIdent, near: current.last) {
                current.append(aptPt)
                destIdx = current.count - 1
            } else {
                destIdx = current.count
            }

            let primaryLegs = rawLegs.filter { !$0.isMissedApproach }
            let missedLegs = rawLegs.filter { $0.isMissedApproach }

            // Longest common suffix deduplication (up to 4 fixes) so enroute fixes matching feeder/IAF legs merge cleanly.
            let maxOverlap = min(4, min(destIdx, primaryLegs.count))
            var overlapCount = 0
            if maxOverlap > 0 {
                for k in stride(from: maxOverlap, through: 1, by: -1) {
                    let tailIdents = current[(destIdx - k)..<destIdx].map(\.ident)
                    let headIdents = primaryLegs[0..<k].map(\.ident)
                    if tailIdents == headIdents {
                        overlapCount = k
                        break
                    }
                }
            }
            for i in 0..<overlapCount {
                let targetIdx = destIdx - overlapCount + i
                let src = primaryLegs[i]
                if !src.altitudeConstraintTag.isEmpty {
                    if current[targetIdx].altitudeConstraintTag.isEmpty {
                        current[targetIdx].altitudeConstraintTag = src.altitudeConstraintTag
                    } else if !current[targetIdx].altitudeConstraintTag.contains(src.altitudeConstraintTag) {
                        current[targetIdx].altitudeConstraintTag += " · \(src.altitudeConstraintTag)"
                    }
                }
                if current[targetIdx].altitudeConstraint == .none {
                    current[targetIdx].altitudeConstraint = src.altitudeConstraint
                }
                if !src.procedureRoleTag.isEmpty {
                    current[targetIdx].procedureRoleTag = src.procedureRoleTag
                }
                current[targetIdx].airwayOrProcedureTag = procedure.shortBadge
            }

            let toInsert = Array(primaryLegs.dropFirst(overlapCount))
            current.insert(contentsOf: toInsert, at: destIdx)
            let updatedDestIdx = destIdx + toInsert.count
            if !missedLegs.isEmpty {
                let missedInsertAt = min(updatedDestIdx + 1, current.count)
                current.insert(contentsOf: missedLegs, at: missedInsertAt)
            }

            if let rwyHint = procedure.associatedRunwayDesignator,
               let destApt = current.last(where: { $0.kind == .airport && !$0.runways.isEmpty }) {
                let strippedHint = rwyHint.hasPrefix("0") ? String(rwyHint.dropFirst()) : rwyHint
                if let exact = destApt.runways.first(where: { $0 == rwyHint || $0 == strippedHint }) {
                    explicitRwy = exact
                }
            }
        }

        let selection = LoadedProcedureSelection(
            kind: procedure.kind,
            airportIdent: procedure.airportIdent,
            procedureIdent: procedure.procedureIdent,
            humanTitle: procedure.humanTitle,
            shortBadge: procedure.shortBadge,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : enrouteOrFeederTransitionIdent,
            isVectorsToFinal: assembled.isVectorsToFinal,
            partialStartFixIdent: partialStartFixIdent,
            partialExitFixIdent: partialExitFixIdent,
            includeMissedApproach: includeMissedApproach,
            isPartial: assembled.isPartial,
            hasVectorLegs: assembled.hasVectorLegs,
            vtfFafIdent: assembled.vtfFafIdent,
            vtfFafLatDeg: assembled.vtfFafLatDeg,
            vtfFafLonDeg: assembled.vtfFafLonDeg,
            vtfInboundCourseTrueDeg: assembled.vtfInboundCourseTrueDeg
        )
        procedurePreview = nil
        _ = applyFlightPlanAction(
            .applyProcedure(
                waypoints: current,
                selection: selection,
                explicitDestinationRunway: explicitRwy
            )
        )
        return rawLegs.count
    }

    /// Removes the active `SID`, `STAR`, or `Approach` legs and clears its procedure selection badge.
    public func clearLoadedProcedure(kind: CifpProcedureKind) {
        _ = applyFlightPlanAction(.clearProcedure(kind))
    }

    /// Updates or clears the pre-commit dashed map & vertical-profile preview for a candidate procedure.
    public func setProcedurePreview(
        _ procedure: CifpProcedureSummary?,
        runwayTransitionIdent: String? = nil,
        enrouteOrFeederTransitionIdent: String? = nil,
        isVectorsToFinal: Bool = false,
        partialStartFixIdent: String? = nil,
        partialExitFixIdent: String? = nil,
        includeMissedApproach: Bool = false
    ) {
        guard let procedure, let db = activeCifpDatabase else {
            procedurePreview = nil
            return
        }
        let assembled = db.assembleProcedure(
            for: procedure,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: enrouteOrFeederTransitionIdent,
            isVectorsToFinal: isVectorsToFinal,
            partialStartFixIdent: partialStartFixIdent,
            partialExitFixIdent: partialExitFixIdent,
            includeMissedApproach: includeMissedApproach
        )
        let primary = assembled.waypoints.filter { !$0.isMissedApproach }
        let missed = assembled.waypoints.filter { $0.isMissedApproach }
        guard !primary.isEmpty else {
            procedurePreview = nil
            return
        }
        procedurePreview = ProcedurePreviewState(
            procedure: procedure,
            runwayTransitionIdent: runwayTransitionIdent,
            enrouteOrFeederTransitionIdent: isVectorsToFinal ? nil : enrouteOrFeederTransitionIdent,
            includeMissedApproach: includeMissedApproach,
            primaryWaypoints: primary,
            missedWaypoints: missed
        )
    }

    /// Inserts a resolved `NavigationPoint` cleanly before `beforeWaypointId`.
    @discardableResult
    public func insertFlightPlanPoint(_ point: NavigationPoint, beforeWaypointId: UUID) -> Bool {
        applyFlightPlanAction(.insertWaypoint(FlightPlanWaypoint(point: point), beforeWaypointId: beforeWaypointId))
    }

    /// Inserts a resolved `NavigationPoint` cleanly at `index` (clamped to `0...flightPlanWaypoints.count`),
    /// supporting ForeFlight click-and-drag leg splitting.
    @discardableResult
    public func insertFlightPlanPoint(_ point: NavigationPoint, at index: Int) -> Bool {
        applyFlightPlanAction(.insertWaypointAtIndex(FlightPlanWaypoint(point: point), index: index))
    }

    /// Updates metadata of the waypoint identified by `id` (immune to concurrent route index shifts).
    public func updateFlightPlanWaypoint(
        id: UUID,
        altitudeConstraint: WaypointAltitudeConstraint,
        turnType: WaypointTurnType,
        turnDirection: WaypointTurnDirection,
        customIdent: String? = nil,
        customKind: WaypointKind? = nil
    ) {
        _ = applyFlightPlanAction(
            .updateWaypointMetadata(
                id: id,
                altitudeConstraint: altitudeConstraint,
                turnType: turnType,
                turnDirection: turnDirection,
                customIdent: customIdent,
                customKind: customKind
            )
        )
        if let updated = flightPlanState.waypoints.first(where: { $0.id == id }) {
            recordPanelWaypointMetadata(updated)
        }
    }

    /// Updates pilot-editable altitude constraint, `Fly-By` / `Fly-Over` turn geometry, forced turn direction,
    /// and optional custom identifier / waypoint category on waypoint `index`.
    public func updateFlightPlanWaypoint(
        at index: Int,
        altitudeConstraint: WaypointAltitudeConstraint,
        turnType: WaypointTurnType,
        turnDirection: WaypointTurnDirection,
        customIdent: String? = nil,
        customKind: WaypointKind? = nil
    ) {
        guard index >= 0, index < flightPlanWaypoints.count else { return }
        updateFlightPlanWaypoint(
            id: flightPlanWaypoints[index].id,
            altitudeConstraint: altitudeConstraint,
            turnType: turnType,
            turnDirection: turnDirection,
            customIdent: customIdent,
            customKind: customKind
        )
    }

    /// Appends any resolved navigation point (airport, VOR, NDB, fix, or coordinate) to the active flight plan.
    @discardableResult
    public func appendFlightPlanPoint(_ point: NavigationPoint) -> Bool {
        applyFlightPlanAction(.appendWaypoint(FlightPlanWaypoint(point: point)))
    }

    /// Appends an identifier resolved against the active navigation database.
    @discardableResult
    public func appendFlightPlanAirport(_ code: String) -> Bool {
        guard let pt = resolveNavigationIdentifier(code, near: flightPlanWaypoints.last) else {
            return false
        }
        return appendFlightPlanPoint(pt)
    }

    /// Removes the waypoint identified by `id` while keeping `activeWaypointIndex` and procedures valid.
    public func removeFlightPlanWaypoint(id: UUID) {
        _ = applyFlightPlanAction(.removeWaypoint(id: id))
    }

    /// Removes the waypoint at `index` and keeps `activeWaypointIndex` valid.
    public func removeFlightPlanWaypoint(at index: Int) {
        _ = applyFlightPlanAction(.removeWaypointAtIndex(index))
    }

    /// Replaces the waypoint identified by `id` while cleaning up any orphaned departure/arrival/approach procedures.
    @discardableResult
    public func replaceFlightPlanWaypoint(id: UUID, with point: NavigationPoint) -> Bool {
        applyFlightPlanAction(.replaceWaypoint(id: id, with: FlightPlanWaypoint(point: point)))
    }

    /// Reverses waypoint order atomically, clearing directional SID/STAR/Approach procedures and resetting active leg.
    @discardableResult
    public func reverseFlightPlanRoute() -> Bool {
        applyFlightPlanAction(.reverseRoute)
    }

    /// Activates Direct-To guidance to the waypoint identified by `waypointId`.
    public func activateDirectTo(waypointId: UUID) {
        if applyFlightPlanAction(.activateLeg(toWaypointId: waypointId)) {
            if let wp = flightPlanState.activeWaypoint {
                gcsState.activeGuidanceMode = "DTO \(wp.ident)"
            }
        }
    }

    /// Activates Direct-To guidance to `flightPlanWaypoints[index]`.
    public func activateDirectTo(index: Int) {
        guard index >= 0, index < flightPlanWaypoints.count else { return }
        if applyFlightPlanAction(.activateLegAtIndex(index)) {
            if let wp = flightPlanState.activeWaypoint {
                gcsState.activeGuidanceMode = "DTO \(wp.ident)"
            }
        }
    }

    /// Selects the arrival runway designator for the destination airport.
    public func selectDestinationRunway(_ designator: String?) {
        _ = applyFlightPlanAction(.selectDestinationRunway(designator))
    }

    /// Clears all flight plan waypoints and session route prioritization.
    public func clearFlightPlan() {
        procedurePreview = nil
        verticalProfileTerrainSamples = []
        _ = applyFlightPlanAction(.clearAll)
    }

    /// Synchronizes airport codes along the route into `FlightDeckSession` so destination 3D runways & HUD stay aligned.
    public func syncFlightPlanToSession() {
        let airportIdents = flightPlanWaypoints
            .filter { $0.kind == .airport }
            .map(\.ident)
        let label = airportIdents.joined(separator: " ")
        let rwySignature = "\(label)|\(destinationRunway ?? "")"
        let utf8 = Array(label.utf8)
        _ = sessionHandle.withSession { session in
            utf8.withUnsafeBufferPointer { ptr in
                flightdeck_session_set_flight_plan_route(session, ptr.baseAddress, ptr.count)
            }
        }
        bumpRouteOverlayRevision()
        if rwySignature != lastAirportRouteSignature {
            lastAirportRouteSignature = rwySignature
            bumpRunwayOverlayRevision()
        }
        persistActiveRouteSnapshot()
    }

    /// Last airport waypoint in the route that carries runway geometry (`nil` if route has no airports).
    public var destinationAirportWaypoint: FlightPlanWaypoint? {
        flightPlanWaypoints.last(where: { $0.kind == .airport && !$0.runways.isEmpty })
    }

    /// Concise route string (`"KEWR → SBJ → N51"` or `"No Route"`).
    public var flightPlanRouteSummary: String {
        if isPreviewingTrack, !kmlPlayback.route.isEmpty {
            return kmlPlayback.route
        }
        guard !flightPlanWaypoints.isEmpty else { return "No Route" }
        if flightPlanWaypoints.count <= 4 {
            return flightPlanWaypoints.map(\.ident).joined(separator: " → ")
        }
        let first = flightPlanWaypoints.first?.ident ?? ""
        let last = flightPlanWaypoints.last?.ident ?? ""
        return "\(first) → ··· (\(flightPlanWaypoints.count)) → \(last)"
    }

    /// Sum of great-circle leg distances across active primary (non-missed-approach) `flightPlanWaypoints` in nautical miles.
    public var totalFlightPlanDistanceNm: Double {
        let activeWps = flightPlanWaypoints.prefix(while: { !$0.isMissedApproach })
        let wps = activeWps.count >= 2 ? Array(activeWps) : flightPlanWaypoints
        guard wps.count >= 2 else { return 0.0 }
        let r = bodyParameters.renderRadiusMeters
        var sumM = 0.0
        for idx in 1..<wps.count {
            let a = wps[idx - 1]
            let b = wps[idx]
            sumM += RouteLegMetrics.between(
                lat1Deg: a.latitudeDeg,
                lon1Deg: a.longitudeDeg,
                lat2Deg: b.latitudeDeg,
                lon2Deg: b.longitudeDeg,
                radiusMeters: r
            ).distanceMeters
        }
        return sumM / 1_852.0
    }

    /// Bearing and distance from `ownship` (or prior waypoint) to the active waypoint.
    public func activeWaypointMetrics(from ownship: OwnshipSnapshot?) -> (ident: String, metrics: RouteLegMetrics)? {
        guard !flightPlanWaypoints.isEmpty else { return nil }
        let idx = min(max(activeWaypointIndex, 0), flightPlanWaypoints.count - 1)
        let target = flightPlanWaypoints[idx]
        let fromLat: Double
        let fromLon: Double
        if let lat = ownship?.latitudeDeg, let lon = ownship?.longitudeDeg {
            fromLat = lat
            fromLon = lon
        } else if idx > 0 {
            fromLat = flightPlanWaypoints[idx - 1].latitudeDeg
            fromLon = flightPlanWaypoints[idx - 1].longitudeDeg
        } else {
            return nil
        }
        let metrics = RouteLegMetrics.between(
            lat1Deg: fromLat,
            lon1Deg: fromLon,
            lat2Deg: target.latitudeDeg,
            lon2Deg: target.longitudeDeg,
            radiusMeters: bodyParameters.renderRadiusMeters
        )
        return (target.ident, metrics)
    }

    private static func stableGeoJsonFeatureId(_ key: String) -> UInt64 {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in key.utf8 {
            hash ^= UInt64(byte)
            hash = hash &* 0x0100_0000_01b3
        }
        return (hash & 0x001F_FFFF_FFFF_FFFF) | 1
    }

    /// Generates a GeoJSON `FeatureCollection` of active/planned route legs, typed waypoints, and KML preview polylines.
    public func flightPlanGeoJson() -> String {
        var features: [[String: Any]] = []

        if isPreviewingTrack, kmlPlayback.coordinates.count >= 2 {
            let step = max(kmlPlayback.coordinates.count / 360, 1)
            var coords: [[Double]] = []
            var idx = 0
            while idx < kmlPlayback.coordinates.count {
                let pt = kmlPlayback.coordinates[idx]
                coords.append([pt.x, pt.y])
                idx += step
            }
            if let last = kmlPlayback.coordinates.last,
               coords.last != [last.x, last.y] {
                coords.append([last.x, last.y])
            }
            features.append([
                "type": "Feature",
                "id": Self.stableGeoJsonFeatureId("kml_track"),
                "properties": ["kind": "kml_track"],
                "geometry": ["type": "LineString", "coordinates": coords],
            ])
        }

        let primaryCount = flightPlanWaypoints.prefix(while: { !$0.isMissedApproach }).count
        if flightPlanWaypoints.count >= 2 {
            let activeIdx = primaryCount >= 2
                ? min(max(activeWaypointIndex, 1), primaryCount - 1)
                : min(max(activeWaypointIndex, 1), flightPlanWaypoints.count - 1)
            let radiusM = bodyParameters.renderRadiusMeters
            for idx in 1..<flightPlanWaypoints.count {
                let a = flightPlanWaypoints[idx - 1]
                let b = flightPlanWaypoints[idx]
                let kind: String
                if b.isMissedApproach || a.isMissedApproach {
                    kind = "missed_leg"
                } else if idx < activeIdx {
                    kind = "past_leg"
                } else if idx == activeIdx {
                    kind = "active_leg"
                } else {
                    kind = "planned_leg"
                }
                let coords = RouteLegMetrics.greatCircleSamples(
                    fromLatDeg: a.latitudeDeg,
                    fromLonDeg: a.longitudeDeg,
                    toLatDeg: b.latitudeDeg,
                    toLonDeg: b.longitudeDeg,
                    radiusMeters: radiusM
                ).map { [$0.lonDeg, $0.latDeg] }
                features.append([
                    "type": "Feature",
                    "id": Self.stableGeoJsonFeatureId("leg:\(idx):\(a.ident):\(b.ident)"),
                    "properties": ["kind": kind],
                    "geometry": [
                        "type": "LineString",
                        "coordinates": coords,
                    ],
                ])
            }
        }

        let clampedActiveIdx = primaryCount >= 2
            ? min(max(activeWaypointIndex, 1), primaryCount - 1)
            : max(activeWaypointIndex, 0)
        for (idx, wp) in flightPlanWaypoints.enumerated() {
            let isActive = (idx == activeWaypointIndex)
            let seqState: String = if wp.isMissedApproach {
                "missed"
            } else if isActive {
                "active"
            } else if primaryCount >= 2 && idx + 1 < clampedActiveIdx {
                "past"
            } else {
                "upcoming"
            }
            let latE6 = Int((wp.latitudeDeg * 1_000_000.0).rounded())
            let lonE6 = Int((wp.longitudeDeg * 1_000_000.0).rounded())
            features.append([
                "type": "Feature",
                "id": Self.stableGeoJsonFeatureId("wp:\(idx):\(wp.ident):\(latE6):\(lonE6)"),
                "properties": [
                    "kind": isActive ? "active_waypoint" : "waypoint",
                    "seq_state": seqState,
                    "wp_kind": wp.kind.rawValue,
                    "is_fly_over": wp.turnType == .flyOver,
                    "badge": wp.kind.badge,
                    "ident": wp.ident,
                    "label": wp.ident,
                ],
                "geometry": [
                    "type": "Point",
                    "coordinates": [wp.longitudeDeg, wp.latitudeDeg],
                ],
            ])
        }

        if let preview = procedurePreview, !preview.primaryWaypoints.isEmpty {
            var previewPrimary = preview.primaryWaypoints
            if let apt = lookupAirport(preview.procedure.airportIdent),
               previewPrimary.last?.kind != .airport {
                previewPrimary.append(
                    FlightPlanWaypoint(
                        pointKey: "apt:\(apt.code)",
                        ident: apt.code,
                        kind: .airport,
                        name: apt.name,
                        latitudeDeg: apt.latitudeDeg,
                        longitudeDeg: apt.longitudeDeg,
                        altitudeDatumM: apt.elevationDatumM,
                        runways: apt.runways
                    )
                )
            }
            if previewPrimary.count >= 2 {
                for idx in 1..<previewPrimary.count {
                    let a = previewPrimary[idx - 1]
                    let b = previewPrimary[idx]
                    features.append([
                        "type": "Feature",
                        "id": Self.stableGeoJsonFeatureId("preview_leg:\(idx):\(a.ident):\(b.ident)"),
                        "properties": ["kind": "preview_leg"],
                        "geometry": [
                            "type": "LineString",
                            "coordinates": [
                                [a.longitudeDeg, a.latitudeDeg],
                                [b.longitudeDeg, b.latitudeDeg],
                            ],
                        ],
                    ])
                }
            }
            if !preview.missedWaypoints.isEmpty {
                let missedChain = ([previewPrimary.last].compactMap { $0 }) + preview.missedWaypoints
                if missedChain.count >= 2 {
                    for idx in 1..<missedChain.count {
                        let a = missedChain[idx - 1]
                        let b = missedChain[idx]
                        features.append([
                            "type": "Feature",
                            "id": Self.stableGeoJsonFeatureId("preview_missed:\(idx):\(a.ident):\(b.ident)"),
                            "properties": ["kind": "preview_missed_leg"],
                            "geometry": [
                                "type": "LineString",
                                "coordinates": [
                                    [a.longitudeDeg, a.latitudeDeg],
                                    [b.longitudeDeg, b.latitudeDeg],
                                ],
                            ],
                        ])
                    }
                }
            }
            for (idx, wp) in (preview.primaryWaypoints + preview.missedWaypoints).enumerated() {
                features.append([
                    "type": "Feature",
                    "id": Self.stableGeoJsonFeatureId("preview_wp:\(idx):\(wp.ident)"),
                    "properties": [
                        "kind": "preview_waypoint",
                        "ident": wp.ident,
                        "label": wp.ident,
                        "is_missed": wp.isMissedApproach,
                    ],
                    "geometry": [
                        "type": "Point",
                        "coordinates": [wp.longitudeDeg, wp.latitudeDeg],
                    ],
                ])
            }
        }

        if primaryBody == .earth, show3dApproachCorridor {
            features.append(contentsOf: buildApproachCorridorFeatures())
        }

        let root: [String: Any] = [
            "type": "FeatureCollection",
            "features": features,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: root, options: [.sortedKeys]),
              let str = String(data: data, encoding: .utf8) else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}"
        }
        return str
    }

    // MARK: - 3D Elevated Approach Corridor & Along-Track Vertical Profile

    private struct ResolvedCorridorFix {
        let waypoint: FlightPlanWaypoint
        let distanceNm: Double
        let minFt: Double?
        let maxFt: Double?
        let glidepathFt: Double
        let stepdownFt: Double
        let isIaf: Bool
        let isFaf: Bool
        let isMapt: Bool
    }

    private func resolveCorridorWaypoints() -> (title: String, airportElevFt: Double, waypoints: [FlightPlanWaypoint], isPreview: Bool)? {
        if let preview = procedurePreview, preview.procedure.kind == .approach, !preview.primaryWaypoints.isEmpty {
            var wps = preview.primaryWaypoints
            var elevFt = 0.0
            if let apt = lookupAirport(preview.procedure.airportIdent) {
                elevFt = apt.elevationDatumM * 3.28084
                if wps.last?.kind != .airport {
                    wps.append(
                        FlightPlanWaypoint(
                            pointKey: "apt:\(apt.code)",
                            ident: apt.code,
                            kind: .airport,
                            name: apt.name,
                            latitudeDeg: apt.latitudeDeg,
                            longitudeDeg: apt.longitudeDeg,
                            altitudeDatumM: apt.elevationDatumM,
                            runways: apt.runways
                        )
                    )
                }
            } else if let dest = flightPlanWaypoints.last(where: { $0.kind == .airport }) {
                elevFt = dest.altitudeDatumM * 3.28084
            }
            return ("\(preview.procedure.airportIdent) \(preview.procedure.humanTitle)", elevFt, wps, true)
        }

        let primary = flightPlanWaypoints.filter { !$0.isMissedApproach }
        guard primary.count >= 2 else { return nil }

        let destApt = primary.last(where: { $0.kind == .airport })
        let airportElevFt = (destApt?.altitudeDatumM ?? 0.0) * 3.28084
        let startIdx = primary.firstIndex(where: {
            $0.pointKey.hasPrefix("cifp:")
                && !$0.airwayOrProcedureTag.hasPrefix("SID ")
                && !$0.airwayOrProcedureTag.hasPrefix("STAR ")
        }) ?? primary.firstIndex(where: { !$0.altitudeConstraintTag.isEmpty || $0.altitudeConstraint.isAssigned }) ?? 0

        let slice = Array(primary[startIdx...])
        guard slice.count >= 2 else { return nil }
        let title = activeApproachProcedure?.summaryLabel ?? flightPlanRouteSummary
        return (title, airportElevFt, slice, false)
    }

    private func resolveCorridorProfileFixes(
        waypoints: [FlightPlanWaypoint],
        airportElevFt: Double
    ) -> [ResolvedCorridorFix] {
        guard !waypoints.isEmpty else { return [] }
        let bodyR = bodyParameters.renderRadiusMeters
        var cumNm: [Double] = [0.0]
        for idx in 1..<waypoints.count {
            let a = waypoints[idx - 1]
            let b = waypoints[idx]
            let legNm = RouteLegMetrics.between(
                lat1Deg: a.latitudeDeg,
                lon1Deg: a.longitudeDeg,
                lat2Deg: b.latitudeDeg,
                lon2Deg: b.longitudeDeg,
                radiusMeters: bodyR
            ).distanceNauticalMiles
            cumNm.append((cumNm.last ?? 0.0) + legNm)
        }

        let totalNm = cumNm.last ?? 0.0
        let parsed: [(minFt: Double?, maxFt: Double?, isIaf: Bool, isFaf: Bool, isMapt: Bool)] = waypoints.enumerated().map { idx, wp in
            let parsedFromTag = CifpProcedureDatabase.parseAltitudeConstraintFeet(from: wp.altitudeConstraintTag)
            let lo: Double?
            let hi: Double?
            switch wp.altitudeConstraint {
            case .at(let ft):
                lo = Double(ft)
                hi = Double(ft)
            case .atOrAbove(let ft):
                lo = Double(ft)
                hi = parsedFromTag.maxFt
            case .atOrBelow(let ft):
                lo = parsedFromTag.minFt
                hi = Double(ft)
            case .between(let l, let u):
                lo = Double(l)
                hi = Double(u)
            case .none:
                lo = parsedFromTag.minFt
                hi = parsedFromTag.maxFt
            }
            let combinedRole = "\(wp.procedureRoleTag) \(wp.altitudeConstraintTag)"
            let isIaf = combinedRole.contains("IAF")
            let isFaf = combinedRole.contains("FAF")
            let isMapt = combinedRole.contains("MAPt") || (idx == waypoints.count - 1 && wp.kind == .airport)
            return (lo, hi, isIaf, isFaf, isMapt)
        }

        let thresholdFt = airportElevFt + 50.0
        var baseAlts: [Double?] = parsed.enumerated().map { idx, item in
            if idx == waypoints.count - 1, waypoints[idx].kind == .airport {
                return thresholdFt
            }
            return item.minFt ?? item.maxFt
        }

        if waypoints.count >= 2,
           waypoints[waypoints.count - 1].kind == .airport,
           waypoints[waypoints.count - 2].ident.hasPrefix("RW"),
           baseAlts[waypoints.count - 2] == nil {
            let dToApt = max(totalNm - cumNm[waypoints.count - 2], 0.0)
            baseAlts[waypoints.count - 2] = thresholdFt + dToApt * 318.4
        }

        var glideAlts = [Double](repeating: max(thresholdFt, 1_500.0), count: waypoints.count)
        let knownIndices = baseAlts.indices.filter { baseAlts[$0] != nil }
        if !knownIndices.isEmpty {
            let firstKnown = knownIndices[0]
            for i in 0..<firstKnown {
                glideAlts[i] = baseAlts[firstKnown] ?? thresholdFt
            }
            for k in 0..<(knownIndices.count - 1) {
                let i0 = knownIndices[k]
                let i1 = knownIndices[k + 1]
                let a0 = baseAlts[i0] ?? thresholdFt
                let a1 = baseAlts[i1] ?? thresholdFt
                glideAlts[i0] = a0
                let spanNm = max(cumNm[i1] - cumNm[i0], 1e-4)
                for i in (i0 + 1)..<i1 {
                    let t = (cumNm[i] - cumNm[i0]) / spanNm
                    glideAlts[i] = a0 + (a1 - a0) * t
                }
                glideAlts[i1] = a1
            }
            let lastKnown = knownIndices[knownIndices.count - 1]
            for i in lastKnown..<waypoints.count {
                glideAlts[i] = baseAlts[lastKnown] ?? thresholdFt
            }
        }

        var stepAlts = glideAlts
        let mdaFloorFt = airportElevFt + 270.0
        let fafIdx = parsed.firstIndex(where: { $0.isFaf })
        for i in 0..<waypoints.count {
            if let fafIdx, i > fafIdx, i < waypoints.count - 1 {
                if let explicit = baseAlts[i] {
                    stepAlts[i] = max(explicit, mdaFloorFt)
                } else {
                    stepAlts[i] = mdaFloorFt
                }
            } else if i == waypoints.count - 1 {
                stepAlts[i] = waypoints[i].kind == .airport ? mdaFloorFt : max(glideAlts[i], mdaFloorFt)
            }
        }

        return waypoints.enumerated().map { idx, wp in
            let p = parsed[idx]
            return ResolvedCorridorFix(
                waypoint: wp,
                distanceNm: cumNm[idx],
                minFt: p.minFt,
                maxFt: p.maxFt,
                glidepathFt: glideAlts[idx],
                stepdownFt: stepAlts[idx],
                isIaf: p.isIaf,
                isFaf: p.isFaf,
                isMapt: p.isMapt
            )
        }
    }

    private func buildApproachCorridorFeatures() -> [[String: Any]] {
        guard let resolved = resolveCorridorWaypoints() else { return [] }
        let fixes = resolveCorridorProfileFixes(waypoints: resolved.waypoints, airportElevFt: resolved.airportElevFt)
        guard fixes.count >= 2 else { return [] }

        let hasAnyConstraint = fixes.contains { $0.minFt != nil || $0.maxFt != nil || $0.isFaf || $0.isIaf }
        guard hasAnyConstraint else { return [] }

        let feetToM = 0.3048
        let floorM = max(resolved.airportElevFt * feetToM - 40.0, -100.0)
        let roleTag = approachGuidanceMode == .precisionGlideslope ? "precision" : "stepdown"
        var out: [[String: Any]] = []

        for idx in 1..<fixes.count {
            let a = fixes[idx - 1]
            let b = fixes[idx]
            let legMetrics = RouteLegMetrics.between(
                lat1Deg: a.waypoint.latitudeDeg,
                lon1Deg: a.waypoint.longitudeDeg,
                lat2Deg: b.waypoint.latitudeDeg,
                lon2Deg: b.waypoint.longitudeDeg,
                radiusMeters: bodyParameters.renderRadiusMeters
            )
            guard legMetrics.distanceMeters >= 40.0 else { continue }

            let altA_m = (approachGuidanceMode == .precisionGlideslope ? a.glidepathFt : a.stepdownFt) * feetToM
            let altB_m = (approachGuidanceMode == .precisionGlideslope ? b.glidepathFt : b.stepdownFt) * feetToM

            let subSteps = min(max(Int((legMetrics.distanceNauticalMiles * 2.5).rounded()), 3), 10)
            for s in 0..<subSteps {
                let t0 = Double(s) / Double(subSteps)
                let t1 = Double(s + 1) / Double(subSteps)
                let lat0 = a.waypoint.latitudeDeg + (b.waypoint.latitudeDeg - a.waypoint.latitudeDeg) * t0
                let lon0 = a.waypoint.longitudeDeg + (b.waypoint.longitudeDeg - a.waypoint.longitudeDeg) * t0
                let lat1 = a.waypoint.latitudeDeg + (b.waypoint.latitudeDeg - a.waypoint.latitudeDeg) * t1
                let lon1 = a.waypoint.longitudeDeg + (b.waypoint.longitudeDeg - a.waypoint.longitudeDeg) * t1

                let segElevM: Double
                if approachGuidanceMode == .precisionGlideslope {
                    let tMid = 0.5 * (t0 + t1)
                    segElevM = altA_m + (altB_m - altA_m) * tMid
                } else {
                    segElevM = altA_m
                }
                let baseM = max(segElevM - 90.0, floorM)
                let heightM = max(segElevM, baseM + 20.0)

                out.append([
                    "type": "Feature",
                    "id": Self.stableGeoJsonFeatureId("corr_line:\(idx):\(s):\(roleTag)"),
                    "properties": [
                        "kind": "corridor_centerline",
                        "corridor_role": roleTag,
                        "elev_m": heightM,
                    ],
                    "geometry": [
                        "type": "LineString",
                        "coordinates": [[lon0, lat0], [lon1, lat1]],
                    ],
                ])

                if let poly = Self.ribbonPolygon(
                    lat0: lat0, lon0: lon0,
                    lat1: lat1, lon1: lon1,
                    halfWidthMeters: 165.0
                ) {
                    out.append([
                        "type": "Feature",
                        "id": Self.stableGeoJsonFeatureId("corr_wall:\(idx):\(s):\(roleTag)"),
                        "properties": [
                            "kind": "corridor_wall",
                            "corridor_role": roleTag,
                            "base_m": baseM,
                            "height_m": heightM,
                        ],
                        "geometry": [
                            "type": "Polygon",
                            "coordinates": [poly],
                        ],
                    ])
                }
            }
        }

        for (fixIdx, fix) in fixes.enumerated() where fix.minFt != nil || fix.maxFt != nil || fix.isFaf || fix.isIaf {
            let topM = max((approachGuidanceMode == .precisionGlideslope ? fix.glidepathFt : fix.stepdownFt) * feetToM, floorM + 30.0)
            let postBaseM = max(topM - 420.0, floorM)
            if let sq = Self.squarePolygon(lat: fix.waypoint.latitudeDeg, lon: fix.waypoint.longitudeDeg, halfSizeMeters: 75.0) {
                out.append([
                    "type": "Feature",
                    "id": Self.stableGeoJsonFeatureId("corr_post:\(fixIdx):\(fix.waypoint.ident):\(roleTag)"),
                    "properties": [
                        "kind": "corridor_post",
                        "corridor_role": roleTag,
                        "base_m": postBaseM,
                        "height_m": topM + 8.0,
                    ],
                    "geometry": [
                        "type": "Polygon",
                        "coordinates": [sq],
                    ],
                ])
            }
        }
        return out
    }

    /// Samples `(distanceNm, latitudeDeg, longitudeDeg)` evenly along the active corridor for DEM terrain sampling.
    public func alongTrackSampleCoordinates(sampleCount: Int = 48) -> [(distanceNm: Double, latitudeDeg: Double, longitudeDeg: Double)] {
        guard sampleCount >= 2, let resolved = resolveCorridorWaypoints(), resolved.waypoints.count >= 2 else {
            return []
        }
        let wps = resolved.waypoints
        let bodyR = bodyParameters.renderRadiusMeters
        var cumNm: [Double] = [0.0]
        for idx in 1..<wps.count {
            let legNm = RouteLegMetrics.between(
                lat1Deg: wps[idx - 1].latitudeDeg,
                lon1Deg: wps[idx - 1].longitudeDeg,
                lat2Deg: wps[idx].latitudeDeg,
                lon2Deg: wps[idx].longitudeDeg,
                radiusMeters: bodyR
            ).distanceNauticalMiles
            cumNm.append((cumNm.last ?? 0.0) + legNm)
        }
        let totalNm = cumNm.last ?? 0.0
        guard totalNm > 0.05 else { return [] }

        var samples: [(Double, Double, Double)] = []
        samples.reserveCapacity(sampleCount)
        for i in 0..<sampleCount {
            let targetDist = totalNm * (Double(i) / Double(sampleCount - 1))
            var segIdx = 0
            while segIdx + 1 < cumNm.count - 1 && cumNm[segIdx + 1] < targetDist {
                segIdx += 1
            }
            let d0 = cumNm[segIdx]
            let d1 = cumNm[min(segIdx + 1, cumNm.count - 1)]
            let t = d1 > d0 ? min(max((targetDist - d0) / (d1 - d0), 0.0), 1.0) : 0.0
            let a = wps[segIdx]
            let b = wps[min(segIdx + 1, wps.count - 1)]
            let lat = a.latitudeDeg + (b.latitudeDeg - a.latitudeDeg) * t
            let lon = a.longitudeDeg + (b.longitudeDeg - a.longitudeDeg) * t
            samples.append((targetDist, lat, lon))
        }
        return samples
    }

    /// Builds a complete 2D vertical profile snapshot (`fixes`, `DEM terrain`, `GS/Step-down`, `VDP`, `ownship`)
    /// synchronized with the 3D corridor and `MaplibreMetalView` terrain samples.
    public func buildVerticalProfileSnapshot(ownship: OwnshipSnapshot?) -> VerticalProfileSnapshot? {
        guard let resolved = resolveCorridorWaypoints() else { return nil }
        let fixes = resolveCorridorProfileFixes(waypoints: resolved.waypoints, airportElevFt: resolved.airportElevFt)
        guard fixes.count >= 2 else { return nil }

        let totalNm = max(fixes.last?.distanceNm ?? 0.0, 0.1)
        let activeIdent: String? = (!resolved.isPreview && activeWaypointIndex >= 0 && activeWaypointIndex < flightPlanWaypoints.count)
            ? flightPlanWaypoints[activeWaypointIndex].ident
            : nil

        let profileFixes: [VerticalProfileFixPoint] = fixes.enumerated().map { idx, fix in
            VerticalProfileFixPoint(
                id: "\(idx):\(fix.waypoint.ident)",
                ident: fix.waypoint.ident,
                distanceNm: fix.distanceNm,
                latitudeDeg: fix.waypoint.latitudeDeg,
                longitudeDeg: fix.waypoint.longitudeDeg,
                minAltitudeFt: fix.minFt,
                maxAltitudeFt: fix.maxFt,
                glidepathAltitudeFt: fix.glidepathFt,
                stepdownAltitudeFt: fix.stepdownFt,
                constraintLabel: fix.waypoint.effectiveAltitudeDisplayTag,
                isIaf: fix.isIaf,
                isFaf: fix.isFaf,
                isMapt: fix.isMapt,
                isMissed: fix.waypoint.isMissedApproach,
                isActive: fix.waypoint.ident == activeIdent
            )
        }

        let mdaFt = resolved.airportElevFt + 270.0
        let daFt = resolved.airportElevFt + 200.0
        let vdpDistanceNm: Double? = {
            guard let lastDist = fixes.last?.distanceNm, lastDist > 1.5 else { return nil }
            let thresholdToVdpNm = max((mdaFt - (resolved.airportElevFt + 50.0)) / 318.4, 0.7)
            let candidate = lastDist - thresholdToVdpNm
            return (candidate > 0.0 && candidate < lastDist) ? candidate : nil
        }()

        var ownDistNm: Double?
        var ownAltFt: Double?
        if let ownLat = ownship?.latitudeDeg,
           let ownLon = ownship?.longitudeDeg {
            var bestDistToTrackM = Double.greatestFiniteMagnitude
            var bestAlongNm = 0.0
            for i in 1..<fixes.count {
                let a = fixes[i - 1]
                let b = fixes[i]
                let cosLat = max(cos(a.waypoint.latitudeDeg * .pi / 180.0), 0.15)
                let mPerLat = 111_132.0
                let mPerLon = 111_320.0 * cosLat
                let bx = (b.waypoint.longitudeDeg - a.waypoint.longitudeDeg) * mPerLon
                let by = (b.waypoint.latitudeDeg - a.waypoint.latitudeDeg) * mPerLat
                let px = (ownLon - a.waypoint.longitudeDeg) * mPerLon
                let py = (ownLat - a.waypoint.latitudeDeg) * mPerLat
                let len2 = bx * bx + by * by
                let t = len2 > 1.0 ? min(max((px * bx + py * by) / len2, 0.0), 1.0) : 0.0
                let qx = t * bx
                let qy = t * by
                let errM = hypot(px - qx, py - qy)
                if errM < bestDistToTrackM {
                    bestDistToTrackM = errM
                    bestAlongNm = a.distanceNm + t * (b.distanceNm - a.distanceNm)
                }
            }
            if bestDistToTrackM < 18_520.0 {
                ownDistNm = bestAlongNm
                if let altM = ownship?.altitudeMslM {
                    ownAltFt = altM * 3.28084
                }
            }
        }

        let terrain = verticalProfileTerrainSamples.filter { $0.distanceNm >= -0.01 && $0.distanceNm <= totalNm + 0.1 }
        let allAlts = profileFixes.flatMap { [$0.glidepathAltitudeFt, $0.stepdownAltitudeFt, $0.minAltitudeFt] }.compactMap { $0 }
            + terrain.map(\.elevationFt)
            + ([ownAltFt].compactMap { $0 })
        let rawMin = allAlts.min() ?? resolved.airportElevFt
        let rawMax = allAlts.max() ?? (resolved.airportElevFt + 5_000.0)
        let minChartFt = floor(max(rawMin - 400.0, 0.0) / 500.0) * 500.0
        let maxChartFt = ceil((rawMax + 800.0) / 500.0) * 500.0

        return VerticalProfileSnapshot(
            title: resolved.title,
            totalDistanceNm: totalNm,
            minChartFt: minChartFt,
            maxChartFt: max(maxChartFt, minChartFt + 2_000.0),
            fixes: profileFixes,
            terrainSamples: terrain,
            ownshipDistanceNm: ownDistNm,
            ownshipAltitudeFt: ownAltFt,
            vdpDistanceNm: vdpDistanceNm,
            decisionAltitudeFt: daFt,
            minimumDescentAltitudeFt: mdaFt,
            guidanceMode: approachGuidanceMode,
            isPreview: resolved.isPreview
        )
    }

    private static func ribbonPolygon(
        lat0: Double,
        lon0: Double,
        lat1: Double,
        lon1: Double,
        halfWidthMeters: Double
    ) -> [[Double]]? {
        let midLat = 0.5 * (lat0 + lat1)
        let cosLat = max(cos(midLat * .pi / 180.0), 0.15)
        let mPerLat = 111_132.0
        let mPerLon = 111_320.0 * cosLat
        let vx = (lon1 - lon0) * mPerLon
        let vy = (lat1 - lat0) * mPerLat
        let len = hypot(vx, vy)
        guard len > 1.0 else { return nil }
        let nx = (-vy / len) * halfWidthMeters
        let ny = (vx / len) * halfWidthMeters
        let dLon = nx / mPerLon
        let dLat = ny / mPerLat
        return [
            [lon0 + dLon, lat0 + dLat],
            [lon0 - dLon, lat0 - dLat],
            [lon1 - dLon, lat1 - dLat],
            [lon1 + dLon, lat1 + dLat],
            [lon0 + dLon, lat0 + dLat],
        ]
    }

    private static func squarePolygon(lat: Double, lon: Double, halfSizeMeters: Double) -> [[Double]]? {
        let cosLat = max(cos(lat * .pi / 180.0), 0.15)
        let dLat = halfSizeMeters / 111_132.0
        let dLon = halfSizeMeters / (111_320.0 * cosLat)
        return [
            [lon - dLon, lat - dLat],
            [lon + dLon, lat - dLat],
            [lon + dLon, lat + dLat],
            [lon - dLon, lat + dLat],
            [lon - dLon, lat - dLat],
        ]
    }

    /// Returns a `@Sendable` closure that queries active CIFP enroute airways GeoJSON off the main actor.
    public func makeEnrouteAirwaysQuery(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        includeLow: Bool,
        includeHigh: Bool
    ) -> @Sendable () -> String {
        let cifp = (primaryBody == .earth) ? activeCifpDatabase : nil
        return {
            guard let cifp else {
                return "{\"type\":\"FeatureCollection\",\"features\":[]}"
            }
            return cifp.airwaysGeoJson(
                minLat: minLat,
                minLon: minLon,
                maxLat: maxLat,
                maxLon: maxLon,
                includeLow: includeLow,
                includeHigh: includeHigh
            )
        }
    }

    /// Returns GeoJSON `LineString` features for active CIFP enroute airways (`V`/`T`/`J`/`Q`) inside the viewport
    /// (`FeatureCollection` is empty when CIFP cycle is expired or unavailable).
    public func enrouteAirwaysGeoJson(
        minLat: Double,
        minLon: Double,
        maxLat: Double,
        maxLon: Double,
        includeLow: Bool,
        includeHigh: Bool
    ) -> String {
        makeEnrouteAirwaysQuery(
            minLat: minLat,
            minLon: minLon,
            maxLat: maxLat,
            maxLon: maxLon,
            includeLow: includeLow,
            includeHigh: includeHigh
        )()
    }

    /// Switches the active EFB / GCS receiver family and enforces honest control-lease rules.
    public func selectReceiverFamily(_ family: AvionicsReceiverFamily) {
        gcsState.receiverFamily = family
        if !family.supportsControlUplink {
            gcsState.hasControlLease = false
            gcsState.armTelegraphArmed = false
        }
        switch family {
        case .wifiGdl90:
            if !isGdl90Listening {
                toggleGdl90Listener()
            } else {
                sourceMode = .gdl90LiveUdp
            }
            gcsState.lastCommandNote = "Listening for GDL-90 ADS-B / AHRS on UDP :\(gdl90Port)"
        case .usbAdsBStub:
            if isGdl90Listening {
                toggleGdl90Listener()
            }
            gcsState.lastCommandNote = "USB ADS-B (1090ES/978 UAT) DriverKit transport stub — no USB SDR enumerated"
        case .sokolyGcsTcp:
            sourceMode = .connextLiveTcp
            gcsState.lastCommandNote = "Sokoly / Connext TCP link target \(connextHost):\(connextPort)"
        }
    }

    /// Fetches the along-track Profile weather/terrain/airspace/wind slice from Rust `airmass`.
    public func corridorProfileSlice(cruiseAltitudeFt: Int = 6_500) -> CorridorProfileSlice {
        let nowUtcS = Int64((dataPackStore.referenceUtcOverride ?? Date()).timeIntervalSince1970)
        let buf = sessionHandle.withSession { session in
            flightdeck_profile_slice_json(session, Int32(cruiseAltitudeFt), nowUtcS)
        }
        guard let buf else { return CorridorProfileSlice() }
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 2 else { return CorridorProfileSlice() }
        let data = Data(bytes: ptr, count: buf.len)
        return (try? JSONDecoder().decode(CorridorProfileSlice.self, from: data)) ?? CorridorProfileSlice()
    }

    /// Executes a `Sokoly-App` GCS guidance command when `gcsState.canActuate` holds.
    @discardableResult
    public func executeGcsCommand(_ command: String) -> Bool {
        guard gcsState.canActuate(isKmlPreview: isPreviewingTrack) else {
            gcsState.lastCommandNote = gcsState.gatingReason(isKmlPreview: isPreviewingTrack) ?? "Command gated"
            return false
        }
        gcsState.activeGuidanceMode = command
        gcsState.lastCommandNote = "Dispatched \(command) under active Control Lease"
        return true
    }
}
