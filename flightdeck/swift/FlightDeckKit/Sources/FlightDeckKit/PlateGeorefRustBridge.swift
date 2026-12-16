import CoreGraphics
import Foundation
import flightdeck_ffiFFI

/// Thin Swift-to-Rust C-ABI bridge delegating GeoPDF `/VP` affine solving and FAA `APD`
/// runway-polygon / threshold-RANSAC / neatline-graticule math to `flightdeck-map::georef`.
enum PlateGeorefRustBridge {
    private static let encoder = JSONEncoder()
    private static let decoder = JSONDecoder()

    struct WireBox: Codable {
        let xMin: Double
        let yMin: Double
        let xMax: Double
        let yMax: Double

        init(_ rect: CGRect) {
            self.xMin = Double(rect.minX)
            self.yMin = Double(rect.minY)
            self.xMax = Double(rect.maxX)
            self.yMax = Double(rect.maxY)
        }

        var cgRect: CGRect {
            CGRect(x: xMin, y: yMin, width: xMax - xMin, height: yMax - yMin)
        }
    }

    struct WirePoint: Codable {
        let x: Double
        let y: Double

        init(_ point: CGPoint) {
            self.x = Double(point.x)
            self.y = Double(point.y)
        }
    }

    struct WireRegistration: Decodable {
        let cornersLonLat: [Double]
        let centerLatitudeDeg: Double
        let centerLongitudeDeg: Double
        let viewportBox: WireBox

        var asGeoPdfRegistration: GeoPdfRegistration {
            GeoPdfRegistration(
                cornersLonLat: cornersLonLat,
                centerLatitudeDeg: centerLatitudeDeg,
                centerLongitudeDeg: centerLongitudeDeg,
                viewportBoxPdf: viewportBox.cgRect
            )
        }
    }

    struct WireGeoPdfInput: Encodable {
        let bbox: [Double]
        let lpts: [Double]
        let gpts: [Double]
    }

    struct WirePdfRunwayPoly: Encodable {
        let p0: WirePoint
        let p1: WirePoint
        let lengthPt: Double
    }

    struct WireSurveyedRunwaySeg: Encodable {
        let endA: String
        let endB: String
        let lonA: Double
        let latA: Double
        let lonB: Double
        let latB: Double
    }

    struct WireTokenPoints: Encodable {
        let designator: String
        let points: [WirePoint]
    }

    struct WireApdVectorInput: Encodable {
        let pdfRunways: [WirePdfRunwayPoly]
        let runwaySegments: [WireSurveyedRunwaySeg]
        let tokenPoints: [WireTokenPoints]
        let refLatDeg: Double
        let refLonDeg: Double
        let mediaBox: WireBox
    }

    struct WireThresholdCandidate: Encodable {
        let designator: String
        let lonDeg: Double
        let latDeg: Double
        let labelLonDeg: Double
        let labelLatDeg: Double
        let outboundEast: Double
        let outboundNorth: Double
        let pdfPoints: [WirePoint]
    }

    struct WireApdThresholdInput: Encodable {
        let candidates: [WireThresholdCandidate]
        let refLatDeg: Double
        let refLonDeg: Double
        let mediaBox: WireBox
    }

    struct WireGraticuleTick: Encodable {
        let pos: Double
        let deg: Double
    }

    struct WireApdGraticuleInput: Encodable {
        let latTicks: [WireGraticuleTick]
        let lonTicks: [WireGraticuleTick]
        let mediaBox: WireBox
    }

    static func solveGeoPdfViewport(
        bbox: [Double],
        lpts: [Double],
        gpts: [Double]
    ) -> GeoPdfRegistration? {
        callSolver(WireGeoPdfInput(bbox: bbox, lpts: lpts, gpts: gpts)) { ptr in
            flightdeck_georef_solve_geopdf_vp_json(ptr)
        }
    }

    static func solveApdVectorRunways(_ input: WireApdVectorInput) -> GeoPdfRegistration? {
        callSolver(input) { ptr in
            flightdeck_georef_solve_apd_vectors_json(ptr)
        }
    }

    static func solveApdThresholds(_ input: WireApdThresholdInput) -> GeoPdfRegistration? {
        callSolver(input) { ptr in
            flightdeck_georef_solve_apd_thresholds_json(ptr)
        }
    }

    static func solveApdGraticule(_ input: WireApdGraticuleInput) -> GeoPdfRegistration? {
        callSolver(input) { ptr in
            flightdeck_georef_solve_apd_graticule_json(ptr)
        }
    }

    private static func callSolver<T: Encodable>(
        _ input: T,
        _ invoke: (UnsafePointer<CChar>?) -> FlightDeckByteBuffer
    ) -> GeoPdfRegistration? {
        guard let encoded = try? encoder.encode(input),
              let jsonStr = String(data: encoded, encoding: .utf8) else {
            return nil
        }
        let data = jsonStr.withCString { cStr in
            takeBuffer(invoke(cStr))
        }
        guard !data.isEmpty,
              let reg = try? decoder.decode(WireRegistration.self, from: data) else {
            return nil
        }
        return reg.asGeoPdfRegistration
    }

    private static func takeBuffer(_ buf: FlightDeckByteBuffer) -> Data {
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { return Data() }
        return Data(bytes: ptr, count: buf.len)
    }
}
