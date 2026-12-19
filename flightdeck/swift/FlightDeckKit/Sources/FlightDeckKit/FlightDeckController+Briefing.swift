import FlightDeckAuth
import Foundation

extension FlightDeckController {
    /// Strict OIDC authentication status for ICAO flight plan filing (fail-closed).
    public var filingAuthStatus: FilingAuthStatus {
        if let override = filingAuthGateOverride {
            switch override {
            case let .authenticated(userId, expiresAtUnix):
                return .authenticated(userId: userId, displayName: userId, provider: "OIDC", expiresAtUnix: expiresAtUnix)
            case .signedOut:
                return .signInRequired(reason: "Sign in with your OIDC account to file, amend, activate, cancel, or close flight plans.")
            }
        }
        return briefingSettingsStore.filingAuthStatus()
    }

    /// Authentication gate enforced before flight plan filing (`H-03`).
    public var authSessionGate: AuthSessionGate {
        filingAuthGateOverride ?? briefingSettingsStore.authSessionGate()
    }

    /// True when an OIDC identity issuer is configured in this build.
    public var isOidcFilingConfigured: Bool {
        briefingSettingsStore.oidcSettings() != nil
    }

    /// Active user account identifier partitioning pilot profiles, aircraft, and flight plans in `JsonDirStore`.
    public var activeUserId: String {
        if case let .authenticated(uid, _) = authSessionGate,
           !uid.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return uid
        }
        return "local-draft-user"
    }

    /// Selected Rust `UserVehicle` (falling back to the default or first vehicle).
    public var selectedUserVehicle: UserVehicle {
        if let selectedAircraftId,
           let match = userVehicles.first(where: { UUID(uuidString: $0.id) == selectedAircraftId }) {
            return match
        }
        if let def = userVehicles.first(where: { $0.isDefault }) ?? userVehicles.first {
            return def
        }
        return UserVehicle(
            id: UUID().uuidString,
            ownerUserId: activeUserId,
            displayName: "",
            isDefault: true,
            identity: VehicleIdentity(registration: "", aircraftType: .icao(""))
        )
    }

    /// Loads (and, on initial boot only, performs one-time migration of legacy fleet into)
    /// the user-partitioned Rust `UserStoreFplRepo`.
    public func reloadUserFilingStore(allowLegacyFleetMigration: Bool = false) {
        let uid = activeUserId
        try? FileManager.default.createDirectory(
            atPath: fplStoreBaseDir,
            withIntermediateDirectories: true
        )
        if let loadedPilot = try? FplBridge.loadPilotProfile(baseDir: fplStoreBaseDir, userId: uid) {
            pilotProfile = loadedPilot
        } else {
            pilotProfile = PilotProfile(userId: uid)
        }

        var loadedVehicles = (try? FplBridge.listVehicles(baseDir: fplStoreBaseDir, userId: uid)) ?? []
        if !loadedVehicles.isEmpty {
            markLegacyFleetMigrated(userId: uid)
        } else if allowLegacyFleetMigration, !isLegacyFleetMigrated(userId: uid) {
            let legacy = fleetStore.load()
            var importedCount = 0
            for item in legacy {
                let mapped = item.toUserVehicle(ownerUserId: uid)
                if let updated = try? FplBridge.upsertVehicle(baseDir: fplStoreBaseDir, vehicle: mapped) {
                    loadedVehicles = updated
                    importedCount += 1
                }
            }
            if importedCount > 0 {
                markLegacyFleetMigrated(userId: uid)
            }
        }
        userVehicles = loadedVehicles
        syncLegacyFleetFromVehicles()

        flightPlanRecords = (try? FplBridge.listPlans(baseDir: fplStoreBaseDir, userId: uid)) ?? []
        refreshFlightPlanListView()
        syncOwnshipIcaoFromSelectedVehicle()
    }

    func isLegacyFleetMigrated(userId: String) -> Bool {
        guard let data = userLocalStateGet(namespace: "migration", key: "legacy_fleet_v1:\(userId)") else {
            return false
        }
        return !data.isEmpty
    }

    func markLegacyFleetMigrated(userId: String) {
        guard !isLegacyFleetMigrated(userId: userId) else { return }
        _ = userLocalStatePut(
            namespace: "migration",
            key: "legacy_fleet_v1:\(userId)",
            data: Data("1".utf8)
        )
    }

    /// Recomputes `flightPlanListView` via Rust `icao-fpl` (`F-01..F-04`, `E-01`, `I-01`).
    public func refreshFlightPlanListView(nowUnix: Int64 = Int64(Date().timeIntervalSince1970)) {
        if let view = try? FplBridge.planListView(plans: flightPlanRecords, nowUnix: nowUnix) {
            flightPlanListView = view
        }
    }

    /// Persists `PilotProfile` to Rust `JsonDirStore` for `activeUserId`.
    public func savePilotProfile(_ profile: PilotProfile) throws {
        try FplBridge.savePilotProfile(baseDir: fplStoreBaseDir, profile: profile)
        pilotProfile = profile
        markDocSyncDirty("profile")
    }

    /// Upserts a `UserVehicle` in Rust `JsonDirStore` and keeps legacy fleet + ADS-B ICAO24 synced.
    public func upsertUserVehicle(_ vehicle: UserVehicle) throws {
        userVehicles = try FplBridge.upsertVehicle(baseDir: fplStoreBaseDir, vehicle: vehicle)
        markLegacyFleetMigrated(userId: activeUserId)
        syncLegacyFleetFromVehicles()
        if let uuid = UUID(uuidString: vehicle.id) {
            selectedAircraftId = uuid
        }
        syncOwnshipIcaoFromSelectedVehicle()
        markDocSyncDirty("fleet")
    }

    /// Marks `vehicleId` as the default aircraft in Rust `JsonDirStore`.
    public func setDefaultUserVehicle(id vehicleId: String) throws {
        userVehicles = try FplBridge.setDefaultVehicle(baseDir: fplStoreBaseDir, userId: activeUserId, vehicleId: vehicleId)
        syncLegacyFleetFromVehicles()
        if let uuid = UUID(uuidString: vehicleId) {
            selectedAircraftId = uuid
        }
        syncOwnshipIcaoFromSelectedVehicle()
        markDocSyncDirty("fleet")
    }

    /// Deletes a `UserVehicle` from Rust `JsonDirStore` and preserves valid selection.
    public func deleteUserVehicle(id vehicleId: String) throws {
        userVehicles = try FplBridge.deleteVehicle(baseDir: fplStoreBaseDir, userId: activeUserId, vehicleId: vehicleId)
        markLegacyFleetMigrated(userId: activeUserId)
        syncLegacyFleetFromVehicles()
        syncOwnshipIcaoFromSelectedVehicle()
        markDocSyncDirty("fleet")
    }

    /// Creates a new `Draft` `FlightPlanRecord` sourced strictly from `selectedUserVehicle` and `pilotProfile` (A-15),
    /// attaching Earth route endpoints if currently planned.
    public func createFlightPlanDraftFromActiveRoute(
        planId: String = UUID().uuidString,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) throws -> FlightPlanRecord {
        var rec = try FplBridge.draftFromProfile(
            planId: planId,
            userId: activeUserId,
            vehicle: selectedUserVehicle,
            pilot: pilotProfile,
            nowUnix: nowUnix
        )
        if let comp = activeBriefingRouteComponents() {
            rec.plan.departure = .airportIdentifier(comp.departure)
            rec.plan.destination = .airportIdentifier(comp.destination)
            rec.plan.routeRaw = comp.routeString
            let totalNm = max(totalFlightPlanDistanceNm, 5.0)
            let speedKt = max(Int(plannedCruiseKtas.rounded()), 45)
            let mins = UInt16(clamping: max(Int((totalNm / Double(speedKt) * 60.0).rounded()), 15))
            rec.plan.totalEet = DurationHm(totalMinutes: mins)
        }
        return rec
    }

    /// Persists a `FlightPlanRecord` in Rust `JsonDirStore` and updates `flightPlanListView`.
    public func saveFlightPlanRecord(_ record: FlightPlanRecord) throws {
        try FplBridge.upsertPlan(baseDir: fplStoreBaseDir, record: record)
        flightPlanRecords = try FplBridge.listPlans(baseDir: fplStoreBaseDir, userId: activeUserId)
        refreshFlightPlanListView()
        markDocSyncDirty("plans")
    }

    /// Removes a `FlightPlanRecord` from Rust `JsonDirStore`, enforcing `F-03`/`F-04` deletion guards.
    @discardableResult
    public func removeFlightPlanRecord(id planId: String) throws -> Bool {
        let removed = try FplBridge.removePlanGuarded(baseDir: fplStoreBaseDir, userId: activeUserId, planId: planId)
        flightPlanRecords = try FplBridge.listPlans(baseDir: fplStoreBaseDir, userId: activeUserId)
        refreshFlightPlanListView()
        if removed {
            markDocSyncDirty("plans")
        }
        return removed
    }

    /// Returns the most relevant active/filed/overdue `FlightPlanRecord` matching the current Earth route, if any.
    public func activeMatchingFlightPlanRecord() -> FlightPlanRecord? {
        guard let comp = activeBriefingRouteComponents() else { return nil }
        let dep = comp.departure.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let dest = comp.destination.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let matching = flightPlanRecords.filter { rec in
            let rDep = rec.plan.departure?.icaoString.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() ?? ""
            let rDest = rec.plan.destination?.icaoString.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() ?? ""
            return rDep == dep && rDest == dest
        }
        return matching.first(where: {
            if case let .filed(meta) = $0.filing {
                return meta.status == .overdue || meta.status == .active || meta.status == .proposed
            }
            return false
        }) ?? matching.sorted(by: { $0.updatedAtUnix > $1.updatedAtUnix }).first
    }

    /// Executes an OIDC-authenticated lifecycle transition (`file`/`amend`/`activate`/`cancel`/`close`) via relay + Rust.
    public func applyFlightPlanLifecycle(
        record: FlightPlanRecord,
        action: FilingAction,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async throws -> FlightPlanRecord {
        if case .markAtcControlled = action {
            let updated = try FplBridge.applyLifecycle(record: record, action: action, nowUnix: nowUnix)
            try saveFlightPlanRecord(updated)
            return updated
        }
        if case .applyClockTick = action {
            let updated = try FplBridge.applyLifecycle(record: record, action: action, nowUnix: nowUnix)
            try saveFlightPlanRecord(updated)
            return updated
        }

        let initialGate = authSessionGate
        switch initialGate {
        case .signedOut:
            let reason: String = switch filingAuthStatus {
            case let .emailUnverified(_, _, _, msg), let .signInRequired(msg), let .oidcNotConfigured(msg):
                msg
            case .authenticated:
                "Sign in with your OIDC account to file or manage flight plans."
            }
            NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
            throw BriefingClientError.authenticationRequired(reason)
        case let .authenticated(_, expiresAtUnix):
            if filingAuthGateOverride != nil, let exp = expiresAtUnix, exp <= nowUnix {
                NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
                throw BriefingClientError.authenticationRequired(
                    "Your OIDC session has expired. Sign in again to file or manage flight plans."
                )
            }
        }

        let authorizer: any RelayAuthorizationProvider
        if filingAuthGateOverride == nil {
            do {
                _ = try await briefingSettingsStore.ensureFreshOidcFilingSession()
                authorizer = try briefingSettingsStore.makeOidcFilingAuthorizer()
            } catch BriefingClientError.signInRequired {
                NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
                NotificationCenter.default.post(name: .oidcSessionDidChange, object: nil)
                throw BriefingClientError.authenticationRequired(
                    "Your OIDC session has expired. Sign in again to file or manage flight plans."
                )
            }
        } else {
            authorizer = try briefingSettingsStore.makeAuthorizer(for: briefingSettings)
        }

        let gate = authSessionGate
        if case .signedOut = gate {
            NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
            throw BriefingClientError.authenticationRequired(
                "Sign in with your OIDC account to file or manage flight plans."
            )
        }

        let client = LeidosBriefingClient()
        let updated = try await client.transitionFlightPlan(
            record: record,
            action: action,
            authGate: gate,
            settings: briefingSettings,
            authorizer: authorizer,
            nowUnix: nowUnix
        )
        try saveFlightPlanRecord(updated)
        return updated
    }

    /// Fetches the latest remote snapshot for `record` via Rust `icao_fpl::protocol` and saves reconciled state (`D-01..D-03`).
    public func syncFlightPlanFromRelay(
        record: FlightPlanRecord,
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async throws -> FlightPlanRecord {
        let gate = authSessionGate
        if case .signedOut = gate {
            NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
            throw BriefingClientError.authenticationRequired("Sign in with your OIDC account to sync flight plans.")
        }
        if filingAuthGateOverride == nil {
            _ = try await briefingSettingsStore.ensureFreshOidcFilingSession()
        }
        let authorizer = filingAuthGateOverride == nil
            ? try briefingSettingsStore.makeOidcFilingAuthorizer()
            : try briefingSettingsStore.makeAuthorizer(for: briefingSettings)
        let updated = try await LeidosBriefingClient().fetchFlightPlan(
            record: record,
            authGate: gate,
            settings: briefingSettings,
            authorizer: authorizer,
            nowUnix: nowUnix
        )
        try saveFlightPlanRecord(updated)
        return updated
    }

    /// Fetches remote state for every `.filed` record in `flightPlanRecords`, returning non-fatal error descriptions without aborting remaining plans.
    @discardableResult
    public func syncAllFiledFlightPlansFromRelay(
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async -> [String] {
        await syncFiledFlightPlansFromRelay(includeTerminal: true, nowUnix: nowUnix)
    }

    /// Fetches remote state for `.proposed`, `.active`, and `.overdue` filed plans, returning non-fatal error descriptions.
    @discardableResult
    public func syncNonTerminalFlightPlansFromRelay(
        nowUnix: Int64 = Int64(Date().timeIntervalSince1970)
    ) async -> [String] {
        await syncFiledFlightPlansFromRelay(includeTerminal: false, nowUnix: nowUnix)
    }

    private func syncFiledFlightPlansFromRelay(
        includeTerminal: Bool,
        nowUnix: Int64
    ) async -> [String] {
        guard case .authenticated = authSessionGate else {
            refreshFlightPlanListView(nowUnix: nowUnix)
            return []
        }
        let targets = flightPlanRecords.filter { rec in
            guard case let .filed(meta) = rec.filing else { return false }
            if includeTerminal { return true }
            return meta.status == .proposed || meta.status == .active || meta.status == .overdue
        }
        guard !targets.isEmpty else {
            refreshFlightPlanListView(nowUnix: nowUnix)
            return []
        }
        var errors: [String] = []
        for record in targets {
            do {
                _ = try await syncFlightPlanFromRelay(record: record, nowUnix: nowUnix)
            } catch {
                let label = record.plan.departure?.icaoString ?? record.id
                errors.append("\(label): \(error.localizedDescription)")
            }
        }
        refreshFlightPlanListView(nowUnix: nowUnix)
        return errors
    }

    private func syncLegacyFleetFromVehicles() {
        guard !userVehicles.isEmpty else {
            aircraftFleet = []
            selectedAircraftId = nil
            fleetStore.save([])
            return
        }
        let legacy = userVehicles.map { $0.toLegacyAircraftProfile() }
        aircraftFleet = legacy
        fleetStore.save(legacy)
        if !legacy.contains(where: { $0.id == selectedAircraftId }) {
            let def = legacy.first(where: { $0.isDefault }) ?? legacy[0]
            selectedAircraftId = def.id
        }
        let ac = selectedAircraft
        plannedCruiseKtas = ac.cruiseKtas
        plannedFuelFlowGph = ac.fuelFlowGph
        plannedCruiseAltitudeFt = ac.defaultCruiseAltitudeFt
    }

    private func syncOwnshipIcaoFromSelectedVehicle() {
        guard let hex = selectedUserVehicle.identity.icao24Hex?
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .uppercased(),
              !hex.isEmpty else {
            return
        }
        if manualOwnshipFilter.isEmpty {
            setOwnshipAdsbFilter(omit: omitOwnshipAdsb, manualQuery: hex)
        }
    }

    /// Currently selected aircraft profile (falling back to the fleet default).
    public var selectedAircraft: UserAircraftProfile {
        if let selectedAircraftId,
           let match = aircraftFleet.first(where: { $0.id == selectedAircraftId }) {
            return match
        }
        return aircraftFleet.first(where: { $0.isDefault })
            ?? aircraftFleet.first
            ?? UserAircraftProfile.blankTemplate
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

    /// Deletes an aircraft profile and keeps selection valid (or clears it when the fleet is empty).
    public func deleteAircraftProfile(id: UUID) {
        aircraftFleet = fleetStore.delete(id: id)
        if aircraftFleet.isEmpty {
            selectedAircraftId = nil
            return
        }
        if !aircraftFleet.contains(where: { $0.id == selectedAircraftId }) {
            let def = selectedAircraft
            selectedAircraftId = def.id
            plannedCruiseKtas = def.cruiseKtas
            plannedFuelFlowGph = def.fuelFlowGph
        }
    }

    /// Persists relay settings.
    public func saveBriefingSettings(_ updated: BriefingRelaySettings) {
        briefingSettings = updated
        briefingSettingsStore.saveSettings(updated)
    }

    /// Current client authentication state (OIDC Passkey session).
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

    /// Updates `tfrOverlayVisible` independently of `briefingOverlayVisible` and bumps the map revision.
    public func setTfrOverlayVisible(_ visible: Bool) {
        guard tfrOverlayVisible != visible else { return }
        tfrOverlayVisible = visible
        briefingOverlayRevision &+= 1
    }

    /// Updates `briefingOverlayVisible` (route NOTAMs/UAS clutter) without hiding TFRs, and bumps revision.
    public func setBriefingOverlayVisible(_ visible: Bool) {
        guard briefingOverlayVisible != visible else { return }
        briefingOverlayVisible = visible
        briefingOverlayRevision &+= 1
    }

    /// Pulses an individual item inside a clustered North-Up tour stop without moving the camera.
    public func pulseBriefingSubItem(_ id: String?) {
        guard briefingSubSelectedItemId != id else { return }
        briefingSubSelectedItemId = id
        briefingOverlayRevision &+= 1
    }

    /// Clears the active briefing and removes hazard overlays from the moving map.
    public func clearActiveBriefing() {
        supersedeBriefingFetch()
        cancelBriefingPdf()
        briefingTourTask?.cancel()
        briefingTourTask = nil
        briefingSelectedItemId = nil
        briefingSubSelectedItemId = nil
        activeBriefing = nil
        activeBriefingTour = nil
        briefingProjectedItems = []
        briefingPromptBundle = nil
        briefingTourStopIndex = 0
        isBriefingTourExpanded = false
        isBriefingTourAutoPlaying = false
        isGeneratingBriefingTour = false
        briefingAssistantMessages = []
        isBriefingAssistantThinking = false
        briefingErrorMessage = nil
        briefingNeedsLeidosVendorAuth = false
        briefingOverlayRevision &+= 1
    }

    /// Installs a briefing received externally (for example from Siri / AppIntents).
    public func applyExternalBriefing(_ bundle: LeidosBriefingBundle) {
        supersedeBriefingFetch()
        cancelBriefingPdf()
        activeBriefing = bundle
        briefingErrorMessage = nil
        briefingNeedsLeidosVendorAuth = false
        briefingOverlayVisible = true
        installBriefingTour(for: bundle, generation: briefingFetchGeneration)
        briefingOverlayRevision &+= 1
        bindBriefingToActiveFlight(briefingId: bundle.id.uuidString.lowercased())
        archiveBriefingIntoNotices(bundle)
    }

    /// Builds a validated Leidos route briefing draft from the active `flightPlanWaypoints`.
    public func buildCurrentRouteBriefingDraft() -> CurrentRouteBriefingDraft? {
        guard let components = activeBriefingRouteComponents() else {
            return nil
        }

        let speedKt = max(Int(plannedCruiseKtas.rounded()), 45)
        let durationIso = CurrentRouteBriefingDraft.flightDurationIso(distanceNm: totalFlightPlanDistanceNm, speedKt: speedKt)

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
        // Each request takes a generation; only the newest one may install its result or clear
        // the in-flight flag (Re-brief, Siri and the Brief button can overlap).
        briefingFetchGeneration &+= 1
        let generation = briefingFetchGeneration
        isFetchingBriefing = true
        briefingErrorMessage = nil
        briefingNeedsLeidosVendorAuth = false
        defer {
            if generation == briefingFetchGeneration { isFetchingBriefing = false }
        }

        do {
            let client = LeidosBriefingClient()
            let plan = try makePlan(briefingSettings)
            let authorizer = try briefingSettingsStore.makeAuthorizer(for: briefingSettings)
            let router = makeBriefingBackendRouter()
            Task { await router.prewarm() }
            let bundle = try await client.fetchNgb(plan, authorizer: authorizer)
            guard generation == briefingFetchGeneration else { return nil }
            cancelBriefingPdf()
            briefingSelectedItemId = nil
            activeBriefing = bundle
            briefingOverlayVisible = true
            installBriefingTour(for: bundle, generation: generation)
            briefingOverlayRevision &+= 1
            bindBriefingToActiveFlight(briefingId: bundle.id.uuidString.lowercased())
            _ = ingestLeidosBriefingWeather(bundle)
            archiveBriefingIntoNotices(bundle)
            startBriefingPdf(plan: plan, bundleId: bundle.id, client: client, authorizer: authorizer)
            return bundle
        } catch let err as BriefingClientError {
            guard generation == briefingFetchGeneration else { return nil }
            if case .pilotVendorNotAuthorized = err {
                briefingNeedsLeidosVendorAuth = true
            }
            if err == .signInRequired {
                NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
            }
            briefingErrorMessage = err.localizedDescription
            return nil
        } catch {
            guard generation == briefingFetchGeneration else { return nil }
            if let oidc = error as? OidcError, oidc == .notSignedIn {
                // The refresh token died (expired or revoked): sign in again.
                briefingErrorMessage = BriefingClientError.signInRequired.localizedDescription
                NotificationCenter.default.post(name: .briefingSignInRequired, object: nil)
                return nil
            }
            briefingErrorMessage = error.localizedDescription
            return nil
        }
    }

    private func startBriefingPdf(
        plan: LeidosBriefingClient.BriefingRequestPlan,
        bundleId: UUID,
        client: LeidosBriefingClient,
        authorizer: any RelayAuthorizationProvider
    ) {
        isFetchingBriefingPdf = true
        briefingPdfErrorMessage = nil
        briefingPdfRetry = (plan, bundleId)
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
                if let updated = self.activeBriefing?.withPdfData(data) {
                    self.activeBriefing = updated
                    self.archiveBriefingIntoNotices(updated)
                }
            case .failure(let error):
                self.briefingPdfErrorMessage = error.localizedDescription
            }
        }
    }

    /// Downloads the PDF again for the active briefing after a failure (timeout, 429, …).
    public func retryBriefingPdf() {
        guard !isFetchingBriefingPdf, let (plan, bundleId) = briefingPdfRetry,
              activeBriefing?.id == bundleId, activeBriefing?.pdfData == nil else { return }
        do {
            let authorizer = try briefingSettingsStore.makeAuthorizer(for: briefingSettings)
            startBriefingPdf(plan: plan, bundleId: bundleId, client: LeidosBriefingClient(), authorizer: authorizer)
        } catch {
            briefingPdfErrorMessage = error.localizedDescription
        }
    }

    /// A pending fetch no longer applies (Clear, or a briefing arrived from elsewhere).
    private func supersedeBriefingFetch() {
        briefingFetchGeneration &+= 1
        isFetchingBriefing = false
    }

    private func cancelBriefingPdf() {
        briefingPdfTask?.cancel()
        briefingPdfTask = nil
        isFetchingBriefingPdf = false
        briefingPdfErrorMessage = nil
    }

    /// Emits RFC 7946 GeoJSON for active Leidos briefing hazards & TFRs (`MaplibreMetalView`).
    /// ForeFlight-style separation: closing the route briefing overlay never suppresses active TFRs.
    public func briefingHazardsGeoJson() -> String {
        guard primaryBody == .earth,
              (tfrOverlayVisible || briefingOverlayVisible),
              let bundle = activeBriefing else {
            return BriefingGeoJsonBuilder.emptyFeatureCollection
        }
        var effectiveGroups = Set<BriefingFilterGroup>()
        if tfrOverlayVisible {
            effectiveGroups.insert(.tfr)
        }
        if briefingOverlayVisible {
            for g in briefingVisibleCategories where g != .tfr {
                effectiveGroups.insert(g)
            }
        }
        guard !effectiveGroups.isEmpty else {
            return BriefingGeoJsonBuilder.emptyFeatureCollection
        }
        var selectedIds = Set<String>()
        if let selected = briefingSelectedItemId {
            selectedIds.insert(selected)
        }
        if isBriefingTourExpanded, let stop = activeBriefingTourStop {
            selectedIds.formUnion(stop.itemIds)
        }
        var anchoredCoords: [String: (Double, Double)] = [:]
        for p in briefingProjectedItems {
            if let anchor = p.anchor {
                anchoredCoords[p.item.id] = (anchor.latitudeDeg, anchor.longitudeDeg)
            }
        }
        return BriefingGeoJsonBuilder.buildGeoJson(
            items: briefingMapItems(bundle.attentionItems, selected: selectedIds),
            visibleGroups: effectiveGroups,
            itemFilters: briefingItemFilters,
            selectedItemIds: selectedIds,
            subSelectedItemId: briefingSubSelectedItemId,
            runwayClosures: briefingRunwayClosureLines(bundle),
            anchoredCoords: anchoredCoords.isEmpty ? nil : anchoredCoords
        )
    }

    // MARK: - Guided Tour & Interactive Q&A

    /// Currently active tour stop if available.
    public var activeBriefingTourStop: BriefingTourStop? {
        guard let tour = activeBriefingTour,
              briefingTourStopIndex >= 0,
              briefingTourStopIndex < tour.stops.count else {
            return nil
        }
        return tour.stops[briefingTourStopIndex]
    }

    /// Saves external/local OpenAI-compatible LLM endpoint settings.
    public func saveBriefingExternalLLMConfig(_ updated: BriefingExternalLLMConfig) {
        briefingExternalLLMConfig = updated
        externalBriefingStore.save(updated)
    }

    /// Selects a specific guided tour stop and highlights its items on the map.
    public func selectBriefingTourStop(index: Int) {
        guard let tour = activeBriefingTour, !tour.stops.isEmpty else { return }
        let clamped = min(max(index, 0), tour.stops.count - 1)
        briefingTourStopIndex = clamped
        isBriefingTourExpanded = true
        briefingSelectedItemId = tour.stops[clamped].itemIds.first
        briefingSubSelectedItemId = tour.stops[clamped].itemIds.count > 1
            ? tour.stops[clamped].itemIds.first
            : nil
        briefingOverlayRevision &+= 1
    }

    /// Moves forward or backward by `delta` stops (wrapping around the tour).
    public func advanceBriefingTour(delta: Int) {
        guard let tour = activeBriefingTour, !tour.stops.isEmpty else { return }
        let count = tour.stops.count
        let next = ((briefingTourStopIndex + delta) % count + count) % count
        selectBriefingTourStop(index: next)
    }

    /// Cycles the active sub-item within a multi-item clustered stop (`↑` / `↓`) without moving the camera.
    public func cycleBriefingSubItem(delta: Int) {
        guard let stop = activeBriefingTourStop, stop.itemIds.count > 1 else { return }
        let count = stop.itemIds.count
        let currentIdx = briefingSubSelectedItemId.flatMap { stop.itemIds.firstIndex(of: $0) } ?? 0
        let nextIdx = ((currentIdx + delta) % count + count) % count
        let nextId = stop.itemIds[nextIdx]
        pulseBriefingSubItem(nextId)
        briefingSelectedItemId = nextId
    }

    /// Returns Rust-projected & decoded details for a specific briefing item ID.
    public func projectedBriefingItem(for itemId: String) -> BriefingProjectedItem? {
        briefingProjectedItems.first { $0.item.id == itemId }
    }

    /// Returns deterministic runway adequacy assessment for a key airport code (`KEWR` == `EWR`), if computed.
    public func briefingRunwayAdequacy(for airportCode: String) -> BriefingRunwayAdequacy? {
        let up = airportCode.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        guard !up.isEmpty else { return nil }
        return briefingPromptBundle?.runwayAdequacy.first { entry in
            let cand = entry.airport.uppercased()
            return cand == up || "K" + cand == up || cand == "K" + up
        }
    }

    /// Plain-English spoken narration phrase for a guided tour stop (`AVSpeechSynthesizer`).
    public func briefingSpeechText(for stop: BriefingTourStop) -> String {
        let sev = stop.maxSeverity.rawValue.uppercased()
        return "\(stop.phase.shortTag). \(sev). \(stop.title). \(stop.pilotTakeaway)"
    }

    /// Asks the interactive Briefing Copilot a question using tool-calling LLMs or Rust deterministic Q&A.
    @discardableResult
    public func askBriefingAssistant(
        _ rawQuestion: String,
        focusedItem: BriefingAttentionItem? = nil
    ) async -> BriefingAssistantResponse? {
        let question = rawQuestion.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !question.isEmpty, activeBriefing != nil else { return nil }

        briefingAssistantMessages.append(
            BriefingAssistantMessage(role: .pilot, text: question)
        )
        isBriefingAssistantThinking = true
        defer { isBriefingAssistantThinking = false }

        guard let bundle = activeBriefing else { return nil }
        let title = bundle.kind.displayTitle
        let promptBundle = briefingPromptBundle ?? BriefingPlanPromptBundle(
            briefingId: bundle.id.uuidString.lowercased(),
            systemInstructions: "",
            userPrompt: "",
            shortKeys: [],
            keyMappings: [],
            jsonSchemaData: Data("{}".utf8),
            fallbackTour: BriefingFlightTour(
                briefingId: bundle.id.uuidString.lowercased(),
                provenance: .deterministic,
                overallBriefing: bundle.digest.headline,
                stops: [],
                fallbackReason: nil
            )
        )
        let projected = briefingProjectedItems
        let handle = sessionHandle
        let bridge = BriefingToolBridge.rustBacked(
            projected: projected,
            keyMappings: promptBundle.keyMappings,
            sessionProvider: {
                handle.withSession { $0 }
            }
        )
        let modelQuestion: String
        if let focusedItem {
            let decoded = projectedBriefingItem(for: focusedItem.id)?.decodedText ?? focusedItem.plainText
            let raw = decoded.trimmingCharacters(in: .whitespacesAndNewlines)
            let summary = raw.isEmpty ? focusedItem.summary : raw
            let clipped = String(summary.prefix(240))
            modelQuestion = "Regarding \(focusedItem.id) (\(focusedItem.code) \(focusedItem.title)): \(clipped) — Question: \(question)"
        } else {
            modelQuestion = question
        }
        let router = makeBriefingBackendRouter()
        let response = await router.answerQuestion(
            question: modelQuestion,
            promptBundle: promptBundle,
            projected: projected,
            toolBridge: bridge,
            sessionPtrProvider: { handle.withSession { $0 } }
        )

        briefingAssistantMessages.append(
            BriefingAssistantMessage(
                role: .assistant,
                text: response.answerText,
                provenance: response.provenance,
                focusedItemId: response.focusedItemId,
                citedItemIds: response.citedItemIds
            )
        )

        if let focusedId = response.focusedItemId {
            briefingSelectedItemId = focusedId
            if let stopIdx = activeBriefingTour?.stops.firstIndex(where: { $0.itemIds.contains(focusedId) }) {
                briefingTourStopIndex = stopIdx
            }
            briefingOverlayRevision &+= 1
        } else if !title.isEmpty {
            briefingOverlayRevision &+= 1
        }
        return response
    }

    func makeBriefingBackendRouter() -> BriefingBackendRouter {
        let extConfig = briefingExternalLLMConfig
        return BriefingBackendRouter(
            externalBackendProvider: {
                guard extConfig.isConfigured else { return nil }
                return OpenAICompatibleBriefingBackend(config: extConfig)
            }
        )
    }

    private func installBriefingTour(for bundle: LeidosBriefingBundle, generation: UInt64) {
        briefingTourTask?.cancel()
        let route = flightPlanWaypoints.map {
            BriefingRouteWaypoint(ident: $0.ident, latitudeDeg: $0.latitudeDeg, longitudeDeg: $0.longitudeDeg)
        }
        let cruiseAlt = plannedCruiseAltitudeFt > 0 ? plannedCruiseAltitudeFt : nil
        let briefingId = bundle.id.uuidString.lowercased()
        let title = bundle.kind.displayTitle
        let keyAirports = bundle.kind.keyAirports

        let planned = sessionHandle.withSession { ptr in
            BriefingRustBridge.planTourBundle(
                briefingId: briefingId,
                title: title,
                items: bundle.attentionItems,
                route: route,
                keyAirports: keyAirports,
                cruiseAltitudeFt: cruiseAlt,
                maxCandidates: 24,
                sessionPtr: ptr
            )
        } ?? BriefingRustBridge.planTourBundle(
            briefingId: briefingId,
            title: title,
            items: bundle.attentionItems,
            route: route,
            keyAirports: keyAirports,
            cruiseAltitudeFt: cruiseAlt,
            maxCandidates: 24,
            sessionPtr: nil
        )

        guard let planned else { return }
        briefingProjectedItems = planned.projected
        briefingPromptBundle = planned.promptBundle
        activeBriefingTour = planned.promptBundle.fallbackTour
        briefingTourStopIndex = 0
        isBriefingTourExpanded = !planned.promptBundle.fallbackTour.stops.isEmpty
        briefingSelectedItemId = planned.promptBundle.fallbackTour.stops.first?.itemIds.first
        briefingSubSelectedItemId = planned.promptBundle.fallbackTour.stops.first.flatMap {
            $0.itemIds.count > 1 ? $0.itemIds.first : nil
        }
        briefingAssistantMessages = []

        let router = makeBriefingBackendRouter()
        isGeneratingBriefingTour = true
        briefingTourTask = Task { [weak self] in
            let upgraded = await router.generateValidatedTour(
                title: title,
                promptBundle: planned.promptBundle,
                projected: planned.projected
            )
            guard let self,
                  !Task.isCancelled,
                  self.briefingFetchGeneration == generation,
                  self.activeBriefing?.id == bundle.id else {
                return
            }
            self.isGeneratingBriefingTour = false
            self.activeBriefingTour = upgraded
            if !upgraded.stops.isEmpty {
                self.briefingTourStopIndex = min(self.briefingTourStopIndex, upgraded.stops.count - 1)
                self.briefingSelectedItemId = self.activeBriefingTourStop?.itemIds.first
                self.briefingSubSelectedItemId = self.activeBriefingTourStop.flatMap {
                    $0.itemIds.count > 1 ? $0.itemIds.first : nil
                }
            }
            self.briefingOverlayRevision &+= 1
        }
    }

    /// Runway closures in force at the planned departure time, placed on surveyed runways.
    /// Closures whose runway is not in the airport database are listed in the panel only.
    func briefingRunwayClosureLines(_ bundle: LeidosBriefingBundle) -> [BriefingRunwayClosureLine] {
        let iso = ISO8601DateFormatter()
        let departure = iso.date(from: bundle.departureInstantUtc) ?? bundle.fetchedAt
        return sessionHandle.withSession { session in
            BriefingRustBridge.runwayClosureLines(
                items: bundle.attentionItems,
                departure: departure,
                showAll: briefingShowAllRunwayClosures,
                sessionPtr: session
            )
        } ?? []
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
                routeString: components.routeString,
                distanceNm: totalFlightPlanDistanceNm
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

public extension Notification.Name {
    /// A briefing or flight plan filing action needs a passkey / OIDC sign-in first (none yet, or the session expired).
    static let briefingSignInRequired = Notification.Name("briefingSignInRequired")
    /// Fired when the OIDC signed-in account or cached claims change.
    static let oidcSessionDidChange = Notification.Name("oidcSessionDidChange")
}
