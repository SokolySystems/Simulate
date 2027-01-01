import FlightDeckKit
import SwiftUI

/// Rust authorizes a single action. A note takes the place of the weather offer.
struct PadAltimeterLine: View {
    let controller: FlightDeckController
    let tape: HudAltimetry
    let unit: AltimeterUnit
    let open: () -> Void

    var body: some View {
        Group {
            if let note = tape.note(device: PadDevice.name) {
                Button(action: open) {
                    PadMapNotice {
                        ViewThatFits(in: .horizontal) {
                            PadStatusLabel(status: tape.noteStatus, text: note).fixedSize()
                            PadStatusLabel(status: tape.noteStatus, text: shortNote)
                                .minimumScaleFactor(0.75)
                        }
                    }
                }
                .accessibilityLabel(note)
                .accessibilityHint("Opens the altimeter")
            } else if let offer = tape.offer, let token = tape.offerToken {
                Button {
                    controller.dialAltimeter(unit.reportAction, value: token)
                } label: {
                    Text("\(offer.id) \(unit.text(offer)) · Use")
                        .font(.padDetail.weight(.semibold))
                        .minimumScaleFactor(0.75)
                        .padDockButton()
                }
            }
        }
        .lineLimit(1)
        .buttonStyle(.plain)
    }

    private var shortNote: String {
        switch tape.notice {
        case .panelLost: "Panel lost · \(PadDevice.name)"
        case .pressureDifference: "Check static system"
        case .cabin: "Cabin differs · GPS"
        case .cabinNoGps: "Cabin differs · No GPS"
        case .lost: "Baro lost · GPS"
        case .missing: "Baro lost"
        case .check: "Check setting"
        case nil: ""
        }
    }
}

private extension HudAltimetry {
    var noteStatus: PadStatus { notice == .pressureDifference ? .note : .caution }
}

/// The setting and its effect are first, within the low sheet's initial height.
struct PadBaroDial: View {
    let controller: FlightDeckController
    @Binding var unit: AltimeterUnit
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var clicks = 0
    @State private var dragged = 0

    var body: some View {
        NavigationStack {
            PadPage {
                if let tape = controller.hudAltimetry {
                    PadSection {
                        dial(tape)
                        PadDivider()
                        PadMetricGrid {
                            PadMetric(label: previewLabel(tape), value: tape.previewFt.map(PadFormat.feet), usual: "12,345 ft")
                            PadMetric(label: "GPS", value: tape.gpsFt.map(PadFormat.feet), usual: "12,345 ft")
                        }
                        .padRow()
                        Picker("Pressure units", selection: $unit) {
                            Text("inHg").tag(AltimeterUnit.inHg)
                            Text("hPa").tag(AltimeterUnit.hpa)
                        }
                        .pickerStyle(.segmented)
                        .padRow()
                        if let note = tape.note(device: PadDevice.name) {
                            PadStatusLabel(status: tape.noteStatus, text: note).padRow()
                            if let command = tape.notice?.acknowledgement {
                                Button("Acknowledge") { select(command, 0) }.padRow()
                            }
                        }
                    }
                    reports(tape)
                    sources(tape)
                    PadSection {
                        Button { select(.standard, 0) } label: {
                            PadValueRow(label: "STD", value: unit == .hpa ? "1013.25 hPa" : "29.92 inHg")
                        }
                        if tape.setting != nil {
                            PadDivider()
                            Button("Use GPS altitude") { select(.useGps, 0) }.padRow()
                        }
                    }
                } else {
                    Text("Altitude unavailable").font(.padBody)
                }
            }
            .navigationTitle("Altimeter")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { PadCloseItem { dismiss() } }
        }
        .padSheet()
        .sensoryFeedback(.selection, trigger: clicks)
    }

    private func previewLabel(_ tape: HudAltimetry) -> String {
        if tape.setting == nil { return "Baro preview" }
        let label = tape.dial.standard ? "STD" : "Baro"
        return tape.source == .device ? "\(label) \(PadDevice.name)" : label
    }

    private func dial(_ tape: HudAltimetry) -> some View {
        Group {
            if textSize.isAccessibilitySize {
                VStack(spacing: PadStyle.Space.small) {
                    setting(tape)
                    HStack(spacing: PadStyle.Space.section) {
                        decrease
                        increase
                    }
                }
            } else {
                HStack(spacing: PadStyle.Space.small) {
                    decrease
                    setting(tape)
                    increase
                }
            }
        }
        .buttonStyle(.plain)
        .padRow()
    }

    private var decrease: some View {
        Button { step(-1) } label: {
            Image(systemName: "minus").padRoundButton(diameter: PadStyle.target)
        }
        .accessibilityLabel("Decrease setting")
    }

    private var increase: some View {
        Button { step(1) } label: {
            Image(systemName: "plus").padRoundButton(diameter: PadStyle.target)
        }
        .accessibilityLabel("Increase setting")
    }

    private func setting(_ tape: HudAltimetry) -> some View {
        Text(unit.text(tape.dial))
            .font(.padTitle.monospacedDigit())
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .frame(maxWidth: .infinity, minHeight: PadStyle.target)
            .padField()
            .contentShape(Rectangle())
            .gesture(DragGesture().onChanged { drag in
                let ticks = Int(drag.translation.width / PadStyle.Space.small)
                if ticks != dragged {
                    step(ticks - dragged)
                    dragged = ticks
                }
            }.onEnded { _ in dragged = 0 })
            .accessibilityLabel("Altimeter setting")
            .accessibilityValue(unit.text(tape.dial))
            .accessibilityHint("Drag left or right to adjust")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: step(1)
                case .decrement: step(-1)
                @unknown default: break
                }
            }
    }

    private func reports(_ tape: HudAltimetry) -> some View {
        PadSection("Nearest reports") {
            if let reason = tape.weatherReason {
                Text(reason).font(.padDetail).foregroundStyle(.secondary).padRow()
            }
            ForEach(tape.reports, id: \.id) { report in
                if let age = report.ageMinutes, report.token != nil, let command = unit.accept(report) {
                    let distance = String(format: "%.1f NM", report.distanceNm)
                    let action = report.inUse == true ? "In use" : "Use"
                    Button { select(command.action, command.value) } label: {
                        PadValueRow(label: report.id, value: "\(unit.text(report)) · \(action)",
                                    detail: "\(age) min ago · \(distance)")
                    }
                    .accessibilityAddTraits(report.inUse == true ? .isSelected : [])
                }
            }
            if let field = tape.field {
                PadDivider()
                PadValueRow(label: "For \(field.id) elevation", value: unit.text(field),
                            detail: PadFormat.feet(field.elevationFt))
            }
        }
    }

    private func sources(_ tape: HudAltimetry) -> some View {
        PadSection("Sources", note: "Differences from the displayed altitude") {
            source("Panel", tape.panelFt, tape.panelDifferenceFt)
            PadDivider()
            source(PadDevice.name, tape.deviceFt, tape.deviceDifferenceFt)
            PadDivider()
            source("GPS", tape.gpsFt, tape.gpsDifferenceFt)
            if let cabin = tape.cabinFt {
                PadDivider()
                PadValueRow(label: "Cabin", value: PadFormat.feet(cabin))
            }
        }
    }

    private func source(_ name: String, _ value: Double?, _ delta: Double?) -> some View {
        let difference = delta.map { ($0 >= 0.5 ? "+" : "") + PadFormat.feet($0) }
        return PadValueRow(label: name, value: value.map(PadFormat.feet) ?? "–", detail: difference)
    }

    private func step(_ ticks: Int) {
        select(unit == .hpa ? .stepHpa : .stepInches, Int32(clamping: ticks))
    }

    private func select(_ action: AltimeterAction, _ value: Int32) {
        if controller.dialAltimeter(action, value: value) { clicks &+= 1 }
    }
}
