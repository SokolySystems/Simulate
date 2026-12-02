import Foundation

/// A provider of terminal procedure plates. The FAA d-TPP is one; a licensed provider such as
/// Jeppesen joins by conforming and being registered with ``AeroDataPackStore/additionalPlateSources``,
/// without changes to the plate viewer or the map overlay.
public protocol PlateSource: Sendable {
    /// The ``ChartProviderRegistry`` id of the provider, stamped on every descriptor it returns.
    var providerId: String { get }
    /// Plates at `airportCode` (FAA or ICAO ident), optionally of one kind.
    func plates(forAirport airportCode: String, kind: ProcedurePlateKind?) -> [ProcedurePlateDescriptor]
    /// The plate for a published procedure, when this source has one.
    func matchingPlate(for procedure: CifpProcedureSummary) -> ProcedurePlateDescriptor?
    /// The PDF of a plate this source returned.
    func pdfData(for descriptor: ProcedurePlateDescriptor) -> Data?
}

extension DtppPlateArchive: PlateSource {
    public var providerId: String { ChartProviderRegistry.faaAeroNavId }

    public func pdfData(for descriptor: ProcedurePlateDescriptor) -> Data? {
        descriptor.pdfName.flatMap(pdfData(named:))
    }
}

/// The FAA d-TPP as one source over every installed FBDTPP01 pack: regional volumes and the
/// sample pack alike. Earlier packs win when two hold the same plate.
public struct FaaDtppPlateSource: PlateSource {
    public let archives: [DtppPlateArchive]

    public init(archives: [DtppPlateArchive]) {
        self.archives = archives.filter(\.isLoaded)
    }

    public var providerId: String { ChartProviderRegistry.faaAeroNavId }

    public func plates(forAirport airportCode: String, kind: ProcedurePlateKind?) -> [ProcedurePlateDescriptor] {
        var seen: Set<String> = []
        return archives
            .flatMap { $0.plates(forAirport: airportCode, kind: kind) }
            .filter { seen.insert($0.id).inserted }
    }

    public func matchingPlate(for procedure: CifpProcedureSummary) -> ProcedurePlateDescriptor? {
        archives.lazy.compactMap { $0.matchingPlate(for: procedure) }.first
    }

    public func pdfData(for descriptor: ProcedurePlateDescriptor) -> Data? {
        archives.lazy.compactMap { $0.pdfData(for: descriptor) }.first
    }
}

/// Every enabled plate source, queried in the user's order of preference.
public struct PlateLibrary: Sendable {
    /// Sources, most preferred first.
    public let sources: [any PlateSource]

    /// Orders `sources` by `registry`: the preferred provider first, then the other enabled
    /// providers; sources of disabled providers are left out.
    public init(sources: [any PlateSource], registry: ChartProviderRegistry) {
        let enabled = sources.filter { registry.enabledProviderIds.contains($0.providerId) }
        let preferred = enabled.filter { $0.providerId == registry.preferredProviderId }
        self.sources = preferred + enabled.filter { $0.providerId != registry.preferredProviderId }
    }

    /// Whether any source can serve plates.
    public var isEmpty: Bool { sources.isEmpty }

    public func plates(forAirport airportCode: String, kind: ProcedurePlateKind? = nil) -> [ProcedurePlateDescriptor] {
        sources.flatMap { $0.plates(forAirport: airportCode, kind: kind) }
    }

    public func matchingPlate(for procedure: CifpProcedureSummary) -> ProcedurePlateDescriptor? {
        sources.lazy.compactMap { $0.matchingPlate(for: procedure) }.first
    }

    /// The PDF of `descriptor`, from the source that issued it.
    public func pdfData(for descriptor: ProcedurePlateDescriptor) -> Data? {
        sources.lazy
            .filter { $0.providerId == descriptor.providerId }
            .compactMap { $0.pdfData(for: descriptor) }
            .first
    }
}
