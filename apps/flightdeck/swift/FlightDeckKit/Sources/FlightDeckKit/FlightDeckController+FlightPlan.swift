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
        return ResolvedAirport(
            code: primary,
            name: name,
            municipality: city,
            latitudeDeg: lat,
            longitudeDeg: lon,
            elevationDatumM: elev,
            towered: towered,
            longestRunwayM: longest,
            runways: runways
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

    /// Searches airports, VOR/VORTAC/NDB navaids, RNAV/VFR fixes, `LAT/LON` coordinates, or planetary sites.
    public func searchNavigationPoints(
        _ query: String,
        near reference: FlightPlanWaypoint? = nil,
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
               limit: limit
           ) {
            var merged: [NavigationPoint] = []
            var seen = Set<String>()
            let appendUnique = { (pt: NavigationPoint) in
                if seen.insert(pt.key).inserted {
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
            for pt in rustResults {
                appendUnique(pt)
            }
            return Array(merged.prefix(max(limit, 1)))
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
        let snap = currentFlightPlanSnapshot()
        if flightPlanUndoStack.last != snap {
            flightPlanUndoStack.append(snap)
            if flightPlanUndoStack.count > 50 {
                flightPlanUndoStack.removeFirst(flightPlanUndoStack.count - 50)
            }
            flightPlanRedoStack.removeAll()
        }
    }

    private func currentFlightPlanSnapshot() -> FlightPlanUndoSnapshot {
        FlightPlanUndoSnapshot(
            waypoints: flightPlanWaypoints,
            activeWaypointIndex: activeWaypointIndex,
            destinationRunway: destinationRunway,
            activeDepartureProcedure: activeDepartureProcedure,
            activeArrivalProcedure: activeArrivalProcedure,
            activeApproachProcedure: activeApproachProcedure
        )
    }

    private func restoreFlightPlanSnapshot(_ snap: FlightPlanUndoSnapshot) {
        isApplyingFlightPlanUndoRedo = true
        defer { isApplyingFlightPlanUndoRedo = false }
        flightPlanWaypoints = snap.waypoints
        activeWaypointIndex = snap.activeWaypointIndex
        destinationRunway = snap.destinationRunway
        activeDepartureProcedure = snap.activeDepartureProcedure
        activeArrivalProcedure = snap.activeArrivalProcedure
        activeApproachProcedure = snap.activeApproachProcedure
        syncFlightPlanToSession()
    }

    /// Reverts the most recent flight-plan edit (`Ctrl-Z` / `Cmd-Z`).
    @discardableResult
    public func undoFlightPlanEdit() -> Bool {
        guard let previous = flightPlanUndoStack.popLast() else { return false }
        flightPlanRedoStack.append(currentFlightPlanSnapshot())
        restoreFlightPlanSnapshot(previous)
        return true
    }

    /// Re-applies the most recently undone flight-plan edit (`Ctrl-Shift-Z` / `Cmd-Shift-Z` / `Ctrl-Y`).
    @discardableResult
    public func redoFlightPlanEdit() -> Bool {
        guard let next = flightPlanRedoStack.popLast() else { return false }
        flightPlanUndoStack.append(currentFlightPlanSnapshot())
        restoreFlightPlanSnapshot(next)
        return true
    }

    public func replaceFlightPlanWaypoints(
        _ updated: [FlightPlanWaypoint],
        destinationRunway: String? = nil
    ) {
        captureFlightPlanUndoSnapshot()
        let previousActiveId: UUID? = (activeWaypointIndex >= 0 && activeWaypointIndex < flightPlanWaypoints.count)
            ? flightPlanWaypoints[activeWaypointIndex].id
            : nil

        flightPlanWaypoints = updated

        if updated.isEmpty {
            activeWaypointIndex = 0
            self.destinationRunway = nil
        } else if let prevId = previousActiveId,
                  let preserved = updated.firstIndex(where: { $0.id == prevId }) {
            activeWaypointIndex = preserved
        } else {
            activeWaypointIndex = updated.count >= 2 ? 1 : 0
        }

        let destAirport = updated.last(where: { $0.kind == .airport && !$0.runways.isEmpty })
        if let explicit = destinationRunway, !explicit.isEmpty {
            self.destinationRunway = explicit
        } else if let destRwys = destAirport?.runways {
            if let cur = self.destinationRunway, destRwys.contains(cur) {
                // Keep existing valid runway selection.
            } else {
                self.destinationRunway = destRwys.first
            }
        } else {
            self.destinationRunway = nil
        }
        syncFlightPlanToSession()
    }

    /// Replaces the active flight plan with an ordered sequence of identifiers or airway tokens
    /// (`"KEWR"`, `"SBJ"`, `"V3"`, `"MXE"`, `"SBJ.V3.MXE"`, `"38.85N/77.04W"`, etc.).
    public func setFlightPlanCodes(_ codes: [String], destinationRunway: String? = nil) {
        let result = appendRouteTokensWithCifp(codes, onto: [])
        replaceFlightPlanWaypoints(result.updated, destinationRunway: destinationRunway)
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
        captureFlightPlanUndoSnapshot()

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
                $0.pointKey.hasPrefix("cifp:")
                    && !$0.airwayOrProcedureTag.hasPrefix("SID ")
                    && !$0.airwayOrProcedureTag.hasPrefix("STAR ")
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

            var toInsert = rawLegs
            if destIdx > 0, current[destIdx - 1].ident == toInsert.first?.ident {
                if !toInsert[0].altitudeConstraintTag.isEmpty {
                    current[destIdx - 1].altitudeConstraintTag = toInsert[0].altitudeConstraintTag
                }
                if current[destIdx - 1].altitudeConstraint == .none {
                    current[destIdx - 1].altitudeConstraint = toInsert[0].altitudeConstraint
                }
                if !toInsert[0].procedureRoleTag.isEmpty {
                    current[destIdx - 1].procedureRoleTag = toInsert[0].procedureRoleTag
                }
                current[destIdx - 1].airwayOrProcedureTag = procedure.shortBadge
                toInsert.removeFirst()
            }
            current.insert(contentsOf: toInsert, at: destIdx)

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
        switch procedure.kind {
        case .sid: activeDepartureProcedure = selection
        case .star: activeArrivalProcedure = selection
        case .approach: activeApproachProcedure = selection
        }

        replaceFlightPlanWaypoints(current, destinationRunway: explicitRwy)
        return rawLegs.count
    }

    /// Removes the active `SID`, `STAR`, or `Approach` legs and clears its procedure selection badge.
    public func clearLoadedProcedure(kind: CifpProcedureKind) {
        captureFlightPlanUndoSnapshot()
        var current = flightPlanWaypoints
        switch kind {
        case .sid:
            activeDepartureProcedure = nil
            current.removeAll { $0.airwayOrProcedureTag.hasPrefix("SID ") }
        case .star:
            activeArrivalProcedure = nil
            current.removeAll { $0.airwayOrProcedureTag.hasPrefix("STAR ") }
        case .approach:
            activeApproachProcedure = nil
            current.removeAll {
                $0.pointKey.hasPrefix("cifp:")
                    && !$0.airwayOrProcedureTag.hasPrefix("SID ")
                    && !$0.airwayOrProcedureTag.hasPrefix("STAR ")
            }
        }
        replaceFlightPlanWaypoints(current)
    }

    /// Inserts a resolved `NavigationPoint` cleanly at `index` (clamped to `0...flightPlanWaypoints.count`),
    /// supporting ForeFlight click-and-drag leg splitting.
    @discardableResult
    public func insertFlightPlanPoint(_ point: NavigationPoint, at index: Int) -> Bool {
        var updated = flightPlanWaypoints
        let idx = min(max(index, 0), updated.count)
        updated.insert(FlightPlanWaypoint(point: point), at: idx)
        replaceFlightPlanWaypoints(updated)
        return true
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
        var updated = flightPlanWaypoints
        updated[index].altitudeConstraint = altitudeConstraint
        updated[index].turnType = turnType
        updated[index].turnDirection = turnDirection
        if !altitudeConstraint.conciseLabel.isEmpty {
            updated[index].altitudeConstraintTag = updated[index].effectiveAltitudeDisplayTag
        } else if updated[index].procedureRoleTag.isEmpty {
            updated[index].altitudeConstraintTag = ""
        } else {
            updated[index].altitudeConstraintTag = updated[index].procedureRoleTag
        }
        if let rawId = customIdent,
           let clean = RouteAsciiInput.normalized(rawId)?.trimmingCharacters(in: .whitespaces),
           !clean.isEmpty {
            updated[index].ident = String(clean.prefix(12))
        }
        if let customKind {
            updated[index].kind = customKind
        }
        recordPanelWaypointMetadata(updated[index])
        replaceFlightPlanWaypoints(updated)
    }

    /// Appends any resolved navigation point (airport, VOR, NDB, fix, or coordinate) to the active flight plan.
    @discardableResult
    public func appendFlightPlanPoint(_ point: NavigationPoint) -> Bool {
        var updated = flightPlanWaypoints
        updated.append(FlightPlanWaypoint(point: point))
        replaceFlightPlanWaypoints(updated)
        return true
    }

    /// Appends an identifier resolved against the active navigation database.
    @discardableResult
    public func appendFlightPlanAirport(_ code: String) -> Bool {
        guard let pt = resolveNavigationIdentifier(code, near: flightPlanWaypoints.last) else {
            return false
        }
        return appendFlightPlanPoint(pt)
    }

    /// Removes the waypoint at `index` and keeps `activeWaypointIndex` valid.
    public func removeFlightPlanWaypoint(at index: Int) {
        guard index >= 0, index < flightPlanWaypoints.count else { return }
        var updated = flightPlanWaypoints
        updated.remove(at: index)
        replaceFlightPlanWaypoints(updated)
    }

    /// Activates Direct-To guidance to `flightPlanWaypoints[index]`.
    public func activateDirectTo(index: Int) {
        guard index >= 0, index < flightPlanWaypoints.count else { return }
        activeWaypointIndex = index
        gcsState.activeGuidanceMode = "DTO \(flightPlanWaypoints[index].ident)"
        syncFlightPlanToSession()
    }

    /// Selects the arrival runway designator for the destination airport.
    public func selectDestinationRunway(_ designator: String?) {
        destinationRunway = designator
        syncFlightPlanToSession()
    }

    /// Clears all flight plan waypoints and session route prioritization.
    public func clearFlightPlan() {
        captureFlightPlanUndoSnapshot()
        activeDepartureProcedure = nil
        activeArrivalProcedure = nil
        activeApproachProcedure = nil
        replaceFlightPlanWaypoints([])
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

    /// Sum of great-circle leg distances across `flightPlanWaypoints` in nautical miles.
    public var totalFlightPlanDistanceNm: Double {
        guard flightPlanWaypoints.count >= 2 else { return 0.0 }
        let r = bodyParameters.renderRadiusMeters
        var sumM = 0.0
        for idx in 1..<flightPlanWaypoints.count {
            let a = flightPlanWaypoints[idx - 1]
            let b = flightPlanWaypoints[idx]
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

        if flightPlanWaypoints.count >= 2 {
            let activeIdx = min(max(activeWaypointIndex, 1), flightPlanWaypoints.count - 1)
            let radiusM = bodyParameters.renderRadiusMeters
            for idx in 1..<flightPlanWaypoints.count {
                let a = flightPlanWaypoints[idx - 1]
                let b = flightPlanWaypoints[idx]
                let kind: String
                if idx < activeIdx {
                    kind = "past_leg"
                } else if idx == activeIdx {
                    kind = "active_leg"
                } else {
                    kind = "planned_leg"
                }
                let legNm = RouteLegMetrics.between(
                    lat1Deg: a.latitudeDeg,
                    lon1Deg: a.longitudeDeg,
                    lat2Deg: b.latitudeDeg,
                    lon2Deg: b.longitudeDeg,
                    radiusMeters: radiusM
                ).distanceNauticalMiles
                let steps = max(1, min(128, Int(ceil(legNm / 15.0))))
                var coords: [[Double]] = []
                coords.reserveCapacity(steps + 1)
                let u1Lat = a.latitudeDeg * .pi / 180.0
                let u1Lon = a.longitudeDeg * .pi / 180.0
                let u2Lat = b.latitudeDeg * .pi / 180.0
                let u2Lon = b.longitudeDeg * .pi / 180.0
                let p1x = cos(u1Lat) * cos(u1Lon), p1y = cos(u1Lat) * sin(u1Lon), p1z = sin(u1Lat)
                let p2x = cos(u2Lat) * cos(u2Lon), p2y = cos(u2Lat) * sin(u2Lon), p2z = sin(u2Lat)
                let dot = min(max(p1x * p2x + p1y * p2y + p1z * p2z, -1.0), 1.0)
                let omega = acos(dot)
                let sinOmega = sin(omega)
                for s in 0...steps {
                    if s == 0 {
                        coords.append([a.longitudeDeg, a.latitudeDeg])
                        continue
                    }
                    if s == steps {
                        coords.append([b.longitudeDeg, b.latitudeDeg])
                        continue
                    }
                    let t = Double(s) / Double(steps)
                    let vx: Double
                    let vy: Double
                    let vz: Double
                    if sinOmega < 1e-6 {
                        let lx = p1x * (1.0 - t) + p2x * t
                        let ly = p1y * (1.0 - t) + p2y * t
                        let lz = p1z * (1.0 - t) + p2z * t
                        let invL = 1.0 / max((lx * lx + ly * ly + lz * lz).squareRoot(), 1e-9)
                        vx = lx * invL; vy = ly * invL; vz = lz * invL
                    } else {
                        let w1 = sin((1.0 - t) * omega) / sinOmega
                        let w2 = sin(t * omega) / sinOmega
                        vx = p1x * w1 + p2x * w2
                        vy = p1y * w1 + p2y * w2
                        vz = p1z * w1 + p2z * w2
                    }
                    let lat = asin(min(max(vz, -1.0), 1.0)) * 180.0 / .pi
                    let lon = atan2(vy, vx) * 180.0 / .pi
                    coords.append([lon, lat])
                }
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

        let clampedActiveIdx = flightPlanWaypoints.count >= 2
            ? min(max(activeWaypointIndex, 1), flightPlanWaypoints.count - 1)
            : max(activeWaypointIndex, 0)
        for (idx, wp) in flightPlanWaypoints.enumerated() {
            let isActive = (idx == activeWaypointIndex)
            let seqState: String = if isActive {
                "active"
            } else if flightPlanWaypoints.count >= 2 && idx + 1 < clampedActiveIdx {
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
        guard primaryBody == .earth,
              let cifp = activeCifpDatabase else {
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
        case .simulationBench:
            if sourceMode == .connextLiveTcp || sourceMode == .gdl90LiveUdp || sourceMode == .kmlReplay {
                sourceMode = .njCorridorCruise
            }
            gcsState.lastCommandNote = "Deterministic 6-DoF simulation bench active"
        }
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
