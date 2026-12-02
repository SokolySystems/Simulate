import Foundation

/// Subscribing to, downloading and removing members of a ``ChartSet``: Sectional sheets and d-TPP
/// volumes. Members of every set share one queue, so downloads run one at a time.
extension AeroDataPackStore {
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

    /// Appends `sheets` to the download queue. Members download one at a time: public gateways
    /// rate-limit a burst, and a single transfer already fills the link.
    func startSheetQueue(for sheets: [ChartSheets.Sheet]) {
        let pending = sheets.filter { !(activity.phase(of: .sheet($0.key))?.isActive ?? false) }
        guard !pending.isEmpty else { return }
        for sheet in pending { activity.phases[.sheet(sheet.key)] = .queued }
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
            }
        }
    }

    private func downloadQueuedSheet(_ sheet: ChartSheets.Sheet, moreOfSameKey: Bool) async {
        let item = AeroDownloadItem.sheet(sheet.key)
        guard subscriptions.sheets.contains(sheet.key) else {
            activity.phases[item] = nil
            return
        }
        activity.phases[item] = .downloading(0)
        do {
            _ = try await ChartSheets.install(sheet, gatewayBaseUrls: activeIpfsGatewayBaseUrls) { fraction in
                Task { @MainActor [weak self] in
                    self?.recordTransfer(of: sheet, item: item, fraction: fraction)
                }
            }
            settleTransfer(of: sheet)
            guard subscriptions.sheets.contains(sheet.key) else {
                // Removed while it was transferring: drop what just arrived.
                try? ChartSheets.removeAllEditions(of: sheet.id, set: sheet.chartSet)
                activity.phases[item] = nil
                return
            }
            activity.phases[item] = moreOfSameKey ? .queued : nil
            do {
                try ChartSheets.removeSupersededEditions(by: sheet, at: effectiveReferenceUtc)
            } catch {
                activity.phases[item] = .failed("Older edition not removed: \(error.localizedDescription)")
            }
            bumpRevision(of: sheet.chartSet)
        } catch is CancellationError {
            activity.phases[item] = nil
        } catch {
            // A failed member leaves the queue: count it as done so the bar still reaches the end.
            settleTransfer(of: sheet)
            activity.phases[item] = .failed(error.localizedDescription)
        }
    }

    private func recordTransfer(of sheet: ChartSheets.Sheet, item: AeroDownloadItem, fraction: Double) {
        guard activity.phase(of: item)?.isActive == true else { return }
        activity.phases[item] = fraction >= 0.999 ? .verifying : .downloading(fraction)
        let transferred = Int64(Double(sheet.bytes) * min(max(fraction, 0), 1))
        activity.sheetQueueBytesDone += transferred - activity.sheetBytesInFlight
        activity.sheetBytesInFlight = transferred
    }

    private func settleTransfer(of sheet: ChartSheets.Sheet) {
        activity.sheetQueueBytesDone += sheet.bytes - activity.sheetBytesInFlight
        activity.sheetBytesInFlight = 0
    }
}
