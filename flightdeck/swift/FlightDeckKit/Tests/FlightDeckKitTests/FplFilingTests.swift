import Foundation
import Testing
@testable import FlightDeckAuth
@testable import FlightDeckKit

@Suite("ICAO Flight Plan Filing, Store & FFI Bridge")
struct FplFilingTests {
    private func makeTempStoreDir() throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("fpl-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    @Test("Pilot & Vehicle headless ViewModels validate H-01, A-02/A-03 MEL, B-03 ZZZZ, H-04 color")
    func pilotAndVehicleEditorRoundtrips() throws {
        var pilotState = try FplBridge.pilotEditorInit(PilotProfile(userId: "alice"))
        #expect(!pilotState.canSave)
        #expect(pilotState.issues.contains { $0.field == .pilotName })
        #expect(pilotState.issues.contains { $0.field == .pilotPhone })
        #expect(pilotState.issues.contains { $0.field == .pilotHomeBase })

        pilotState = try FplBridge.pilotEditorReduce(pilotState, action: .setFullName("Jane Pilot"))
        pilotState = try FplBridge.pilotEditorReduce(pilotState, action: .setPhone("555-0199"))
        pilotState = try FplBridge.pilotEditorReduce(pilotState, action: .setHomeBase("N51"))
        pilotState = try FplBridge.pilotEditorReduce(pilotState, action: .setTimezone(offsetMinutes: -300, label: "EST"))
        #expect(pilotState.canSave)
        #expect(pilotState.pilotDataPreview.contains("Jane Pilot"))
        #expect(pilotState.pilotDataPreview.contains("BASE N51"))

        let baseVehicle = UserVehicle(
            id: "v1",
            ownerUserId: "alice",
            displayName: "Experimental",
            isDefault: true,
            identity: VehicleIdentity(registration: "N998EX")
        )
        var vState = try FplBridge.vehicleEditorInit(baseVehicle)
        #expect(!vState.canSave) // Missing color (H-04)

        vState = try FplBridge.vehicleEditorReduce(
            vState,
            action: .setAircraftType(code: "ZZZZ", typDescription: nil, autoWake: false)
        )
        #expect(vState.requiresTypDescription)
        #expect(vState.issues.contains { $0.field == .field18Typ })

        vState = try FplBridge.vehicleEditorReduce(
            vState,
            action: .setAircraftType(code: "ZZZZ", typDescription: "VANS RV8", autoWake: false)
        )
        vState = try FplBridge.vehicleEditorReduce(
            vState,
            action: .setComNavCode(code: .D, installed: true, serviceable: true)
        )
        vState = try FplBridge.vehicleEditorReduce(
            vState,
            action: .setComNavCode(code: .G, installed: true, serviceable: false) // MEL inop -> omitted
        )
        vState = try FplBridge.vehicleEditorReduce(
            vState,
            action: .setTransponder(EquipmentToggle(code: .C, serviceable: true))
        )
        vState = try FplBridge.vehicleEditorReduce(
            vState,
            action: .setAdsbUat(EquipmentToggle(code: .U1, serviceable: true))
        )
        vState = try FplBridge.vehicleEditorReduce(vState, action: .setColorAndMarkings("RED:WHITE"))
        #expect(vState.canSave)
        #expect(vState.encoded10aPreview == "SD")
        #expect(vState.encoded10bPreview == "CU1")
    }

    @Test("ICAO vehicle code catalog covers all enum codes with non-empty docs")
    func vehicleCodeCatalogCoversAllCodes() throws {
        let catalog = try FplBridge.vehicleCodeCatalog()
        #expect(catalog.wakeTurbulence.count == WakeTurbulenceCategory.allCases.count)
        #expect(catalog.comNav.count == ComNavCode.allCases.count)
        #expect(catalog.transponder.count == TransponderCode.allCases.count)
        #expect(catalog.adsb1090.count == Adsb1090Code.allCases.count)
        #expect(catalog.adsbUat.count == AdsbUatCode.allCases.count)

        for w in WakeTurbulenceCategory.allCases {
            let doc = try #require(catalog.wakeDoc(for: w))
            #expect(!doc.title.isEmpty && !doc.detail.isEmpty)
        }
        for c in ComNavCode.allCases {
            let doc = try #require(catalog.comNavDoc(for: c))
            #expect(!doc.title.isEmpty && !doc.detail.isEmpty)
        }
        for t in TransponderCode.allCases {
            let doc = try #require(catalog.transponderDoc(for: t))
            #expect(!doc.title.isEmpty && !doc.detail.isEmpty)
        }
        for b in Adsb1090Code.allCases {
            let doc = try #require(catalog.adsb1090Doc(for: b))
            #expect(!doc.title.isEmpty && !doc.detail.isEmpty)
        }
        for u in AdsbUatCode.allCases {
            let doc = try #require(catalog.adsbUatDoc(for: u))
            #expect(!doc.title.isEmpty && !doc.detail.isEmpty)
        }
        #expect(catalog.surveillanceNil.code == "N")
        #expect(!catalog.fieldGuides.isEmpty)
    }

    @Test("FlightPlanForm, lifecycle transition C-18 lock, per-user store & F-03 removal guard")
    func planFormLifecycleAndStore() throws {
        let dir = try makeTempStoreDir()
        defer { try? FileManager.default.removeItem(at: dir) }

        var pilot = PilotProfile(
            userId: "pilot-1",
            contact: PilotContact(fullName: "Alice Aviator", phone: "555-1234", homeBase: "KDOV")
        )
        pilot.preferredTzOffsetMinutes = -300
        pilot.preferredTzLabel = "EST"
        try FplBridge.savePilotProfile(baseDir: dir.path, profile: pilot)

        let vehicle = UserVehicle(
            id: "ac-1",
            ownerUserId: "pilot-1",
            displayName: "C172",
            isDefault: true,
            identity: VehicleIdentity(registration: "N172SP", icao24Hex: "A1B2C3"),
            sar: SurvivalAndAppearance(colorAndMarkings: "WHITE:BLUE")
        )
        _ = try FplBridge.upsertVehicle(baseDir: dir.path, vehicle: vehicle)

        let now: Int64 = 1_780_000_000
        let draft = try FplBridge.draftFromProfile(
            planId: "plan-1",
            userId: "pilot-1",
            vehicle: vehicle,
            pilot: pilot,
            nowUnix: now
        )
        #expect(draft.plan.departure == nil) // A-15: no silent default

        var form = try FplBridge.planFormInit(
            record: draft,
            authGate: .authenticated(userId: "pilot-1", expiresAtUnix: now + 3600),
            nowUnix: now
        )
        #expect(form.canEditFlightRules)
        #expect(form.authBlockedReason == nil)

        form = try FplBridge.planFormReduce(form, action: .setDeparture("AFIL"), nowUnix: now)
        #expect(form.requiresDepField18)
        form = try FplBridge.planFormReduce(form, action: .setField18Subfield(tag: "DEP/", value: "4035N07425W"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .setDestination("N51"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .applyMinutesFromNow(minutes: 45, tzOffsetMinutes: -300, tzLabel: "EST"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .setRoute("DCT"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .setTotalEet("0115"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .setPersonsOnBoard("2"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .appendField18Rmk("STUDENT SOLO"), nowUnix: now)
        form = try FplBridge.planFormReduce(form, action: .setSupplementalRemarks("GATE ACCESS 4421"), nowUnix: now)

        #expect(form.encodedField18.contains("RMK/STUDENT SOLO"))
        #expect(!form.encodedField18.contains("GATE ACCESS")) // G-01 separation

        let fileCap = try #require(form.capabilities.first { $0.action == "file" })
        #expect(fileCap.enabled)

        // File -> PROPOSED, verify F-03 blocks deletion & C-18 locks VFR/IFR switch
        let filed = try FplBridge.applyLifecycle(
            record: form.record,
            action: .file(providerPlanId: "FP-9001", beaconCode: "1205"),
            nowUnix: now
        )
        try FplBridge.upsertPlan(baseDir: dir.path, record: filed)

        let listView = try FplBridge.planListView(plans: [filed], nowUnix: now)
        #expect(listView.items.count == 1)
        #expect(listView.items[0].statusBadge == .proposed)
        #expect(listView.items[0].beaconCode == "1205")
        #expect(!listView.items[0].canRemove)

        #expect(throws: FplBridgeError.self) {
            try FplBridge.removePlanGuarded(baseDir: dir.path, userId: "pilot-1", planId: "plan-1")
        }

        let filedForm = try FplBridge.planFormInit(
            record: filed,
            authGate: .authenticated(userId: "pilot-1", expiresAtUnix: now + 3600),
            nowUnix: now
        )
        #expect(!filedForm.canEditFlightRules)
        let afterRulesAttempt = try FplBridge.planFormReduce(filedForm, action: .setFlightRules(.ifr), nowUnix: now)
        #expect(afterRulesAttempt.record.plan.flightRules == .vfr) // C-18 locked!

        // Cancel -> CANCELLED, now removable per F-04
        let cancelled = try FplBridge.applyLifecycle(record: filed, action: .cancel, nowUnix: now + 60)
        try FplBridge.upsertPlan(baseDir: dir.path, record: cancelled)
        let removed = try FplBridge.removePlanGuarded(baseDir: dir.path, userId: "pilot-1", planId: "plan-1")
        #expect(removed)
    }

    @Test("H-03 Auth gate blocks signed-out & expired sessions cleanly")
    func authGateEnforced() throws {
        let suiteName = "FplFilingTests.auth.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let store = BriefingSettingsStore(defaults: defaults, settingsKey: "test.settings", useKeychain: false)

        #expect(store.currentAuthState() == .signedOut)
        #expect(!store.filingAuthStatus().isAuthenticated)
        #expect(throws: BriefingClientError.signInRequired) {
            _ = try store.makeOidcFilingAuthorizer()
        }

        let expiredGate = AuthSessionGate.authenticated(userId: "alice", expiresAtUnix: 100)
        let form = try FplBridge.planFormInit(
            record: FlightPlanRecord(
                id: "p1",
                ownerUserId: "alice",
                aircraftId: "v1",
                linkedNavRouteId: nil,
                plan: try FplBridge.draftFromProfile(
                    planId: "p1",
                    userId: "alice",
                    vehicle: UserVehicle(
                        id: "v1",
                        ownerUserId: "alice",
                        displayName: "C172",
                        isDefault: true,
                        identity: VehicleIdentity(registration: "N172SP")
                    ),
                    pilot: PilotProfile(userId: "alice"),
                    nowUnix: 500
                ).plan,
                filing: .draft,
                createdAtUnix: 500,
                updatedAtUnix: 500
            ),
            authGate: expiredGate,
            nowUnix: 500
        )
        #expect(form.authBlockedReason != nil)
        #expect(form.capabilities.allSatisfy { !$0.enabled })
    }

    @Test("FlightDeckController migrates legacy fleet into per-user Rust JsonDirStore")
    @MainActor
    func controllerMigratesLegacyFleetAndConnextRoundtrip() throws {
        let dir = try makeTempStoreDir()
        defer { try? FileManager.default.removeItem(at: dir) }

        let suiteName = "FplFilingTests.ctrl.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let fleetStore = AircraftFleetStore(defaults: defaults, storageKey: "test.fleet")
        let settingsStore = BriefingSettingsStore(defaults: defaults, settingsKey: "test.settings", useKeychain: false)
        let snapStore = RouteSnapshotStore(defaults: defaults, storageKey: "test.snap")

        let controller = FlightDeckController(
            body: .earthWgs84Egm96,
            fleetStore: fleetStore,
            briefingSettingsStore: settingsStore,
            routeSnapshotStore: snapStore,
            fplStoreBaseDir: dir.path
        )

        #expect(!controller.userVehicles.isEmpty)
        #expect(controller.userVehicles.contains { $0.identity.registration == "N172SP" })

        let encoded = try FplBridge.connextEncodeFpn(
            mode: "enrouteFixesOnly",
            waypoints: [
                EncodeFpnWaypointDto(
                    ident: "KEWR",
                    latitudeDeg: 40.6895,
                    longitudeDeg: -74.1745,
                    isAirport: true,
                    isCifp: false,
                    airwayOrProcedureTag: ""
                ),
                EncodeFpnWaypointDto(
                    ident: "N51",
                    latitudeDeg: 40.5829,
                    longitudeDeg: -74.7364,
                    isAirport: true,
                    isCifp: false,
                    airwayOrProcedureTag: ""
                ),
            ],
            departureProcedure: nil,
            arrivalProcedure: nil,
            approachProcedure: nil
        )
        #expect(encoded.fpnBody.hasPrefix("FPN/RI:F:KEWR,"))
        let decoded = try FplBridge.connextDecodeFpn(encoded.fpnBody)
        #expect(decoded.waypoints.map(\.ident) == ["KEWR", "N51"])
    }

    @Test("OidcJwtDecoder and OidcAccountIdentityStore enforce email_verified, preserve preferred_username for display, and isolate issuers")
    func oidcJwtAndCrossIssuerIsolation() throws {
        func makeJwt(_ json: String) -> String {
            let b64 = Data(json.utf8)
                .base64EncodedString()
                .replacingOccurrences(of: "+", with: "-")
                .replacingOccurrences(of: "/", with: "_")
                .replacingOccurrences(of: "=", with: "")
            return "eyJhbGciOiJFZERTQSJ9.\(b64).c2ln"
        }

        // 1. Verified email + preferred_username -> verified email wins and populates email
        let verifiedClaims = try #require(
            OidcJwtDecoder.decodeClaims(
                from: makeJwt(#"{"sub":"pilot-sub-42","email":"pilot@example.com","email_verified":true,"preferred_username":"cptpilot","iss":"https://auth1.example.test/auth/v1/","exp":1900000000}"#),
                fallbackIssuer: "https://fallback.test/"
            )
        )
        #expect(verifiedClaims.subject == "pilot-sub-42")
        #expect(verifiedClaims.email == "pilot@example.com")
        #expect(verifiedClaims.emailVerified == true)
        #expect(verifiedClaims.preferredUsername == "cptpilot")
        #expect(verifiedClaims.displayLabel == "pilot@example.com")
        #expect(verifiedClaims.issuer == "https://auth1.example.test/auth/v1/")
        #expect(verifiedClaims.expiresAtUnix == 1_900_000_000)

        // 2. Email present but unverified (false / omitted / non-bool) -> email nil, display falls back
        for payload in [
            #"{"sub":"u1","email":"unverified@example.com","email_verified":false,"preferred_username":"nick"}"#,
            #"{"sub":"u1","email":"unverified@example.com","preferred_username":"nick"}"#,
            #"{"sub":"u1","email":"unverified@example.com","email_verified":1,"preferred_username":"nick"}"#,
        ] {
            let unverified = try #require(OidcJwtDecoder.decodeClaims(from: makeJwt(payload), fallbackIssuer: "https://fallback.test/"))
            #expect(unverified.email == nil)
            #expect(unverified.preferredUsername == "nick")
            #expect(unverified.displayLabel == "nick")
        }

        // 3. preferred_username only (no email) -> never masquerades as email
        let prefOnly = try #require(
            OidcJwtDecoder.decodeClaims(
                from: makeJwt(#"{"sub":"u2","preferred_username":"fo-only"}"#),
                fallbackIssuer: "https://fallback.test/"
            )
        )
        #expect(prefOnly.email == nil)
        #expect(prefOnly.preferredUsername == "fo-only")
        #expect(prefOnly.displayLabel == "fo-only")

        // 4. sub only -> display falls back to subject
        let subOnly = try #require(
            OidcJwtDecoder.decodeClaims(
                from: makeJwt(#"{"sub":"sub-only-99"}"#),
                fallbackIssuer: "https://fallback.test/"
            )
        )
        #expect(subOnly.email == nil)
        #expect(subOnly.preferredUsername == nil)
        #expect(subOnly.displayLabel == "sub-only-99")

        // 5. Legacy Keychain JSON (before emailVerified/preferredUsername existed) still decodes
        let legacyJson = #"{"subject":"old-sub","email":"old@example.com","issuer":"https://legacy.test"}"#
        let decodedLegacy = try JSONDecoder().decode(OidcIdentityClaims.self, from: Data(legacyJson.utf8))
        #expect(decodedLegacy.subject == "old-sub")
        #expect(decodedLegacy.email == "old@example.com")
        #expect(decodedLegacy.emailVerified == nil)
        #expect(decodedLegacy.preferredUsername == nil)
        #expect(decodedLegacy.displayLabel == "old@example.com")

        #expect(OidcJwtDecoder.decodeClaims(from: "not-a-jwt", fallbackIssuer: "x") == nil)

        let suiteName = "FplFilingTests.oidcStore.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let store = OidcAccountIdentityStore(defaults: defaults, useKeychain: false)
        let s1 = OidcSettings(
            issuer: URL(string: "https://staging.example.test/auth/v1/")!,
            clientId: "flightdeck-ipad",
            redirectUri: URL(string: "flightdeck://oauth/callback")!
        )
        let s2 = OidcSettings(
            issuer: URL(string: "https://prod.example.test/auth/v1/")!,
            clientId: "flightdeck-ipad",
            redirectUri: URL(string: "flightdeck://oauth/callback")!
        )
        store.save(OidcIdentityClaims(subject: "sub-staging", email: "s@test", emailVerified: true, issuer: s1.issuer.absoluteString), for: s1)
        store.save(OidcIdentityClaims(subject: "sub-prod", email: "p@test", emailVerified: true, issuer: s2.issuer.absoluteString), for: s2)
        #expect(store.load(for: s1)?.subject == "sub-staging")
        #expect(store.load(for: s2)?.subject == "sub-prod")
        store.clear(for: s1)
        #expect(store.load(for: s1) == nil)
        #expect(store.load(for: s2)?.subject == "sub-prod")
    }

    @Test("Strict OIDC filing gate refuses unsigned state")
    @MainActor
    func strictOidcFilingGateBlocksDevTokenAndSignedOutController() async throws {
        let suiteName = "FplFilingTests.strictOidc.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: suiteName))
        defer { defaults.removePersistentDomain(forName: suiteName) }

        let settingsStore = BriefingSettingsStore(defaults: defaults, settingsKey: "test.settings", useKeychain: false)
        #expect(settingsStore.currentAuthState() == .signedOut)
        if case .oidcNotConfigured = settingsStore.filingAuthStatus() {
            // Expected: OIDC issuer not configured -> fail-closed
        } else {
            Issue.record("Expected .oidcNotConfigured when issuer is missing, got \(settingsStore.filingAuthStatus())")
        }
        #expect(settingsStore.authSessionGate() == .signedOut)

        let dir = try makeTempStoreDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let controller = FlightDeckController(
            body: .earthWgs84Egm96,
            fleetStore: AircraftFleetStore(defaults: defaults, storageKey: "test.fleet"),
            briefingSettingsStore: settingsStore,
            routeSnapshotStore: RouteSnapshotStore(defaults: defaults, storageKey: "test.snap"),
            fplStoreBaseDir: dir.path
        )
        let draft = try controller.createFlightPlanDraftFromActiveRoute(nowUnix: 1_780_000_000)
        do {
            _ = try await controller.applyFlightPlanLifecycle(
                record: draft,
                action: .file(providerPlanId: "", beaconCode: nil),
                nowUnix: 1_780_000_000
            )
            Issue.record("Expected filing to fail when OIDC is signed out / unconfigured")
        } catch let err as BriefingClientError {
            if case .authenticationRequired = err {
                // Expected fail-closed behavior
            } else {
                Issue.record("Expected authenticationRequired, got \(err)")
            }
        }
    }

    @Test("Sans-I/O protocol wire bridge enforces H-03, encodes envelopes, and merges external fetches")
    func sansIoWireProtocolBridgeRoundtrip() throws {
        let now: Int64 = 1_780_000_000
        let pilot = PilotProfile(
            userId: "pilot-wire",
            contact: PilotContact(fullName: "Wire Pilot", phone: "555-7777", homeBase: "KDOV")
        )
        let vehicle = UserVehicle(
            id: "v-wire",
            ownerUserId: "pilot-wire",
            displayName: "C172",
            isDefault: true,
            identity: VehicleIdentity(registration: "N172SP"),
            sar: SurvivalAndAppearance(colorAndMarkings: "WHITE:BLUE")
        )
        var draft = try FplBridge.draftFromProfile(
            planId: "wire-1",
            userId: "pilot-wire",
            vehicle: vehicle,
            pilot: pilot,
            nowUnix: now
        )
        draft.plan.departure = .airportIdentifier("N51")
        draft.plan.destination = .airportIdentifier("KDOV")
        draft.plan.departureSchedule = DepartureSchedule(departureUtcUnix: now + 1800, tzOffsetMinutes: 0, tzLabel: "UTC")
        draft.plan.routeRaw = "DCT"
        draft.plan.totalEet = DurationHm(totalMinutes: 60)
        draft.plan.supplementary.fuelEndurance = DurationHm(totalMinutes: 240)
        draft.plan.supplementary.personsOnBoard = "2"

        let fileCmd = FilingCommand.file(record: draft)
        do {
            _ = try FplBridge.prepareWireRequest(command: fileCmd, authGate: .signedOut, nowUnix: now)
            Issue.record("Expected signed-out prepareWireRequest to throw AuthError")
        } catch let FplBridgeError.rust(code, _) {
            #expect(code == "AuthError")
        }

        let authGate = AuthSessionGate.authenticated(userId: "pilot-wire", expiresAtUnix: now + 3600)
        let fileReq = try FplBridge.prepareWireRequest(command: fileCmd, authGate: authGate, nowUnix: now)
        #expect(fileReq.method == .post)
        #expect(fileReq.path == "v1/fpl/file")
        let bodyData = try #require(fileReq.bodyData)
        let fileBody = try #require((try JSONSerialization.jsonObject(with: bodyData)) as? [String: Any])
        let icao = try #require(fileBody["icaoFlightPlan"] as? [String: Any])
        #expect(icao["aircraftEquipment"] as? String == "SG")
        #expect(icao["surveillanceEquipment"] as? String == "C")
        #expect((icao["pilotData"] as? String)?.contains("Wire Pilot") == true)

        let filedJson = Data(#"{"kind":"filed","flightIdentifier":"FS-888","beaconCode":"4321","versionStamp":"20261215120000000"}"#.utf8)
        let filed = try FplBridge.applyWireResponse(record: draft, command: fileCmd, responseData: filedJson, nowUnix: now)
        if case let .filed(meta) = filed.filing {
            #expect(meta.providerPlanId == "FS-888")
            #expect(meta.beaconCode == "4321")
            #expect(meta.versionStamp == "20261215120000000")
        } else {
            Issue.record("Expected filed state after applyWireResponse")
        }

        let fetchCmd = FilingCommand.fetch(record: filed)
        let fetchReq = try FplBridge.prepareWireRequest(command: fetchCmd, authGate: authGate, nowUnix: now + 60)
        #expect(fetchReq.method == .get)
        #expect(fetchReq.path == "v1/fpl/plans/FS-888")
        #expect(fetchReq.bodyData == nil)

        var localEdited = filed
        localEdited.plan.supplementary.personsOnBoard = "3"
        var remotePlan = filed.plan
        remotePlan.routeRaw = "SBJ V3 MXE"
        let remotePayload: [String: Any] = [
            "kind": "fetched",
            "remotePlan": try JSONSerialization.jsonObject(with: JSONEncoder().encode(remotePlan)),
            "status": "PROPOSED",
            "atcControlled": false,
            "beaconCode": "4321",
            "serverVersion": 2,
            "alerts": []
        ]
        let remoteData = try JSONSerialization.data(withJSONObject: remotePayload)
        let synced = try FplBridge.applyWireResponse(record: localEdited, command: fetchCmd, responseData: remoteData, nowUnix: now + 120)
        #expect(synced.plan.routeRaw == "SBJ V3 MXE")
        #expect(synced.plan.supplementary.personsOnBoard == "3")
    }
}
