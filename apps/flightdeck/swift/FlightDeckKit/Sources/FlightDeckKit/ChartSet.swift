import Foundation

/// A family of published files downloaded member by member: the VFR Sectional as one chart pack
/// per FAA sheet, or the d-TPP as one plate pack per FAA volume. Each member is listed by the
/// manifest under ``manifestAuthority``, verified against its SHA-256 and header, and kept per
/// edition so the next one can be fetched before it takes effect.
public struct ChartSet: Sendable, Hashable {
    /// Manifest authority slug of a member entry.
    public let manifestAuthority: String
    /// Published file names are `<filePrefix><id>.<fileExtension>`.
    public let filePrefix: String
    /// Extension of a member file.
    public let fileExtension: String
    /// The bytes every member file starts with.
    public let magic: Data
    /// Folder under the data store that holds installed members.
    public let directoryName: String
    /// Prefix of subscription and progress keys. Empty for the Sectional, whose subscriptions were
    /// stored by bare sheet id before other sets existed.
    public let keyPrefix: String

    /// The VFR Sectional, one lossless chart pack per FAA sheet.
    public static let sectional = ChartSet(
        manifestAuthority: "faa_vfr_sectional_chartpack",
        filePrefix: "sectional-",
        fileExtension: "chartpack",
        magic: Data("MLCHART1".utf8),
        directoryName: "chartpack",
        keyPrefix: ""
    )

    /// The FAA d-TPP terminal procedures, one FBDTPP01 plate pack per FAA volume.
    public static let dtppVolumes = ChartSet(
        manifestAuthority: "faa_dtpp_volume",
        filePrefix: "dtpp-",
        fileExtension: "bin",
        magic: Data("FBDTPP01".utf8),
        directoryName: "dtpp-volumes",
        keyPrefix: "dtpp/"
    )

    /// Global low-resolution Terrarium terrain, one pack, so 3D terrain works offline anywhere.
    public static let terrainGlobal = ChartSet(
        manifestAuthority: "world_terrain_dem",
        filePrefix: "dem-",
        fileExtension: "pmtiles",
        magic: Data("PMTiles".utf8),
        directoryName: "terrain-global",
        keyPrefix: "terrain/"
    )

    /// High-resolution Terrarium terrain, one pack per region.
    public static let terrainRegions = ChartSet(
        manifestAuthority: "world_terrain_dem_region",
        filePrefix: "dem-",
        fileExtension: "pmtiles",
        magic: Data("PMTiles".utf8),
        directoryName: "terrain-regions",
        keyPrefix: "terrain-region/"
    )

    /// Every set the store lists and downloads.
    public static let all: [ChartSet] = [.sectional, .dtppVolumes, .terrainGlobal, .terrainRegions]

    /// Where members of this set are installed.
    public var defaultRootDirectory: URL {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        return support
            .appendingPathComponent("AeroDataStore", isDirectory: true)
            .appendingPathComponent(directoryName, isDirectory: true)
    }

    /// Whether a subscription or progress key names a member of this set.
    public func ownsKey(_ key: String) -> Bool {
        keyPrefix.isEmpty ? !key.contains("/") : key.hasPrefix(keyPrefix)
    }

    /// The member id a key of this set names.
    public func memberId(ofKey key: String) -> String {
        String(key.dropFirst(keyPrefix.count))
    }

    /// Whether a manifest entry belongs to this set.
    func lists(_ entry: RemoteAeroManifestEntry) -> Bool {
        entry.authority.lowercased().replacingOccurrences(of: "-", with: "_") == manifestAuthority
    }
}
