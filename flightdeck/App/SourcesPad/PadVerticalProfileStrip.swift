import SwiftUI
import FlightDeckKit

/// Collapsible quiet-dark-cockpit along-track 2D vertical profile strip synchronized with the 3D
/// approach corridor and MapLibre DEM terrain samples.
struct PadVerticalProfileStrip: View {
    @Bindable var controller: FlightDeckController
    let snapshot: VerticalProfileSnapshot
    let onFocusFix: (VerticalProfileFixPoint) -> Void
    var onCollapse: (() -> Void)? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            headerBar
            profileCanvas
                .frame(height: 112)
            fixChipsRow
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .frame(maxWidth: 1080)
        .cockpitFloatingChrome(cornerRadius: 16, borderTint: PadTheme.commanded.opacity(0.40))
    }

    private var headerBar: some View {
        HStack(spacing: 8) {
            Image(systemName: "chart.xyaxis.line")
                .font(.system(size: 11.5, weight: .bold))
                .foregroundStyle(PadTheme.commanded)

            Text(snapshot.title)
                .font(.system(size: 11, weight: .bold, design: .monospaced))
                .foregroundStyle(PadTheme.value)
                .lineLimit(1)

            if snapshot.isPreview {
                Text("PREVIEW")
                    .font(.system(size: 8.5, weight: .heavy, design: .monospaced))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 2)
                    .background(PadTheme.caution.opacity(0.20), in: Capsule())
                    .foregroundStyle(PadTheme.caution)
            }

            Spacer(minLength: 4)

            Picker("Guidance", selection: $controller.approachGuidanceMode) {
                ForEach(ApproachVerticalGuidanceMode.allCases) { mode in
                    Text(mode.shortLabel).tag(mode)
                }
            }
            .pickerStyle(.segmented)
            .frame(maxWidth: 210)
            .controlSize(.mini)

            Toggle("3D", isOn: $controller.show3dApproachCorridor)
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .foregroundStyle(PadTheme.label)
                .tint(PadTheme.plan)
                .toggleStyle(.switch)
                .controlSize(.mini)
                .fixedSize()

            if let onCollapse {
                Button(action: onCollapse) {
                    Image(systemName: "chevron.down")
                        .font(.system(size: 10.5, weight: .bold))
                        .foregroundStyle(PadTheme.label)
                        .frame(width: 24, height: 22)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Collapse Vertical Profile")
            }
        }
    }

    private var profileCanvas: some View {
        Canvas { ctx, size in
            let leftPad: CGFloat = 46
            let rightPad: CGFloat = 14
            let topPad: CGFloat = 14
            let bottomPad: CGFloat = 18
            let plotW = max(size.width - leftPad - rightPad, 20)
            let plotH = max(size.height - topPad - bottomPad, 20)

            let minAlt = snapshot.minChartFt
            let maxAlt = max(snapshot.maxChartFt, minAlt + 1_000.0)
            let altSpan = maxAlt - minAlt
            let totalNm = max(snapshot.totalDistanceNm, 0.1)

            func xFor(_ distNm: Double) -> CGFloat {
                leftPad + CGFloat(min(max(distNm / totalNm, 0.0), 1.0)) * plotW
            }
            func yFor(_ altFt: Double) -> CGFloat {
                let norm = min(max((altFt - minAlt) / altSpan, 0.0), 1.0)
                return topPad + (1.0 - CGFloat(norm)) * plotH
            }

            let gridAlts = [minAlt, minAlt + altSpan * 0.5, maxAlt]
            for alt in gridAlts {
                let y = yFor(alt)
                var line = Path()
                line.move(to: CGPoint(x: leftPad, y: y))
                line.addLine(to: CGPoint(x: leftPad + plotW, y: y))
                ctx.stroke(line, with: .color(PadTheme.separator.opacity(0.55)), lineWidth: 0.8)

                let label = Text(String(format: "%.0f'", alt))
                    .font(.system(size: 8.5, weight: .semibold, design: .monospaced))
                    .foregroundColor(PadTheme.label)
                ctx.draw(label, at: CGPoint(x: leftPad - 4, y: y), anchor: .trailing)
            }

            if snapshot.terrainSamples.count >= 2 {
                var terrainFill = Path()
                var terrainRidge = Path()
                let baseBottom = topPad + plotH
                for (idx, sample) in snapshot.terrainSamples.enumerated() {
                    let pt = CGPoint(x: xFor(sample.distanceNm), y: yFor(sample.elevationFt))
                    if idx == 0 {
                        terrainFill.move(to: CGPoint(x: pt.x, y: baseBottom))
                        terrainFill.addLine(to: pt)
                        terrainRidge.move(to: pt)
                    } else {
                        terrainFill.addLine(to: pt)
                        terrainRidge.addLine(to: pt)
                    }
                }
                if let last = snapshot.terrainSamples.last {
                    terrainFill.addLine(to: CGPoint(x: xFor(last.distanceNm), y: baseBottom))
                }
                terrainFill.closeSubpath()
                ctx.fill(terrainFill, with: .color(Color(red: 0.44, green: 0.36, blue: 0.28).opacity(0.45)))
                ctx.stroke(terrainRidge, with: .color(Color(red: 0.78, green: 0.65, blue: 0.50).opacity(0.90)), lineWidth: 1.4)
            }

            for fix in snapshot.fixes {
                let x = xFor(fix.distanceNm)
                var vLine = Path()
                vLine.move(to: CGPoint(x: x, y: topPad))
                vLine.addLine(to: CGPoint(x: x, y: topPad + plotH))
                ctx.stroke(
                    vLine,
                    with: .color(fix.isActive ? PadTheme.plan.opacity(0.65) : PadTheme.separator.opacity(0.40)),
                    style: StrokeStyle(lineWidth: fix.isActive ? 1.2 : 0.8, dash: [3, 3])
                )

                let nmLabel = Text(fix.ident)
                    .font(.system(size: 8.5, weight: fix.isActive ? .heavy : .semibold, design: .monospaced))
                    .foregroundColor(fix.isActive ? PadTheme.plan : PadTheme.label)
                ctx.draw(nmLabel, at: CGPoint(x: x, y: topPad + plotH + 9), anchor: .center)
            }

            if snapshot.fixes.count >= 2 {
                var path = Path()
                let isPrecision = (snapshot.guidanceMode == .precisionGlideslope)
                for idx in 0..<snapshot.fixes.count {
                    let fix = snapshot.fixes[idx]
                    let alt = (isPrecision ? fix.glidepathAltitudeFt : fix.stepdownAltitudeFt) ?? minAlt
                    let pt = CGPoint(x: xFor(fix.distanceNm), y: yFor(alt))
                    if idx == 0 {
                        path.move(to: pt)
                    } else if isPrecision {
                        path.addLine(to: pt)
                    } else {
                        let prevAlt = snapshot.fixes[idx - 1].stepdownAltitudeFt ?? alt
                        path.addLine(to: CGPoint(x: pt.x, y: yFor(prevAlt)))
                        path.addLine(to: pt)
                    }
                }
                let pathColor = isPrecision ? PadTheme.plan : Color(red: 0.22, green: 0.83, blue: 1.0)
                ctx.stroke(path, with: .color(pathColor), lineWidth: 2.5)

                for fix in snapshot.fixes {
                    let alt = (isPrecision ? fix.glidepathAltitudeFt : fix.stepdownAltitudeFt) ?? minAlt
                    let pt = CGPoint(x: xFor(fix.distanceNm), y: yFor(alt))
                    let dotRect = CGRect(x: pt.x - 3.2, y: pt.y - 3.2, width: 6.4, height: 6.4)
                    ctx.fill(Path(ellipseIn: dotRect), with: .color(pathColor))
                    if let minF = fix.minAltitudeFt ?? fix.maxAltitudeFt {
                        let altTxt = Text(String(format: "%.0f", minF))
                            .font(.system(size: 8, weight: .bold, design: .monospaced))
                            .foregroundColor(PadTheme.value)
                        ctx.draw(altTxt, at: CGPoint(x: pt.x, y: max(pt.y - 9, 6)), anchor: .center)
                    }
                }
            }

            if snapshot.guidanceMode == .nonPrecisionStepdown,
               let vdpNm = snapshot.vdpDistanceNm,
               let mdaFt = snapshot.minimumDescentAltitudeFt {
                let vx = xFor(vdpNm)
                let vy = yFor(mdaFt)
                var vTick = Path()
                vTick.move(to: CGPoint(x: vx - 4, y: vy - 8))
                vTick.addLine(to: CGPoint(x: vx, y: vy))
                vTick.addLine(to: CGPoint(x: vx + 4, y: vy - 8))
                ctx.stroke(vTick, with: .color(PadTheme.caution), lineWidth: 1.8)
                let vLabel = Text("VDP")
                    .font(.system(size: 8, weight: .heavy, design: .monospaced))
                    .foregroundColor(PadTheme.caution)
                ctx.draw(vLabel, at: CGPoint(x: vx, y: max(vy - 15, 7)), anchor: .center)
            }

            if let ownDist = snapshot.ownshipDistanceNm,
               let ownAlt = snapshot.ownshipAltitudeFt {
                let ox = xFor(ownDist)
                let oy = yFor(ownAlt)
                let ownRect = CGRect(x: ox - 5, y: oy - 5, width: 10, height: 10)
                ctx.fill(Path(ellipseIn: ownRect), with: .color(PadTheme.active))
                ctx.stroke(Path(ellipseIn: ownRect), with: .color(PadTheme.background), lineWidth: 1.5)
                let tag = Text(String(format: "%.0f'", ownAlt))
                    .font(.system(size: 8.5, weight: .heavy, design: .monospaced))
                    .foregroundColor(PadTheme.active)
                ctx.draw(tag, at: CGPoint(x: min(ox + 8, leftPad + plotW - 18), y: max(oy - 10, 7)), anchor: .leading)
            }
        }
        .background(PadTheme.background.opacity(0.65), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(PadTheme.separator.opacity(0.70), lineWidth: 1)
        )
    }

    private var fixChipsRow: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                Text("FOCUS 3D:")
                    .font(.system(size: 9, weight: .heavy, design: .monospaced))
                    .foregroundStyle(PadTheme.label)
                ForEach(snapshot.fixes) { fix in
                    let isFocused = (controller.highlightedProfileWaypointIdent == fix.ident)
                    Button {
                        controller.highlightedProfileWaypointIdent = fix.ident
                        onFocusFix(fix)
                    } label: {
                        HStack(spacing: 4) {
                            Text(fix.ident)
                                .font(.system(size: 10, weight: .bold, design: .monospaced))
                            if let minFt = fix.minAltitudeFt ?? fix.maxAltitudeFt {
                                Text(String(format: "%.0f'", minFt))
                                    .font(.system(size: 9, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(PadTheme.commanded)
                            }
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(
                            isFocused ? PadTheme.commanded.opacity(0.20) : PadTheme.control,
                            in: Capsule()
                        )
                        .overlay(
                            Capsule()
                                .strokeBorder(isFocused ? PadTheme.commanded : PadTheme.separator, lineWidth: 1)
                        )
                        .foregroundStyle(isFocused ? PadTheme.commanded : PadTheme.value)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }
}
