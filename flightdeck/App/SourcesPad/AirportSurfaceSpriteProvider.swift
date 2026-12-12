import CoreGraphics
import CoreText
import FlightDeckKit
import Foundation

#if canImport(UIKit)
import UIKit
#endif

/// Renders `"surf_badge:<kind>|<text>"` Retina airport surface badges locally with zero network
/// latency:
/// - `twy|<REF>`: FAA black rounded box with yellow border and bold yellow text.
/// - `ramp|<FREQ>`: white pill with dark slate border and dark mono/sans text.
/// - `hs|<ID>`: translucent amber rounded badge (`HS<ID>`).
/// - `sphps|<RWY>`: FAA mandatory red box with white border and bold white text.
/// - `stand|<ID>`: compact subtle charcoal pill for gate/parking labels.
let airportSurfaceBadgeCallback: MaplibreVisionOSImageCallback = { _, idPtr, rawRatio, outPtr in
    guard let idPtr, let outPtr else { return MAPLIBRE_VISIONOS_IMAGE_FAILED }
    let raw = String(cString: idPtr)
    guard let sep = raw.firstIndex(of: "|") else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }
    let kind = String(raw[..<sep])
    let text = String(raw[raw.index(after: sep)...]).trimmingCharacters(in: .whitespacesAndNewlines)
    guard !text.isEmpty else { return MAPLIBRE_VISIONOS_IMAGE_ABSENT }

    let scale = min(max(rawRatio, 2.0), 3.0)
    let s = CGFloat(scale)

    let displayText: String
    let fontSize: CGFloat
    let bgColor: CGColor
    let borderColor: CGColor?
    let fgColor: CGColor
    let borderWidth: CGFloat
    let padX: CGFloat
    let padY: CGFloat
    let cornerRadius: CGFloat

    switch kind {
    case "twy":
        displayText = text
        fontSize = 11.5 * s
        bgColor = CGColor(srgbRed: 0.08, green: 0.09, blue: 0.11, alpha: 0.96)
        borderColor = CGColor(srgbRed: 0.98, green: 0.84, blue: 0.18, alpha: 0.95)
        fgColor = CGColor(srgbRed: 0.99, green: 0.86, blue: 0.22, alpha: 1.0)
        borderWidth = 1.2 * s
        padX = 4.5 * s
        padY = 2.2 * s
        cornerRadius = 2.5 * s
    case "sphps":
        displayText = text
        fontSize = 11.5 * s
        bgColor = CGColor(srgbRed: 0.79, green: 0.10, blue: 0.11, alpha: 0.99)
        borderColor = CGColor(srgbRed: 0.05, green: 0.06, blue: 0.08, alpha: 0.98)
        fgColor = CGColor(srgbRed: 1.0, green: 1.0, blue: 1.0, alpha: 1.0)
        borderWidth = 1.6 * s
        padX = 4.8 * s
        padY = 2.0 * s
        cornerRadius = 1.8 * s
    case "ramp":
        displayText = text
        fontSize = 10.5 * s
        bgColor = CGColor(srgbRed: 0.97, green: 0.98, blue: 0.99, alpha: 0.95)
        borderColor = CGColor(srgbRed: 0.22, green: 0.27, blue: 0.35, alpha: 0.95)
        fgColor = CGColor(srgbRed: 0.08, green: 0.11, blue: 0.16, alpha: 1.0)
        borderWidth = 1.1 * s
        padX = 5.5 * s
        padY = 2.2 * s
        cornerRadius = 3.5 * s
    case "hs":
        displayText = text.hasPrefix("HS") ? text : "HS\(text)"
        fontSize = 11.5 * s
        bgColor = CGColor(srgbRed: 0.92, green: 0.38, blue: 0.06, alpha: 0.88)
        borderColor = CGColor(srgbRed: 1.0, green: 0.84, blue: 0.58, alpha: 0.96)
        fgColor = CGColor(srgbRed: 1.0, green: 0.98, blue: 0.94, alpha: 1.0)
        borderWidth = 1.3 * s
        padX = 6.0 * s
        padY = 2.8 * s
        cornerRadius = 8.0 * s
    case "stand":
        displayText = text
        fontSize = 9.5 * s
        bgColor = CGColor(srgbRed: 0.13, green: 0.16, blue: 0.20, alpha: 0.82)
        borderColor = CGColor(srgbRed: 0.72, green: 0.78, blue: 0.86, alpha: 0.65)
        fgColor = CGColor(srgbRed: 0.96, green: 0.97, blue: 0.99, alpha: 1.0)
        borderWidth = 0.8 * s
        padX = 3.5 * s
        padY = 1.6 * s
        cornerRadius = 2.5 * s
    default:
        return MAPLIBRE_VISIONOS_IMAGE_ABSENT
    }

    #if canImport(UIKit)
    let uiFont = UIFont.systemFont(ofSize: fontSize, weight: .bold)
    let ctFont = CTFontCreateWithFontDescriptor(uiFont.fontDescriptor as CTFontDescriptor, fontSize, nil)
    #else
    let ctFont = CTFontCreateWithName("Helvetica-Bold" as CFString, fontSize, nil)
    #endif

    let attrs: [NSAttributedString.Key: Any] = [
        NSAttributedString.Key(kCTFontAttributeName as String): ctFont,
        NSAttributedString.Key(kCTForegroundColorAttributeName as String): fgColor,
    ]
    let attrStr = CFAttributedStringCreate(nil, displayText as CFString, attrs as CFDictionary)!
    let line = CTLineCreateWithAttributedString(attrStr)
    var ascent: CGFloat = 0
    var descent: CGFloat = 0
    var leading: CGFloat = 0
    let textW = ceil(CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading)))
    let textH = ceil(ascent + descent)

    let outerPad = ceil(1.5 * s)
    let w = max(8, Int(ceil(textW + 2 * (padX + outerPad))))
    let h = max(8, Int(ceil(textH + 2 * (padY + outerPad))))
    let cs = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    guard let ctx = CGContext(
        data: nil,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: cs,
        bitmapInfo: bitmapInfo
    ) else {
        return MAPLIBRE_VISIONOS_IMAGE_FAILED
    }

    ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)
    let boxRect = CGRect(
        x: outerPad,
        y: outerPad,
        width: CGFloat(w) - 2 * outerPad,
        height: CGFloat(h) - 2 * outerPad
    )
    let path = CGPath(roundedRect: boxRect, cornerWidth: cornerRadius, cornerHeight: cornerRadius, transform: nil)
    ctx.addPath(path)
    ctx.setFillColor(bgColor)
    ctx.fillPath()
    if let borderColor {
        ctx.addPath(path)
        ctx.setStrokeColor(borderColor)
        ctx.setLineWidth(borderWidth)
        ctx.strokePath()
    }

    ctx.textMatrix = .identity
    let textX = (CGFloat(w) - textW) * 0.5
    let textY = (CGFloat(h) - (ascent + descent)) * 0.5 + descent
    ctx.textPosition = CGPoint(x: textX, y: textY)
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
