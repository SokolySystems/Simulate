import Foundation

/// The VFR Sectional's sheets, under the name the map's chart layer uses.
public typealias SectionalChartpack = ChartSheets

/// Members of a ``ChartSet``, one file per member per edition: listing them from a manifest,
/// installing, finding and removing them. Sectional sheets are kept losslessly on their published
/// Lambert grid and drawn by the map's GPU chart layer; d-TPP volumes feed the plate viewer. Only
/// members the user subscribes to are downloaded, since a full set is gigabytes.
public enum ChartSheets {
    /// Manifest authority slug of a Sectional chart-pack sheet entry.
    public static let manifestAuthority = ChartSet.sectional.manifestAuthority

    private static let markerExtension = "installed.json"

    /// One published member of one edition.
    public struct Sheet: Sendable, Equatable, Identifiable {
        /// The set the member belongs to.
        public let chartSet: ChartSet
        /// Member slug, e.g. `los-angeles` or `ne-1`, taken from the published file name.
        public let id: String
        /// Display name, e.g. `Los Angeles` or `Northeast 1`.
        public let title: String
        /// Two-letter state codes covered, when published.
        public let states: [String]
        /// Edition effective date (`YYYY-MM-DD`), which also names the install directory.
        public let effectiveDate: String
        /// Start of the edition's validity.
        public let effectiveFromUtc: Date
        /// End of the edition's validity.
        public let effectiveUntilUtc: Date
        /// Release download URL, the fallback after IPFS.
        public let url: String
        /// IPFS CID, fetched through the gateways first.
        public let cid: String?
        /// Expected SHA-256 of the file, lowercase hex.
        public let sha256Hex: String
        /// File size in bytes.
        public let bytes: Int64
        /// Coverage `[west, south, east, north]`, when published.
        public let bounds: [Double]?
        /// Finer coverage boxes `[west, south, east, north]`, when published.
        public let coverage: [[Double]]?

        /// The subscription and progress key, unique across sets.
        public var key: String { chartSet.keyPrefix + id }

        /// Whether the edition is in effect at `date`.
        public func isEffective(at date: Date) -> Bool {
            effectiveFromUtc <= date && date < effectiveUntilUtc
        }

        /// The member a manifest entry describes, or `nil` for another set or an entry missing
        /// its validity window.
        public init?(entry: RemoteAeroManifestEntry, set: ChartSet = .sectional) {
            guard set.lists(entry),
                  let fromText = entry.effectiveFromUtc,
                  let untilText = entry.effectiveUntilUtc,
                  let from = AiracCycleGrid.parseIso8601Utc(fromText),
                  let until = AiracCycleGrid.parseIso8601Utc(untilText) else {
                return nil
            }
            let fileName = (entry.file ?? URL(string: entry.url)?.lastPathComponent ?? entry.url)
            var slug = (fileName as NSString).deletingPathExtension
            if slug.hasPrefix(set.filePrefix) { slug.removeFirst(set.filePrefix.count) }
            guard !slug.isEmpty else { return nil }
            self.chartSet = set
            self.id = slug
            self.title = entry.title ?? Self.titleFromSlug(slug)
            self.states = entry.states ?? []
            self.effectiveDate = entry.effectiveOn
            self.effectiveFromUtc = from
            self.effectiveUntilUtc = until
            self.url = entry.url
            self.cid = entry.cid
            self.sha256Hex = entry.sha256.lowercased()
            self.bytes = entry.bytes
            self.bounds = entry.bounds
            self.coverage = entry.coverage
        }

        private static func titleFromSlug(_ slug: String) -> String {
            slug.split(separator: "-").map { $0.prefix(1).uppercased() + $0.dropFirst() }.joined(separator: " ")
        }
    }

    /// What an install records beside its file, so installed members are found and their validity
    /// checked offline, without the manifest.
    private struct InstallRecord: Codable {
        let id: String
        let sha256Hex: String
        let effectiveFromUtc: Date
        let effectiveUntilUtc: Date
        /// Host that served the bytes, so a device check can tell an IPFS gateway from a Release.
        let sourceHost: String?
    }

    /// Where Sectional sheets are installed by default.
    public static var defaultRootDirectory: URL { ChartSet.sectional.defaultRootDirectory }

    private static func fileUrl(for sheet: Sheet, root: URL?) -> URL {
        (root ?? sheet.chartSet.defaultRootDirectory)
            .appendingPathComponent(sheet.effectiveDate, isDirectory: true)
            .appendingPathComponent("\(sheet.chartSet.filePrefix)\(sheet.id).\(sheet.chartSet.fileExtension)")
    }

    private static func markerUrl(forPack file: URL) -> URL {
        file.deletingPathExtension().appendingPathExtension(markerExtension)
    }

    /// The members of `set` in `entries` whose edition is in effect at `date`, by title. Where two
    /// editions of a member overlap, as yearly terrain editions do, the newer one is listed.
    public static func sheets(
        in entries: [RemoteAeroManifestEntry],
        at date: Date,
        set: ChartSet = .sectional
    ) -> [Sheet] {
        var byId: [String: Sheet] = [:]
        for sheet in entries.compactMap({ Sheet(entry: $0, set: set) }) where sheet.isEffective(at: date) {
            if let listed = byId[sheet.id], listed.effectiveFromUtc >= sheet.effectiveFromUtc { continue }
            byId[sheet.id] = sheet
        }
        return byId.values.sorted { $0.title < $1.title }
    }

    /// The members of `set` of the earliest edition in `entries` that starts after `date`, by
    /// title: the next edition, published ahead of its effective date.
    public static func upcomingSheets(
        in entries: [RemoteAeroManifestEntry],
        at date: Date,
        set: ChartSet = .sectional
    ) -> [Sheet] {
        let future = entries.compactMap { Sheet(entry: $0, set: set) }.filter { $0.effectiveFromUtc > date }
        guard let next = future.map(\.effectiveFromUtc).min() else { return [] }
        var byId: [String: Sheet] = [:]
        for sheet in future where sheet.effectiveFromUtc == next {
            byId[sheet.id] = sheet
        }
        return byId.values.sorted { $0.title < $1.title }
    }

    /// Install records of every member file of `set` under `root`, with their files.
    private static func installed(set: ChartSet, root: URL?) -> [(file: URL, record: InstallRecord)] {
        let fm = FileManager.default
        let base = root ?? set.defaultRootDirectory
        guard let cycles = try? fm.contentsOfDirectory(at: base, includingPropertiesForKeys: nil) else { return [] }
        var found: [(file: URL, record: InstallRecord)] = []
        for cycle in cycles {
            guard let files = try? fm.contentsOfDirectory(at: cycle, includingPropertiesForKeys: nil) else { continue }
            for file in files where file.pathExtension == set.fileExtension {
                if let record = readRecord(forPack: file) { found.append((file, record)) }
            }
        }
        return found
    }

    /// Slugs of every installed member of `set`, of any edition.
    public static func installedSheetIds(set: ChartSet = .sectional, root: URL? = nil) -> Set<String> {
        Set(installed(set: set, root: root).map(\.record.id))
    }

    /// Removes every installed edition of member `id` of `set`.
    public static func removeAllEditions(of id: String, set: ChartSet = .sectional, root: URL? = nil) throws {
        let fm = FileManager.default
        let base = root ?? set.defaultRootDirectory
        guard let cycles = try? fm.contentsOfDirectory(at: base, includingPropertiesForKeys: nil) else { return }
        for cycle in cycles {
            let file = cycle.appendingPathComponent("\(set.filePrefix)\(id).\(set.fileExtension)")
            for url in [markerUrl(forPack: file), file] where fm.fileExists(atPath: url.path) {
                try fm.removeItem(at: url)
            }
        }
    }

    /// The host that served an installed member, when recorded.
    public static func sourceHost(of sheet: Sheet, root: URL? = nil) -> String? {
        readRecord(forPack: fileUrl(for: sheet, root: root))?.sourceHost
    }

    /// Whether `sheet` is installed and verified.
    public static func isInstalled(_ sheet: Sheet, root: URL? = nil) -> Bool {
        let file = fileUrl(for: sheet, root: root)
        guard let record = readRecord(forPack: file) else { return false }
        return record.sha256Hex == sheet.sha256Hex && FileManager.default.fileExists(atPath: file.path)
    }

    /// Aggregate validity counts across distinct member IDs installed for a ``ChartSet``.
    public struct SetInstallSummary: Equatable, Sendable {
        public let validCount: Int
        public let expiredCount: Int
        public let upcomingOnlyCount: Int
        public let activeEffectiveFromUtc: Date?
        public let latestExpiredUntilUtc: Date?

        public init(
            validCount: Int = 0,
            expiredCount: Int = 0,
            upcomingOnlyCount: Int = 0,
            activeEffectiveFromUtc: Date? = nil,
            latestExpiredUntilUtc: Date? = nil
        ) {
            self.validCount = validCount
            self.expiredCount = expiredCount
            self.upcomingOnlyCount = upcomingOnlyCount
            self.activeEffectiveFromUtc = activeEffectiveFromUtc
            self.latestExpiredUntilUtc = latestExpiredUntilUtc
        }
    }

    /// Summarizes distinct installed member IDs of `set` at `date`.
    public static func installSummary(at date: Date, set: ChartSet = .sectional, root: URL? = nil) -> SetInstallSummary {
        var byId: [String: [InstallRecord]] = [:]
        for (_, record) in installed(set: set, root: root) {
            byId[record.id, default: []].append(record)
        }
        var validCount = 0
        var expiredCount = 0
        var upcomingOnlyCount = 0
        var activeEffectiveFromUtc: Date?
        var latestExpiredUntilUtc: Date?
        for records in byId.values {
            let active = records.filter { $0.effectiveFromUtc <= date && date < $0.effectiveUntilUtc }
            if let earliestActive = active.map(\.effectiveFromUtc).min() {
                validCount += 1
                if let current = activeEffectiveFromUtc {
                    activeEffectiveFromUtc = min(current, earliestActive)
                } else {
                    activeEffectiveFromUtc = earliestActive
                }
            } else {
                let expired = records.filter { date >= $0.effectiveUntilUtc }
                if let latestExpired = expired.map(\.effectiveUntilUtc).max() {
                    expiredCount += 1
                    if let current = latestExpiredUntilUtc {
                        latestExpiredUntilUtc = max(current, latestExpired)
                    } else {
                        latestExpiredUntilUtc = latestExpired
                    }
                } else if records.contains(where: { $0.effectiveFromUtc > date }) {
                    upcomingOnlyCount += 1
                }
            }
        }
        return SetInstallSummary(
            validCount: validCount,
            expiredCount: expiredCount,
            upcomingOnlyCount: upcomingOnlyCount,
            activeEffectiveFromUtc: activeEffectiveFromUtc,
            latestExpiredUntilUtc: latestExpiredUntilUtc
        )
    }

    /// Paths of every verified installed member of `set` whose edition is in effect at `date`, sorted.
    public static func installedPaths(at date: Date, set: ChartSet = .sectional, root: URL? = nil) -> [String] {
        installed(set: set, root: root)
            .filter { $0.record.effectiveFromUtc <= date && date < $0.record.effectiveUntilUtc }
            .map(\.file.path)
            .sorted()
    }

    /// `(id, path)` pairs of every verified installed member of `set` whose edition is in effect at `date`, sorted by `id`.
    public static func installedEntries(at date: Date, set: ChartSet = .sectional, root: URL? = nil) -> [(id: String, path: String)] {
        installed(set: set, root: root)
            .filter { $0.record.effectiveFromUtc <= date && date < $0.record.effectiveUntilUtc }
            .map { (id: $0.record.id, path: $0.file.path) }
            .sorted { $0.id < $1.id }
    }

    private static func readRecord(forPack file: URL) -> InstallRecord? {
        guard let data = try? Data(contentsOf: markerUrl(forPack: file)) else { return nil }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return try? decoder.decode(InstallRecord.self, from: data)
    }

    /// Downloads `sheet` through `gatewayBaseUrls` by CID, then from its Release URL, verifies its
    /// header and SHA-256, and installs it; returns its path. `onProgress` receives the transfer
    /// fraction. A gateway that answers 429 is asked again after its Retry-After, a few times,
    /// before the next source is tried.
    public static func install(
        _ sheet: Sheet,
        gatewayBaseUrls: [String],
        root: URL? = nil,
        onProgress: @escaping @Sendable (Double) -> Void = { _ in }
    ) async throws -> String {
        let destination = fileUrl(for: sheet, root: root)
        if isInstalled(sheet, root: root) { return destination.path }
        try FileManager.default.createDirectory(
            at: destination.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        AeroChartTileProxy.markExcludedFromBackup(root ?? sheet.chartSet.defaultRootDirectory)
        // IPFS first, the Release URL as fallback; both are held to the member's SHA-256.
        var sources = sheet.cid.map { cid in gatewayBaseUrls.map { "\($0)/\(cid)" } } ?? []
        sources.append(sheet.url)
        var lastError: Error = URLError(.badURL)
        for source in sources {
            guard let url = URL(string: source) else { continue }
            var attempts = 0
            while true {
                do {
                    try await download(url, sheet: sheet, to: destination, onProgress: onProgress)
                    try writeRecord(for: sheet, at: destination, sourceHost: url.host)
                    return destination.path
                } catch {
                    lastError = error
                    try Task.checkCancellation()
                    attempts = attempts.addingReportingOverflow(1).partialValue
                    guard attempts < 4, let delay = AeroPackStreamDownloader.rateLimitDelay(for: error) else { break }
                    try await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
                }
            }
        }
        throw lastError
    }

    private static func writeRecord(for sheet: Sheet, at destination: URL, sourceHost: String?) throws {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .iso8601
        let record = InstallRecord(
            id: sheet.id,
            sha256Hex: sheet.sha256Hex,
            effectiveFromUtc: sheet.effectiveFromUtc,
            effectiveUntilUtc: sheet.effectiveUntilUtc,
            sourceHost: sourceHost
        )
        try encoder.encode(record).write(to: markerUrl(forPack: destination), options: .atomic)
        AeroChartTileProxy.markExcludedFromBackup(destination)
    }

    /// Removes the installed editions of `sheet`'s member that started before it, once `sheet` is
    /// in effect at `date`: the newer edition replaces them. Editions of a member that has not yet
    /// taken effect stay, so the one in use is never removed early.
    public static func removeSupersededEditions(by sheet: Sheet, at date: Date, root: URL? = nil) throws {
        guard sheet.isEffective(at: date), isInstalled(sheet, root: root) else { return }
        let fm = FileManager.default
        for (file, record) in installed(set: sheet.chartSet, root: root)
        where record.id == sheet.id && record.effectiveFromUtc < sheet.effectiveFromUtc {
            for url in [markerUrl(forPack: file), file] where fm.fileExists(atPath: url.path) {
                try fm.removeItem(at: url)
            }
        }
    }

    /// Removes one installed edition of a member.
    public static func remove(_ sheet: Sheet, root: URL? = nil) throws {
        let file = fileUrl(for: sheet, root: root)
        let fm = FileManager.default
        for url in [markerUrl(forPack: file), file] where fm.fileExists(atPath: url.path) {
            try fm.removeItem(at: url)
        }
    }

    private static func download(
        _ url: URL,
        sheet: Sheet,
        to destination: URL,
        onProgress: @escaping @Sendable (Double) -> Void
    ) async throws {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 3600
        let temporary = try await AeroPackStreamDownloader.download(
            from: url,
            configuration: configuration,
            expectedBytes: sheet.bytes,
            onProgress: onProgress
        )
        defer { try? FileManager.default.removeItem(at: temporary) }
        let handle = try FileHandle(forReadingFrom: temporary)
        let header = try handle.read(upToCount: sheet.chartSet.magic.count) ?? Data()
        try handle.close()
        guard header == sheet.chartSet.magic else { throw URLError(.cannotDecodeContentData) }
        let sha = try AeroDataPackStore.computeFileSha256Hex(at: temporary)
        guard sha.lowercased() == sheet.sha256Hex else { throw URLError(.cannotDecodeContentData) }
        if FileManager.default.fileExists(atPath: destination.path) {
            try FileManager.default.removeItem(at: destination)
        }
        try FileManager.default.moveItem(at: temporary, to: destination)
    }
}
