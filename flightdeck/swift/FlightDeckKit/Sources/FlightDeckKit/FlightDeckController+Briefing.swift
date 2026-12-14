import FlightDeckAuth
import Foundation

extension FlightDeckController {
    /// Currently selected aircraft profile (falling back to the fleet default).
    public var selectedAircraft: UserAircraftProfile {
        if let selectedAircraftId,
           let match = aircraftFleet.first(where: { $0.id == selectedAircraftId }) {
            return match
        }
        return aircraftFleet.first(where: { $0.isDefault })
            ?? aircraftFleet.first
            ?? UserAircraftProfile.starterFleet[0]
    }

    /// Selects an aircraft for route planning & briefing requests and syncs cruise performance.
    public func selectAircraft(id: UUID) {
        guard let match = aircraftFleet.first(where: { $0.id == id }) else { return }
        selectedAircraftId = match.id
        plannedCruiseKtas = match.cruiseKtas
        plannedFuelFlowGph = match.fuelFlowGph
    }

    /// Creates or updates a pilot aircraft profile in persistent storage.
    public func upsertAircraftProfile(_ profile: UserAircraftProfile) {
        aircraftFleet = fleetStore.upsert(profile)
        if let updated = aircraftFleet.first(where: { $0.id == profile.id }) {
            selectedAircraftId = updated.id
            plannedCruiseKtas = updated.cruiseKtas
            plannedFuelFlowGph = updated.fuelFlowGph
        }
    }

    /// Marks an aircraft profile as the default (used automatically by Siri intents).
    public func setDefaultAircraftProfile(id: UUID) {
        aircraftFleet = fleetStore.setDefault(id: id)
        selectAircraft(id: id)
    }

    /// Deletes a non-last aircraft profile and keeps selection valid.
    public func deleteAircraftProfile(id: UUID) {
        aircraftFleet = fleetStore.delete(id: id)
        if !aircraftFleet.contains(where: { $0.id == selectedAircraftId }) {
            let def = selectedAircraft
            selectedAircraftId = def.id
            plannedCruiseKtas = def.cruiseKtas
            plannedFuelFlowGph = def.fuelFlowGph
        }
    }

    /// Persists relay settings and optionally updates the Keychain bearer token.
    public func saveBriefingSettings(_ updated: BriefingRelaySettings, bearerToken: String?) {
        briefingSettings = updated
        briefingSettingsStore.saveSettings(updated)
        if let bearerToken {
            briefingSettingsStore.saveBearerToken(bearerToken)
        }
    }

    /// Reads the active Stub Bearer Token (Keychain override or bundled local dev config).
    public func loadBriefingBearerToken() -> String {
        briefingSettingsStore.loadBearerToken()
    }

    /// Reads only an explicit user-saved token override (does not expose bundled local dev config in Settings UI).
    public func loadUserOverrideBriefingToken() -> String {
        briefingSettingsStore.loadUserOverrideToken()
    }

    /// True when the local dev build embeds a Stub Bearer Token from `Local.xcconfig`.
    public var hasBundledBriefingDevToken: Bool {
        briefingSettingsStore.hasBundledDevToken()
    }

    /// Current client authentication state (Dev Stub Token vs future Passkey / Sign in with Apple).
    public var briefingAuthState: BriefingAuthState {
        briefingSettingsStore.currentAuthState()
    }

    /// Toggles visibility of a hazard category group in both the side panel and MapLibre overlay.
    public func toggleBriefingFilterGroup(_ group: BriefingFilterGroup) {
        if briefingVisibleCategories.contains(group) {
            briefingVisibleCategories.remove(group)
        } else {
            briefingVisibleCategories.insert(group)
        }
        briefingOverlayRevision &+= 1
    }

    /// Toggles a panel filter chip; the map follows. Turning the last chip off turns all back on.
    public func toggleBriefingItemFilter(_ filter: BriefingItemFilter) {
        if briefingItemFilters.contains(filter) {
            briefingItemFilters.remove(filter)
            if briefingItemFilters.isEmpty { briefingItemFilters = Set(BriefingItemFilter.allCases) }
        } else {
            briefingItemFilters.insert(filter)
        }
        briefingOverlayRevision &+= 1
    }

    /// Shows only `filter` (long-press a chip); calling it again for the same filter shows all.
    public func soloBriefingItemFilter(_ filter: BriefingItemFilter) {
        briefingItemFilters = briefingItemFilters == [filter] ? Set(BriefingItemFilter.allCases) : [filter]
        briefingOverlayRevision &+= 1
    }

    /// Selects (or clears) the item highlighted on the map.
    public func selectBriefingItem(_ id: String?) {
        guard briefingSelectedItemId != id else { return }
        briefingSelectedItemId = id
        briefingOverlayRevision &+= 1
    }

    /// Updates `briefingOverlayVisible` and bumps the map revision.
    public func setBriefingOverlayVisible(_ visible: Bool) {
        guard briefingOverlayVisible != visible else { return }
        briefingOverlayVisible = visible
        briefingOverlayRevision &+= 1
    }

    /// Clears the active briefing and removes hazard overlays from the moving map.
    public func clearActiveBriefing() {
        briefingFetchGeneration &+= 1
        isFetchingBriefing = false
        cancelBriefingPdf()
        briefingSelectedItemId = nil
        activeBriefing = nil
        briefingErrorMessage = nil
        briefingNeedsSignIn = false
        briefingNeedsLeidosVendorAuth = false
        briefingOverlayRevision &+= 1
    }

    /// Installs a briefing received externally (for example from Siri / AppIntents).
    public func applyExternalBriefing(_ bundle: LeidosBriefingBundle) {
        briefingFetchGeneration &+= 1
        isFetchingBriefing = false
        cancelBriefingPdf()
        activeBriefing = bundle
        briefingErrorMessage = nil
        briefingNeedsSignIn = false
        briefingNeedsLeidosVendorAuth = false
        briefingOverlayVisible = true
        briefingOverlayRevision &+= 1
        ingestLeidosBriefingWeather(bundle)
    }

    /// Builds a validated Leidos route briefing draft from the active `flightPlanWaypoints`.
    public func buildCurrentRouteBriefingDraft() -> CurrentRouteBriefingDraft? {
        guard let components = activeBriefingRouteComponents() else {
            return nil
        }

        let totalNm = max(totalFlightPlanDistanceNm, 5.0)
        let speedKt = max(Int(plannedCruiseKtas.rounded()), 45)
        let totalMinutes = max(Int((totalNm / Double(speedKt) * 60.0).rounded()), 15)
        let hours = min(totalMinutes / 60, 99)
        let mins = totalMinutes % 60
        let durationIso: String = if hours > 0 && mins > 0 {
            "PT\(hours)H\(mins)M"
        } else if hours > 0 {
            "PT\(hours)H"
        } else {
            "PT\(mins)M"
        }

        let ac = selectedAircraft
        return CurrentRouteBriefingDraft(
            departure: components.departure,
            destination: components.destination,
            routeString: components.routeString,
            flightDurationIso: durationIso,
            altitudeFt: ac.defaultCruiseAltitudeFt,
            speedKt: speedKt,
            aircraftTailNumber: ac.tailNumber,
            aircraftType: ac.icaoType,
            flightRules: ac.defaultFlightRules
        )
    }

    /// Requests a Leidos route briefing (`NGB` + official `NGBV2` PDF) for the current flight plan.
    @discardableResult
    public func requestCurrentRouteBriefing() async -> LeidosBriefingBundle? {
        guard let draft = buildCurrentRouteBriefingDraft() else {
            briefingErrorMessage = "Add at least a departure and destination airport on Earth to brief this route."
            return nil
        }
        return await runBriefing {
            try LeidosBriefingClient().planRouteBriefing(draft: draft, settings: $0)
        }
    }

    /// Requests a Leidos area briefing (`NGB` + official `NGBV2` PDF) for a spoken or coded fix (`"N51"` or `"November five one"`).
    @discardableResult
    public func requestAreaBriefing(
        rawLocation: String,
        radiusNm: Int? = nil
    ) async -> LeidosBriefingBundle? {
        let fix = AviationPhoneticParser.normalizeIdentifier(rawLocation)
        guard !fix.isEmpty else {
            briefingErrorMessage = "Enter or speak an airport/fix identifier (e.g. N51 or KDOV)."
            return nil
        }
        let aircraft = selectedAircraft
        return await runBriefing {
            try LeidosBriefingClient().planAreaBriefing(
                fixName: fix,
                radiusNm: radiusNm,
                aircraft: aircraft,
                settings: $0
            )
        }
    }

    /// Fetches the structured `NGB` briefing and installs it as soon as it arrives (about 1 s),
    /// then downloads the official PDF in the background (8-11 s) and attaches it to the same
    /// briefing. A newer briefing, an external one, or Clear cancels the pending PDF, and a PDF
    /// that arrives for a briefing that is no longer active is discarded.
    private func runBriefing(
        _ makePlan: (BriefingRelaySettings) throws -> LeidosBriefingClient.BriefingRequestPlan
    ) async -> LeidosBriefingBundle? {
        briefingFetchGeneration &+= 1
        let gen = briefingFetchGeneration
        isFetchingBriefing = true
        briefingErrorMessage = nil
        briefingNeedsSignIn = false
        briefingNeedsLeidosVendorAuth = false
        defer {
            if briefingFetchGeneration == gen {
                isFetchingBriefing = false
            }
        }

        do {
            let client = LeidosBriefingClient()
            let plan = try makePlan(briefingSettings)
            let authorizer = try briefingSettingsStore.makeAuthorizer(for: briefingSettings)
            let bundle = try await client.fetchNgb(plan, authorizer: authorizer)
            guard briefingFetchGeneration == gen else { return nil }
            cancelBriefingPdf()
            briefingSelectedItemId = nil
            activeBriefing = bundle
            briefingOverlayVisible = true
            briefingOverlayRevision &+= 1
            ingestLeidosBriefingWeather(bundle)
            lastBriefingPdfPlan = (bundle.id, plan, authorizer)
            startBriefingPdf(plan: plan, bundleId: bundle.id, client: client, authorizer: authorizer)
            return bundle
        } catch let err as BriefingClientError {
            guard briefingFetchGeneration == gen else { return nil }
            if case .signInRequired = err {
                briefingNeedsSignIn = true
            } else if case .unauthorized = err {
                briefingNeedsSignIn = (briefingSettingsStore.oidcSession != nil)
            } else if case .pilotVendorNotAuthorized = err {
                briefingNeedsLeidosVendorAuth = true
            }
            briefingErrorMessage = err.localizedDescription
            return nil
        } catch {
            guard briefingFetchGeneration == gen else { return nil }
            briefingErrorMessage = error.localizedDescription
            return nil
        }
    }

    /// Retries downloading the official PDF for the current active briefing if the background fetch failed.
    public func retryBriefingPdf() {
        guard let active = activeBriefing,
              active.pdfData == nil,
              !isFetchingBriefingPdf,
              let saved = lastBriefingPdfPlan,
              saved.bundleId == active.id else { return }
        startBriefingPdf(plan: saved.plan, bundleId: saved.bundleId, client: LeidosBriefingClient(), authorizer: saved.authorizer)
    }

    private func startBriefingPdf(
        plan: LeidosBriefingClient.BriefingRequestPlan,
        bundleId: UUID,
        client: LeidosBriefingClient,
        authorizer: any RelayAuthorizationProvider
    ) {
        isFetchingBriefingPdf = true
        briefingPdfErrorMessage = nil
        briefingPdfTask = Task { [weak self] in
            let result: Result<Data, Error>
            do {
                result = .success(try await client.fetchPdf(plan, authorizer: authorizer))
            } catch {
                result = .failure(error)
            }
            guard let self, !Task.isCancelled, self.activeBriefing?.id == bundleId else { return }
            self.isFetchingBriefingPdf = false
            self.briefingPdfTask = nil
            switch result {
            case .success(let data):
                self.activeBriefing = self.activeBriefing?.withPdfData(data)
            case .failure(let error):
                self.briefingPdfErrorMessage = error.localizedDescription
            }
        }
    }

    private func cancelBriefingPdf() {
        briefingPdfTask?.cancel()
        briefingPdfTask = nil
        isFetchingBriefingPdf = false
        briefingPdfErrorMessage = nil
    }

    /// Emits RFC 7946 GeoJSON for active Leidos briefing hazards & weather stations (`MaplibreMetalView`).
    public func briefingHazardsGeoJson() -> String {
        guard primaryBody == .earth,
              briefingOverlayVisible,
              let bundle = activeBriefing else {
            return BriefingGeoJsonBuilder.emptyFeatureCollection
        }
        return BriefingGeoJsonBuilder.buildGeoJson(
            items: bundle.attentionItems,
            visibleGroups: briefingVisibleCategories,
            itemFilters: briefingItemFilters,
            selectedItemId: briefingSelectedItemId,
            runwayClosures: briefingRunwayClosureLines(bundle)
        )
    }

    /// Runway closures in force at the planned departure time, placed on surveyed runways.
    /// Closures whose runway is not in the airport database are listed in the panel only.
    func briefingRunwayClosureLines(_ bundle: LeidosBriefingBundle) -> [BriefingRunwayClosureLine] {
        let iso = ISO8601DateFormatter()
        let departure = iso.date(from: bundle.departureInstantUtc) ?? bundle.fetchedAt
        var airports: [String: ResolvedAirport?] = [:]
        return bundle.attentionItems.compactMap { item in
            guard let closure = BriefingRunwayClosure.parse(item),
                  briefingShowAllRunwayClosures || (item.effective?.isActive(at: departure) ?? true) else { return nil }
            let code = closure.airport
            if airports[code] == nil {
                airports[code] = .some(lookupAirport(code) ?? (code.count == 3 ? lookupAirport("K" + code) : nil))
            }
            guard let airport = airports[code] ?? nil, let seg = closure.segment(in: airport.runwaySegments) else { return nil }
            return closure.line(on: seg, departure: departure)
        }
    }

    /// Persists the active route snapshot so Siri `CurrentRouteBriefingIntent` works even from the lock screen.
    func persistActiveRouteSnapshot() {
        guard primaryBody == .earth else { return }
        guard let components = activeBriefingRouteComponents() else {
            routeSnapshotStore.save(nil)
            return
        }
        routeSnapshotStore.save(
            PersistedRouteSnapshot(
                departure: components.departure,
                destination: components.destination,
                intermediateIdents: components.intermediateIdents,
                routeString: components.routeString
            )
        )
    }

    private func activeBriefingRouteComponents() -> (
        departure: String,
        destination: String,
        intermediateIdents: [String],
        routeString: String
    )? {
        guard primaryBody == .earth,
              flightPlanWaypoints.count >= 2,
              let first = flightPlanWaypoints.first,
              let last = flightPlanWaypoints.last else {
            return nil
        }
        let dep = Self.normalizeBriefingFixIdent(first.ident)
        let dest = Self.normalizeBriefingFixIdent(last.ident)
        guard !dep.isEmpty, !dest.isEmpty else { return nil }
        let middle = flightPlanWaypoints
            .dropFirst()
            .dropLast()
            .map { Self.normalizeBriefingFixIdent($0.ident) }
            .filter { !$0.isEmpty }
        let routeStr = middle.isEmpty ? "DCT" : middle.joined(separator: " ")
        return (dep, dest, middle, routeStr)
    }

    private static func normalizeBriefingFixIdent(_ raw: String) -> String {
        raw.trimmingCharacters(in: .whitespacesAndNewlines)
            .uppercased()
            .replacingOccurrences(of: " ", with: "")
    }
}
