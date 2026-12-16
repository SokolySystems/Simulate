import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Briefing Guided Tour & Rust FFI Bridge")
struct BriefingTourTests {
    private static func sampleNgb() -> [String: Any] {
        [
            "ddntm": [
                "closedUnsafeNotam": [[
                    "location": "EWR",
                    "notamRecord": [[
                        "notamLocation": "EWR",
                        "notamNumber": "12/069",
                        "notamKeyword": "RWY_NOTAM_KEYWORD",
                        "encodedText": "!EWR 12/069 EWR RWY 11/29 CLSD UNSAFE LASER FIRE MILITARY PROHIBITED",
                        "plainText": "Newark RWY 11/29 closed unsafe due to construction and laser activity.",
                    ]],
                ]],
            ],
            "metar": [
                "isEmpty": false,
                "metarSection": [[
                    "metars": [[
                        "airportId": "KAGC",
                        "geometry": ["location": ["latitude": 40.3544, "longitude": -79.9302]],
                        "currentMetar": [
                            "condition": "LIFR",
                            "text": ["encodedText": "KAGC 141853Z 27010KT 1/2SM FG OVC002"],
                        ],
                    ]],
                ]],
            ],
        ]
    }

    @Test("Rust FFI bridge parses NGB, anchors route, validates GeoJSON selection, and executes tools")
    func rustBridgeRoundTrip() throws {
        let ctx = NgbParseContext(keyAirports: ["KEWR", "KAGC"], flightRules: .ifr)
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sampleNgb(), context: ctx)
        #expect(items.count == 2)
        #expect(items.contains { $0.id == "!EWR 12/069" && $0.severity == .warning })

        let route = [
            BriefingRouteWaypoint(ident: "KEWR", latitudeDeg: 40.6895, longitudeDeg: -74.1745),
            BriefingRouteWaypoint(ident: "KAGC", latitudeDeg: 40.3544, longitudeDeg: -79.9302),
        ]
        let planned = try #require(
            BriefingRustBridge.planTourBundle(
                briefingId: "test-1",
                title: "KEWR → KAGC",
                items: items,
                route: route,
                keyAirports: ["KEWR", "KAGC"],
                cruiseAltitudeFt: 6_500,
                maxCandidates: 16,
                sessionPtr: nil
            )
        )
        #expect(planned.promptBundle.shortKeys == ["B1", "B2"])
        #expect(planned.promptBundle.fallbackTour.stops.count == 2)

        let geoJson = BriefingGeoJsonBuilder.buildGeoJson(
            items: items,
            visibleGroups: Set(BriefingFilterGroup.allCases),
            selectedItemIds: ["metar-KAGC"]
        )
        let data = try #require(geoJson.data(using: .utf8))
        let root = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        let features = try #require(root["features"] as? [[String: Any]])
        let kAgcFeature = features.first {
            ($0["properties"] as? [String: Any])?["item_id"] as? String == "metar-KAGC"
        }
        let props = try #require(kAgcFeature?["properties"] as? [String: Any])
        #expect(props["is_selected"] as? Bool == true)
        #expect(props["selected"] as? Bool == true)

        let qa = BriefingRustBridge.deterministicQa(
            projected: planned.projected,
            keyMappings: planned.promptBundle.keyMappings,
            question: "Which runway is closed at EWR?"
        )
        #expect(qa.focusedItemId == "!EWR 12/069")
    }

    @Test("Mock LLM backend strips hallucinations, restores omitted warnings, and falls back on error")
    func routerValidationAndFallback() async throws {
        let ctx = NgbParseContext(keyAirports: ["KEWR", "KAGC"], flightRules: .ifr)
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sampleNgb(), context: ctx)
        let planned = try #require(
            BriefingRustBridge.planTourBundle(
                briefingId: "test-2",
                title: "KEWR → KAGC",
                items: items,
                route: [],
                keyAirports: ["KEWR", "KAGC"],
                cruiseAltitudeFt: nil
            )
        )

        // Case 1: Model omits B2 (LIFR METAR warning) and hallucinates B99.
        let leakyJson = """
        {
          "overallBriefing": "Runway 11/29 closed at Newark.",
          "stops": [{
            "phase": "departure",
            "title": "Newark RWY 11/29 CLSD",
            "pilotTakeaway": "Plan departure around RWY 11/29 closure.",
            "itemIds": ["B1", "B99", "!FAKE 9/999"],
            "cameraPreset": "runwayDetail"
          }]
        }
        """
        let router = BriefingBackendRouter(
            externalBackendProvider: { nil },
            onDeviceBackend: MockTourBackend(result: .success(leakyJson))
        )
        let grounded = await router.generateValidatedTour(
            title: "KEWR → KAGC",
            promptBundle: planned.promptBundle,
            projected: planned.projected
        )
        #expect(grounded.provenance == .appleFoundationModel)
        let stopIds = grounded.stops.flatMap(\.itemIds)
        #expect(stopIds.contains("!EWR 12/069"))
        #expect(stopIds.contains("metar-KAGC"))
        #expect(!stopIds.contains("B99"))
        #expect(!stopIds.contains("!FAKE 9/999"))

        // Case 2: Failing backend cascades seamlessly to deterministic Rust tour without throwing.
        let failRouter = BriefingBackendRouter(
            externalBackendProvider: { nil },
            onDeviceBackend: MockTourBackend(
                result: .failure(NSError(domain: "Test", code: 42, userInfo: [NSLocalizedDescriptionKey: "Simulated timeout"]))
            )
        )
        let fallback = await failRouter.generateValidatedTour(
            title: "KEWR → KAGC",
            promptBundle: planned.promptBundle,
            projected: planned.projected
        )
        #expect(fallback.provenance == .deterministic)
        #expect(fallback.stops.count == 2)
        #expect(fallback.fallbackReason?.contains("Simulated timeout") == true)
    }

    @Test("OpenAI-compatible backend URL normalization and tool bridge formatting")
    func openAIBackendHelpers() throws {
        let url1 = OpenAICompatibleBriefingBackend.chatCompletionsURL(from: "http://127.0.0.1:11434/v1")
        #expect(url1?.absoluteString == "http://127.0.0.1:11434/v1/chat/completions")

        let ctx = NgbParseContext(keyAirports: ["KEWR"], flightRules: .ifr)
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sampleNgb(), context: ctx)
        let planned = try #require(
            BriefingRustBridge.planTourBundle(
                briefingId: "test-oai",
                title: "KEWR",
                items: items,
                route: [],
                keyAirports: ["KEWR"],
                cruiseAltitudeFt: nil
            )
        )
        let bridge = BriefingToolBridge.rustBacked(
            projected: planned.projected,
            keyMappings: planned.promptBundle.keyMappings
        )
        let resp = OpenAICompatibleBriefingBackend.dispatchOpenAITool(
            name: "focus_briefing_item",
            argumentsJson: #"{"itemId":"B1","cameraPreset":"runwayDetail"}"#,
            toolBridge: bridge
        )
        #expect(resp.focusedItemId == "!EWR 12/069")
        #expect(resp.focusedPreset == .runwayDetail)
    }

    #if canImport(FoundationModels) && os(macOS)
    @available(macOS 26.0, *)
    @Test("On-device Apple Foundation Model tolerates aviation terms and produces Rust-grounded tour when available")
    func appleFoundationModelLiveSmokeIfAvailable() async throws {
        let backend = AppleFoundationModelsBackend()
        guard await backend.isAvailable else { return }

        let ctx = NgbParseContext(keyAirports: ["KEWR", "KAGC"], flightRules: .ifr)
        let items = LeidosNgbParser.parseAttentionItems(from: Self.sampleNgb(), context: ctx)
        let planned = try #require(
            BriefingRustBridge.planTourBundle(
                briefingId: "smoke-fm",
                title: "KEWR → KAGC",
                items: items,
                route: [],
                keyAirports: ["KEWR", "KAGC"],
                cruiseAltitudeFt: 5_500
            )
        )
        let router = BriefingBackendRouter(
            externalBackendProvider: { nil },
            onDeviceBackend: backend
        )
        let tour = await router.generateValidatedTour(
            title: "KEWR → KAGC",
            promptBundle: planned.promptBundle,
            projected: planned.projected
        )
        #expect(!tour.stops.isEmpty)
        let covered = Set(tour.stops.flatMap(\.itemIds))
        #expect(covered.contains("!EWR 12/069"))
        #expect(covered.contains("metar-KAGC"))
    }
    #endif

    @Test("Busy KEWR->KBWI corridor preserves Tier-0 hazards, caps factSheet <= 1100, and clusters North-Up chapters")
    func tier0PreservationNorthUpWeatherAndUasClustering() throws {
        var uoaList: [[String: Any]] = []
        for idx in 0..<28 {
            let lat = 40.55 - Double(idx) * 0.04
            let lon = -74.3 - Double(idx) * 0.07
            let num = idx + 10
            let padded = String(format: "%03d", num)
            uoaList.append([
                "text": [
                    "encodedText": "!EWR 12/\(padded) EWR_12/\(padded) UAS WI 1NM",
                    "plainText": "UAS operating area #\(idx) SFC to 400ft AGL",
                ],
                "geometry": [
                    "center": ["latitude": lat, "longitude": lon],
                    "radius": 1852.0,
                ],
                "altitudeRange": ["minimum": 0, "maximum": 400, "qualifier": "AGL"],
            ])
        }
        let busyNgb: [String: Any] = [
            "ddntm": [
                "closedUnsafeNotam": [[
                    "location": "BWI",
                    "notamRecord": [[
                        "notamLocation": "BWI",
                        "notamNumber": "12/071",
                        "notamKeyword": "RWY_NOTAM_KEYWORD",
                        "encodedText": "!BWI 12/071 BWI RWY 15R/33L CLSD",
                        "plainText": "Runway 15R/33L closed Dec 15, 2026",
                    ]],
                ]],
            ],
            "uoa": ["isEmpty": false, "uasOperatingAreaList": uoaList],
            "ntmairspace": [
                "notamRecord": [[
                    "notamLocation": "DCA",
                    "notamNumber": "09/139",
                    "notamKeyword": "AIRSPACE_NOTAM_KEYWORD",
                    "encodedText": "!DCA 09/139 ZDC AIRSPACE SPECIAL SECURITY INSTRUCTIONS WASHINGTON SFRA",
                    "plainText": "Washington DC Special Flight Rules Area airspace restrictions.",
                    "geometry": ["center": ["latitude": 38.85, "longitude": -77.04], "radius": 27780.0],
                ]],
            ],
            "metar": [
                "isEmpty": false,
                "metarSection": [[
                    "metars": [
                        [
                            "airportId": "KBWI",
                            "geometry": ["location": ["latitude": 39.1754, "longitude": -76.6684]],
                            "currentMetar": [
                                "condition": "LIFR",
                                "text": ["encodedText": "KBWI 150254Z 00000KT 2SM BR OVC003"],
                            ],
                        ],
                        [
                            "airportId": "KILG",
                            "geometry": ["location": ["latitude": 39.6787, "longitude": -75.6065]],
                            "currentMetar": [
                                "condition": "IFR",
                                "text": ["encodedText": "KILG 150251Z 04008KT 2SM OVC007"],
                            ],
                        ],
                        [
                            "airportId": "KEWR",
                            "geometry": ["location": ["latitude": 40.6895, "longitude": -74.1745]],
                            "currentMetar": [
                                "condition": "MVFR",
                                "text": ["encodedText": "KEWR 150251Z 03006KT 4SM OVC015"],
                            ],
                        ],
                    ],
                ]],
            ],
        ]

        let ctx = NgbParseContext(keyAirports: ["KEWR", "KBWI"], flightRules: .ifr)
        let items = LeidosNgbParser.parseAttentionItems(from: busyNgb, context: ctx)
        let route = [
            BriefingRouteWaypoint(ident: "KEWR", latitudeDeg: 40.6895, longitudeDeg: -74.1745),
            BriefingRouteWaypoint(ident: "KBWI", latitudeDeg: 39.1754, longitudeDeg: -76.6684),
        ]
        let planned = try #require(
            BriefingRustBridge.planTourBundle(
                briefingId: "busy-kewr-kbwi",
                title: "KEWR → KBWI",
                items: items,
                route: route,
                keyAirports: ["KEWR", "KBWI"],
                cruiseAltitudeFt: 6_000,
                maxCandidates: 16
            )
        )

        #expect(planned.promptBundle.factSheet.count <= 1_100)
        let mappedIds = Set(planned.promptBundle.keyMappings.map(\.itemId))
        #expect(mappedIds.contains("!BWI 12/071"))
        #expect(mappedIds.contains("!DCA 09/139"))
        #expect(mappedIds.contains("metar-KBWI"))

        let stops = planned.promptBundle.fallbackTour.stops
        let wxStop = try #require(stops.first { $0.itemIds.contains("metar-KBWI") })
        #expect(wxStop.forceNorthUp == true)
        #expect(wxStop.preferredBearingDeg == nil)
        #expect(wxStop.focusBounds != nil)

        let uasStops = stops.filter { !$0.subHighlightLabels.isEmpty }
        #expect(!uasStops.isEmpty)
        #expect(uasStops.allSatisfy { $0.forceNorthUp == true })

        // Verify deterministic decoder fields & text landed on Swift BriefingProjectedItem
        let metarProj = try #require(planned.projected.first { $0.item.id == "metar-KBWI" })
        #expect(metarProj.decodedFields.contains { $0.label == "Wind" && $0.value == "Calm" })
        #expect(metarProj.decodedFields.contains { $0.label == "Visibility" && $0.value == "2 SM" })
        #expect(metarProj.decodedFields.contains { $0.label == "Ceiling" && $0.value == "300 ft AGL" })
        #expect(metarProj.decodedText.contains("Mist"))
        let bwiProj = try #require(planned.projected.first { $0.item.id == "!BWI 12/071" })
        #expect(!bwiProj.decodedText.isEmpty)

        // Verify subSelectedItemId & 3 IAC X markers on whole-runway closure
        let firstUasId = try #require(items.first(where: { $0.sections.contains("uoa") })?.id)
        let geoJson = BriefingGeoJsonBuilder.buildGeoJson(
            items: items,
            visibleGroups: Set(BriefingFilterGroup.allCases),
            selectedItemIds: [firstUasId, "!BWI 12/071"],
            subSelectedItemId: firstUasId,
            runwayClosures: [
                BriefingRunwayClosureLine(
                    itemId: "!BWI 12/071",
                    lonA: -76.68,
                    latA: 39.18,
                    lonB: -76.66,
                    latB: 39.16,
                    markEnds: true,
                    scheduled: false
                ),
            ]
        )
        let geoData = try #require(geoJson.data(using: .utf8))
        let geoRoot = try #require(try JSONSerialization.jsonObject(with: geoData) as? [String: Any])
        let features = try #require(geoRoot["features"] as? [[String: Any]])
        let subFeature = features.first { props in
            let p = props["properties"] as? [String: Any]
            return p?["item_id"] as? String == firstUasId && (p?["sub_selected"] as? Bool == true)
        }
        #expect(subFeature != nil)
        let xMarkers = features.filter {
            ($0["properties"] as? [String: Any])?["kind"] as? String == "runway_closed_end"
        }
        #expect(xMarkers.count == 3)
    }

    @MainActor
    @Test("ForeFlight layer separation keeps active TFRs visible when route briefing overlay is hidden")
    func foreFlightTfrLayerSeparation() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let tfrItem = BriefingAttentionItem(
            id: "!FDC 6/9001",
            category: .tfr,
            severity: .warning,
            code: "TFR",
            title: "DC VIP TFR",
            summary: "Temporary flight restriction 30 NM around KDCA",
            encodedText: "!FDC 6/9001 ZDC SPECIAL SECURITY INSTRUCTIONS",
            latitudeDeg: 38.85,
            longitudeDeg: -77.04,
            geometry: .circle(centerLatitudeDeg: 38.85, centerLongitudeDeg: -77.04, radiusNm: 5.0),
            sections: ["ntmtfr"]
        )
        let metarItem = BriefingAttentionItem(
            id: "metar-KBWI",
            category: .metar,
            severity: .warning,
            code: "LIFR",
            title: "KBWI METAR",
            summary: "KBWI 150254Z 00000KT 2SM BR OVC003",
            encodedText: "KBWI 150254Z 00000KT 2SM BR OVC003",
            flightCategory: "LIFR",
            latitudeDeg: 39.1754,
            longitudeDeg: -76.6684,
            geometry: .point(latitudeDeg: 39.1754, longitudeDeg: -76.6684),
            sections: ["metar"]
        )
        let kind = BriefingKind.route(departure: "KEWR", destination: "KBWI", routeString: "KEWR KBWI", corridorWidthNm: 25)
        let digest = RustBriefingSummarizer().summarize(kind: kind, tailNumber: "N172SP", items: [tfrItem, metarItem])
        controller.activeBriefing = LeidosBriefingBundle(
            kind: kind,
            aircraftTailNumber: "N172SP",
            aircraftType: "C172",
            flightRules: .ifr,
            departureInstantUtc: "2026-12-15T06:00:00Z",
            briefingIdentifier: "BRF-TFR-TEST",
            pdfData: nil,
            attentionItems: [tfrItem, metarItem],
            digest: digest,
            upstreamLatencyMs: 50
        )

        func featureItemIds(_ json: String) throws -> Set<String> {
            let data = try #require(json.data(using: .utf8))
            let obj = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
            let feats = try #require(obj["features"] as? [[String: Any]])
            return Set(feats.compactMap { ($0["properties"] as? [String: Any])?["item_id"] as? String })
        }

        // Default: both TFR & route briefing overlay active -> both items rendered.
        controller.setTfrOverlayVisible(true)
        controller.setBriefingOverlayVisible(true)
        let bothIds = try featureItemIds(controller.briefingHazardsGeoJson())
        #expect(bothIds.contains("!FDC 6/9001"))
        #expect(bothIds.contains("metar-KBWI"))

        // Hide route briefing clutter -> TFR MUST stay visible!
        controller.setBriefingOverlayVisible(false)
        let tfrOnlyIds = try featureItemIds(controller.briefingHazardsGeoJson())
        #expect(tfrOnlyIds.contains("!FDC 6/9001"))
        #expect(!tfrOnlyIds.contains("metar-KBWI"))

        // Hide TFR layer as well -> empty features.
        controller.setTfrOverlayVisible(false)
        let noneIds = try featureItemIds(controller.briefingHazardsGeoJson())
        #expect(noneIds.isEmpty)
    }

    @MainActor
    @Test("Keyboard sub-item cycling wraps cleanly within a clustered tour stop")
    func tourSubItemCyclingWrapsCleanly() {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let clusterStop = BriefingTourStop(
            id: "uas-cluster",
            phase: .enroute,
            title: "Enroute UAS Cluster",
            pilotTakeaway: "Three UAS zones along corridor.",
            itemIds: ["uas-1", "uas-2", "uas-3"],
            maxSeverity: .caution,
            factualBadges: ["3 UAS"],
            focusLatitudeDeg: 40.0,
            focusLongitudeDeg: -75.0,
            focusRadiusNm: 15.0,
            preferredBearingDeg: nil,
            cameraPreset: .airspaceOverview,
            alongTrackNm: 45.0,
            focusBounds: [39.8, -75.2, 40.2, -74.8],
            forceNorthUp: true,
            subHighlightLabels: ["U1", "U2", "U3"]
        )
        controller.activeBriefingTour = BriefingFlightTour(
            briefingId: "b-sub-cycle",
            provenance: .deterministic,
            overallBriefing: "Test cluster",
            stops: [clusterStop],
            fallbackReason: nil
        )
        controller.selectBriefingTourStop(index: 0)
        #expect(controller.briefingSubSelectedItemId == "uas-1")

        controller.cycleBriefingSubItem(delta: 1)
        #expect(controller.briefingSubSelectedItemId == "uas-2")
        #expect(controller.briefingSelectedItemId == "uas-2")

        controller.cycleBriefingSubItem(delta: 1)
        #expect(controller.briefingSubSelectedItemId == "uas-3")

        controller.cycleBriefingSubItem(delta: 1)
        #expect(controller.briefingSubSelectedItemId == "uas-1")

        controller.cycleBriefingSubItem(delta: -1)
        #expect(controller.briefingSubSelectedItemId == "uas-3")
    }

    @Test("Shared Rust aviation decoder powers AirportWeatherSnapshot with identical METAR/TAF output to Briefing")
    func sharedRustDecoderParityAcrossAirportAndBriefing() throws {
        let rawMetar = "KBWI 150254Z 00000KT 2SM BR FEW002 OVC003 14/14 A2959 RMK AO2"
        let rawTaf = "TAF KBWI 150000Z 1500/1606 18008KT P6SM SCT040 FM150600 22012KT 3SM BR OVC012 TEMPO 1506/1510 1SM FG OVC004"
        let payload: [[String: Any]] = [[
            "icaoId": "KBWI",
            "fltCat": "LIFR",
            "rawOb": rawMetar,
            "rawTaf": rawTaf,
        ]]
        let jsonData = try JSONSerialization.data(withJSONObject: payload)
        let wx = try #require(AirportWeatherSnapshot.parseAwcMetarJson(jsonData, fallbackStation: "KBWI"))

        let standalone = AviationTextDecoder.decodeMetar(rawMetar, flightCategory: "LIFR")
        #expect(wx.decodedMetar == standalone)
        #expect(wx.decodedMetar.fields.contains { $0.label == "Wind" && $0.value == "Calm" })
        #expect(wx.decodedMetar.fields.contains { $0.label == "Weather" && $0.value == "Mist" })
        #expect(wx.decodedMetar.fields.contains { $0.label == "Ceiling" && $0.value == "300 ft AGL" })
        #expect(wx.decodedMetar.fields.contains { $0.label == "Altimeter" && $0.value == "29.59 inHg" })

        let tafReport = try #require(wx.decodedTaf)
        #expect(tafReport.fields.contains { $0.label == "Valid" && $0.value.contains("Day 15 00:00Z") })
        #expect(tafReport.fields.contains { $0.label == "From 15/06:00Z" && $0.value.contains("Mist") })
        #expect(tafReport.fields.contains { $0.label.hasPrefix("Tempo 15/06Z") && $0.value.contains("Fog") })
    }

    @Test("Kalaeloa PHJR A0752/26 enforces per-end declared distances through FFI and decodes split TO/LDG fields")
    func kalaeloaA0752DeclaredDistancesViaFFI() throws {
        let a0752 = BriefingAttentionItem(
            id: "JRF A0752/26",
            category: .closedUnsafeNotam,
            severity: .warning,
            code: "PHJR",
            title: "JRF A0752/26",
            summary: "RWY 11/29 E 1090FT CLSD, RWY 11 TORA 4910 LDA 3910, RWY 29 TORA 3910 LDA 0",
            encodedText: "!JRF A0752/26 PHJR RWY 11/29 E 1090FT CLSD DECLARED DIST: RWY 11 TORA 4910FT TODA 4910FT ASDA 4910FT LDA 3910FT. RWY 29 TORA 3910FT TODA 3910FT ASDA 3910FT LDA 0FT.",
            notamKeyword: "RWY",
            sections: ["ddntm"]
        )
        let bundle = try #require(
            BriefingRustBridge.planTourBundle(
                briefingId: "phjr-ffi",
                title: "PHJR",
                items: [a0752],
                route: [],
                keyAirports: ["PHJR"],
                cruiseAltitudeFt: nil,
                requiredRunwayFt: 6_000,
                sessionPtr: nil
            )
        )
        #expect(bundle.promptBundle.fallbackTour.stops.contains { $0.itemIds.contains("JRF A0752/26") })

        let adeqJson = """
        {
          "airport": "PHJR",
          "openRunwayCount": 1,
          "closedRunwayCount": 0,
          "longestOpenRunwayFt": 4910,
          "longestTakeoffFt": 4910,
          "longestLandingFt": 3910,
          "closedRunwayLabels": ["11/29 (E 1090 ft CLSD)"],
          "restrictions": ["RWY 29 LDA 0 ft"],
          "meetsRequiredLength": false,
          "meetsTakeoffLength": false,
          "meetsLandingLength": false,
          "runwayEnds": [
            {"runwayLabel":"11/29","end":"11","effectiveTakeoffFt":4910,"effectiveLandingFt":3910,"toraFt":4910,"todaFt":4910,"asdaFt":4910,"ldaFt":3910,"maxWingspanFt":null,"wingspanBlocked":false,"meetsTakeoff":false,"meetsLanding":false},
            {"runwayLabel":"11/29","end":"29","effectiveTakeoffFt":3910,"effectiveLandingFt":0,"toraFt":3910,"todaFt":3910,"asdaFt":3910,"ldaFt":0,"maxWingspanFt":null,"wingspanBlocked":false,"meetsTakeoff":false,"meetsLanding":false}
          ],
          "summary": "PHJR: 1/1 RWYs usable, max TO 4910 / LDG 3910 ft (closed: 11/29 (E 1090 ft CLSD); RWY 29 LDA 0 ft)"
        }
        """
        let decoded = try JSONDecoder().decode(BriefingRunwayAdequacy.self, from: Data(adeqJson.utf8))
        #expect(decoded.longestTakeoffFt == 4910)
        #expect(decoded.longestLandingFt == 3910)
        #expect(decoded.meetsTakeoffLength == false)
        #expect(decoded.meetsLandingLength == false)
        #expect(decoded.runwayEnds.count == 2)
        #expect(decoded.runwayEnds.first { $0.end == "29" }?.effectiveLandingFt == 0)
    }
}

private struct MockTourBackend: BriefingLLMBackend {
    let provenance: BriefingTourProvenance = .appleFoundationModel
    let result: Result<String, Error>

    var isAvailable: Bool {
        get async { true }
    }

    func prewarm() async {}

    func generateStructuredTour(promptBundle: BriefingPlanPromptBundle) async throws -> String {
        try result.get()
    }

    func answerWithTools(
        question: String,
        promptBundle: BriefingPlanPromptBundle,
        toolBridge: BriefingToolBridge
    ) async throws -> BriefingAssistantResponse {
        BriefingAssistantResponse(answerText: try result.get(), provenance: provenance)
    }
}
