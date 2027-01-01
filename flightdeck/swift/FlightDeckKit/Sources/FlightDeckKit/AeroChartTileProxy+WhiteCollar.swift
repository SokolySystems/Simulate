import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

extension AeroChartTileProxy {
    /// Result of sanitizing a raster chart tile payload before caching or serving to MapLibre.
    public enum SanitizedChartTile: Sendable, Equatable {
        /// Valid chart tile ready to serve with the given image bytes and MIME type.
        case tile(Data, contentType: String)
        /// Solid blank exterior tile outside chart coverage; must be served as `404 Not Found`
        /// so lower chart layers (e.g. VFR Sectional beneath VFR Terminal) remain visible.
        case blank
    }

    private final class KnownBlankJpegCache: @unchecked Sendable {
        private let lock = NSLock()
        private let maxEntries = 32
        private let maxPayloadBytes = 8_192
        private var payloads: Set<Data> = []

        func contains(_ data: Data) -> Bool {
            guard data.count <= maxPayloadBytes else { return false }
            lock.lock()
            defer { lock.unlock() }
            return payloads.contains(data)
        }

        func insert(_ data: Data) {
            guard data.count <= maxPayloadBytes else { return }
            lock.lock()
            defer { lock.unlock() }
            if payloads.count >= maxEntries, !payloads.contains(data) {
                return
            }
            payloads.insert(data)
        }
    }

    private static let knownBlankJpegs = KnownBlankJpegCache()

    /// Strips opaque near-white exterior collars produced when FAA ArcGIS chart services publish
    /// JPEG-only tiles (zero alpha channel) outside chart neatlines.
    ///
    /// - For `.faaVfrTerminal`: wholly blank near-white JPEGs return `.blank` (`404`), and
    ///   neatline boundary JPEGs whose exterior white collar spans a full tile side have their
    ///   exterior flood-filled to transparent alpha (`A = 0`) with 1-pixel edge RGB bleed and
    ///   re-encoded as straight-alpha PNG so `vfr-sectional-drape` composites seamlessly right up
    ///   to the black TAC neatline. Interior TAC tiles (including white paper areas around
    ///   Anchorage `PANC`) exit on the fast path and return their original JPEG bytes unchanged.
    /// - For `.faaVfrSectional`: only 100% uniform near-white exterior JPEGs (outside US chart
    ///   coverage over ocean or Canada) return `.blank` (`404`), avoiding false positives on
    ///   glaciers or white chart features.
    /// - For `.faaIfrLow`, `.faaIfrHigh`, and all PNG/WebP tiles: returned unchanged.
    public static func sanitizeChartTile(
        _ data: Data,
        contentType: String,
        authority: AeroDataAuthority
    ) -> SanitizedChartTile {
        guard contentType == "image/jpeg" else {
            return .tile(data, contentType: contentType)
        }
        switch authority {
        case .faaVfrTerminal:
            return sanitizeTerminalJpeg(data)
        case .faaVfrSectional:
            return sanitizeSectionalBlankJpeg(data)
        default:
            return .tile(data, contentType: contentType)
        }
    }

    private static func sanitizeSectionalBlankJpeg(_ data: Data) -> SanitizedChartTile {
        if knownBlankJpegs.contains(data) {
            return .blank
        }
        // Uniform solid #FDFDFD blank JPEGs from ArcGIS are ~1.6 KB; never decode full chart tiles.
        guard data.count <= 4_096,
              let (w, h, rgba) = decodeRgb8(data) else {
            return .tile(data, contentType: "image/jpeg")
        }
        let pixelCount = w * h
        for idx in 0..<pixelCount {
            let p = idx * 4
            let r = rgba[p]
            let g = rgba[p + 1]
            let b = rgba[p + 2]
            let mn = min(r, min(g, b))
            let mx = max(r, max(g, b))
            if mn < 250 || (mx - mn) > 4 {
                return .tile(data, contentType: "image/jpeg")
            }
        }
        knownBlankJpegs.insert(data)
        return .blank
    }

    private static func sanitizeTerminalJpeg(_ data: Data) -> SanitizedChartTile {
        if knownBlankJpegs.contains(data) {
            return .blank
        }
        guard let (w, h, initialRgba) = decodeRgb8(data), w >= 8, h >= 8 else {
            return .tile(data, contentType: "image/jpeg")
        }
        var rgba = initialRgba

        @inline(__always) func isSeed(_ p: Int) -> Bool {
            rgba[p] >= 250 && rgba[p + 1] >= 250 && rgba[p + 2] >= 250
        }

        @inline(__always) func isFill(_ p: Int) -> Bool {
            let r = rgba[p]
            let g = rgba[p + 1]
            let b = rgba[p + 2]
            let mn = min(r, min(g, b))
            let mx = max(r, max(g, b))
            return mn >= 244 && (mx - mn) <= 8
        }

        let minSide = min(w, h)
        let minSeedRun = max(16, minSide - max(2, minSide / 32))

        // Fast rejection for interior tiles: any contiguous perimeter run >= minSeedRun (> side/2)
        // must hit at least one corner or edge midpoint on a square tile.
        if w == h {
            let mid = w / 2
            let probeHit =
                isSeed(0)
                || isSeed((w - 1) * 4)
                || isSeed(((h - 1) * w) * 4)
                || isSeed(((h - 1) * w + (w - 1)) * 4)
                || isSeed(mid * 4)
                || isSeed(((h - 1) * w + mid) * 4)
                || isSeed((mid * w) * 4)
                || isSeed((mid * w + (w - 1)) * 4)
            if !probeHit {
                return .tile(data, contentType: "image/jpeg")
            }
        }

        // Walk tile perimeter clockwise so corner exterior collars form one continuous run.
        let perimCount = 2 * (w + h) - 4
        var perimIdx = ContiguousArray<Int>()
        perimIdx.reserveCapacity(perimCount)
        for x in 0..<w { perimIdx.append(x) }
        for y in 1..<h { perimIdx.append(y * w + (w - 1)) }
        for x in stride(from: w - 2, through: 0, by: -1) { perimIdx.append((h - 1) * w + x) }
        for y in stride(from: h - 2, through: 1, by: -1) { perimIdx.append(y * w) }

        var perimWhite = ContiguousArray<UInt8>(repeating: 0, count: perimCount)
        var firstNonWhite = -1
        for i in 0..<perimCount {
            if isSeed(perimIdx[i] * 4) {
                perimWhite[i] = 1
            } else if firstNonWhite < 0 {
                firstNonWhite = i
            }
        }

        let pixelCount = w * h
        var visited = ContiguousArray<UInt8>(repeating: 0, count: pixelCount)
        var queue = ContiguousArray<Int>()
        queue.reserveCapacity(pixelCount)

        if firstNonWhite < 0 {
            for idx in perimIdx where visited[idx] == 0 {
                visited[idx] = 1
                queue.append(idx)
            }
        } else {
            var runStart = -1
            for step in 0...perimCount {
                let isWhite = step < perimCount && perimWhite[(firstNonWhite + step) % perimCount] == 1
                if isWhite {
                    if runStart < 0 { runStart = step }
                } else if runStart >= 0 {
                    if step - runStart >= minSeedRun {
                        for s in runStart..<step {
                            let idx = perimIdx[(firstNonWhite + s) % perimCount]
                            if visited[idx] == 0 {
                                visited[idx] = 1
                                queue.append(idx)
                            }
                        }
                    }
                    runStart = -1
                }
            }
        }

        guard !queue.isEmpty else {
            return .tile(data, contentType: "image/jpeg")
        }

        // 4-connected BFS over contiguous exterior near-white pixels.
        var head = 0
        while head < queue.count {
            let cur = queue[head]
            head += 1
            let x = cur % w
            let y = cur / w
            if x > 0 {
                let ni = cur - 1
                if visited[ni] == 0 && isFill(ni * 4) {
                    visited[ni] = 1
                    queue.append(ni)
                }
            }
            if x + 1 < w {
                let ni = cur + 1
                if visited[ni] == 0 && isFill(ni * 4) {
                    visited[ni] = 1
                    queue.append(ni)
                }
            }
            if y > 0 {
                let ni = cur - w
                if visited[ni] == 0 && isFill(ni * 4) {
                    visited[ni] = 1
                    queue.append(ni)
                }
            }
            if y + 1 < h {
                let ni = cur + w
                if visited[ni] == 0 && isFill(ni * 4) {
                    visited[ni] = 1
                    queue.append(ni)
                }
            }
        }

        if queue.count == pixelCount {
            knownBlankJpegs.insert(data)
            return .blank
        }

        // Assign straight alpha and bleed adjacent opaque RGB into the 1-pixel transparent fringe
        // so linear GPU texture sampling along the neatline never introduces dark or white halos.
        for idx in 0..<pixelCount {
            rgba[idx * 4 + 3] = visited[idx] == 1 ? 0 : 255
        }
        for idx in queue {
            let x = idx % w
            let y = idx / w
            var rSum = 0
            var gSum = 0
            var bSum = 0
            var count = 0
            if x > 0, visited[idx - 1] == 0 {
                let p = (idx - 1) * 4
                rSum += Int(rgba[p]); gSum += Int(rgba[p + 1]); bSum += Int(rgba[p + 2]); count += 1
            }
            if x + 1 < w, visited[idx + 1] == 0 {
                let p = (idx + 1) * 4
                rSum += Int(rgba[p]); gSum += Int(rgba[p + 1]); bSum += Int(rgba[p + 2]); count += 1
            }
            if y > 0, visited[idx - w] == 0 {
                let p = (idx - w) * 4
                rSum += Int(rgba[p]); gSum += Int(rgba[p + 1]); bSum += Int(rgba[p + 2]); count += 1
            }
            if y + 1 < h, visited[idx + w] == 0 {
                let p = (idx + w) * 4
                rSum += Int(rgba[p]); gSum += Int(rgba[p + 1]); bSum += Int(rgba[p + 2]); count += 1
            }
            let p = idx * 4
            if count > 0 {
                rgba[p] = UInt8(rSum / count)
                rgba[p + 1] = UInt8(gSum / count)
                rgba[p + 2] = UInt8(bSum / count)
            } else {
                rgba[p] = 0
                rgba[p + 1] = 0
                rgba[p + 2] = 0
            }
        }

        guard let pngData = encodeStraightRgbaPng(rgba, width: w, height: h) else {
            return .tile(data, contentType: "image/jpeg")
        }
        return .tile(pngData, contentType: "image/png")
    }

    private static func decodeRgb8(_ data: Data) -> (width: Int, height: Int, rgba: [UInt8])? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
            return nil
        }
        let w = img.width
        let h = img.height
        guard w > 0, h > 0, w <= 2048, h <= 2048 else { return nil }
        var rgba = [UInt8](repeating: 0, count: w * h * 4)
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &rgba,
            width: w,
            height: h,
            bitsPerComponent: 8,
            bytesPerRow: w * 4,
            space: cs,
            bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
        ) else {
            return nil
        }
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
        return (w, h, rgba)
    }

    private static func encodeStraightRgbaPng(_ rgba: [UInt8], width: Int, height: Int) -> Data? {
        let cs = CGColorSpaceCreateDeviceRGB()
        let data = Data(rgba)
        guard let provider = CGDataProvider(data: data as CFData),
              let image = CGImage(
                  width: width,
                  height: height,
                  bitsPerComponent: 8,
                  bitsPerPixel: 32,
                  bytesPerRow: width * 4,
                  space: cs,
                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
                  provider: provider,
                  decode: nil,
                  shouldInterpolate: false,
                  intent: .defaultIntent
              ) else {
            return nil
        }
        let out = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(out, UTType.png.identifier as CFString, 1, nil) else {
            return nil
        }
        CGImageDestinationAddImage(dest, image, nil)
        guard CGImageDestinationFinalize(dest) else { return nil }
        return out as Data
    }
}
