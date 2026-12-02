import CoreGraphics
import CoreText
import Foundation
import RealityKit
import simd

#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

extension SvsRealityScene {
    /// Rebuilds conformal 3D perspective SVS / XR traffic symbology following **RTCA DO-317B**,
    /// **RTCA DO-315B**, and **FAA TSO-C119d (TCAS II)** standards:
    /// - **No UI cards or pill boxes** (`100%` transparent background around every symbol and character).
    /// - **Viewport-aligned TCAS II / ADS-B symbols**:
    ///   - `RA`: Filled red square (`#FF453A`)
    ///   - `TA`: Filled amber circle (`#FFB020`)
    ///   - `Proximate`: Filled cyan diamond (`#00FFFF`)
    ///   - `Other`: Hollow (open) white diamond (`#ECF0F3`, transparent center)
    ///   - `Designated`: Segmented 4-corner HUD target-lock reticle (`⌜ ⌝ / ⌞ ⌟`)
    /// - **Standard TCAS II data tag**: Two-digit signed relative altitude (`+04↑` above symbol when above
    ///   ownship, `-05↓` below symbol when at/below ownship) + unboxed haloed Flight ID for proximate/threat/designated targets.
    func rebuildTrafficXr(
        _ targets: [TrafficTarget],
        designatedTrackId: UInt64?,
        declutterMode: TrafficXrDeclutterMode,
        showAltitudeStems: Bool,
        opacity: Float
    ) {
        trafficGroup.children.removeAll()
        let filtered = targets.filter { target in
            let isDesignated = designatedTrackId == target.trackId
            switch declutterMode {
            case .all:
                return true
            case .relevant:
                if isDesignated || target.threat >= .proximate { return true }
                return !target.onGround
                    && target.slantRangeNm <= 12.0
                    && abs(target.relAltitudeHundredsFt) <= 35
            case .threatsOnly:
                return isDesignated || target.threat >= .proximate
            }
        }

        for target in filtered.prefix(28) {
            let pos = enuToScene(target.offsetEnuM)
            let dist = max(simd_length(pos), 3.0)
            // Range-scaled angular subtense per MIL-STD-1787D / RTCA DO-315B (`~1.2°–1.6°` symbol, `~9 mrad` characters).
            let rangeFactor = min(max(3.2 / max(target.slantRangeNm, 0.7), 0.72), 1.45)
            let baseSubtense = dist * 0.072 * rangeFactor
            let symbolHeightM = min(max(baseSubtense, 0.42), 24.0)
            let isDesignated = designatedTrackId == target.trackId
            let rgb = trafficColorRgb(target: target)

            let container = Entity()
            container.name = "svs.traffic.\(target.callsign)"
            container.position = pos
            container.components.set(
                SvsTrafficHitComponent(trackId: target.trackId, callsign: target.callsign)
            )
            #if os(visionOS)
            container.components.set(InputTargetComponent())
            #endif
            container.components.set(
                CollisionComponent(shapes: [.generateSphere(radius: symbolHeightM * 0.85)])
            )

            // 1. Unboxed TCAS II / SVS symbol + haloed relative-altitude/callsign reticle centered at `(0, 0, 0)`,
            //    explicitly oriented upright toward the eye `(0, 0, 0)` so symbols are never flat to the surface.
            let reticle = makeSvsTcasSymbolEntity(
                target: target,
                isDesignated: isDesignated,
                worldAlignedPos: pos,
                heightMeters: symbolHeightM,
                rgb: rgb,
                opacity: target.ownshipShadow ? opacity * 0.55 : opacity
            )
            reticle.name = "svs.traffic.symbol"
            container.addChild(reticle)

            // 2. Subtle 3D ground/flight-path velocity trend vector (`45 s` for threats/designated, `30 s` for proximate).
            if target.threat >= .proximate || isDesignated {
                let lookaheadSec: Float = target.threat >= .trafficAdvisory ? 45.0 : 30.0
                let velScene = SIMD3<Float>(
                    target.velocityEnuMps.x,
                    target.velocityEnuMps.z,
                    -target.velocityEnuMps.y
                ) * (collimationScale * lookaheadSec)
                let vecLen = simd_length(velScene)
                if vecLen > symbolHeightM * 0.45,
                   let leader = makeBarSegment(
                       from: .zero,
                       to: velScene,
                       thickness: max(symbolHeightM * 0.038, 0.008),
                       rgba: SIMD4<Float>(rgb.x, rgb.y, rgb.z, opacity * 0.72)
                   ) {
                    leader.name = "svs.traffic.velocityLeader"
                    container.addChild(leader)
                }
            }

            // 3. Optional gossamer-thin co-altitude reference stem for proximate/threat/designated targets
            //    with meaningful vertical separation (`abs(pos.y) >= 0.20 * symbolHeightM`).
            if showAltitudeStems,
               !target.ownshipShadow,
               (target.threat >= .proximate || isDesignated),
               target.slantRangeNm <= 8.0,
               abs(pos.y) >= symbolHeightM * 0.20 {
                addCoAltitudeStem(
                    to: container,
                    localYToOwnshipPlane: -pos.y,
                    symbolHeightM: symbolHeightM,
                    rgb: rgb,
                    opacity: opacity
                )
            }

            trafficGroup.addChild(container)
        }
    }

    /// Renders unboxed HUD/HMD off-boresight target edge cues on the `2.4 m` FoV rim whenever
    /// any `RA`, `TA`, or `designated` target lies `> 28°` outside the pilot's instantaneous head gaze.
    func rebuildOffBoresightCues(
        _ targets: [TrafficTarget],
        designatedTrackId: UInt64?,
        headPose: PilotHeadPose,
        qBoresight: simd_quatf,
        enabled: Bool,
        opacity: Float
    ) {
        offAxisGroup.children.removeAll()
        guard enabled else { return }

        let qYaw = simd_quatf(angle: -headPose.yawRad, axis: SIMD3<Float>(0, 1, 0))
        let qPitch = simd_quatf(angle: headPose.pitchRad, axis: SIMD3<Float>(1, 0, 0))
        let qRoll = simd_quatf(angle: -headPose.rollRad, axis: SIMD3<Float>(0, 0, 1))
        let sceneFromHead = qBoresight * qYaw * qPitch * qRoll
        let headFromScene = sceneFromHead.inverse
        offAxisGroup.orientation = sceneFromHead

        let priorityTargets = targets.filter { t in
            guard !t.ownshipShadow else { return false }
            return t.trackId == designatedTrackId || t.threat >= .trafficAdvisory
        }

        let offAxisThresholdRad: Float = 28.0 * (.pi / 180.0)
        let coneHalfAngleRad: Float = 17.5 * (.pi / 180.0)
        let hwdRadius: Float = 2.4
        let rimR = hwdRadius * sin(coneHalfAngleRad)
        let rimZ = -hwdRadius * cos(coneHalfAngleRad)

        for target in priorityTargets.prefix(3) {
            let posWorldAligned = enuToScene(target.offsetEnuM)
            let posCockpit = worldAlignedRoot.orientation.act(posWorldAligned)
            let len = simd_length(posCockpit)
            guard len > 0.05 else { continue }

            let dirInGaze = headFromScene.act(posCockpit / len)
            let forwardCos = min(max(-dirInGaze.z, -1.0), 1.0)
            let offGazeRad = acos(forwardCos)
            guard offGazeRad > offAxisThresholdRad else { continue }

            var radial2D = SIMD2<Float>(dirInGaze.x, dirInGaze.y)
            let radialLen = simd_length(radial2D)
            radial2D = radialLen < 1e-4 ? SIMD2<Float>(1.0, 0.0) : (radial2D / radialLen)
            let ortho2D = SIMD2<Float>(-radial2D.y, radial2D.x)
            let tipPos = SIMD3<Float>(radial2D.x * rimR, radial2D.y * rimR, rimZ)

            let isDesignated = designatedTrackId == target.trackId
            let rgb = trafficColorRgb(target: target)
            let rgba = SIMD4<Float>(rgb.x, rgb.y, rgb.z, opacity * 0.92)

            let cueHolder = Entity()
            cueHolder.name = "svs.hwd.offAxis.\(target.callsign)"

            // Clean unboxed HUD edge-pointer chevron (`>` pointing outward along target azimuth/elevation).
            let armBack: Float = 0.072
            let armHalfSpan: Float = 0.046
            let wingA = tipPos
                - SIMD3<Float>(radial2D.x * armBack, radial2D.y * armBack, 0)
                + SIMD3<Float>(ortho2D.x * armHalfSpan, ortho2D.y * armHalfSpan, 0)
            let wingB = tipPos
                - SIMD3<Float>(radial2D.x * armBack, radial2D.y * armBack, 0)
                - SIMD3<Float>(ortho2D.x * armHalfSpan, ortho2D.y * armHalfSpan, 0)
            if let segA = makeBarSegment(from: wingA, to: tipPos, thickness: 0.0068, rgba: rgba) {
                cueHolder.addChild(segA)
            }
            if let segB = makeBarSegment(from: wingB, to: tipPos, thickness: 0.0068, rgba: rgba) {
                cueHolder.addChild(segB)
            }

            // Unboxed TCAS relative-altitude tag tucked cleanly inside the FoV rim chevron (`+01↑` / `1.3NM`).
            let arrow = verticalSenseArrow(target.verticalTrend)
            let altTag = formatRelAltitude(target.relAltitudeHundredsFt) + arrow
            let subTag = isDesignated ? target.callsign : String(format: "%.1fNM", target.slantRangeNm)
            let tagPos = tipPos - SIMD3<Float>(radial2D.x * 0.175, radial2D.y * 0.110, 0)
            let label = makeUnboxedTextEntity(
                primaryLine: altTag,
                secondaryLine: subTag,
                position: tagPos,
                heightMeters: 0.092,
                rgb: rgb,
                inWorldAlignedSpace: false
            )
            cueHolder.addChild(label)
            offAxisGroup.addChild(cueHolder)
        }
    }

    private func addCoAltitudeStem(
        to container: Entity,
        localYToOwnshipPlane: Float,
        symbolHeightM: Float,
        rgb: SIMD3<Float>,
        opacity: Float
    ) {
        let clearance = copysign(symbolHeightM * 0.19, localYToOwnshipPlane)
        let startPoint = SIMD3<Float>(0, clearance, 0)
        let basePoint = SIMD3<Float>(0, localYToOwnshipPlane, 0)
        let stemRgba = SIMD4<Float>(rgb.x, rgb.y, rgb.z, opacity * 0.24)
        if let stem = makeBarSegment(
            from: startPoint,
            to: basePoint,
            thickness: max(symbolHeightM * 0.020, 0.005),
            rgba: stemRgba
        ) {
            stem.name = "svs.traffic.altitudeStem"
            container.addChild(stem)
        }
    }

    func trafficColorRgb(target: TrafficTarget) -> SIMD3<Float> {
        if target.ownshipShadow {
            return Self.rgbFloat(AvionicsColorSystem.disabled)
        }
        switch target.threat {
        case .resolutionAdvisory:
            return Self.rgbFloat(AvionicsColorSystem.warning)
        case .trafficAdvisory:
            return Self.rgbFloat(AvionicsColorSystem.caution)
        case .proximate:
            return Self.rgbFloat(AvionicsColorSystem.commanded)
        case .other:
            return Self.rgbFloat(AvionicsColorSystem.value)
        }
    }

    private func formatRelAltitude(_ relHundreds: Int32) -> String {
        if relHundreds == 0 {
            return "00"
        }
        return String(format: "%+03d", relHundreds)
    }

    private func verticalSenseArrow(_ trend: TrafficVerticalTrend) -> String {
        switch trend {
        case .climbing: "↑"
        case .descending: "↓"
        case .level: ""
        }
    }

    /// Computes a full 3D upright billboard quaternion inside `worldAlignedRoot` so `+Z` faces the eye `(0, 0, 0)`
    /// and `+Y` remains upright in `rootEntity` regardless of aircraft pitch/bank or view elevation.
    func uprightBillboardOrientation(forWorldAlignedPos pos: SIMD3<Float>) -> simd_quatf {
        let pEye = worldAlignedRoot.orientation.act(pos)
        let len = simd_length(pEye)
        guard len > 1e-3 else { return worldAlignedRoot.orientation.inverse }
        let fwdToEye = -pEye / len
        let worldUp = SIMD3<Float>(0, 1, 0)
        let rawRight = simd_cross(worldUp, fwdToEye)
        let rightLen = simd_length(rawRight)
        let right = rightLen > 1e-3 ? (rawRight / rightLen) : SIMD3<Float>(1, 0, 0)
        let up = simd_normalize(simd_cross(fwdToEye, right))
        let eyeBasis = simd_quatf(simd_float3x3(columns: (right, up, fwdToEye)))
        return worldAlignedRoot.orientation.inverse * eyeBasis
    }

    /// Creates an upright eye-facing quad with a `100%` transparent background carrying the standard
    /// TCAS II / SVS symbol (`■` / `●` / `◆` / `◇` + optional `⌜⌝` reticle) at `(0, 0, 0)` and
    /// unboxed stroke-haloed relative altitude (`+04↑` above when above ownship, `-05↓` below when below).
    private func makeSvsTcasSymbolEntity(
        target: TrafficTarget,
        isDesignated: Bool,
        worldAlignedPos: SIMD3<Float>,
        heightMeters: Float,
        rgb: SIMD3<Float>,
        opacity: Float
    ) -> Entity {
        let holder = Entity()
        holder.orientation = uprightBillboardOrientation(forWorldAlignedPos: worldAlignedPos)

        let altLine = formatRelAltitude(target.relAltitudeHundredsFt) + verticalSenseArrow(target.verticalTrend)
        let showCallsign = (isDesignated || target.threat >= .proximate)
            && !target.callsign.isEmpty
            && (isDesignated || target.callsign != target.addressHex)
        let callsignLine = showCallsign ? target.callsign : ""
        let placeAbove = target.relAltitudeHundredsFt > 0

        let cacheKey = "tcas|\(target.threat.rawValue)|\(isDesignated ? 1 : 0)|\(placeAbove ? 1 : 0)|\(altLine)|\(callsignLine)|\(Int((opacity * 100).rounded()))"
        let mat: UnlitMaterial
        if let cached = placardMaterialCache[cacheKey] {
            mat = cached
        } else {
            let built = Self.buildTcasReticleMaterial(
                threat: target.threat,
                isDesignated: isDesignated,
                ownshipShadow: target.ownshipShadow,
                placeAltitudeAbove: placeAbove,
                altText: altLine,
                callsignText: callsignLine,
                rgb: rgb,
                opacity: opacity
            )
            if placardMaterialCache.count > 256 {
                placardMaterialCache.removeAll(keepingCapacity: true)
            }
            placardMaterialCache[cacheKey] = built
            mat = built
        }

        let card = ModelEntity(mesh: unitPlane, materials: [mat])
        // `256 x 224` canvas aspect (`1.143 : 1`) centered symmetrically at `(0, 0, 0)` so the TCAS symbol
        // sits on the exact conformal 3D line-of-sight!
        card.scale = SIMD3<Float>(heightMeters * (256.0 / 224.0), heightMeters, 1.0)
        holder.addChild(card)
        return holder
    }

    /// Creates an unboxed, stroke-haloed aviation text entity (zero background card/pill) for runways,
    /// airspace boundaries, and off-boresight cues.
    func makeUnboxedTextEntity(
        primaryLine: String,
        secondaryLine: String?,
        position: SIMD3<Float>,
        heightMeters: Float,
        rgb: SIMD3<Float>,
        inWorldAlignedSpace: Bool = true
    ) -> Entity {
        let holder = Entity()
        holder.position = position
        if inWorldAlignedSpace {
            holder.orientation = uprightBillboardOrientation(forWorldAlignedPos: position)
        }

        let maxChars = max(primaryLine.count, secondaryLine?.count ?? 0, 3)
        let lineAspect: Float = (secondaryLine != nil) ? 0.34 : 0.60
        let widthMeters = max(heightMeters * Float(maxChars) * lineAspect, heightMeters * 1.4)
        let cacheKey = "txt|\(primaryLine)\n\(secondaryLine ?? "")|\(Int((rgb.x * 255).rounded()))|\(Int((rgb.y * 255).rounded()))|\(Int((rgb.z * 255).rounded()))"
        let mat: UnlitMaterial
        if let cached = placardMaterialCache[cacheKey] {
            mat = cached
        } else {
            let built = Self.buildUnboxedHaloTextMaterial(
                primaryLine: primaryLine,
                secondaryLine: secondaryLine,
                rgb: rgb
            )
            if placardMaterialCache.count > 256 {
                placardMaterialCache.removeAll(keepingCapacity: true)
            }
            placardMaterialCache[cacheKey] = built
            mat = built
        }

        let card = ModelEntity(mesh: unitPlane, materials: [mat])
        card.scale = SIMD3<Float>(widthMeters, heightMeters, 1.0)
        holder.addChild(card)
        return holder
    }

    private static func buildTcasReticleMaterial(
        threat: TrafficThreatLevel,
        isDesignated: Bool,
        ownshipShadow: Bool,
        placeAltitudeAbove: Bool,
        altText: String,
        callsignText: String,
        rgb: SIMD3<Float>,
        opacity: Float
    ) -> UnlitMaterial {
        let w = 256
        let h = 224
        guard let ctx = CGContext(
            data: nil,
            width: w,
            height: h,
            bitsPerComponent: 8,
            bytesPerRow: w * 4,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return UnlitMaterial()
        }
        ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))

        let cx = CGFloat(w) * 0.5
        let cy = CGFloat(h) * 0.5
        let r: CGFloat = 23.0
        let fg = CGColor(srgbRed: CGFloat(rgb.x), green: CGFloat(rgb.y), blue: CGFloat(rgb.z), alpha: 1.0)
        let bgTok = AvionicsColorSystem.background
        let halo = CGColor(
            srgbRed: CGFloat(bgTok.redUnit),
            green: CGFloat(bgTok.greenUnit),
            blue: CGFloat(bgTok.blueUnit),
            alpha: 0.90
        )

        // 1. Standard TCAS II / DO-317B geometric symbol centered at `(cx, cy)`.
        drawTcasSymbolShape(ctx: ctx, cx: cx, cy: cy, r: r, threat: threat, ownshipShadow: ownshipShadow, fg: fg, halo: halo)

        // 2. Segmented 4-corner HUD designation brackets (`⌜ ⌝ / ⌞ ⌟`) when designated.
        if isDesignated {
            let actTok = AvionicsColorSystem.active
            let lockColor = CGColor(
                srgbRed: CGFloat(actTok.redUnit),
                green: CGFloat(actTok.greenUnit),
                blue: CGFloat(actTok.blueUnit),
                alpha: 1.0
            )
            let bHalf = r * 1.48
            let leg = r * 0.52
            let path = CGMutablePath()
            for sx: CGFloat in [-1.0, 1.0] {
                for sy: CGFloat in [-1.0, 1.0] {
                    let corner = CGPoint(x: cx + sx * bHalf, y: cy + sy * bHalf)
                    path.move(to: CGPoint(x: cx + sx * (bHalf - leg), y: corner.y))
                    path.addLine(to: corner)
                    path.addLine(to: CGPoint(x: corner.x, y: cy + sy * (bHalf - leg)))
                }
            }
            ctx.setLineCap(.square)
            ctx.setLineJoin(.miter)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(6.2)
            ctx.addPath(path)
            ctx.strokePath()
            ctx.setStrokeColor(lockColor)
            ctx.setLineWidth(3.2)
            ctx.addPath(path)
            ctx.strokePath()
        }

        // 3. Unboxed stroke-haloed TCAS relative altitude (`+04↑` above when `relAlt > 0`, `-05↓` below when `<= 0`).
        let altFont = CTFontCreateWithName("Menlo-Bold" as CFString, 32, nil)
        let symClearance = (isDesignated ? r * 1.62 : r * 1.24) + 7.0
        let altY: CGFloat = placeAltitudeAbove
            ? (cy + symClearance)
            : (cy - symClearance - 28.0)
        drawCenteredHaloText(ctx: ctx, text: altText, font: altFont, centerX: cx, baselineY: altY, fg: fg, halo: halo)

        // 4. Unboxed stroke-haloed Flight ID (`UAL1439`) on opposite side for proximate/threat/designated targets.
        if !callsignText.isEmpty {
            let csFont = CTFontCreateWithName("Menlo-Bold" as CFString, 24, nil)
            let csY: CGFloat = placeAltitudeAbove
                ? (cy - symClearance - 22.0)
                : (cy + symClearance + 2.0)
            drawCenteredHaloText(ctx: ctx, text: callsignText, font: csFont, centerX: cx, baselineY: csY, fg: fg, halo: halo)
        }

        guard let cgImage = ctx.makeImage(),
              let tex = try? TextureResource.generate(from: cgImage, options: .init(semantic: .color)) else {
            return UnlitMaterial()
        }
        var mat = UnlitMaterial()
        mat.color = .init(tint: .white, texture: .init(tex))
        if #available(macOS 15.0, iOS 18.0, visionOS 2.0, *) {
            mat.faceCulling = .none
        }
        mat.blending = .transparent(opacity: .init(floatLiteral: min(max(opacity, 0.05), 1.0)))
        return mat
    }

    private static func drawTcasSymbolShape(
        ctx: CGContext,
        cx: CGFloat,
        cy: CGFloat,
        r: CGFloat,
        threat: TrafficThreatLevel,
        ownshipShadow: Bool,
        fg: CGColor,
        halo: CGColor
    ) {
        if ownshipShadow {
            let rect = CGRect(x: cx - r * 0.65, y: cy - r * 0.65, width: r * 1.3, height: r * 1.3)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(5.5)
            ctx.strokeEllipse(in: rect)
            ctx.setStrokeColor(fg)
            ctx.setLineWidth(2.6)
            ctx.strokeEllipse(in: rect)
            return
        }
        switch threat {
        case .resolutionAdvisory:
            // TCAS II RA: Solid Filled Red Square
            let s = r * 0.86
            let rect = CGRect(x: cx - s, y: cy - s, width: s * 2.0, height: s * 2.0)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(5.5)
            ctx.stroke(rect)
            ctx.setFillColor(fg)
            ctx.fill(rect)
        case .trafficAdvisory:
            // TCAS II TA: Solid Filled Amber Circle
            let s = r * 0.92
            let rect = CGRect(x: cx - s, y: cy - s, width: s * 2.0, height: s * 2.0)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(5.5)
            ctx.strokeEllipse(in: rect)
            ctx.setFillColor(fg)
            ctx.fillEllipse(in: rect)
        case .proximate:
            // TCAS II Proximate: Solid Filled Cyan Diamond
            let diamond = makeDiamondPath(cx: cx, cy: cy, r: r)
            ctx.setLineJoin(.miter)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(5.5)
            ctx.addPath(diamond)
            ctx.strokePath()
            ctx.setFillColor(fg)
            ctx.addPath(diamond)
            ctx.fillPath()
        case .other:
            // TCAS II Other: Open (Hollow) White Diamond — transparent interior!
            let diamond = makeDiamondPath(cx: cx, cy: cy, r: r * 0.94)
            ctx.setLineJoin(.miter)
            ctx.setStrokeColor(halo)
            ctx.setLineWidth(7.2)
            ctx.addPath(diamond)
            ctx.strokePath()
            ctx.setStrokeColor(fg)
            ctx.setLineWidth(3.6)
            ctx.addPath(diamond)
            ctx.strokePath()
        }
    }

    private static func makeDiamondPath(cx: CGFloat, cy: CGFloat, r: CGFloat) -> CGPath {
        let p = CGMutablePath()
        p.move(to: CGPoint(x: cx, y: cy + r))
        p.addLine(to: CGPoint(x: cx + r, y: cy))
        p.addLine(to: CGPoint(x: cx, y: cy - r))
        p.addLine(to: CGPoint(x: cx - r, y: cy))
        p.closeSubpath()
        return p
    }

    private static func buildUnboxedHaloTextMaterial(
        primaryLine: String,
        secondaryLine: String?,
        rgb: SIMD3<Float>
    ) -> UnlitMaterial {
        let primaryFont = CTFontCreateWithName("Menlo-Bold" as CFString, 34, nil)
        let secondaryFont = CTFontCreateWithName("Menlo-Bold" as CFString, 26, nil)
        let fg = CGColor(srgbRed: CGFloat(rgb.x), green: CGFloat(rgb.y), blue: CGFloat(rgb.z), alpha: 1.0)
        let bgTok = AvionicsColorSystem.background
        let halo = CGColor(
            srgbRed: CGFloat(bgTok.redUnit),
            green: CGFloat(bgTok.greenUnit),
            blue: CGFloat(bgTok.blueUnit),
            alpha: 0.90
        )

        let l1 = CTLineCreateWithAttributedString(
            NSAttributedString(string: primaryLine, attributes: [.font: primaryFont])
        )
        let b1 = CTLineGetBoundsWithOptions(l1, .useOpticalBounds)
        var b2 = CGRect.zero
        if let sec = secondaryLine, !sec.isEmpty {
            let l2 = CTLineCreateWithAttributedString(
                NSAttributedString(string: sec, attributes: [.font: secondaryFont])
            )
            b2 = CTLineGetBoundsWithOptions(l2, .useOpticalBounds)
        }
        let hasSec = (secondaryLine?.isEmpty == false)
        let w = max(Int(ceil(max(b1.width, b2.width))) + 24, 64)
        let h = max(Int(ceil(b1.height + (hasSec ? b2.height + 8.0 : 0.0))) + 20, 44)

        guard let ctx = CGContext(
            data: nil,
            width: w,
            height: h,
            bitsPerComponent: 8,
            bytesPerRow: w * 4,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return UnlitMaterial()
        }
        ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
        let cx = CGFloat(w) * 0.5
        if let sec = secondaryLine, !sec.isEmpty {
            drawCenteredHaloText(ctx: ctx, text: sec, font: secondaryFont, centerX: cx, baselineY: 10.0, fg: fg, halo: halo)
            drawCenteredHaloText(ctx: ctx, text: primaryLine, font: primaryFont, centerX: cx, baselineY: 16.0 + b2.height, fg: fg, halo: halo)
        } else {
            drawCenteredHaloText(ctx: ctx, text: primaryLine, font: primaryFont, centerX: cx, baselineY: 10.0, fg: fg, halo: halo)
        }

        guard let cgImage = ctx.makeImage(),
              let tex = try? TextureResource.generate(from: cgImage, options: .init(semantic: .color)) else {
            return UnlitMaterial()
        }
        var mat = UnlitMaterial()
        mat.color = .init(tint: .white, texture: .init(tex))
        if #available(macOS 15.0, iOS 18.0, visionOS 2.0, *) {
            mat.faceCulling = .none
        }
        mat.blending = .transparent(opacity: .init(floatLiteral: 0.96))
        return mat
    }

    private static func drawCenteredHaloText(
        ctx: CGContext,
        text: String,
        font: CTFont,
        centerX: CGFloat,
        baselineY: CGFloat,
        fg: CGColor,
        halo: CGColor
    ) {
        let haloAttr: [NSAttributedString.Key: Any] = [
            .font: font,
            .strokeColor: halo,
            .strokeWidth: 7.5,
        ]
        let fillAttr: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: fg,
        ]
        let haloLine = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: haloAttr))
        let fillLine = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: fillAttr))
        let bounds = CTLineGetBoundsWithOptions(fillLine, .useOpticalBounds)
        let x = centerX - bounds.width * 0.5 - bounds.origin.x
        let y = baselineY - bounds.origin.y
        ctx.saveGState()
        ctx.setLineJoin(.round)
        ctx.textPosition = CGPoint(x: x, y: y)
        CTLineDraw(haloLine, ctx)
        ctx.textPosition = CGPoint(x: x, y: y)
        CTLineDraw(fillLine, ctx)
        ctx.restoreGState()
    }
}
