import CoreGraphics
import Foundation
import PDFKit

/// Surveyed runway threshold endpoint used to solve 2D similarity georeferencing for FAA `d-TPP` Airport Diagrams (`APD`).
public struct SurveyedRunwayEnd: Equatable, Sendable {
    /// Normalized runway designator without leading `"RW"` (`"4L"`, `"04L"`, `"22R"`, `"11"`, `"29"`).
    public let designator: String
    /// Surveyed pavement-end longitude (`degrees`, `WGS-84`).
    public let longitudeDeg: Double
    /// Surveyed pavement-end latitude (`degrees`, `WGS-84`).
    public let latitudeDeg: Double
    /// Outbound runway label anchor (~`105 m` off the pavement end where FAA prints the runway number on `APD` charts).
    public let labelLongitudeDeg: Double
    /// Outbound runway label anchor latitude (`degrees`, `WGS-84`).
    public let labelLatitudeDeg: Double
    /// Unit East component pointing outbound from the threshold along the extended runway centerline (`0` if unknown).
    public let outboundEast: Double
    /// Unit North component pointing outbound from the threshold along the extended runway centerline (`0` if unknown).
    public let outboundNorth: Double

    /// Creates a surveyed runway endpoint record.
    public init(
        designator: String,
        longitudeDeg: Double,
        latitudeDeg: Double,
        labelLongitudeDeg: Double,
        labelLatitudeDeg: Double,
        outboundEast: Double = 0.0,
        outboundNorth: Double = 0.0
    ) {
        self.designator = designator
        self.longitudeDeg = longitudeDeg
        self.latitudeDeg = latitudeDeg
        self.labelLongitudeDeg = labelLongitudeDeg
        self.labelLatitudeDeg = labelLatitudeDeg
        self.outboundEast = outboundEast
        self.outboundNorth = outboundNorth
    }
}

/// Solves verified `WGS-84` corner coordinates (`[NW, NE, SE, SW]`) for official FAA `d-TPP` Airport Diagrams (`APD`)
/// using extracted PDF vector runway polygons, surveyed runway threshold RANSAC, or printed neatline graticule ticks.
public enum AirportDiagramGeoreferencer {
    /// Solves `GeoPdfRegistration` for page 1 of `pdfData`, returning `nil` if the diagram is marked `"NOT TO SCALE"`
    /// or lacks sufficient geometric control points.
    public static func solve(
        pdfData: Data,
        referenceLatDeg: Double,
        referenceLonDeg: Double,
        runwaySegments: [SurveyedRunwaySegment] = [],
        runwayEnds: [SurveyedRunwayEnd]
    ) -> GeoPdfRegistration? {
        if let vp = GeoPdfPlateRenderer.extractGeoRegistration(from: pdfData) {
            return vp
        }
        guard let doc = PDFDocument(data: pdfData),
              let page = doc.page(at: 0) else {
            return nil
        }

        let media = page.bounds(for: .mediaBox)
        guard media.width > 100.0, media.height > 100.0 else { return nil }

        let pageText = (page.string ?? "").uppercased()
        if pageText.contains("NOT TO SCALE") {
            return nil
        }

        if !runwaySegments.isEmpty,
           let polyReg = solveFromVectorRunways(
               pdfData: pdfData,
               doc: doc,
               page: page,
               media: media,
               refLatDeg: referenceLatDeg,
               refLonDeg: referenceLonDeg,
               runwaySegments: runwaySegments
           ) {
            return polyReg
        }

        if runwayEnds.count >= 3,
           let thrReg = solveFromRunwayThresholds(
               doc: doc,
               page: page,
               media: media,
               refLatDeg: referenceLatDeg,
               refLonDeg: referenceLonDeg,
               runwayEnds: runwayEnds
           ) {
            return thrReg
        }

        return solveFromGraticuleTicks(doc: doc, page: page, media: media)
    }

    // MARK: - Method 1: Exact PDF Vector Runway Polygon Similarity Fit

    private struct PdfRunwaySegment {
        let p0: CGPoint
        let p1: CGPoint
        let lengthPt: Double
        let widthPt: Double
    }

    private final class PdfRunwayScanState {
        var stack: [(ctm: CGAffineTransform, lum: Double)] = []
        var ctm: CGAffineTransform = .identity
        var lum: Double = 0.0
        var subpaths: [[CGPoint]] = []
        var current: [CGPoint] = []
        var cropBox: CGRect
        var depth: Int = 0
        var results: [PdfRunwaySegment] = []

        init(cropBox: CGRect) {
            self.cropBox = cropBox
        }

        func finishFill() {
            let all = subpaths + (current.isEmpty ? [] : [current])
            subpaths.removeAll(keepingCapacity: true)
            current.removeAll(keepingCapacity: true)
            guard lum < 0.28 else { return }
            for poly in all where poly.count >= 4 {
                let clean: [CGPoint]
                if poly.count > 1, hypot(poly[0].x - poly[poly.count - 1].x, poly[0].y - poly[poly.count - 1].y) < 0.05 {
                    clean = Array(poly.dropLast())
                } else {
                    clean = poly
                }
                guard clean.count >= 4 else { continue }
                var mx = 0.0
                var my = 0.0
                for p in clean { mx += p.x; my += p.y }
                mx /= Double(clean.count)
                my /= Double(clean.count)
                var cxx = 0.0
                var cxy = 0.0
                var cyy = 0.0
                for p in clean {
                    let dx = p.x - mx
                    let dy = p.y - my
                    cxx += dx * dx
                    cxy += dx * dy
                    cyy += dy * dy
                }
                let ang = 0.5 * atan2(2.0 * cxy, cxx - cyy)
                let ux = cos(ang)
                let uy = sin(ang)
                let vx = -uy
                let vy = ux
                var uMin = Double.infinity
                var uMax = -Double.infinity
                var vMin = Double.infinity
                var vMax = -Double.infinity
                for p in clean {
                    let dx = p.x - mx
                    let dy = p.y - my
                    let u = dx * ux + dy * uy
                    let v = dx * vx + dy * vy
                    if u < uMin { uMin = u }
                    if u > uMax { uMax = u }
                    if v < vMin { vMin = v }
                    if v > vMax { vMax = v }
                }
                let lenPt = uMax - uMin
                let widPt = vMax - vMin
                guard lenPt >= 45.0, widPt >= 1.2, widPt <= 22.0, lenPt / widPt >= 5.0 else {
                    continue
                }
                let endTol = max(widPt * 1.1, 3.0)
                let endA = clean.filter { ($0.x - mx) * ux + ($0.y - my) * uy <= uMin + endTol }
                let endB = clean.filter { ($0.x - mx) * ux + ($0.y - my) * uy >= uMax - endTol }
                let vA = endA.isEmpty ? 0.5 * (vMin + vMax)
                    : endA.reduce(0.0) { $0 + (($1.x - mx) * vx + ($1.y - my) * vy) } / Double(endA.count)
                let vB = endB.isEmpty ? 0.5 * (vMin + vMax)
                    : endB.reduce(0.0) { $0 + (($1.x - mx) * vx + ($1.y - my) * vy) } / Double(endB.count)
                let p0 = CGPoint(x: mx + uMin * ux + vA * vx, y: my + uMin * uy + vA * vy)
                let p1 = CGPoint(x: mx + uMax * ux + vB * vx, y: my + uMax * uy + vB * vy)
                if cropBox.contains(p0) && cropBox.contains(p1) {
                    results.append(PdfRunwaySegment(p0: p0, p1: p1, lengthPt: lenPt, widthPt: widPt))
                }
            }
        }
    }

    private static func makePdfOperatorTable() -> CGPDFOperatorTableRef? {
        guard let table = CGPDFOperatorTableCreate() else { return nil }
        func popNum(_ s: CGPDFScannerRef) -> Double? {
            var d: CGPDFReal = 0
            return CGPDFScannerPopNumber(s, &d) ? Double(d) : nil
        }
        func register(_ op: String, _ fn: @escaping CGPDFOperatorCallback) {
            op.withCString { CGPDFOperatorTableSetCallback(table, $0, fn) }
        }
        register("q") { _, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            st.stack.append((st.ctm, st.lum))
        }
        register("Q") { _, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            if let top = st.stack.popLast() {
                st.ctm = top.ctm
                st.lum = top.lum
            }
        }
        register("cm") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            guard let f = popNum(s), let e = popNum(s), let d = popNum(s),
                  let c = popNum(s), let b = popNum(s), let a = popNum(s) else { return }
            st.ctm = CGAffineTransform(a: a, b: b, c: c, d: d, tx: e, ty: f).concatenating(st.ctm)
        }
        register("g") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            if let g = popNum(s) { st.lum = g }
        }
        register("rg") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            guard let b = popNum(s), let g = popNum(s), let r = popNum(s) else { return }
            st.lum = 0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        register("k") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            guard let k = popNum(s), let y = popNum(s), let m = popNum(s), let c = popNum(s) else { return }
            st.lum = 1.0 - min(1.0, 0.3 * (c + m + y) / 3.0 + k)
        }
        register("m") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            guard let y = popNum(s), let x = popNum(s) else { return }
            if !st.current.isEmpty { st.subpaths.append(st.current) }
            st.current = [CGPoint(x: x, y: y).applying(st.ctm)]
        }
        register("l") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            guard let y = popNum(s), let x = popNum(s) else { return }
            st.current.append(CGPoint(x: x, y: y).applying(st.ctm))
        }
        for curveOp in ["c", "v", "y"] {
            register(curveOp) { s, info in
                let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
                guard let y3 = popNum(s), let x3 = popNum(s) else { return }
                st.current.append(CGPoint(x: x3, y: y3).applying(st.ctm))
            }
        }
        register("re") { s, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            guard let h = popNum(s), let w = popNum(s), let y = popNum(s), let x = popNum(s) else { return }
            if !st.current.isEmpty {
                st.subpaths.append(st.current)
                st.current.removeAll(keepingCapacity: true)
            }
            st.subpaths.append([
                CGPoint(x: x, y: y).applying(st.ctm),
                CGPoint(x: x + w, y: y).applying(st.ctm),
                CGPoint(x: x + w, y: y + h).applying(st.ctm),
                CGPoint(x: x, y: y + h).applying(st.ctm),
            ])
        }
        register("h") { _, info in
            let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
            if let first = st.current.first { st.current.append(first) }
        }
        for fillOp in ["f", "F", "f*", "B", "B*", "b", "b*"] {
            register(fillOp) { _, info in
                Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue().finishFill()
            }
        }
        for clrOp in ["S", "s", "n"] {
            register(clrOp) { _, info in
                let st = Unmanaged<PdfRunwayScanState>.fromOpaque(info!).takeUnretainedValue()
                st.subpaths.removeAll(keepingCapacity: true)
                st.current.removeAll(keepingCapacity: true)
            }
        }
        return table
    }

    private static func extractPdfRunways(pdfData: Data, cropBox: CGRect) -> [PdfRunwaySegment] {
        guard let provider = CGDataProvider(data: pdfData as CFData),
              let cgDoc = CGPDFDocument(provider),
              let cgPage = cgDoc.page(at: 1),
              let table = makePdfOperatorTable() else {
            return []
        }
        defer { CGPDFOperatorTableRelease(table) }
        let state = PdfRunwayScanState(cropBox: cropBox)
        let cs = CGPDFContentStreamCreateWithPage(cgPage)
        let scanner = CGPDFScannerCreate(cs, table, Unmanaged.passUnretained(state).toOpaque())
        CGPDFScannerScan(scanner)
        CGPDFScannerRelease(scanner)
        CGPDFContentStreamRelease(cs)
        return state.results.sorted { $0.lengthPt > $1.lengthPt }
    }

    private static func solveFromVectorRunways(
        pdfData: Data,
        doc: PDFDocument,
        page: PDFPage,
        media: CGRect,
        refLatDeg: Double,
        refLonDeg: Double,
        runwaySegments: [SurveyedRunwaySegment]
    ) -> GeoPdfRegistration? {
        let diagramRect = CGRect(
            x: media.minX + 6.0,
            y: media.minY + 12.0,
            width: media.width - 12.0,
            height: media.height * 0.90
        )
        let pdfRunways = extractPdfRunways(pdfData: pdfData, cropBox: diagramRect)
        guard !pdfRunways.isEmpty else { return nil }

        var tokenPtsByEnd: [String: [CGPoint]] = [:]
        for seg in runwaySegments {
            for rawDesig in [seg.endA, seg.endB] where tokenPtsByEnd[rawDesig] == nil {
                let stripped = stripLeadingZero(rawDesig)
                let toks = stripped == rawDesig ? [rawDesig] : [stripped, rawDesig]
                var pts: [CGPoint] = []
                for tok in toks {
                    for sel in doc.findString(tok, withOptions: .literal) {
                        let matched = (sel.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                        guard matched == tok else { continue }
                        let b = sel.bounds(for: page)
                        guard diagramRect.contains(CGPoint(x: b.midX, y: b.midY)),
                              b.width >= 3.0, b.width <= 28.0,
                              b.height >= 3.0, b.height <= 24.0 else {
                            continue
                        }
                        let pt = CGPoint(x: b.midX, y: b.midY)
                        if !pts.contains(where: { hypot($0.x - pt.x, $0.y - pt.y) < 5.0 }) {
                            pts.append(pt)
                        }
                    }
                }
                tokenPtsByEnd[rawDesig] = pts
            }
        }

        return PlateGeorefRustBridge.solveApdVectorRunways(
            .init(
                pdfRunways: pdfRunways.map {
                    .init(p0: .init($0.p0), p1: .init($0.p1), lengthPt: $0.lengthPt)
                },
                runwaySegments: runwaySegments.map {
                    .init(
                        endA: $0.endA, endB: $0.endB,
                        lonA: $0.lonA, latA: $0.latA, lonB: $0.lonB, latB: $0.latB
                    )
                },
                tokenPoints: tokenPtsByEnd.map {
                    .init(designator: $0.key, points: $0.value.map(PlateGeorefRustBridge.WirePoint.init))
                },
                refLatDeg: refLatDeg,
                refLonDeg: refLonDeg,
                mediaBox: .init(media)
            )
        )
    }

    // MARK: - Method 2: Printed Graticule Tick Solver (`DD°MM(.M)'N/S/E/W`)

    private static func solveFromGraticuleTicks(
        doc: PDFDocument,
        page: PDFPage,
        media: CGRect
    ) -> GeoPdfRegistration? {
        guard let rawText = page.string,
              let regex = try? NSRegularExpression(pattern: #"(\d{1,3})°(\d{1,2}(?:\.\d+)?)[\x27\u2032]?\s*([NSEW])"#) else {
            return nil
        }

        let ns = rawText as NSString
        let matches = regex.matches(in: rawText, range: NSRange(location: 0, length: ns.length))
        guard matches.count >= 4 else { return nil }

        var latTicks: [PlateGeorefRustBridge.WireGraticuleTick] = []
        var lonTicks: [PlateGeorefRustBridge.WireGraticuleTick] = []

        for m in matches {
            let full = ns.substring(with: m.range)
            let degStr = ns.substring(with: m.range(at: 1))
            let minStr = ns.substring(with: m.range(at: 2))
            let hemi = ns.substring(with: m.range(at: 3))
            guard let deg = Double(degStr), let mins = Double(minStr) else { continue }
            let signed = ((hemi == "S" || hemi == "W") ? -1.0 : 1.0) * (deg + mins / 60.0)

            for sel in doc.findString(full, withOptions: .literal) {
                let b = sel.bounds(for: page)
                guard b.width > 1.0, b.height > 1.0 else { continue }
                if hemi == "N" || hemi == "S" {
                    latTicks.append(.init(pos: Double(b.midY), deg: signed))
                } else {
                    lonTicks.append(.init(pos: Double(b.midX), deg: signed))
                }
            }
        }

        return PlateGeorefRustBridge.solveApdGraticule(
            .init(latTicks: latTicks, lonTicks: lonTicks, mediaBox: .init(media))
        )
    }

    // MARK: - Method 3: Surveyed Runway Designator 2D Similarity RANSAC

    private static func solveFromRunwayThresholds(
        doc: PDFDocument,
        page: PDFPage,
        media: CGRect,
        refLatDeg: Double,
        refLonDeg: Double,
        runwayEnds: [SurveyedRunwayEnd]
    ) -> GeoPdfRegistration? {
        // Collect PDF bounding-box centers for each runway designator (`"4L"` / `"04L"`, `"22R"`, `"11"`, `"29"`).
        // Ignore the header notes box at the top 10% (`y > 0.90 * height`) where runway lighting notes live.
        let diagramRect = CGRect(
            x: media.minX + 12.0,
            y: media.minY + 18.0,
            width: media.width - 24.0,
            height: media.height * 0.86
        )

        var candidates: [PlateGeorefRustBridge.WireThresholdCandidate] = []
        for end in runwayEnds {
            let stripped = stripLeadingZero(end.designator)
            let searchTokens = stripped == end.designator ? [end.designator] : [stripped, end.designator]
            var pts: [CGPoint] = []
            for tok in searchTokens {
                for sel in doc.findString(tok, withOptions: .literal) {
                    let matched = (sel.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                    guard matched == tok else { continue }
                    // Verify token isn't embedded inside a longer number like `"11000"` or `"290"`:
                    let b = sel.bounds(for: page)
                    guard diagramRect.contains(CGPoint(x: b.midX, y: b.midY)),
                          b.width >= 3.5, b.width <= 26.0,
                          b.height >= 3.5, b.height <= 22.0 else {
                        continue
                    }
                    let pt = CGPoint(x: b.midX, y: b.midY)
                    if !pts.contains(where: { hypot($0.x - pt.x, $0.y - pt.y) < 6.0 }) {
                        pts.append(pt)
                    }
                }
            }
            if !pts.isEmpty {
                candidates.append(.init(
                    designator: end.designator,
                    lonDeg: end.longitudeDeg,
                    latDeg: end.latitudeDeg,
                    labelLonDeg: end.labelLongitudeDeg,
                    labelLatDeg: end.labelLatitudeDeg,
                    outboundEast: end.outboundEast,
                    outboundNorth: end.outboundNorth,
                    pdfPoints: pts.map(PlateGeorefRustBridge.WirePoint.init)
                ))
            }
        }

        guard candidates.count >= 3 else { return nil }
        return PlateGeorefRustBridge.solveApdThresholds(
            .init(candidates: candidates, refLatDeg: refLatDeg, refLonDeg: refLonDeg, mediaBox: .init(media))
        )
    }

    private static func stripLeadingZero(_ rwy: String) -> String {
        let upper = rwy.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        if upper.count >= 2, upper.hasPrefix("0"), Array(upper)[1].isNumber {
            return String(upper.dropFirst())
        }
        return upper
    }
}
