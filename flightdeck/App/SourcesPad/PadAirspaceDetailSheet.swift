import SwiftUI
import FlightDeckKit

/// Modal inspector for a tapped or searched FAA NASR airspace volume, displaying
/// altitude bounds, controlling agency, hours of operation, and full VHF/UHF frequencies.
struct PadAirspaceDetailSheet: View {
    let airspace: InspectedAirspace
    let onFocusOnMap: (InspectedAirspace) -> Void

    @Environment(\.dismiss) private var dismiss

    private var classTint: Color {
        switch airspace.classCode.uppercased() {
        case "B": Color.blue
        case "C": Color.purple
        case "D": Color.cyan
        case "P", "R", "TFR", "ADIZ", "SFRA", "FRZ": Color.red
        case "FIR", "ARTCC": Color.teal
        case "UIR": Color.indigo
        case "MOA", "W", "A": Color.orange
        default: Color.teal
        }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    headerCard
                    if let cruiseTable = airspace.cruiseTable, !cruiseTable.bands.isEmpty {
                        cruiseTableSection(cruiseTable)
                    }
                    frequenciesSection
                }
                .padding(16)
            }
            .navigationTitle(airspace.ident.isEmpty ? "Airspace" : airspace.ident)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .preferredColorScheme(.dark)
    }

    private var headerCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text(airspace.categoryTitle)
                    .font(.system(size: 10, weight: .heavy, design: .monospaced))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3.5)
                    .background(classTint.opacity(0.22), in: Capsule())
                    .overlay(Capsule().strokeBorder(classTint.opacity(0.65), lineWidth: 0.8))
                    .foregroundStyle(classTint)

                let detail = airspace.localType.replacingOccurrences(of: "_", with: " ")
                if !detail.isEmpty, detail != airspace.categoryTitle {
                    Text(detail)
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)

                Button {
                    onFocusOnMap(airspace)
                } label: {
                    Label("Focus on Map", systemImage: "scope")
                        .font(.system(size: 11.5, weight: .bold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5.5)
                        .background(PadFplPalette.plannedRoute.opacity(0.18), in: Capsule())
                        .foregroundStyle(PadFplPalette.plannedRoute)
                }
                .buttonStyle(.plain)
            }

            Text(airspace.name)
                .font(.system(size: 18, weight: .bold))
                .foregroundStyle(.primary)

            Divider().opacity(0.35)

            HStack(spacing: 18) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("ALTITUDE BAND")
                        .font(.system(size: 9, weight: .heavy, design: .monospaced))
                        .foregroundStyle(.secondary)
                    Text(airspace.altitudeSummary)
                        .font(.system(size: 13, weight: .bold, design: .monospaced))
                        .foregroundStyle(.primary)
                }

                if !airspace.hours.isEmpty {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("HOURS")
                            .font(.system(size: 9, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                        Text(airspace.hours)
                            .font(.system(size: 12, weight: .semibold, design: .monospaced))
                            .foregroundStyle(.primary)
                    }
                }
                Spacer(minLength: 0)
            }

            if !airspace.agency.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    Text("CONTROLLING AGENCY")
                        .font(.system(size: 9, weight: .heavy, design: .monospaced))
                        .foregroundStyle(.secondary)
                    Text(airspace.agency)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(.primary)
                }
            }

            let noteLines = airspace.remarks
                .split(separator: "\n")
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
            if !noteLines.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("OPERATIONAL NOTES")
                        .font(.system(size: 9, weight: .heavy, design: .monospaced))
                        .foregroundStyle(.secondary)
                    ForEach(Array(noteLines.enumerated()), id: \.offset) { _, line in
                        HStack(alignment: .top, spacing: 6) {
                            Text("•")
                                .font(.system(size: 11, weight: .bold))
                                .foregroundStyle(classTint)
                            Text(line)
                                .font(.system(size: 12, weight: .medium))
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    @ViewBuilder
    private func cruiseTableSection(_ table: AirspaceCruiseTable) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Label("Cruise Table", systemImage: "arrow.up.and.down.text.horizontal")
                    .font(.subheadline.weight(.bold))
                    .foregroundStyle(classTint)
                Spacer(minLength: 4)
                Text(table.courseBasis)
                    .font(.system(size: 9.5, weight: .semibold, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }

            HStack(spacing: 8) {
                Text("STRATUM")
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text("000°–179°")
                    .frame(width: 112, alignment: .leading)
                Text("180°–359°")
                    .frame(width: 112, alignment: .leading)
            }
            .font(.system(size: 9, weight: .heavy, design: .monospaced))
            .foregroundStyle(.secondary)

            ForEach(Array(table.bands.enumerated()), id: \.offset) { _, band in
                HStack(alignment: .top, spacing: 8) {
                    Text(band.stratum)
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundStyle(.primary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Text(band.eastbound)
                        .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                        .foregroundStyle(.primary)
                        .frame(width: 112, alignment: .leading)
                    Text(band.westbound)
                        .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                        .foregroundStyle(.primary)
                        .frame(width: 112, alignment: .leading)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(PadFplPalette.surfaceWell.opacity(0.65), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }

    @ViewBuilder
    private var frequenciesSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("Communication Frequencies", systemImage: "antenna.radiowaves.left.and.right")
                .font(.subheadline.weight(.bold))
                .foregroundStyle(PadFplPalette.plannedRoute)

            if airspace.frequencies.isEmpty {
                Text("No published NASR ATC frequencies indexed for this volume. Check sector chart box or Enroute ARTCC.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.vertical, 6)
            } else {
                ForEach(CommFrequencyBucket.allCases) { bucket in
                    let group = airspace.frequencies.filter { $0.bucket == bucket }
                    if !group.isEmpty {
                        Text(bucket.rawValue.uppercased())
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.top, 4)

                        ForEach(group) { freq in
                            PadCommFrequencyRow(frequency: freq)
                        }
                    }
                }
            }
        }
        .padding(14)
        .padSheetSectionSurface(cornerRadius: 16)
    }
}

/// Keep the frequency beside the name so a compound altitude has the entire line to wrap.
struct PadAirspaceRowLabel: View {
    let airspace: InspectedAirspace
    let tint: Color
    var selected = false
    var showNote = false

    var body: some View {
        HStack(spacing: 8) {
            Text(airspace.compactCategoryTitle)
                .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                .frame(minWidth: 26)
                .padding(.horizontal, 5)
                .padding(.vertical, 3)
                .background(tint.opacity(selected ? 0.34 : 0.18), in: RoundedRectangle(cornerRadius: 6))
                .foregroundStyle(selected ? Color.white : tint)
                .fixedSize()

            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 4) {
                    Text(airspace.name)
                        .font(.system(size: 11.5, weight: .bold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Spacer(minLength: 0)
                    if let frequency = airspace.primaryFrequencyLabel {
                        Text(frequency)
                            .font(.system(size: 9.5, weight: .heavy, design: .monospaced))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2.5)
                            .background(PadFplPalette.activeLeg.opacity(0.16), in: Capsule())
                            .foregroundStyle(PadFplPalette.activeLeg)
                            .fixedSize()
                    }
                }
                ViewThatFits(in: .horizontal) {
                    if !airspace.agency.isEmpty {
                        Text("\(airspace.altitudeSummary) · \(airspace.agency)").fixedSize()
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(airspace.altitudeSummary)
                            .lineLimit(nil)
                            .fixedSize(horizontal: false, vertical: true)
                        if !airspace.agency.isEmpty {
                            Text(airspace.agency).lineLimit(1)
                        }
                    }
                }
                .font(.system(size: 9.5, design: .monospaced))
                .foregroundStyle(selected ? Color.primary.opacity(0.88) : .secondary)

                if showNote, let note = airspace.remarks.split(separator: "\n").first {
                    Text(note)
                        .font(.system(size: 9))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
        }
        .multilineTextAlignment(.leading)
        .contentShape(Rectangle())
    }
}

/// Shared tabular VHF/UHF communication row reused by Airport `Comms` tab and Airspace Detail sheet.
struct PadCommFrequencyRow: View {
    let frequency: CommFrequencyItem

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(frequency.displayTitle)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(.primary)
                        .lineLimit(2)

                    if frequency.isUhf {
                        badgePill("UHF", tint: .orange)
                    } else if frequency.isPhoneOnly {
                        badgePill("PHONE", tint: .secondary)
                    }
                }

                if let hrs = frequency.formattedHours {
                    Text(hrs)
                        .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                        .foregroundStyle(.secondary)
                }

                ForEach(frequency.formattedPhones, id: \.self) { phone in
                    HStack(spacing: 4) {
                        Image(systemName: "phone.fill")
                            .font(.system(size: 9.5))
                            .foregroundStyle(.secondary)
                        Text(phone)
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }
                }

                if let detail = frequency.detailSubtitle {
                    Text(detail)
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            Spacer(minLength: 8)

            if !frequency.displayFrequency.isEmpty {
                Text(frequency.displayFrequency)
                    .font(.system(size: 14.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(PadFplPalette.plannedRoute)
                    .padding(.horizontal, 9)
                    .padding(.vertical, 5)
                    .background(PadFplPalette.plannedRoute.opacity(0.14), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .textSelection(.enabled)
            }
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 8)
        .background(PadFplPalette.surfaceWell.opacity(0.65), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
    }

    private func badgePill(_ text: String, tint: Color) -> some View {
        Text(text)
            .font(.system(size: 9, weight: .heavy, design: .monospaced))
            .padding(.horizontal, 5)
            .padding(.vertical, 1.5)
            .background(tint.opacity(0.16), in: Capsule())
            .foregroundStyle(tint)
    }
}
