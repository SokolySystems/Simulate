import CoreGraphics
import CoreText
import Darwin
import FlightDeckKit
import Foundation

#if canImport(UIKit)
import UIKit
#endif

/// Thread-safe on-demand Retina vector sprite generator registered with `maplibre_visionos`
/// (`"cdti:..."` directional RTCA DO-317B chevrons & TCAS alert rings/squares, and `"cdti_tag:..."`
/// unboxed stroke-haloed `SF Mono Bold` data tags). Renders `100%` locally with zero network dependency.
enum CdtiSpriteProvider {
    /// Registers `"cdti"`, `"cdti_tag"`, `"aero"`, and `"aero_tag"` sprite namespaces on a `MaplibreVisionOSMap` instance.
    static func register(on mapPtr: OpaquePointer) {
        _ = "cdti".withCString { ns in
            "v1".withCString { gen in
                maplibre_visionos_register_image_provider(mapPtr, ns, gen, cdtiIconCallback, nil)
            }
        }
        _ = "cdti_tag".withCString { ns in
            "v1".withCString { gen in
                maplibre_visionos_register_image_provider(mapPtr, ns, gen, cdtiTagCallback, nil)
            }
        }
        _ = "aero".withCString { ns in
            "v1".withCString { gen in
                maplibre_visionos_register_image_provider(mapPtr, ns, gen, aeroIconCallback, nil)
            }
        }
        _ = "aero_tag".withCString { ns in
            "v1".withCString { gen in
                maplibre_visionos_register_image_provider(mapPtr, ns, gen, aeroTagCallback, nil)
            }
        }
        _ = "surf_badge".withCString { ns in
            "v1".withCString { gen in
                maplibre_visionos_register_image_provider(mapPtr, ns, gen, airportSurfaceBadgeCallback, nil)
            }
        }
        _ = "airspace_tag".withCString { ns in
            "v1".withCString { gen in
                maplibre_visionos_register_image_provider(mapPtr, ns, gen, airspaceTagCallback, nil)
            }
        }
    }

    static func colorRgb(for threat: String) -> (CGFloat, CGFloat, CGFloat) {
        let c = switch threat {
        case "ra": AvionicsColorSystem.warning
        case "ta": AvionicsColorSystem.caution
        case "proximate": AvionicsColorSystem.commanded
        case "surface": AvionicsColorSystem.label
        case "ownship_shadow": AvionicsColorSystem.disabled
        default: AvionicsColorSystem.value
        }
        return (CGFloat(c.r) / 255.0, CGFloat(c.g) / 255.0, CGFloat(c.b) / 255.0)
    }

    static func haloColor() -> CGColor {
        CGColor(srgbRed: 0.0, green: 0.0, blue: 0.0, alpha: 0.96)
    }

    /// Exports a premultiplied-alpha `CGContext` bitmap into straight-alpha RGBA heap bytes owned by `MaplibreVisionOSImage`.
    static func exportStraightRgba(
        from ctx: CGContext,
        width: Int,
        height: Int,
        scale: Float,
        anchor: CGPoint?,
        into outImage: UnsafeMutablePointer<MaplibreVisionOSImage>
    ) -> Int32 {
        guard let srcBase = ctx.data else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
        let src = srcBase.assumingMemoryBound(to: UInt8.self)
        let srcBytesPerRow = ctx.bytesPerRow
        let totalBytes = width * height * 4
        guard let rawOut = malloc(totalBytes) else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
        let dst = rawOut.assumingMemoryBound(to: UInt8.self)

        for y in 0..<height {
            let rowSrc = src.advanced(by: y * srcBytesPerRow)
            let rowDst = dst.advanced(by: y * width * 4)
            for x in 0..<width {
                let p = x * 4
                let a = rowSrc[p + 3]
                if a == 0 {
                    rowDst[p] = 0
                    rowDst[p + 1] = 0
                    rowDst[p + 2] = 0
                    rowDst[p + 3] = 0
                } else if a == 255 {
                    rowDst[p] = rowSrc[p]
                    rowDst[p + 1] = rowSrc[p + 1]
                    rowDst[p + 2] = rowSrc[p + 2]
                    rowDst[p + 3] = 255
                } else {
                    let ai = Int(a)
                    rowDst[p] = UInt8(min((Int(rowSrc[p]) * 255 + ai / 2) / ai, 255))
                    rowDst[p + 1] = UInt8(min((Int(rowSrc[p + 1]) * 255 + ai / 2) / ai, 255))
                    rowDst[p + 2] = UInt8(min((Int(rowSrc[p + 2]) * 255 + ai / 2) / ai, 255))
                    rowDst[p + 3] = a
                }
            }
        }

        outImage.pointee.width = UInt32(width)
        outImage.pointee.height = UInt32(height)
        outImage.pointee.rgba = UnsafePointer(dst)
        outImage.pointee.release_context = rawOut
        outImage.pointee.release = cdtiFreeBuffer
        outImage.pointee.pixel_ratio = scale
        if let anchor {
            outImage.pointee.has_anchor = true
            outImage.pointee.anchor_x = Float(anchor.x)
            outImage.pointee.anchor_y = Float(anchor.y)
        } else {
            outImage.pointee.has_anchor = false
            outImage.pointee.anchor_x = 0
            outImage.pointee.anchor_y = 0
        }
        return MAPLIBRE_VISIONOS_IMAGE_READY
    }
}

private let cdtiFreeBuffer: @convention(c) (UnsafeMutableRawPointer?) -> Void = { ptr in
    if let ptr {
        free(ptr)
    }
}

/// Renders `"cdti:<threat>_<dir|nondir>[_vec]"` RTCA DO-317B 2D plan-view traffic icons (`100%` unboxed).
/// Up (`-Y` in bitmap) corresponds to `0°` true north and rotates smoothly with `"icon-rotate": ["get", "track_deg"]`.
private let cdtiIconCallback: MaplibreVisionOSImageCallback = { _, idPtr, rawRatio, outPtr in
    guard let idPtr, let outPtr else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
    let spec = String(cString: idPtr)
    let parts = spec.split(separator: "_").map(String.init)
    let hasVec = parts.last == "vec"
    let isDir = parts.contains("dir")
    let threat: String = if spec.hasPrefix("ownship_shadow") {
        "ownship_shadow"
    } else {
        parts.first ?? "other"
    }

    let scale = min(max(rawRatio, 2.0), 3.0)
    let s = CGFloat(scale)
    let w = Int((44.0 * s).rounded())
    let h = Int((64.0 * s).rounded())
    let cx = CGFloat(w) * 0.5
    let cy = CGFloat(h) * 0.64

    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    guard let ctx = CGContext(
        data: nil,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: colorSpace,
        bitmapInfo: bitmapInfo
    ) else {
        return MAPLIBRE_VISIONOS_IMAGE_FAILED
    }
    // Flip Y so `(0, 0)` is top-left (`-Y` = `0°` forward nose direction, matching `MaplibreVisionOSImage` anchor!).
    ctx.translateBy(x: 0, y: CGFloat(h))
    ctx.scaleBy(x: 1, y: -1)
    ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let (cr, cg, cb) = CdtiSpriteProvider.colorRgb(for: threat)
    let fg = CGColor(srgbRed: cr, green: cg, blue: cb, alpha: threat == "ownship_shadow" ? 0.60 : 1.0)
    let halo = CdtiSpriteProvider.haloColor()

    let isSurface = threat == "surface"
    let r: CGFloat = (isSurface ? 6.8 : 8.8) * s
    let outerR: CGFloat = 13.6 * s

    // 1. Forward motion trend vector extending ahead of nose/enclosure (`-Y`).
    if hasVec, isDir {
        let vecStart = cy - ((threat == "ta" || threat == "ra") ? (outerR + 1.5 * s) : (r * 1.18))
        let vecEnd = 3.5 * s
        if vecStart > vecEnd + 2.0 * s {
            ctx.saveGState()
            ctx.setLineCap(.round)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(3.6 * s)
            ctx.move(to: CGPoint(x: cx, y: vecStart))
            ctx.addLine(to: CGPoint(x: cx, y: vecEnd))
            ctx.strokePath()

            ctx.setStrokeColor(fg)
            ctx.setLineWidth(1.8 * s)
            ctx.move(to: CGPoint(x: cx, y: vecStart))
            ctx.addLine(to: CGPoint(x: cx, y: vecEnd))
            ctx.strokePath()
            ctx.restoreGState()
        }
    }

    // 1b. Dedicated ForeFlight / Garmin-style Ownship Airplane Silhouette (`"cdti:ownship_ship"`):
    //     crisp swept-wing fuselage/wings/empennage (`#ECF0F3` white + `#00FFFF` cyan trim + `#0B0D11` casing)
    //     facing `0°` (`-Y` up in bitmap), rotating smoothly with `"icon-rotate": ["get", "heading_deg"]`.
    if spec == "ownship_ship" {
        let side = Int((46.0 * s).rounded())
        let oc = CGFloat(side) * 0.5
        guard let ownCtx = CGContext(
            data: nil,
            width: side,
            height: side,
            bitsPerComponent: 8,
            bytesPerRow: side * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo
        ) else {
            return MAPLIBRE_VISIONOS_IMAGE_FAILED
        }
        ownCtx.translateBy(x: 0, y: CGFloat(side))
        ownCtx.scaleBy(x: 1, y: -1)
        ownCtx.clear(CGRect(x: 0, y: 0, width: side, height: side))
        ownCtx.setAllowsAntialiasing(true)
        ownCtx.setShouldAntialias(true)

        let ship = CGMutablePath()
        // Swept aviation ownship silhouette (`nose -> right fuselage -> right wing -> right tail -> notch -> left`).
        let pts: [(CGFloat, CGFloat)] = [
            (0.0, -15.5),
            (2.2, -10.5),
            (2.5, -3.5),
            (14.5, 2.5),
            (14.5, 5.2),
            (2.4, 2.2),
            (2.0, 9.8),
            (6.8, 13.0),
            (6.8, 15.0),
            (0.0, 13.2),
            (-6.8, 15.0),
            (-6.8, 13.0),
            (-2.0, 9.8),
            (-2.4, 2.2),
            (-14.5, 5.2),
            (-14.5, 2.5),
            (-2.5, -3.5),
            (-2.2, -10.5),
        ]
        for (idx, p) in pts.enumerated() {
            let pt = CGPoint(x: oc + p.0 * s, y: oc + p.1 * s)
            if idx == 0 { ship.move(to: pt) } else { ship.addLine(to: pt) }
        }
        ship.closeSubpath()

        let (wr, wg, wb) = CdtiSpriteProvider.colorRgb(for: "other")
        let (ar, ag, ab) = CdtiSpriteProvider.colorRgb(for: "proximate")
        let whiteFill = CGColor(srgbRed: wr, green: wg, blue: wb, alpha: 1.0)
        let cyanTrim = CGColor(srgbRed: ar, green: ag, blue: ab, alpha: 1.0)

        ownCtx.setLineJoin(.round)
        ownCtx.addPath(ship)
        ownCtx.setStrokeColor(halo)
        ownCtx.setLineWidth(4.8 * s)
        ownCtx.strokePath()

        ownCtx.addPath(ship)
        ownCtx.setStrokeColor(cyanTrim)
        ownCtx.setLineWidth(2.2 * s)
        ownCtx.strokePath()

        ownCtx.addPath(ship)
        ownCtx.setFillColor(whiteFill)
        ownCtx.fillPath()

        return CdtiSpriteProvider.exportStraightRgba(
            from: ownCtx,
            width: side,
            height: side,
            scale: scale,
            anchor: CGPoint(x: oc, y: oc),
            into: outPtr
        )
    }

    // 1c. Dedicated viewport-upright outer square for `RA` (`"cdti:ra_box"`) so rotating `track_deg`
    //     never turns a Resolution Advisory square into a 45° diamond (`TSO-C119d` shape invariance).
    if spec == "ra_box" {
        let boxSide = Int((34.0 * s).rounded())
        let bc = CGFloat(boxSide) * 0.5
        guard let boxCtx = CGContext(
            data: nil,
            width: boxSide,
            height: boxSide,
            bitsPerComponent: 8,
            bytesPerRow: boxSide * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo
        ) else {
            return MAPLIBRE_VISIONOS_IMAGE_FAILED
        }
        boxCtx.clear(CGRect(x: 0, y: 0, width: boxSide, height: boxSide))
        boxCtx.setAllowsAntialiasing(true)
        boxCtx.setShouldAntialias(true)
        let (rr, rg, rb) = CdtiSpriteProvider.colorRgb(for: "ra")
        let raFg = CGColor(srgbRed: rr, green: rg, blue: rb, alpha: 1.0)
        let sqRect = CGRect(x: bc - outerR, y: bc - outerR, width: outerR * 2, height: outerR * 2)
        boxCtx.setStrokeColor(halo)
        boxCtx.setLineWidth(4.4 * s)
        boxCtx.stroke(sqRect)
        boxCtx.setStrokeColor(raFg)
        boxCtx.setLineWidth(2.3 * s)
        boxCtx.stroke(sqRect)
        return CdtiSpriteProvider.exportStraightRgba(
            from: boxCtx,
            width: boxSide,
            height: boxSide,
            scale: scale,
            anchor: CGPoint(x: bc, y: bc),
            into: outPtr
        )
    }

    // 2. RTCA DO-317B outer TCAS alert circle (`TA` is rotationally invariant; `RA` uses upright `cdti:ra_box`).
    if threat == "ta" {
        let ringRect = CGRect(x: cx - outerR, y: cy - outerR, width: outerR * 2, height: outerR * 2)
        ctx.setStrokeColor(halo)
        ctx.setLineWidth(4.2 * s)
        ctx.strokeEllipse(in: ringRect)
        ctx.setStrokeColor(fg)
        ctx.setLineWidth(2.1 * s)
        ctx.strokeEllipse(in: ringRect)
    }

    // 3. Directional notched arrowhead (`⮝`) when track is valid, or TCAS diamond when trackless.
    let symPath = CGMutablePath()
    if isDir {
        symPath.move(to: CGPoint(x: cx, y: cy - r * 1.15))
        symPath.addLine(to: CGPoint(x: cx + r * 0.82, y: cy + r * 0.88))
        symPath.addLine(to: CGPoint(x: cx, y: cy + r * 0.36))
        symPath.addLine(to: CGPoint(x: cx - r * 0.82, y: cy + r * 0.88))
        symPath.closeSubpath()
    } else {
        symPath.move(to: CGPoint(x: cx, y: cy - r))
        symPath.addLine(to: CGPoint(x: cx + r, y: cy))
        symPath.addLine(to: CGPoint(x: cx, y: cy + r))
        symPath.addLine(to: CGPoint(x: cx - r, y: cy))
        symPath.closeSubpath()
    }

    let isFilled = (threat == "ra" || threat == "ta" || threat == "proximate" || threat == "surface")
    ctx.setLineJoin(.miter)
    if isFilled {
        ctx.addPath(symPath)
        ctx.setStrokeColor(halo)
        ctx.setLineWidth(3.0 * s)
        ctx.strokePath()
        ctx.addPath(symPath)
        ctx.setFillColor(fg)
        ctx.fillPath()
    } else {
        // Hollow (open) chevron / diamond for non-threat `Other` traffic (`100%` transparent interior).
        ctx.addPath(symPath)
        ctx.setStrokeColor(halo)
        ctx.setLineWidth(4.2 * s)
        ctx.strokePath()
        ctx.addPath(symPath)
        ctx.setStrokeColor(fg)
        ctx.setLineWidth(2.0 * s)
        ctx.strokePath()
    }

    return CdtiSpriteProvider.exportStraightRgba(
        from: ctx,
        width: w,
        height: h,
        scale: scale,
        anchor: CGPoint(x: cx, y: cy),
        into: outPtr
    )
}

/// Renders `"cdti_tag:<threat>|<line1>[|<line2>]"` unboxed stroke-haloed `SF Mono Bold` data tags
/// with true `↑`/`↓` vertical sense arrows and `100%` transparent background (`alpha = 0`).
private let cdtiTagCallback: MaplibreVisionOSImageCallback = { _, idPtr, rawRatio, outPtr in
    guard let idPtr, let outPtr else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
    let raw = String(cString: idPtr)
    let cols = raw.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
    guard cols.count >= 2 else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }
    let threat = cols[0]
    let lines = cols.dropFirst().filter { !$0.isEmpty }
    guard !lines.isEmpty else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }

    let scale = min(max(rawRatio, 2.0), 3.0)
    let s = CGFloat(scale)
    let fontSize = 11.0 * s
    #if canImport(UIKit)
    let uiFont = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .bold)
    let ctFont = CTFontCreateWithFontDescriptor(uiFont.fontDescriptor as CTFontDescriptor, fontSize, nil)
    #else
    let ctFont = CTFontCreateWithName("Menlo-Bold" as CFString, fontSize, nil)
    #endif

    let (cr, cg, cb) = CdtiSpriteProvider.colorRgb(for: threat)
    let fg = CGColor(srgbRed: cr, green: cg, blue: cb, alpha: 1.0)
    let halo = CdtiSpriteProvider.haloColor()

    let lineGap = 2.0 * s
    let padX = 5.0 * s
    let padY = 4.0 * s

    var ctLines: [(CTLine, CGFloat, CGFloat, CGFloat)] = []
    var maxW: CGFloat = 16.0 * s
    var totalH: CGFloat = padY * 2

    for text in lines {
        let attrs: [NSAttributedString.Key: Any] = [
            NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): fg,
        ]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attrs))
        var asc: CGFloat = 0
        var desc: CGFloat = 0
        var lead: CGFloat = 0
        let lw = CGFloat(CTLineGetTypographicBounds(line, &asc, &desc, &lead))
        maxW = max(maxW, lw + padX * 2)
        totalH += (asc + desc)
        ctLines.append((line, lw, asc, desc))
    }
    if ctLines.count > 1 {
        totalH += CGFloat(ctLines.count - 1) * lineGap
    }

    let w = max(Int(ceil(maxW)), 16)
    let h = max(Int(ceil(totalH)), 16)
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    guard let ctx = CGContext(
        data: nil,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: colorSpace,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        return MAPLIBRE_VISIONOS_IMAGE_FAILED
    }
    ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    // CoreText baseline `y` increases upward from bottom (`0` = bottom of image).
    var cursorTop = CGFloat(h) - padY
    for (idx, text) in lines.enumerated() {
        let (fillLine, lw, asc, desc) = ctLines[idx]
        let baselineY = cursorTop - asc
        let x = (CGFloat(w) - lw) * 0.5

        let strokeAttrs: [NSAttributedString.Key: Any] = [
            NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
            NSAttributedString.Key(kCTStrokeColorAttributeName as String): halo,
            NSAttributedString.Key(kCTStrokeWidthAttributeName as String): 5.5,
        ]
        let strokeLine = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: strokeAttrs))
        ctx.saveGState()
        ctx.setLineJoin(.round)
        ctx.textPosition = CGPoint(x: x, y: baselineY)
        CTLineDraw(strokeLine, ctx)
        ctx.textPosition = CGPoint(x: x, y: baselineY)
        CTLineDraw(fillLine, ctx)
        ctx.restoreGState()

        cursorTop -= (asc + desc + lineGap)
    }

    return CdtiSpriteProvider.exportStraightRgba(
        from: ctx,
        width: w,
        height: h,
        scale: scale,
        anchor: nil,
        into: outPtr
    )
}

/// Renders `"aero:<symbol_id>"` FAA vector symbols (`apt_towered_hard`, `nav_vortac`, `fix_rnav`, etc.)
/// using Rust (`flightdeck_map::navdata::sprites`) via `FlightDeckAeroSpriteRenderer`.
private let aeroIconCallback: MaplibreVisionOSImageCallback = { _, idPtr, rawRatio, outPtr in
    guard let idPtr, let outPtr else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
    let spec = String(cString: idPtr)
    let scale = min(max(rawRatio, 1.5), 3.0)
    guard let sprite = FlightDeckAeroSpriteRenderer.renderRgba(spec: spec, pixelRatio: scale),
          !sprite.rgba.isEmpty,
          let rawOut = malloc(sprite.rgba.count) else {
        return MAPLIBRE_VISIONOS_IMAGE_ABSENT
    }
    sprite.rgba.withUnsafeBytes { rawBuf in
        if let base = rawBuf.baseAddress {
            memcpy(rawOut, base, sprite.rgba.count)
        }
    }
    outPtr.pointee.width = UInt32(sprite.width)
    outPtr.pointee.height = UInt32(sprite.height)
    outPtr.pointee.rgba = UnsafePointer(rawOut.assumingMemoryBound(to: UInt8.self))
    outPtr.pointee.release_context = rawOut
    outPtr.pointee.release = cdtiFreeBuffer
    outPtr.pointee.pixel_ratio = sprite.pixelRatio
    outPtr.pointee.has_anchor = true
    outPtr.pointee.anchor_x = sprite.anchorX
    outPtr.pointee.anchor_y = sprite.anchorY
    return MAPLIBRE_VISIONOS_IMAGE_READY
}

/// Renders `"aero_tag:<palette>|<ident>[|<lighting>]"` crisp haloed monospaced identifier labels offline (no font network dependency).
private let aeroTagCallback: MaplibreVisionOSImageCallback = { _, idPtr, rawRatio, outPtr in
    guard let idPtr, let outPtr else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
    let raw = String(cString: idPtr)
    let parts = raw.split(separator: "|", maxSplits: 2, omittingEmptySubsequences: false).map(String.init)
    guard parts.count >= 2, !parts[1].isEmpty else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }
    let palette = parts[0]
    let ident = parts[1]
    let lighting = parts.count >= 3 ? parts[2] : ""

    let scale = min(max(rawRatio, 1.5), 3.0)
    let s = CGFloat(scale)
    let fontSize = 11.5 * s
    let lightFontSize = 9.6 * s
    #if canImport(UIKit)
    let uiFont = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .bold)
    let ctFont = CTFontCreateWithFontDescriptor(uiFont.fontDescriptor as CTFontDescriptor, fontSize, nil)
    let lightUiFont = UIFont.monospacedSystemFont(ofSize: lightFontSize, weight: .semibold)
    let lightCtFont = CTFontCreateWithFontDescriptor(lightUiFont.fontDescriptor as CTFontDescriptor, lightFontSize, nil)
    #else
    let ctFont = CTFontCreateWithName("Menlo-Bold" as CFString, fontSize, nil)
    let lightCtFont = CTFontCreateWithName("Menlo-Bold" as CFString, lightFontSize, nil)
    #endif

    let fgColor: CGColor = switch palette {
    case "apt_twr": CGColor(srgbRed: 0.42, green: 0.72, blue: 1.00, alpha: 1.0)
    case "apt_ntwr": CGColor(srgbRed: 0.96, green: 0.45, blue: 0.72, alpha: 1.0)
    case "apt_water": CGColor(srgbRed: 0.30, green: 0.84, blue: 0.92, alpha: 1.0)
    case "nav_vhf": CGColor(srgbRed: 0.40, green: 0.85, blue: 1.00, alpha: 1.0)
    case "nav_ndb": CGColor(srgbRed: 0.96, green: 0.74, blue: 0.32, alpha: 1.0)
    case "fix_rnav": CGColor(srgbRed: 0.58, green: 0.78, blue: 1.00, alpha: 1.0)
    case "fix_vfr": CGColor(srgbRed: 0.96, green: 0.45, blue: 0.72, alpha: 1.0)
    case "fix_cnf": CGColor(srgbRed: 0.80, green: 0.84, blue: 0.89, alpha: 1.0)
    case "site_planet": CGColor(srgbRed: 0.96, green: 0.80, blue: 0.24, alpha: 1.0)
    default: CGColor(srgbRed: 0.94, green: 0.96, blue: 0.98, alpha: 1.0)
    }
    let lightColor = CGColor(srgbRed: 0.99, green: 0.90, blue: 0.54, alpha: 1.0)
    let halo = CdtiSpriteProvider.haloColor()

    let fgAttrString = NSMutableAttributedString(
        string: ident,
        attributes: [
            NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): fgColor,
        ]
    )
    let strokeAttrString = NSMutableAttributedString(
        string: ident,
        attributes: [
            NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
            NSAttributedString.Key(kCTStrokeColorAttributeName as String): halo,
            NSAttributedString.Key(kCTStrokeWidthAttributeName as String): 5.0,
        ]
    )
    if !lighting.isEmpty {
        let displayLighting = lighting == "*L" ? "★L" : lighting
        let suffix = " \(displayLighting)"
        fgAttrString.append(NSAttributedString(
            string: suffix,
            attributes: [
                NSAttributedString.Key(kCTFontAttributeName as String): lightCtFont,
                NSAttributedString.Key(kCTForegroundColorAttributeName as String): lightColor,
            ]
        ))
        strokeAttrString.append(NSAttributedString(
            string: suffix,
            attributes: [
                NSAttributedString.Key(kCTFontAttributeName as String): lightCtFont,
                NSAttributedString.Key(kCTStrokeColorAttributeName as String): halo,
                NSAttributedString.Key(kCTStrokeWidthAttributeName as String): 5.0,
            ]
        ))
    }

    let line = CTLineCreateWithAttributedString(fgAttrString)
    var asc: CGFloat = 0
    var desc: CGFloat = 0
    var lead: CGFloat = 0
    let lw = CGFloat(CTLineGetTypographicBounds(line, &asc, &desc, &lead))
    let padX = 4.0 * s
    let padY = 2.5 * s
    let w = max(Int(ceil(lw + padX * 2)), 12)
    let h = max(Int(ceil(asc + desc + padY * 2)), 12)

    guard let ctx = CGContext(
        data: nil,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        return MAPLIBRE_VISIONOS_IMAGE_FAILED
    }
    ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let strokeLine = CTLineCreateWithAttributedString(strokeAttrString)
    let x = (CGFloat(w) - lw) * 0.5
    let baselineY = CGFloat(h) - padY - asc
    ctx.setLineJoin(.round)
    ctx.textPosition = CGPoint(x: x, y: baselineY)
    CTLineDraw(strokeLine, ctx)
    ctx.textPosition = CGPoint(x: x, y: baselineY)
    CTLineDraw(line, ctx)

    return CdtiSpriteProvider.exportStraightRgba(
        from: ctx,
        width: w,
        height: h,
        scale: scale,
        anchor: nil,
        into: outPtr
    )
}

/// Renders `"airspace_tag:<class>|<theme>|<top>|<bottom>"` FAA IAC 2 controlled airspace
/// altitude callout sprites offline (`B`/`C` single unbroken horizontal fraction bar;
/// `D` 4-corner dashed square bracket box).
private let airspaceTagCallback: MaplibreVisionOSImageCallback = { _, idPtr, rawRatio, outPtr in
    guard let idPtr, let outPtr else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
    let raw = String(cString: idPtr)
    let parts = raw.split(separator: "|", maxSplits: 3, omittingEmptySubsequences: false).map(String.init)
    guard parts.count >= 3 else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }
    let airClass = parts[0]
    let isPaper = parts[1] == "paper"
    let topText = parts[2].trimmingCharacters(in: .whitespacesAndNewlines)
    let bottomText = parts.count >= 4 ? parts[3].trimmingCharacters(in: .whitespacesAndNewlines) : ""
    guard !topText.isEmpty else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }

    let isClassD = airClass == "D"
    let scale = min(max(rawRatio, 2.0), 3.0)
    let s = CGFloat(scale)
    let fontSize = (isClassD ? 15.2 : 14.4) * s
    #if canImport(UIKit)
    let uiFont = UIFont.systemFont(ofSize: fontSize, weight: isClassD ? .heavy : .bold)
    let ctFont = CTFontCreateWithFontDescriptor(uiFont.fontDescriptor as CTFontDescriptor, fontSize, nil)
    #else
    let ctFont = CTFontCreateWithName("HelveticaNeue-Bold" as CFString, fontSize, nil)
    #endif

    let fgColor: CGColor = switch (airClass, isPaper) {
    case ("C", true):
        CGColor(srgbRed: 0.620, green: 0.165, blue: 0.486, alpha: 1.0)
    case ("C", false):
        CGColor(srgbRed: 0.745, green: 0.245, blue: 0.575, alpha: 1.0)
    case (_, true):
        CGColor(srgbRed: 0.086, green: 0.420, blue: 0.710, alpha: 1.0)
    case (_, false):
        CGColor(srgbRed: 0.165, green: 0.510, blue: 0.840, alpha: 1.0)
    }
    let haloColor = CGColor(srgbRed: 0.027, green: 0.051, blue: 0.086, alpha: 0.94)

    let makePair = { (text: String) -> (fill: CTLine, stroke: CTLine, width: CGFloat) in
        let fill = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [
            NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): fgColor,
        ]))
        let stroke = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [
            NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
            NSAttributedString.Key(kCTStrokeColorAttributeName as String): haloColor,
            NSAttributedString.Key(kCTStrokeWidthAttributeName as String): 4.2,
        ]))
        let width = CGFloat(CTLineGetTypographicBounds(fill, nil, nil, nil))
        return (fill, stroke, width)
    }

    let topPair = makePair(topText)
    let bottomPair = bottomText.isEmpty ? nil : makePair(bottomText)
    let capH = max(CTFontGetCapHeight(ctFont), 10.0 * s)
    let hasStack = bottomPair != nil
    let maxTextW = max(topPair.width, bottomPair?.width ?? 0.0)
    let barGap = 3.0 * s
    let padX = (isClassD ? 8.0 : 5.5) * s
    let padY = (isClassD ? 7.2 : 3.8) * s
    let contentH = hasStack ? (capH * 2.0 + barGap * 2.0) : capH
    let barW = maxTextW + (isClassD ? 5.0 : 7.0) * s
    let rawW = max(maxTextW, hasStack ? barW : 0.0) + padX * 2.0
    let rawH = contentH + padY * 2.0
    let canvasW: CGFloat = isClassD && !hasStack ? max(maxTextW + 17.0 * s, capH + 18.0 * s) : rawW
    let canvasH: CGFloat = isClassD && !hasStack ? max(rawH, canvasW * 0.90) : rawH
    let w = max(Int(ceil(canvasW)), 22)
    let h = max(Int(ceil(canvasH)), 22)

    guard let ctx = CGContext(
        data: nil,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        return MAPLIBRE_VISIONOS_IMAGE_FAILED
    }
    ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let cx = CGFloat(w) * 0.5
    let cy = CGFloat(h) * 0.5
    let barLineWidth = (isClassD ? 2.45 : 2.35) * s
    let haloLineWidth = (isClassD ? 3.9 : 3.8) * s

    let cornerPath = CGMutablePath()
    if isClassD {
        let inset = 2.6 * s
        let box = CGRect(
            x: inset,
            y: inset,
            width: CGFloat(w) - inset * 2.0,
            height: CGFloat(h) - inset * 2.0
        )
        let leg = min(7.2 * s, min(box.width, box.height) * 0.34)
        // Top-left, top-right, bottom-left, bottom-right L-brackets (FAA IAC 2 Class D).
        cornerPath.move(to: CGPoint(x: box.minX, y: box.maxY - leg))
        cornerPath.addLine(to: CGPoint(x: box.minX, y: box.maxY))
        cornerPath.addLine(to: CGPoint(x: box.minX + leg, y: box.maxY))

        cornerPath.move(to: CGPoint(x: box.maxX - leg, y: box.maxY))
        cornerPath.addLine(to: CGPoint(x: box.maxX, y: box.maxY))
        cornerPath.addLine(to: CGPoint(x: box.maxX, y: box.maxY - leg))

        cornerPath.move(to: CGPoint(x: box.minX, y: box.minY + leg))
        cornerPath.addLine(to: CGPoint(x: box.minX, y: box.minY))
        cornerPath.addLine(to: CGPoint(x: box.minX + leg, y: box.minY))

        cornerPath.move(to: CGPoint(x: box.maxX - leg, y: box.minY))
        cornerPath.addLine(to: CGPoint(x: box.maxX, y: box.minY))
        cornerPath.addLine(to: CGPoint(x: box.maxX, y: box.minY + leg))

        ctx.saveGState()
        ctx.setLineJoin(.miter)
        ctx.setLineCap(.butt)
        ctx.addPath(cornerPath)
        ctx.setStrokeColor(haloColor)
        ctx.setLineWidth(haloLineWidth)
        ctx.strokePath()
        ctx.restoreGState()
    }

    let bottomBaseline = hasStack ? (cy - contentH * 0.5) : (cy - capH * 0.5)
    let barY = bottomBaseline + capH + barGap
    let topBaseline = hasStack ? (barY + barGap) : (cy - capH * 0.5)

    if hasStack {
        let barStart = CGPoint(x: cx - barW * 0.5, y: barY)
        let barEnd = CGPoint(x: cx + barW * 0.5, y: barY)
        ctx.saveGState()
        ctx.setLineCap(.round)
        ctx.setStrokeColor(haloColor)
        ctx.setLineWidth(haloLineWidth)
        ctx.move(to: barStart)
        ctx.addLine(to: barEnd)
        ctx.strokePath()
        ctx.restoreGState()
    }

    ctx.setLineJoin(.round)
    ctx.textPosition = CGPoint(x: cx - topPair.width * 0.5, y: topBaseline)
    CTLineDraw(topPair.stroke, ctx)
    if let bottomPair {
        ctx.textPosition = CGPoint(x: cx - bottomPair.width * 0.5, y: bottomBaseline)
        CTLineDraw(bottomPair.stroke, ctx)
    }

    if isClassD {
        ctx.saveGState()
        ctx.setLineJoin(.miter)
        ctx.setLineCap(.butt)
        ctx.addPath(cornerPath)
        ctx.setStrokeColor(fgColor)
        ctx.setLineWidth(barLineWidth)
        ctx.strokePath()
        ctx.restoreGState()
    }

    if hasStack {
        let barStart = CGPoint(x: cx - barW * 0.5, y: barY)
        let barEnd = CGPoint(x: cx + barW * 0.5, y: barY)
        ctx.saveGState()
        ctx.setLineCap(.butt)
        ctx.setStrokeColor(fgColor)
        ctx.setLineWidth(barLineWidth)
        ctx.move(to: barStart)
        ctx.addLine(to: barEnd)
        ctx.strokePath()
        ctx.restoreGState()
    }

    ctx.textPosition = CGPoint(x: cx - topPair.width * 0.5, y: topBaseline)
    CTLineDraw(topPair.fill, ctx)
    if let bottomPair {
        ctx.textPosition = CGPoint(x: cx - bottomPair.width * 0.5, y: bottomBaseline)
        CTLineDraw(bottomPair.fill, ctx)
    }

    return CdtiSpriteProvider.exportStraightRgba(
        from: ctx,
        width: w,
        height: h,
        scale: scale,
        anchor: nil,
        into: outPtr
    )
}
