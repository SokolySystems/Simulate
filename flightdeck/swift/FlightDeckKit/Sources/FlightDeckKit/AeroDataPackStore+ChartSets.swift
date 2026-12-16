import Foundation

/// Combined availability of a chart overlay across per-sheet ChartSets and single-archive packs.
public enum AeroChartOverlayStatus: Equatable, Sendable {
    case valid(badge: String, installedCount: Int?, listedCount: Int?)
    case expired
    case notYetEffective
    case notDownloaded

    public var isValidForUse: Bool {
        if case .valid = self { return true }
        return false
    }

    public var isExpiredInvalid: Bool {
        if case .expired = self { return true }
        return false
    }
}

/// Subscribing to, downloading and removing members of a ``ChartSet``: Sectional sheets and d-TPP
/// volumes. Members of every set share one queue, so downloads run one at a time.
extension AeroDataPackStore {
    /// Summary of verified installed members of `set` at `utc` (defaulting to the store clock).
    public func chartSetInstallSummary(
        for set: ChartSet,
        at utc: Date? = nil,
        root: URL? = nil
    ) -> ChartSheets.SetInstallSummary {
        _ = chartSetRevisions[set]
        if set == .sectional { _ = sectionalSheetRevision }
        if set == .dtppVolumes { _ = dtppVolumeRevision }
        let refUtc = utc ?? effectiveReferenceUtc
        return ChartSheets.installSummary(at: refUtc, set: set, root: root)
    }

    /// Unified availability of the US VFR Sectional overlay across downloaded per-sheet ChartPacks
    /// (`ChartSet.sectional`) and any legacy single-file `.faaVfrSectional` archive.
    public func usVfrChartStatus(
        at utc: Date? = nil,
        sectionalRoot: URL? = nil
    ) -> AeroChartOverlayStatus {
        let refUtc = utc ?? effectiveReferenceUtc
        let summary = chartSetInstallSummary(for: .sectional, at: refUtc, root: sectionalRoot)
        let legacy = validity(for: .faaVfrSectional, at: refUtc)
        if summary.validCount > 0 {
            let listed = currentSheets(of: .sectional).count
            let airac = AiracCycleGrid.airacCode(at: summary.activeEffectiveFromUtc ?? refUtc)
            let badge = (listed > 0 && summary.validCount < listed) ? "\(summary.validCount)/\(listed)" : airac
            return .valid(
                badge: badge,
                installedCount: summary.validCount,
                listedCount: listed > 0 ? listed : nil
            )
        }
        if case .valid(let pack, _, _) = legacy {
            return .valid(badge: pack.airacCode, installedCount: nil, listedCount: nil)
        }
        if summary.expiredCount > 0 || legacy.isExpiredInvalid {
            return .expired
        }
        if summary.upcomingOnlyCount > 0 {
            return .notYetEffective
        }
        if case .notYetEffective = legacy {
            return .notYetEffective
        }
        return .notDownloaded
    }

    /// Listed members of `set` in effect now.
    public func currentSheets(of set: ChartSet) -> [ChartSheets.Sheet] {
        listedChartSetMembers[set] ?? []
    }

    /// Listed members of `set` of the next edition.
    public func upcomingSheets(of set: ChartSet) -> [ChartSheets.Sheet] {
        upcomingChartSetMembers[set] ?? []
    }

    /// Sectional chart-pack sheets the manifest lists for the cycle in effect, by title.
    public var sectionalSheets: [ChartSheets.Sheet] { currentSheets(of: .sectional) }
    /// Sectional sheets of the next edition, listed ahead of its effective date.
    public var upcomingSectionalSheets: [ChartSheets.Sheet] { upcomingSheets(of: .sectional) }
    /// FAA d-TPP volumes of the edition in effect.
    public var dtppVolumes: [ChartSheets.Sheet] { currentSheets(of: .dtppVolumes) }
    /// FAA d-TPP volumes of the next edition.
    public var upcomingDtppVolumes: [ChartSheets.Sheet] { upcomingSheets(of: .dtppVolumes) }

    /// Whether `sheet` is installed and verified.
    public func isSheetInstalled(_ sheet: ChartSheets.Sheet) -> Bool {
        _ = chartSetRevisions[sheet.chartSet] // re-evaluate observers after an install or removal
        return ChartSheets.isInstalled(sheet)
    }

    /// Paths of the installed terrain packs in effect now, regions before the global pack.
    public func installedTerrainPaths() -> [String] {
        _ = chartSetRevisions[.terrainRegions]
        _ = chartSetRevisions[.terrainGlobal]
        return [ChartSet.terrainRegions, .terrainGlobal]
            .flatMap { ChartSheets.installedPaths(at: effectiveReferenceUtc, set: $0) }
    }

    /// Whether `sheet` is installed and verified.
    public func isSectionalSheetInstalled(_ sheet: SectionalChartpack.Sheet) -> Bool {
        isSheetInstalled(sheet)
    }

    /// Paths of the installed Sectional sheets in effect now, for the map's chart-pack layer.
    public func installedSectionalSheetPaths() -> [String] {
        _ = sectionalSheetRevision
        return SectionalChartpack.installedPaths(at: effectiveReferenceUtc)
    }

    /// Paths of the installed d-TPP volumes in effect now, for the plate viewer.
    public func installedDtppVolumePaths() -> [String] {
        _ = dtppVolumeRevision
        return ChartSheets.installedPaths(at: effectiveReferenceUtc, set: .dtppVolumes)
    }

    /// Whether the member `id` of `set` is subscribed.
    public func isSubscribed(_ id: String, in set: ChartSet) -> Bool {
        subscriptions.sheets.contains(set.keyPrefix + id)
    }

    /// The listed edition of member `id` of `set` in effect now.
    public func currentSheet(id: String, in set: ChartSet) -> ChartSheets.Sheet? {
        currentSheets(of: set).first { $0.id == id }
    }

    /// The listed next edition of member `id` of `set`.
    public func upcomingSheet(id: String, in set: ChartSet) -> ChartSheets.Sheet? {
        upcomingSheets(of: set).first { $0.id == id }
    }

    /// Slugs of every listed member of `set`, current or next edition, sorted by title.
    public func listedSheetIds(in set: ChartSet) -> [String] {
        var seen: Set<String> = []
        return (currentSheets(of: set) + upcomingSheets(of: set))
            .sorted { $0.title < $1.title }
            .compactMap { seen.insert($0.id).inserted ? $0.id : nil }
    }

    /// Subscribes to members `ids` of `set` and downloads their current and next editions.
    public func downloadSheets(ids: [String], in set: ChartSet) {
        subscriptions.subscribe(sheets: ids.map { set.keyPrefix + $0 })
        let wanted = Set(ids)
        startSheetQueue(for: subscribedSheetsMissing().filter { $0.chartSet == set && wanted.contains($0.id) })
    }

    /// Subscribes to every listed member of `set` and downloads them all.
    public func downloadAllSheets(in set: ChartSet) {
        downloadSheets(ids: listedSheetIds(in: set), in: set)
    }

    /// Unsubscribes from member `id` of `set` and deletes every installed edition of it.
    public func removeSheet(id: String, in set: ChartSet) {
        let key = set.keyPrefix + id
        subscriptions.set(.sheet(key), subscribed: false)
        do {
            try ChartSheets.removeAllEditions(of: id, set: set)
            activity.phases[.sheet(key)] = nil
        } catch {
            activity.phases[.sheet(key)] = .failed("Remove failed: \(error.localizedDescription)")
        }
        bumpRevision(of: set)
    }

    /// Stops `set`'s downloads, unsubscribes from all its members and deletes them.
    public func removeAllSheets(in set: ChartSet) {
        stopSheetDownloads(in: set)
        let installed = ChartSheets.installedSheetIds(set: set)
        let subscribed = subscriptions.sheets.filter(set.ownsKey).map(set.memberId(ofKey:))
        for id in installed.union(subscribed) {
            removeSheet(id: id, in: set)
        }
    }

    /// Stops `set`'s downloads. Members with no edition on the device are unsubscribed, so they
    /// do not resume on the next launch; installed members stay and keep updating later.
    public func stopSheetDownloads(in set: ChartSet) {
        let stopping = activeSheets().filter { $0.chartSet == set }
        let others = activeSheets().filter { $0.chartSet != set }
        cancelSheetQueue()
        let installed = ChartSheets.installedSheetIds(set: set)
        for sheet in stopping where !installed.contains(sheet.id) {
            subscriptions.set(.sheet(sheet.key), subscribed: false)
        }
        startSheetQueue(for: others)
    }

    /// Stops downloading member `id` of `set` and lets the rest of the queue carry on. A member
    /// with no edition on the device is unsubscribed.
    public func stopSheetDownload(id: String, in set: ChartSet) {
        let others = activeSheets().filter { !($0.chartSet == set && $0.id == id) }
        cancelSheetQueue()
        if !ChartSheets.installedSheetIds(set: set).contains(id) {
            subscriptions.set(.sheet(set.keyPrefix + id), subscribed: false)
        }
        startSheetQueue(for: others)
    }

    /// Stops the queue; subscriptions and installed members stay.
    public func cancelSheetQueue() {
        sheetQueueTask?.cancel()
        sheetQueueTask = nil
        sheetQueuePending = []
        activity.resetSheetQueueProgress()
        for item in activity.phases.keys {
            if case .sheet = item { activity.phases[item] = nil }
        }
        let sheetEntryIds = activity.queueEntries.compactMap { entry -> String? in
            if case .sheet = entry.item { return entry.id }
            return nil
        }
        for id in sheetEntryIds {
            activity.cancelEntry(id: id)
        }
        activity.resetBatchIfIdle()
    }

    /// Editions of subscribed members of every set, current and next, listed but not installed.
    func subscribedSheetsMissing() -> [ChartSheets.Sheet] {
        let listed = ChartSet.all.flatMap { currentSheets(of: $0) + upcomingSheets(of: $0) }
        return listed.filter { subscriptions.sheets.contains($0.key) && !ChartSheets.isInstalled($0) }
    }

    private func bumpRevision(of set: ChartSet) {
        chartSetRevisions[set, default: 0] &+= 1
        if set == .terrainGlobal || set == .terrainRegions {
            AeroChartTileProxy.shared.terrainTiles.configure(paths: installedTerrainPaths())
        }
        if set == .sectional { sectionalSheetRevision &+= 1 }
        if set == .dtppVolumes { dtppVolumeRevision &+= 1 }
    }

    /// Whether any member of `set` is queued or transferring.
    public func isDownloading(in set: ChartSet) -> Bool {
        activity.phases.contains { item, phase in
            if case .sheet(let key) = item { return set.ownsKey(key) && phase.isActive }
            return false
        }
    }

    /// Members queued or transferring, in queue order.
    private func activeSheets() -> [ChartSheets.Sheet] {
        sheetQueuePending.filter { activity.phase(of: .sheet($0.key))?.isActive ?? false }
    }

    private static func categoryLabel(for set: ChartSet) -> String {
        switch set {
        case .dtppVolumes: "Procedures"
        case .terrainGlobal: "World Terrain"
        case .terrainRegions: "Detailed Terrain"
        default: "Sectional"
        }
    }

    private static func sheetEntryId(_ sheet: ChartSheets.Sheet) -> String {
        "sheet:\(sheet.key):\(sheet.effectiveDate)"
    }

    /// Appends `sheets` to the download queue. Members download one at a time: public gateways
    /// rate-limit a burst, and a single transfer already fills the link.
    func startSheetQueue(for sheets: [ChartSheets.Sheet]) {
        let pending = sheets.filter { !(activity.phase(of: .sheet($0.key))?.isActive ?? false) }
        guard !pending.isEmpty else { return }
        let refUtc = effectiveReferenceUtc
        for sheet in pending {
            activity.phases[.sheet(sheet.key)] = .queued
            activity.enqueueEntry(AeroDownloadQueueEntry(
                id: Self.sheetEntryId(sheet),
                item: .sheet(sheet.key),
                title: sheet.title,
                category: Self.categoryLabel(for: sheet.chartSet),
                editionLabel: sheet.effectiveFromUtc > refUtc ? "Next \(sheet.effectiveDate)" : nil,
                totalBytes: sheet.bytes,
                phase: .queued
            ))
        }
        sheetQueuePending += pending
        activity.sheetQueueBytesTotal += pending.reduce(Int64(0)) { $0 + $1.bytes }
        let previous = sheetQueueTask
        sheetQueueTask = Task { @MainActor [weak self] in
            await previous?.value
            for (index, sheet) in pending.enumerated() {
                guard let self, !Task.isCancelled else { return }
                let more = pending.dropFirst(index + 1).contains { $0.key == sheet.key }
                await self.downloadQueuedSheet(sheet, moreOfSameKey: more)
            }
            guard let self, !Task.isCancelled else { return }
            if self.activeSheets().isEmpty {
                self.sheetQueuePending = []
                self.activity.resetSheetQueueProgress()
                self.activity.resetBatchIfIdle()
            }
        }
    }

    private func downloadQueuedSheet(_ sheet: ChartSheets.Sheet, moreOfSameKey: Bool) async {
        let item = AeroDownloadItem.sheet(sheet.key)
        let entryId = Self.sheetEntryId(sheet)
        guard subscriptions.sheets.contains(sheet.key) else {
            activity.phases[item] = nil
            activity.cancelEntry(id: entryId)
            return
        }
        activity.phases[item] = .downloading(0)
        activity.updateEntryProgress(id: entryId, fraction: 0)
        do {
            _ = try await ChartSheets.install(sheet, gatewayBaseUrls: activeIpfsGatewayBaseUrls) { [weak self] fraction in
                Task { @MainActor in
                    self?.recordTransfer(of: sheet, item: item, entryId: entryId, fraction: fraction)
                }
            }
            settleTransfer(of: sheet)
            guard subscriptions.sheets.contains(sheet.key) else {
                // Removed while it was transferring: drop what just arrived.
                try? ChartSheets.removeAllEditions(of: sheet.id, set: sheet.chartSet)
                activity.phases[item] = nil
                activity.cancelEntry(id: entryId)
                return
            }
            activity.phases[item] = moreOfSameKey ? .queued : nil
            do {
                try ChartSheets.removeSupersededEditions(by: sheet, at: effectiveReferenceUtc)
            } catch {
                activity.phases[item] = .failed("Older edition not removed: \(error.localizedDescription)")
            }
            activity.finishEntry(id: entryId)
            bumpRevision(of: sheet.chartSet)
        } catch is CancellationError {
            activity.phases[item] = nil
            activity.cancelEntry(id: entryId)
        } catch {
            // A failed member leaves the queue: count it as done so the bar still reaches the end.
            settleTransfer(of: sheet)
            activity.phases[item] = .failed(error.localizedDescription)
            activity.finishEntry(id: entryId)
        }
    }

    private func recordTransfer(of sheet: ChartSheets.Sheet, item: AeroDownloadItem, entryId: String, fraction: Double) {
        guard activity.phase(of: item)?.isActive == true else { return }
        activity.phases[item] = fraction >= 0.999 ? .verifying : .downloading(fraction)
        activity.updateEntryProgress(id: entryId, fraction: fraction)
        let transferred = Int64(Double(sheet.bytes) * min(max(fraction, 0), 1))
        activity.sheetQueueBytesDone += transferred - activity.sheetBytesInFlight
        activity.sheetBytesInFlight = transferred
    }

    private func settleTransfer(of sheet: ChartSheets.Sheet) {
        activity.sheetQueueBytesDone += sheet.bytes - activity.sheetBytesInFlight
        activity.sheetBytesInFlight = 0
    }
}
