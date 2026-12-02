import Foundation
import Testing
@testable import FlightDeckKit

@Suite("Plate sources")
struct PlateSourcesTests {
    /// A provider that serves one approach plate at KDEN, standing in for a licensed source.
    private struct StubSource: PlateSource {
        let providerId: String
        let pdf: Data

        func plates(forAirport airportCode: String, kind: ProcedurePlateKind?) -> [ProcedurePlateDescriptor] {
            guard airportCode == "KDEN", kind == nil || kind == .approach else { return [] }
            return [descriptor]
        }

        func matchingPlate(for procedure: CifpProcedureSummary) -> ProcedurePlateDescriptor? { nil }

        func pdfData(for descriptor: ProcedurePlateDescriptor) -> Data? {
            descriptor.providerId == providerId ? pdf : nil
        }

        var descriptor: ProcedurePlateDescriptor {
            ProcedurePlateDescriptor(
                id: "\(providerId):KDEN:ILS16R", providerId: providerId, providerBadge: providerId,
                airportIdent: "KDEN", kind: .approach, title: "ILS RWY 16R", pdfName: "ILS16R.PDF",
                cifpIdent: "I16R", isOfficialPdf: true, supportsMapOverlay: true
            )
        }
    }

    private static let faa = StubSource(providerId: ChartProviderRegistry.faaAeroNavId, pdf: Data("faa".utf8))
    private static let jepp = StubSource(providerId: ChartProviderRegistry.jeppesenId, pdf: Data("jepp".utf8))

    @Test("A provider that is not enabled is left out")
    func disabledProviderIgnored() {
        let library = PlateLibrary(sources: [Self.jepp, Self.faa], registry: ChartProviderRegistry())
        #expect(library.sources.map(\.providerId) == [ChartProviderRegistry.faaAeroNavId])
        #expect(library.plates(forAirport: "KDEN").map(\.providerId) == [ChartProviderRegistry.faaAeroNavId])
    }

    @Test("The preferred provider's plates come first, and each PDF comes from the provider that listed it")
    func preferredFirstAndRouted() throws {
        var registry = ChartProviderRegistry()
        registry.selectPreferredProvider(ChartProviderRegistry.jeppesenId)
        let library = PlateLibrary(sources: [Self.faa, Self.jepp], registry: registry)
        let plates = library.plates(forAirport: "KDEN", kind: .approach)
        #expect(plates.map(\.providerId) == [ChartProviderRegistry.jeppesenId, ChartProviderRegistry.faaAeroNavId])
        let faaPlate = try #require(plates.last)
        #expect(library.pdfData(for: faaPlate) == Data("faa".utf8))
        #expect(library.pdfData(for: Self.jepp.descriptor) == Data("jepp".utf8))
    }

    @Test("The FAA d-TPP source lists a plate held by two packs once")
    func faaPacksDeduplicated() throws {
        let fixture = try Self.writePack()
        defer { try? FileManager.default.removeItem(at: fixture.deletingLastPathComponent()) }
        let one = DtppPlateArchive(fileUrl: fixture)
        let two = DtppPlateArchive(fileUrl: fixture)
        let source = FaaDtppPlateSource(archives: [one, two])
        let plates = source.plates(forAirport: "DEN", kind: nil)
        #expect(plates.count == 1)
        let plate = try #require(plates.first)
        #expect(source.pdfData(for: plate) == Data("%PDF-plate".utf8))
    }

    /// A one-plate FBDTPP01 pack: magic, catalog length, JSON catalog, then the PDF bytes.
    static func packData() -> Data {
        let pdf = Data("%PDF-plate".utf8)
        let catalog = """
        [{"airport_ident":"KDEN","faa_ident":"DEN","icao_ident":"KDEN","chart_code":"IAP",
          "chart_name":"ILS RWY 16R","pdf_name":"00001IL16R.PDF","cifp_ident":"I16R",
          "rel_offset":0,"length":\(pdf.count),"sha256_hex":""}]
        """
        var data = Data("FBDTPP01".utf8)
        var length = UInt32(catalog.utf8.count).littleEndian
        data.append(Data(bytes: &length, count: 4))
        data.append(Data(catalog.utf8))
        data.append(pdf)
        return data
    }

    private static func writePack() throws -> URL {
        let data = packData()
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("plates-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("dtpp-test.bin")
        try data.write(to: url)
        return url
    }
}
