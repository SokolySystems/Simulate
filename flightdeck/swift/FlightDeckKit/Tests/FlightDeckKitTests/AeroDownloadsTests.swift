import CryptoKit
import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Subscriptions and sheet downloads")
@MainActor
struct AeroDownloadsTests {
    private static let now = Date(timeIntervalSince1970: 1_796_000_000) // inside the 2026-10-29 cycle

    private static func scratchDefaults() throws -> UserDefaults {
        let suite = "aero-downloads-test-\(UUID().uuidString)"
        return try #require(UserDefaults(suiteName: suite))
    }

    private static func sheetEntry(_ id: String, from: String, until: String, sha: String, cid: String) -> String {
        """
        {"authority": "faa_vfr_sectional_chartpack", "airac": "x", "effective_on": "\(from.prefix(10))",
         "next_effective_on": "\(until.prefix(10))", "effective_from_utc": "\(from)",
         "effective_until_utc": "\(until)", "file": "sectional-\(id).chartpack",
         "url": "file:///missing-\(id)", "ipfs_cid": "\(cid)", "sha256_hex": "\(sha)", "size_bytes": 4104}
        """
    }

    @Test("Subscriptions survive a relaunch and start out unstored")
    func subscriptionsPersist() throws {
        let defaults = try Self.scratchDefaults()
        let first = AeroSubscriptions(defaults: defaults)
        #expect(!first.isStored)
        first.set(.product(.faaVfrTerminal), subscribed: true)
        first.subscribe(sheets: ["los-angeles", "seattle"])
        first.set(.sheet("seattle"), subscribed: false)

        let relaunched = AeroSubscriptions(defaults: defaults)
        #expect(relaunched.isStored)
        #expect(relaunched.products == [.faaVfrTerminal])
        #expect(relaunched.sheets == ["los-angeles"])
        #expect(relaunched.contains(.sheet("los-angeles")))
        relaunched.unsubscribeAllSheets()
        #expect(AeroSubscriptions(defaults: defaults).sheets.isEmpty)
    }

    @Test("The next edition's sheets are listed apart from the edition in effect")
    func upcomingSheetsListed() {
        let sha = String(repeating: "c", count: 64)
        let json = "{\"entries\": [" + [
            Self.sheetEntry("seattle", from: "2026-10-29T09:01:00Z", until: "2026-12-24T09:01:00Z", sha: sha, cid: "a"),
            Self.sheetEntry("seattle", from: "2026-12-24T09:01:00Z", until: "2027-02-18T09:01:00Z", sha: sha, cid: "b"),
            Self.sheetEntry("denver", from: "2026-12-24T09:01:00Z", until: "2027-02-18T09:01:00Z", sha: sha, cid: "c"),
            Self.sheetEntry("denver", from: "2027-02-18T09:01:00Z", until: "2027-04-15T09:01:00Z", sha: sha, cid: "d"),
        ].joined(separator: ",") + "]}"
        let entries = AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8))
        #expect(SectionalChartpack.sheets(in: entries, at: Self.now).map(\.id) == ["seattle"])
        let upcoming = SectionalChartpack.upcomingSheets(in: entries, at: Self.now)
        #expect(upcoming.map(\.id) == ["denver", "seattle"])
        #expect(upcoming.allSatisfy { $0.effectiveDate == "2026-12-24" })
    }

    @Test("A sheet download reports progress, records its host, and removal deletes every edition")
    func installReportsProgress() async throws {
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("downloads-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: base) }
        let gateway = base.appendingPathComponent("ipfs", isDirectory: true)
        try FileManager.default.createDirectory(at: gateway, withIntermediateDirectories: true)
        let body = Data("MLCHART1".utf8) + Data((0..<4096).map { UInt8($0 % 251) })
        try body.write(to: gateway.appendingPathComponent("bafyprogress"))
        let sha = SHA256.hash(data: body).map { String(format: "%02x", $0) }.joined()
        let json = "{\"entries\": [" + Self.sheetEntry(
            "seattle", from: "2026-10-29T09:01:00Z", until: "2026-12-24T09:01:00Z", sha: sha, cid: "bafyprogress"
        ) + "]}"
        let sheet = try #require(SectionalChartpack.sheets(
            in: AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8)), at: Self.now
        ).first)
        let root = base.appendingPathComponent("store", isDirectory: true)
        let fractions = FractionLog()
        let gatewayBase = gateway.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/"))

        _ = try await SectionalChartpack.install(sheet, gatewayBaseUrls: [gatewayBase], root: root) { fraction in
            fractions.append(fraction)
        }
        #expect(SectionalChartpack.isInstalled(sheet, root: root))
        #expect(fractions.values.last ?? 0 >= 0.99, "progress must reach the end")
        #expect(SectionalChartpack.sourceHost(of: sheet, root: root) == gateway.host)
        #expect(SectionalChartpack.installedSheetIds(root: root) == ["seattle"])

        try SectionalChartpack.removeAllEditions(of: "seattle", root: root)
        #expect(SectionalChartpack.installedSheetIds(root: root).isEmpty)
    }

    @Test("A 429 waits for its Retry-After; other errors do not")
    func rateLimitDelay() {
        let limited = NSError(domain: "AeroDataStore", code: 429, userInfo: ["AeroRetryAfterSeconds": 7.0])
        #expect(AeroPackStreamDownloader.rateLimitDelay(for: limited) == 7)
        let unbounded = NSError(domain: "AeroDataStore", code: 429, userInfo: ["AeroRetryAfterSeconds": 600.0])
        #expect(AeroPackStreamDownloader.rateLimitDelay(for: unbounded) == 30)
        #expect(AeroPackStreamDownloader.rateLimitDelay(for: NSError(domain: "AeroDataStore", code: 404)) == nil)
        #expect(AeroPackStreamDownloader.rateLimitDelay(for: URLError(.timedOut)) == nil)
    }

    nonisolated private static let stagedResources = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent()
        .appendingPathComponent("../../../../../target/ipad-bundle-resources")
        .standardizedFileURL

    @Test(
        "Subscriptions stored before built-in editions counted gain them once, and a removal sticks",
        .enabled(if:
            FileManager.default.fileExists(
                atPath: stagedResources.appendingPathComponent("chart_faa_ifr_low.json").path
            )
            && FileManager.default.fileExists(
                atPath: stagedResources.appendingPathComponent("ifr_low.pmtiles").path
            )
        )
    )
    func builtInEditionsMigrate() throws {
        let defaults = try Self.scratchDefaults()
        let seededEarlier = AeroSubscriptions(defaults: defaults)
        seededEarlier.set(.product(.faaCifp), subscribed: true)
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("seed-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }

        let store = AeroDataPackStore(
            storeDirectory: root, resourceDirectoryOverride: Self.stagedResources, subscriptionDefaults: defaults
        )
        #expect(store.subscriptions.products.contains(.faaIfrLow))
        #expect(store.subscriptions.products.contains(.faaCifp))
        #expect(!store.subscriptions.products.contains(.faaVfrSectional))

        store.removeProduct(.faaIfrLow)
        let relaunched = AeroDataPackStore(
            storeDirectory: root, resourceDirectoryOverride: Self.stagedResources, subscriptionDefaults: defaults
        )
        #expect(!relaunched.subscriptions.products.contains(.faaIfrLow))
    }

    @Test("The whole-US raster Sectional is not offered; the per-sheet packs replace it")
    func downloadableProducts() {
        #expect(!AeroDataPackStore.downloadableProducts.contains(.faaVfrSectional))
        #expect(AeroDataPackStore.downloadableProducts.contains(.faaVfrTerminal))
    }

    @Test("US VFR chart status reflects installed Sectional sheets without legacy single-file archive")
    func usVfrChartStatusFromSectionalSheets() async throws {
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("vfr-status-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: base) }
        let storeDir = base.appendingPathComponent("store", isDirectory: true)
        let sectionalRoot = base.appendingPathComponent("chartpack", isDirectory: true)
        let gateway = base.appendingPathComponent("ipfs", isDirectory: true)
        try FileManager.default.createDirectory(at: gateway, withIntermediateDirectories: true)

        let body = Data("MLCHART1".utf8) + Data((0..<2048).map { UInt8($0 % 251) })
        try body.write(to: gateway.appendingPathComponent("bafystatus"))
        let sha = SHA256.hash(data: body).map { String(format: "%02x", $0) }.joined()
        let json = "{\"entries\": [" + Self.sheetEntry(
            "seattle", from: "2026-10-29T09:01:00Z", until: "2026-12-24T09:01:00Z", sha: sha, cid: "bafystatus"
        ) + "]}"
        let sheet = try #require(SectionalChartpack.sheets(
            in: AeroDataPackStore.parseRemoteManifestEntries(Data(json.utf8)), at: Self.now
        ).first)

        let defaults = try Self.scratchDefaults()
        let store = AeroDataPackStore(storeDirectory: storeDir, subscriptionDefaults: defaults)
        store.removeOrOffloadPack(for: .faaVfrSectional)
        #expect(store.usVfrChartStatus(at: Self.now, sectionalRoot: sectionalRoot) == .notDownloaded)

        let gatewayBase = gateway.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        _ = try await ChartSheets.install(sheet, gatewayBaseUrls: [gatewayBase], root: sectionalRoot)

        let validStatus = store.usVfrChartStatus(at: Self.now, sectionalRoot: sectionalRoot)
        #expect(validStatus.isValidForUse)

        let beforeEffective = Date(timeIntervalSince1970: 1_793_000_000) // before 2026-10-29
        #expect(store.usVfrChartStatus(at: beforeEffective, sectionalRoot: sectionalRoot) == .notYetEffective)

        let afterExpiry = Date(timeIntervalSince1970: 1_799_000_000) // after 2026-12-24
        #expect(store.usVfrChartStatus(at: afterExpiry, sectionalRoot: sectionalRoot).isExpiredInvalid)
    }

    @Test("Unified download activity tracks monotonic byte-weighted progress, active items, and cancellations")
    func unifiedDownloadActivityQueue() {
        let activity = AeroDownloadActivity()
        let e1 = AeroDownloadQueueEntry(
            id: "product:faa-cifp:2026-10-29",
            item: .product(.faaCifp),
            title: "Procedures & Airways",
            category: "Navdata",
            totalBytes: 100
        )
        let e2 = AeroDownloadQueueEntry(
            id: "sheet:seattle:2026-10-29",
            item: .sheet("seattle"),
            title: "Seattle",
            category: "Sectional",
            totalBytes: 300
        )
        let e3 = AeroDownloadQueueEntry(
            id: "sheet:denver:2026-10-29",
            item: .sheet("denver"),
            title: "Denver",
            category: "Sectional",
            totalBytes: 200
        )

        activity.enqueueEntry(e1)
        activity.enqueueEntry(e2)
        activity.enqueueEntry(e3)
        #expect(activity.totalBatchBytes == 600)
        #expect(activity.totalBatchItems == 3)
        #expect(activity.queuedTransfers.count == 3)
        #expect(activity.currentTransfers.isEmpty)

        activity.updateEntryProgress(id: e1.id, fraction: 0.5)
        #expect(activity.currentTransfers.map(\.id) == [e1.id])
        #expect(activity.queuedTransfers.map(\.id) == [e2.id, e3.id])
        #expect(activity.completedBatchBytes == 50)
        let fracAtHalf = activity.overallFraction
        #expect(abs(fracAtHalf - (50.0 / 600.0)) < 0.001)

        activity.finishEntry(id: e1.id)
        #expect(activity.completedBatchItems == 1)
        #expect(activity.completedBatchBytes == 100)
        #expect(activity.overallFraction >= fracAtHalf)
        #expect(abs(activity.overallFraction - (100.0 / 600.0)) < 0.001)

        activity.cancelEntry(id: e3.id)
        #expect(activity.totalBatchBytes == 400)
        #expect(activity.totalBatchItems == 2)
        #expect(activity.queuedTransfers.map(\.id) == [e2.id])

        activity.updateEntryProgress(id: e2.id, fraction: 0.5)
        #expect(activity.completedBatchBytes == 250)
        #expect(abs(activity.overallFraction - (250.0 / 400.0)) < 0.001)

        activity.finishEntry(id: e2.id)
        #expect(!activity.isBusy)
        #expect(activity.totalBatchBytes == 0)
        #expect(activity.completedBatchBytes == 0)
        #expect(activity.totalBatchItems == 0)
        #expect(activity.completedBatchItems == 0)
    }
}

/// Collects progress fractions reported from any thread.
private final class FractionLog: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: [Double] = []

    func append(_ value: Double) {
        lock.lock()
        stored.append(value)
        lock.unlock()
    }

    var values: [Double] {
        lock.lock()
        defer { lock.unlock() }
        return stored
    }
}
