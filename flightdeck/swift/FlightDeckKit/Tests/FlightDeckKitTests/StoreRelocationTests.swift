import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Store survives a moved app container")
@MainActor
struct StoreRelocationTests {
    private struct Layout {
        let root: URL
        let kept: URL
        let orphan: URL
    }

    /// A store whose index was written when the container lived elsewhere, holding one indexed
    /// pack and one file no index entry names.
    private static func layout(indexBody: Data?) throws -> Layout {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("relocate-\(UUID().uuidString)", isDirectory: true)
            .appendingPathComponent("AeroDataStore", isDirectory: true)
        let kept = root.appendingPathComponent("faa-cifp/2099-01-01/cifp_procedures.bin")
        let orphan = root.appendingPathComponent("faa-vfr-sectional/2026-10-29/vfr_sectional.pmtiles")
        for file in [kept, orphan] {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(repeating: 7, count: 64).write(to: file)
        }
        let index = root.appendingPathComponent("store_index.json")
        if let indexBody {
            try indexBody.write(to: index)
        } else {
            let oldPath = "/var/mobile/Containers/Data/Application/OLD-CONTAINER/Library/Application Support/"
                + "AeroDataStore/faa-cifp/2099-01-01/cifp_procedures.bin"
            let pack = InstalledAeroPack(
                authority: .faaCifp, airacCode: "9901", effectiveDate: "2099-01-01", expiresDate: "2099-01-29",
                effectiveFromUtc: Date(timeIntervalSince1970: 0),
                effectiveUntilUtc: Date(timeIntervalSince1970: 4_102_444_800),
                sha256Hex: String(repeating: "0", count: 64), sizeBytes: 64, minZoom: 0, maxZoom: 0,
                bounds: [], filePath: oldPath, isBundledSeed: false
            )
            let encoder = JSONEncoder()
            encoder.dateEncodingStrategy = .iso8601
            try encoder.encode([pack]).write(to: index)
        }
        return Layout(root: root, kept: kept, orphan: orphan)
    }

    @Test("Indexed packs are found under the new container and unindexed pack files are deleted")
    func relocatesAndSweeps() throws {
        let l = try Self.layout(indexBody: nil)
        defer { try? FileManager.default.removeItem(at: l.root.deletingLastPathComponent()) }
        let store = AeroDataPackStore(storeDirectory: l.root)
        let cifp = try #require(store.installedPacks.first { $0.authority == .faaCifp && !$0.isBundledSeed })
        #expect(URL(fileURLWithPath: cifp.filePath).resolvingSymlinksInPath() == l.kept.resolvingSymlinksInPath())
        #expect(FileManager.default.fileExists(atPath: l.kept.path))
        #expect(!FileManager.default.fileExists(atPath: l.orphan.path))
    }

    @Test("An unreadable index deletes nothing")
    func unreadableIndexKeepsFiles() throws {
        let l = try Self.layout(indexBody: Data("not json".utf8))
        defer { try? FileManager.default.removeItem(at: l.root.deletingLastPathComponent()) }
        _ = AeroDataPackStore(storeDirectory: l.root)
        #expect(FileManager.default.fileExists(atPath: l.kept.path))
        #expect(FileManager.default.fileExists(atPath: l.orphan.path))
    }
}
