import Foundation

/// The store index records absolute paths, but iOS may move an app's data container when the app
/// is reinstalled or restored. Paths are re-resolved against the current store root so packs
/// survive the move, and pack files no readable index refers to are deleted, since nothing else
/// can reach them.
extension AeroDataPackStore {
    /// The packs in the index at `indexUrl`, or `nil` when there is no index or it cannot be read.
    nonisolated static func readableIndex(at indexUrl: URL) -> [InstalledAeroPack]? {
        guard let data = try? Data(contentsOf: indexUrl) else { return nil }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return try? decoder.decode([InstalledAeroPack].self, from: data)
    }

    /// `pack` with its path moved under `root` when the recorded file is gone but the same
    /// relative path exists under the current store root.
    nonisolated static func relocated(_ pack: InstalledAeroPack, into root: URL) -> InstalledAeroPack {
        let fm = FileManager.default
        guard !pack.isBundledSeed, !fm.fileExists(atPath: pack.filePath) else { return pack }
        let marker = "/\(root.lastPathComponent)/"
        guard let range = pack.filePath.range(of: marker, options: .backwards) else { return pack }
        let candidate = root.appendingPathComponent(String(pack.filePath[range.upperBound...]))
        guard fm.fileExists(atPath: candidate.path) else { return pack }
        var moved = pack
        moved.filePath = candidate.path
        return moved
    }

    /// Deletes files in the per-product folders under `root` that no pack in `referenced` points
    /// at; returns the bytes freed.
    @discardableResult
    nonisolated static func removeUnreferencedPackFiles(in root: URL, referenced: [InstalledAeroPack]) -> Int64 {
        let fm = FileManager.default
        let kept = Set(referenced.map { URL(fileURLWithPath: $0.filePath).resolvingSymlinksInPath().path })
        var freed: Int64 = 0
        for authority in AeroDataAuthority.allCases {
            let folder = root.appendingPathComponent(authority.rawValue, isDirectory: true)
            guard let editions = try? fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) else { continue }
            for edition in editions {
                let keys: Set<URLResourceKey> = [.fileSizeKey, .isRegularFileKey]
                let files = (try? fm.contentsOfDirectory(at: edition, includingPropertiesForKeys: Array(keys))) ?? []
                for file in files where !kept.contains(file.resolvingSymlinksInPath().path) {
                    let values = try? file.resourceValues(forKeys: keys)
                    guard values?.isRegularFile == true else { continue }
                    let size = values?.fileSize ?? 0
                    if (try? fm.removeItem(at: file)) != nil { freed += Int64(size) }
                }
                if (try? fm.contentsOfDirectory(atPath: edition.path))?.isEmpty == true {
                    try? fm.removeItem(at: edition)
                }
            }
        }
        return freed
    }
}
