import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Georeferenced `[NW, NE, SE, SW]` `WGS-84` corner solution extracted from an ISO 32000-1 GeoPDF `/VP` dictionary.
public struct GeoPdfRegistration: Equatable, Sendable {
    /// Eight `f64` coordinates `[nwLon, nwLat, neLon, neLat, seLon, seLat, swLon, swLat]` in degrees.
    public let cornersLonLat: [Double]
    public let centerLatitudeDeg: Double
    public let centerLongitudeDeg: Double
    /// Georeferenced planview `/BBox` in PDF user-space points (`nil` when derived from runway geometry).
    public let viewportBoxPdf: CGRect?

    public init(
        cornersLonLat: [Double],
        centerLatitudeDeg: Double,
        centerLongitudeDeg: Double,
        viewportBoxPdf: CGRect? = nil
    ) {
        self.cornersLonLat = cornersLonLat
        self.centerLatitudeDeg = centerLatitudeDeg
        self.centerLongitudeDeg = centerLongitudeDeg
        self.viewportBoxPdf = viewportBoxPdf
    }
}

/// CoreGraphics ISO 32000-1 GeoPDF `/VP` corner solver and rasterizer for downloaded official plates.
public enum GeoPdfPlateRenderer {
    /// Transparent 1x1 PNG seeded at map initialization before a procedure plate is pinned.
    public static func placeholderTransparentPngUrl() -> URL {
        let dir = plateCacheDirectory()
        let url = dir.appendingPathComponent("empty_plate_1x1.png")
        if FileManager.default.fileExists(atPath: url.path) {
            return url
        }
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        if let ctx = CGContext(
            data: nil,
            width: 1,
            height: 1,
            bitsPerComponent: 8,
            bytesPerRow: 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ),
           let cgImg = ctx.makeImage() {
            _ = writePng(cgImage: cgImg, to: url)
        }
        return url
    }

    /// Extracts ISO 32000-1 `/VP` (`/BBox`, `/Measure` -> `/LPTS`, `/GPTS`) affine corner registration from page 1.
    public static func extractGeoRegistration(from pdfData: Data) -> GeoPdfRegistration? {
        guard let provider = CGDataProvider(data: pdfData as CFData),
              let doc = CGPDFDocument(provider),
              let page = doc.page(at: 1),
              let pageDict = page.dictionary else {
            return nil
        }

        let media = page.getBoxRect(.mediaBox)
        guard media.width > 10.0, media.height > 10.0 else { return nil }

        var vpArrayRef: CGPDFArrayRef?
        guard CGPDFDictionaryGetArray(pageDict, "VP", &vpArrayRef),
              let vpArray = vpArrayRef else {
            return nil
        }

        let vpCount = CGPDFArrayGetCount(vpArray)
        for idx in 0..<vpCount {
            if let reg = solveViewportDictionary(in: vpArray, index: idx, mediaBox: media) {
                return reg
            }
        }
        return nil
    }

    /// Rasterizes a georeferenced FAA `d-TPP` PDF page to a cached high-DPI PNG and returns its `[NW, NE, SE, SW]` corners.
    public static func renderGeoPdfOverlayPng(
        pdfData: Data,
        cacheKey: String,
        maxEdgePixels: Int = 2400,
        fallbackRegistration: GeoPdfRegistration? = nil,
        invertColors: Bool = false
    ) -> (pngUrl: URL, registration: GeoPdfRegistration)? {
        guard let reg = extractGeoRegistration(from: pdfData) ?? fallbackRegistration,
              let provider = CGDataProvider(data: pdfData as CFData),
              let doc = CGPDFDocument(provider),
              let page = doc.page(at: 1) else {
            return nil
        }

        let safeName = sanitizeFileName(cacheKey)
        let modeTag = invertColors ? "inv" : "day"
        let outUrl = plateCacheDirectory().appendingPathComponent("geopdf_vp_\(safeName)_\(maxEdgePixels)_\(modeTag).png")
        if FileManager.default.fileExists(atPath: outUrl.path) {
            return (outUrl, reg)
        }

        let media = page.getBoxRect(.mediaBox)
        let cropRect = reg.viewportBoxPdf ?? media
        let scale = Double(maxEdgePixels) / Double(max(cropRect.width, cropRect.height))
        let pxW = max(Int((Double(cropRect.width) * scale).rounded()), 64)
        let pxH = max(Int((Double(cropRect.height) * scale).rounded()), 64)

        let colorSpace = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: nil,
            width: pxW,
            height: pxH,
            bitsPerComponent: 8,
            bytesPerRow: pxW * 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return nil
        }

        let fullRect = CGRect(x: 0, y: 0, width: pxW, height: pxH)
        ctx.setFillColor(red: 0.99, green: 0.99, blue: 0.97, alpha: 1.0)
        ctx.fill(fullRect)
        ctx.interpolationQuality = .high
        ctx.saveGState()
        ctx.scaleBy(x: CGFloat(scale), y: CGFloat(scale))
        ctx.translateBy(x: -cropRect.minX, y: -cropRect.minY)
        ctx.drawPDFPage(page)
        ctx.restoreGState()

        if invertColors {
            ctx.saveGState()
            ctx.setBlendMode(.difference)
            ctx.setFillColor(red: 0.94, green: 0.95, blue: 0.96, alpha: 1.0)
            ctx.fill(fullRect)
            ctx.restoreGState()
            ctx.setStrokeColor(red: 0.0, green: 1.0, blue: 1.0, alpha: 0.65)
        } else {
            ctx.setStrokeColor(red: 0.14, green: 0.56, blue: 0.78, alpha: 0.85)
        }
        ctx.setLineWidth(3.0)
        ctx.stroke(CGRect(x: 1.5, y: 1.5, width: CGFloat(pxW) - 3.0, height: CGFloat(pxH) - 3.0))

        guard let cgImg = ctx.makeImage(), writePng(cgImage: cgImg, to: outUrl) else {
            return nil
        }
        return (outUrl, reg)
    }

    // MARK: - Private GeoPDF `/VP` Affine Solver & Helpers

    private static func solveViewportDictionary(
        in vpArray: CGPDFArrayRef,
        index: Int,
        mediaBox: CGRect
    ) -> GeoPdfRegistration? {
        var vpDictRef: CGPDFDictionaryRef?
        var measDictRef: CGPDFDictionaryRef?
        guard CGPDFArrayGetDictionary(vpArray, index, &vpDictRef),
              let vpDict = vpDictRef,
              CGPDFDictionaryGetDictionary(vpDict, "Measure", &measDictRef),
              let measDict = measDictRef else {
            return nil
        }

        let bbox = readRealArray(from: vpDict, key: "BBox")
        let lpts = readRealArray(from: measDict, key: "LPTS")
        let gpts = readRealArray(from: measDict, key: "GPTS")
        guard bbox.count == 4 else { return nil }
        return PlateGeorefRustBridge.solveGeoPdfViewport(bbox: bbox, lpts: lpts, gpts: gpts)
    }

    private static func readRealArray(from dict: CGPDFDictionaryRef, key: String) -> [Double] {
        var arrRef: CGPDFArrayRef?
        guard CGPDFDictionaryGetArray(dict, key, &arrRef), let arr = arrRef else {
            return []
        }
        let count = CGPDFArrayGetCount(arr)
        var out: [Double] = []
        out.reserveCapacity(count)
        for idx in 0..<count {
            var val: CGPDFReal = 0
            if CGPDFArrayGetNumber(arr, idx, &val) {
                out.append(Double(val))
            }
        }
        return out
    }

    private static func writePng(cgImage: CGImage, to url: URL) -> Bool {
        guard let dest = CGImageDestinationCreateWithURL(
            url as CFURL,
            UTType.png.identifier as CFString,
            1,
            nil
        ) else {
            return false
        }
        CGImageDestinationAddImage(dest, cgImage, nil)
        return CGImageDestinationFinalize(dest)
    }

    private static let purgeLegacySynthOnce: Void = {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckProcedurePlates", isDirectory: true)
        guard let entries = try? FileManager.default.contentsOfDirectory(atPath: dir.path) else { return }
        for entry in entries where entry.hasPrefix("synth_") && entry.hasSuffix(".png") {
            try? FileManager.default.removeItem(at: dir.appendingPathComponent(entry))
        }
    }()

    private static func plateCacheDirectory() -> URL {
        _ = purgeLegacySynthOnce
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("FlightDeckProcedurePlates", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private static func sanitizeFileName(_ raw: String) -> String {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_"))
        return String(raw.unicodeScalars.map { allowed.contains($0) ? Character($0) : "_" })
    }
}
