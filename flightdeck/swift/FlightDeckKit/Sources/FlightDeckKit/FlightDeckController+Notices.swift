import Foundation
import flightdeck_ffiFFI

extension FlightDeckController {
    private var noticeReferenceUnixS: Int64 {
        Int64(dataPackStore.effectiveReferenceUtc.timeIntervalSince1970)
    }

    private var noticeCacheFilePath: String {
        dataPackStore.cachesDirectoryUrl
            .appendingPathComponent("flightdeck-cache.redb")
            .path
    }

    private var userStoreFilePath: String {
        URL(fileURLWithPath: fplStoreBaseDir, isDirectory: true)
            .appendingPathComponent("flightdeck-user.redb")
            .path
    }

    /// Opens `Caches/flightdeck-cache.redb` on Earth and immediately restores cached notices & weather.
    public func openNoticeCacheStore() {
        let nowS = noticeReferenceUnixS
        let opened = sessionHandle.withSession { session in
            noticeCacheFilePath.withCString { cPath in
                flightdeck_session_open_cache_store(session, cPath, nowS)
            }
        } ?? false
        if opened {
            refreshCachedNoticeProjections(nowUtcS: nowS)
            let restoredAirmass = readAirmassSummary()
            if restoredAirmass.productCount > 0 {
                airmassSummary = restoredAirmass
                airmassOverlayRevision &+= 1
            }
        }
    }

    /// Opens `Application Support/.../flightdeck-user.redb` and restores saved `FlightStore` & prefs.
    public func openUserStore() {
        try? FileManager.default.createDirectory(
            atPath: fplStoreBaseDir,
            withIntermediateDirectories: true
        )
        let opened = sessionHandle.withSession { session in
            userStoreFilePath.withCString { cPath in
                flightdeck_session_open_user_store(session, cPath)
            }
        } ?? false
        guard opened else { return }

        // Hydrate / migrate `customIpfsGatewayBaseUrl` & pack manifest metadata into `local_only_state`.
        if let savedGatewayData = userLocalStateGet(namespace: "pack_manifest", key: "custom_ipfs_gateway_v1"),
           let savedGateway = String(data: savedGatewayData, encoding: .utf8),
           !savedGateway.isEmpty,
           dataPackStore.customIpfsGatewayBaseUrl.isEmpty {
            dataPackStore.customIpfsGatewayBaseUrl = savedGateway
        } else if !dataPackStore.customIpfsGatewayBaseUrl.isEmpty {
            _ = userLocalStatePut(
                namespace: "pack_manifest",
                key: "custom_ipfs_gateway_v1",
                data: Data(dataPackStore.customIpfsGatewayBaseUrl.utf8)
            )
        }
        dataPackStore.onPersistCustomIpfsGateway = { [weak self] normalized in
            _ = self?.userLocalStatePut(
                namespace: "pack_manifest",
                key: "custom_ipfs_gateway_v1",
                data: Data(normalized.utf8)
            )
        }
    }

    /// Reads an entry from non-CRDT `local_only_state` in `UserStore`.
    public func userLocalStateGet(namespace: String, key: String) -> Data? {
        takeSessionData { session in
            namespace.withCString { cNs in
                key.withCString { cKey in
                    flightdeck_session_user_local_state_get(session, cNs, cKey)
                }
            }
        }
    }

    /// Writes an entry to non-CRDT `local_only_state` in `UserStore`.
    @discardableResult
    public func userLocalStatePut(namespace: String, key: String, data: Data) -> Bool {
        sessionHandle.withSession { session in
            namespace.withCString { cNs in
                key.withCString { cKey in
                    data.withUnsafeBytes { rawBuf in
                        let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress
                        return flightdeck_session_user_local_state_put(
                            session, cNs, cKey, ptr, data.count
                        )
                    }
                }
            }
        } ?? false
    }

    /// GeoJSON FeatureCollection containing fused Graphic TFR + non-graphic NMS TFR overlays.
    public var graphicTfrGeoJson: String {
        guard primaryBody == .earth, tfrOverlayVisible, let overlay = cachedNoticeOverlay else {
            return BriefingGeoJsonBuilder.emptyFeatureCollection
        }
        return overlay.geojson
    }

    /// Earliest future UTC boundary (`now_utc_s`) when a scheduled notice activates or expires.
    public var nextGraphicTfrChangeUtc: Int64? {
        guard dataPackStore.referenceUtcOverride == nil,
              primaryBody == .earth,
              tfrOverlayVisible else {
            return nil
        }
        return cachedNoticeOverlay?.nextChange ?? cachedNoticeStatus?.nextChangeUtcS
    }

    /// Updates the airport currently inspected in `PadWaypointDetailsSheet` to trigger immediate facility fetch.
    public func setInspectedNoticeFacility(_ code: String?) {
        let normalized = code?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let next = (normalized?.isEmpty == false) ? normalized : nil
        let changed = next != inspectedNoticeFacility
        inspectedNoticeFacility = next
        if changed, next != nil, noticesOnline {
            triggerImmediateNoticeSync()
        }
    }

    /// Clears persisted NMS backoff/error state (e.g. immediately after Passkey sign-in).
    public func clearNmsBackoff() {
        sessionHandle.withSession { session in
            "faa_nms".withCString { cSrc in
                flightdeck_session_notices_clear_backoff(session, cSrc)
            }
        }
        refreshCachedNoticeProjections(nowUtcS: noticeReferenceUnixS)
    }

    /// Triggers a coalesced single-flight notice sync cycle without waiting for the 60s poll timer.
    public func triggerImmediateNoticeSync() {
        guard noticesOnline, immediateNoticeSyncTask == nil else { return }
        immediateNoticeSyncTask = Task { [weak self] in
            defer { self?.immediateNoticeSyncTask = nil }
            guard let self else { return }
            await self.runNoticeSyncCycle(online: true)
        }
    }

    /// Monitors FAA Graphic TFR + `sokoly-cloud` NMS relay using Rust `SyncPlanner`.
    public func monitorNotices(online: Bool) async {
        noticesOnline = online
        refreshCachedNoticeProjections(nowUtcS: noticeReferenceUnixS)
        guard online else { return }
        let graphicTransport = GraphicTfrTransport()
        let nmsClient = NmsNotamClient()
        while !Task.isCancelled {
            await runNoticeSyncCycle(
                online: online,
                graphicTransport: graphicTransport,
                nmsClient: nmsClient
            )
            do {
                try await Task.sleep(for: .seconds(60))
            } catch {
                return
            }
        }
    }

    /// Re-evaluates scheduled/expired NOTAM windows offline when a UTC boundary arrives.
    public func advanceNotices(at boundary: Int64) async {
        while Date().timeIntervalSince1970 < Double(boundary) {
            let delay = max(0, Double(boundary) - Date().timeIntervalSince1970)
            do {
                try await Task.sleep(for: .seconds(delay))
            } catch {
                return
            }
        }
        guard !Task.isCancelled, boundary == nextGraphicTfrChangeUtc else { return }
        let refUtc = noticeReferenceUnixS
        _ = sessionHandle.withSession { session in
            flightdeck_session_notices_advance_time_json(session, refUtc)
        }.map { buf in
            flightdeck_byte_buffer_free(buf)
        }
        refreshCachedNoticeProjections(nowUtcS: refUtc)
    }

    /// Runs one debounced sync cycle planned by Rust `NotamCoordinator`.
    public func runNoticeSyncCycle(
        online: Bool,
        graphicTransport: GraphicTfrTransport = GraphicTfrTransport(),
        nmsClient: NmsNotamClient = NmsNotamClient()
    ) async {
        let nowS = noticeReferenceUnixS
        let authorizer = try? briefingSettingsStore.makeNmsAuthorizer(for: briefingSettings)
        let authenticated = authorizer != nil
        updateRustNoticeContext(authenticated: authenticated, online: online)
        let actions = planRustSyncActions(nowUtcS: nowS)
        guard !actions.isEmpty else { return }

        for action in actions {
            guard !Task.isCancelled else { return }
            switch action {
            case .fetchGraphicTfrIndex:
                await executeGraphicIndexFetch(graphicTransport, nowUtcS: nowS)
            case let .fetchGraphicTfrDetails(requests):
                let xmlMap = await graphicTransport.fetchDetails(requests)
                ingestGraphicTfrDetails(xmlMap, nowUtcS: Int64(Date().timeIntervalSince1970))
            case let .fetchNmsLayers(scopeKey, sinceUtc, ifNoneMatch):
                if let authorizer {
                    await executeNmsAction(
                        scopeKey: scopeKey,
                        nmsClient: nmsClient,
                        authorizer: authorizer
                    ) {
                        try await nmsClient.fetchLayersRaw(
                            sinceUtc: sinceUtc,
                            ifNoneMatch: ifNoneMatch,
                            settings: briefingSettings,
                            authorizer: authorizer
                        )
                    }
                }
            case let .fetchNmsFacility(scopeKey, code, sinceUtc, ifNoneMatch):
                if let authorizer {
                    await executeNmsAction(
                        scopeKey: scopeKey,
                        nmsClient: nmsClient,
                        authorizer: authorizer
                    ) {
                        try await nmsClient.fetchFacilityRaw(
                            facility: code,
                            sinceUtc: sinceUtc,
                            ifNoneMatch: ifNoneMatch,
                            settings: briefingSettings,
                            authorizer: authorizer
                        )
                    }
                }
            case let .fetchNmsCorridor(scopeKey, waypoints, widthNm, sinceUtc, ifNoneMatch):
                if let authorizer {
                    await executeNmsAction(
                        scopeKey: scopeKey,
                        nmsClient: nmsClient,
                        authorizer: authorizer
                    ) {
                        try await nmsClient.fetchCorridorRaw(
                            NmsCorridorRequest(waypoints: waypoints, corridorHalfWidthNm: widthNm),
                            sinceUtc: sinceUtc,
                            ifNoneMatch: ifNoneMatch,
                            settings: briefingSettings,
                            authorizer: authorizer
                        )
                    }
                }
            case let .fetchNmsPoint(scopeKey, lat, lon, radiusNm, sinceUtc, ifNoneMatch):
                if let authorizer {
                    await executeNmsAction(
                        scopeKey: scopeKey,
                        nmsClient: nmsClient,
                        authorizer: authorizer
                    ) {
                        try await nmsClient.fetchPointRaw(
                            lat: lat,
                            lon: lon,
                            radiusNm: radiusNm,
                            sinceUtc: sinceUtc,
                            ifNoneMatch: ifNoneMatch,
                            settings: briefingSettings,
                            authorizer: authorizer
                        )
                    }
                }
            }
        }
    }

    @discardableResult
    public func ingestGraphicTfrIndex(_ indexJson: String, nowUtcS: Int64) -> NoticeDeltaSummary? {
        let data = takeSessionData { session in
            indexJson.withCString { cJson in
                flightdeck_session_notices_ingest_tfr_index_json(session, cJson, nowUtcS)
            }
        }
        refreshCachedNoticeProjections(nowUtcS: nowUtcS)
        return data.flatMap { try? JSONDecoder().decode(NoticeDeltaSummary.self, from: $0) }
    }

    @discardableResult
    public func ingestGraphicTfrDetails(_ details: [String: String], nowUtcS: Int64) -> NoticeDeltaSummary? {
        guard let jsonBytes = try? JSONEncoder().encode(details),
              let jsonStr = String(data: jsonBytes, encoding: .utf8) else {
            return nil
        }
        let data = takeSessionData { session in
            jsonStr.withCString { cDetails in
                flightdeck_session_notices_ingest_tfr_details_json(session, cDetails, nowUtcS)
            }
        }
        refreshCachedNoticeProjections(nowUtcS: nowUtcS)
        return data.flatMap { try? JSONDecoder().decode(NoticeDeltaSummary.self, from: $0) }
    }

    @discardableResult
    public func ingestNmsEnvelopeJson(
        sourceId: String = "faa_nms",
        scopeKey: String = "layers",
        jsonData: Data,
        etag: String? = nil,
        nowUtcS: Int64
    ) -> NoticeDeltaSummary? {
        guard let jsonStr = String(data: jsonData, encoding: .utf8) else { return nil }
        let data = takeSessionData { session in
            sourceId.withCString { cSrc in
                scopeKey.withCString { cScope in
                    jsonStr.withCString { cBody in
                        (etag ?? "").withCString { cTag in
                            flightdeck_session_notices_ingest_nms_json(
                                session, cSrc, cScope, cBody, etag == nil ? nil : cTag, nowUtcS
                            )
                        }
                    }
                }
            }
        }
        refreshCachedNoticeProjections(nowUtcS: nowUtcS)
        return data.flatMap { try? JSONDecoder().decode(NoticeDeltaSummary.self, from: $0) }
    }

    public func recordNmsNotModified(
        sourceId: String = "faa_nms",
        scopeKey: String,
        etag: String?,
        cursorUtc: String?,
        nowUtcS: Int64
    ) {
        _ = sessionHandle.withSession { session in
            let buf = sourceId.withCString { cSrc in
                scopeKey.withCString { cScope in
                    (etag ?? "").withCString { cTag in
                        (cursorUtc ?? "").withCString { cCursor in
                            flightdeck_session_notices_ingest_nms_not_modified(
                                session,
                                cSrc,
                                cScope,
                                etag == nil ? nil : cTag,
                                cursorUtc == nil ? nil : cCursor,
                                nowUtcS
                            )
                        }
                    }
                }
            }
            flightdeck_byte_buffer_free(buf)
        }
        refreshCachedNoticeProjections(nowUtcS: nowUtcS)
    }

    public func recordNmsError(
        sourceId: String = "faa_nms",
        scopeKey: String,
        statusCode: UInt16,
        retryAfterSeconds: Int?,
        reason: String,
        nowUtcS: Int64
    ) {
        sessionHandle.withSession { session in
            sourceId.withCString { cSrc in
                scopeKey.withCString { cScope in
                    reason.withCString { cReason in
                        flightdeck_session_notices_ingest_nms_error(
                            session,
                            cSrc,
                            cScope,
                            statusCode,
                            retryAfterSeconds != nil,
                            Int64(retryAfterSeconds ?? 0),
                            cReason,
                            nowUtcS
                        )
                    }
                }
            }
        }
        refreshCachedNoticeProjections(nowUtcS: nowUtcS)
    }

    /// Archives an official Leidos briefing bundle into `NotamCoordinator` and cleans up evicted Tier-3 PDFs.
    public func archiveBriefingIntoNotices(_ bundle: LeidosBriefingBundle, nowUtcS: Int64? = nil) {
        let nowS = nowUtcS ?? Int64(bundle.fetchedAt.timeIntervalSince1970)
        var pdfPath: String?
        if let pdf = bundle.pdfData, !pdf.isEmpty {
            let path = NoticeBriefingDiskStore.pdfPath(
                baseCacheDirectory: dataPackStore.cachesDirectoryUrl,
                briefingId: bundle.id.uuidString.lowercased()
            )
            NoticeBriefingDiskStore.savePdf(pdf, at: path)
            pdfPath = path
        }
        let upload = BriefingArchiveUpload(
            briefingId: bundle.id.uuidString.lowercased(),
            routeFingerprint: bundle.kind.displayTitle,
            pdfPath: pdfPath,
            fetchedUtcS: nowS,
            items: bundle.attentionItems,
            digest: bundle.digest
        )
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .secondsSince1970
        guard let encoded = try? encoder.encode(upload),
              let jsonStr = String(data: encoded, encoding: .utf8) else {
            return
        }
        let deltaData = takeSessionData { session in
            jsonStr.withCString { cJson in
                flightdeck_session_notices_ingest_briefing_json(session, cJson, nowS)
            }
        }
        if let deltaData,
           let delta = try? JSONDecoder().decode(NoticeDeltaSummary.self, from: deltaData) {
            NoticeBriefingDiskStore.removeFiles(at: delta.removedPdfPaths)
        }
        refreshCachedNoticeProjections(nowUtcS: nowS)
    }

    /// Returns live deduplicated airport NOTAMs for `PadWaypointDetailsSheet`.
    public func facilityNotams(for code: String) -> FacilityNotamSummaryModel? {
        guard primaryBody == .earth else { return nil }
        let nowS = noticeReferenceUnixS
        let data = takeSessionData { session in
            code.withCString { cCode in
                flightdeck_session_notices_facility_json(session, cCode, nowS)
            }
        }
        return data.flatMap { try? JSONDecoder().decode(FacilityNotamSummaryModel.self, from: $0) }
    }

    /// Returns live NMS comparison badges keyed by `itemId` for `PadBriefingPanel`.
    public func briefingStatusBadges(for briefingId: String) -> [String: BriefingItemBadgeModel] {
        guard primaryBody == .earth else { return [:] }
        let nowS = noticeReferenceUnixS
        let data = takeSessionData { session in
            briefingId.withCString { cId in
                flightdeck_session_notices_briefing_badges_json(session, cId, nowS)
            }
        }
        guard let data,
              let entries = try? JSONDecoder().decode([BriefingItemBadgeModel].self, from: data) else {
            return [:]
        }
        return Dictionary(entries.map { ($0.itemId, $0) }, uniquingKeysWith: { _, latest in latest })
    }

    func graphicTfrHits(latitude: Double, longitude: Double) -> [InspectedAirspace] {
        guard tfrOverlayVisible, primaryBody == .earth else { return [] }
        let nowS = noticeReferenceUnixS
        let data = takeSessionData { session in
            flightdeck_session_notices_hits_json(session, nowS, latitude, longitude)
        }
        guard let data else { return [] }
        return (try? JSONDecoder().decode([InspectedAirspace].self, from: data)) ?? []
    }

    /// Preserves non-duplicate briefing hazards against active Rust TFRs (canonical ID normalized in Rust).
    func briefingMapItems(_ items: [BriefingAttentionItem], selected: Set<String>) -> [BriefingAttentionItem] {
        guard tfrOverlayVisible,
              let status = cachedNoticeStatus,
              !status.tfrStale,
              let overlay = cachedNoticeOverlay else {
            return items
        }
        let timed = overlay.timedIds
        return items.filter { item in
            guard item.category == .tfr, !selected.contains(item.id) else { return true }
            if timed.contains(item.code) { return false }
            let trimmedId = item.id.trimmingCharacters(in: .whitespacesAndNewlines)
            if let fdcRange = trimmedId.range(of: #"\d/\d{4}"#, options: .regularExpression) {
                if timed.contains(String(trimmedId[fdcRange])) { return false }
            }
            if let encRange = item.encodedText.range(of: #"\d/\d{4}"#, options: .regularExpression) {
                if timed.contains(String(item.encodedText[encRange])) { return false }
            }
            return true
        }
    }

    // MARK: - Private helpers

    private func executeGraphicIndexFetch(_ transport: GraphicTfrTransport, nowUtcS: Int64) async {
        do {
            let list = try await transport.fetchIndex()
            try Task.checkCancellation()
            _ = ingestGraphicTfrIndex(list, nowUtcS: nowUtcS)
            let followUp = planRustSyncActions(nowUtcS: nowUtcS)
            for next in followUp {
                if case let .fetchGraphicTfrDetails(reqs) = next {
                    let xmlMap = await transport.fetchDetails(reqs)
                    ingestGraphicTfrDetails(xmlMap, nowUtcS: Int64(Date().timeIntervalSince1970))
                }
            }
        } catch {
            sessionHandle.withSession { session in
                error.localizedDescription.withCString { cReason in
                    flightdeck_session_notices_ingest_tfr_error(
                        session, 0, false, 0, cReason, nowUtcS
                    )
                }
            }
            refreshCachedNoticeProjections(nowUtcS: nowUtcS)
        }
    }

    private func executeNmsAction(
        scopeKey: String,
        nmsClient: NmsNotamClient,
        authorizer: any RelayAuthorizationProvider,
        perform: () async throws -> NmsRawFetchResult
    ) async {
        let nowS = Int64(Date().timeIntervalSince1970)
        do {
            let res = try await perform()
            try Task.checkCancellation()
            switch res {
            case let .ok(body, freshness):
                _ = ingestNmsEnvelopeJson(
                    sourceId: "faa_nms",
                    scopeKey: scopeKey,
                    jsonData: body,
                    etag: freshness.etag,
                    nowUtcS: nowS
                )
            case let .notModified(freshness):
                recordNmsNotModified(
                    sourceId: "faa_nms",
                    scopeKey: scopeKey,
                    etag: freshness.etag,
                    cursorUtc: freshness.cursorUtc,
                    nowUtcS: nowS
                )
            }
        } catch let nmsErr as NmsClientError {
            recordNmsError(
                sourceId: "faa_nms",
                scopeKey: scopeKey,
                statusCode: nmsErr.httpStatusCode,
                retryAfterSeconds: nmsErr.retryAfterSeconds,
                reason: nmsErr.localizedDescription,
                nowUtcS: nowS
            )
        } catch {
            recordNmsError(
                sourceId: "faa_nms",
                scopeKey: scopeKey,
                statusCode: 0,
                retryAfterSeconds: nil,
                reason: error.localizedDescription,
                nowUtcS: nowS
            )
        }
    }

    private func updateRustNoticeContext(authenticated: Bool, online: Bool) {
        let waypoints = flightPlanWaypoints.map { [$0.latitudeDeg, $0.longitudeDeg] }
        var keyAirports: [String] = []
        if let first = flightPlanWaypoints.first?.ident { keyAirports.append(first) }
        if let last = flightPlanWaypoints.last?.ident, !keyAirports.contains(last) {
            keyAirports.append(last)
        }
        let ownshipCoord: [Double]? = latestFrame?.ownship.latitudeDeg.flatMap { lat in
            latestFrame?.ownship.longitudeDeg.map { lon in [lat, lon] }
        }
        let ctx = NoticeSyncContextPayload(
            viewportBbox: [
                mapReferenceLatitudeDeg - 1.5,
                mapReferenceLongitudeDeg - 1.5,
                mapReferenceLatitudeDeg + 1.5,
                mapReferenceLongitudeDeg + 1.5,
            ],
            zoom: 8.0,
            ownship: ownshipCoord,
            routeWaypoints: waypoints,
            keyAirports: keyAirports,
            inspectedFacility: inspectedNoticeFacility,
            authenticated: authenticated,
            online: online,
            tfrEnabled: tfrOverlayVisible,
            notamsEnabled: tfrOverlayVisible || briefingOverlayVisible || inspectedNoticeFacility != nil,
            routeRevision: routeOverlayRevision
        )
        guard let data = try? JSONEncoder().encode(ctx),
              let jsonStr = String(data: data, encoding: .utf8) else {
            return
        }
        _ = sessionHandle.withSession { session in
            jsonStr.withCString { cJson in
                flightdeck_session_notices_update_context_json(session, cJson)
            }
        }
    }

    private func planRustSyncActions(nowUtcS: Int64) -> [NoticeSyncAction] {
        let data = takeSessionData { session in
            flightdeck_session_notices_plan_sync_json(session, nowUtcS)
        }
        guard let data else { return [] }
        return (try? JSONDecoder().decode([NoticeSyncAction].self, from: data)) ?? []
    }

    func refreshCachedNoticeProjections(nowUtcS: Int64? = nil) {
        let refS = nowUtcS ?? noticeReferenceUnixS
        let overlayData = takeSessionData { session in
            flightdeck_session_notices_tfr_overlay_json(session, refS)
        }
        let statusData = takeSessionData { session in
            flightdeck_session_notices_status_json(session, refS)
        }
        let newOverlay = overlayData.flatMap { try? JSONDecoder().decode(NoticeTfrOverlay.self, from: $0) }
        let newStatus = statusData.flatMap { try? JSONDecoder().decode(NoticeStatusSummary.self, from: $0) }

        let changed = cachedNoticeOverlay != newOverlay || cachedNoticeStatus != newStatus
        cachedNoticeOverlay = newOverlay
        cachedNoticeStatus = newStatus
        if changed {
            briefingOverlayRevision &+= 1
            graphicTfrRevision &+= 1
        }
        graphicTfrStatus = formatNoticeStatusLine(overlay: newOverlay, status: newStatus)
    }

    private func formatNoticeStatusLine(
        overlay: NoticeTfrOverlay?,
        status: NoticeStatusSummary?
    ) -> String {
        guard let overlay, overlay.checkedAt > 0 else {
            if let status, status.fusedCount > 0 {
                let nmsState = status.nmsStale ? "STALE" : "\(status.fusedCount) live"
                return "TFR wait · NMS \(nmsState)"
            }
            return "Checking FAA & NMS notices…"
        }
        let checked = Date(timeIntervalSince1970: TimeInterval(overlay.checkedAt))
        let components = Calendar(identifier: .gregorian).dateComponents(in: .gmt, from: checked)
        let utc = String(format: "%02d:%02d", components.hour ?? 0, components.minute ?? 0)
        if status?.tfrStale == true {
            return "FAA stale · \(utc)Z · Check NOTAMs"
        }
        let missing = overlay.pending > 0 ? " · \(overlay.pending) pending" : ""
        let nmsPart: String = if let status, status.nmsAsOfUtcS != nil {
            status.nmsStale ? " · NMS stale" : " · NMS ok"
        } else {
            ""
        }
        return "TFR \(overlay.mappedIds.count)/\(overlay.listed) · \(utc)Z\(missing)\(nmsPart)"
    }

    func takeSessionData(_ call: (OpaquePointer) -> FlightDeckByteBuffer) -> Data? {
        sessionHandle.withSession { session in
            takeFfiDataAndFree(call(session))
        } ?? nil
    }

    private func takeFfiDataAndFree(_ buf: FlightDeckByteBuffer) -> Data? {
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return nil }
        return Data(bytes: ptr, count: buf.len)
    }
}
