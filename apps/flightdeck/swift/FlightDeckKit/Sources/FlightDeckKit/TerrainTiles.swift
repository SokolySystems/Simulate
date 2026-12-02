import Foundation

/// Installed offline terrain: the global low-resolution pack and any downloaded high-resolution
/// regions, all Terrarium tiles interchangeable with the online Mapterhorn source. A tile comes
/// from the most detailed pack that holds it, so a region overrides the global pack where both
/// cover the same tile.
public final class TerrainTiles: @unchecked Sendable {
    /// The online Terrarium source the offline packs match tile for tile.
    public static let onlineTemplate = "https://tiles.mapterhorn.com/{z}/{x}/{y}.webp"
    /// Highest zoom the online source serves.
    public static let onlineMaxZoom = 12

    private let lock = NSLock()
    // Guarded by `lock`; most detailed pack first.
    private var readers: [PmtilesArchiveReader] = []
    private var configuredPaths: [String] = []

    public init() {}

    /// Opens the packs at `paths`, replacing those opened before; the same paths again change
    /// nothing. Unreadable files are skipped.
    public func configure(paths: [String]) {
        let wanted = paths.sorted()
        guard lock.withLock({ configuredPaths != wanted }) else { return }
        let opened = paths.compactMap(PmtilesArchiveReader.init(filePath:))
            .sorted { $0.maxZoom == $1.maxZoom ? $0.filePath < $1.filePath : $0.maxZoom > $1.maxZoom }
        lock.withLock {
            readers = opened
            configuredPaths = wanted
        }
    }

    /// Whether any pack is installed.
    public var isEmpty: Bool { lock.withLock { readers.isEmpty } }

    /// Highest zoom any installed pack serves, or `nil` when none is installed.
    public var maxZoom: Int? { lock.withLock { readers.first?.maxZoom } }

    /// The tile at `(z, x, y)` from the most detailed pack that holds it.
    public func tileData(z: Int, x: Int, y: Int) -> Data? {
        let candidates = lock.withLock { readers }
        return candidates.lazy.compactMap { $0.tileData(z: z, x: x, y: y) }.first
    }

    /// The online URL of a tile, for when no pack holds it.
    public static func onlineUrl(z: Int, x: Int, y: Int) -> URL? {
        URL(string: onlineTemplate
            .replacingOccurrences(of: "{z}", with: "\(z)")
            .replacingOccurrences(of: "{x}", with: "\(x)")
            .replacingOccurrences(of: "{y}", with: "\(y)"))
    }
}
