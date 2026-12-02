import Foundation

extension AeroDataPackStore {
    /// The plate pack at `path`, opened once and reused while it stays installed.
    func plateArchive(at path: String) -> DtppPlateArchive {
        if let cached = plateArchiveCache[path] { return cached }
        let archive = DtppPlateArchive.reader(forPackPath: path)
        plateArchiveCache = plateArchiveCache.filter { FileManager.default.fileExists(atPath: $0.key) }
        plateArchiveCache[path] = archive
        return archive
    }
}
