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
        case "P", "R", "TFR": Color.red
        case "MOA", "W", "A": Color.orange
        default: Color.teal
        }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    headerCard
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
                Text("CLASS \(airspace.classCode)")
                    .font(.system(size: 10, weight: .heavy, design: .monospaced))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3.5)
                    .background(classTint.opacity(0.22), in: Capsule())
                    .overlay(Capsule().strokeBorder(classTint.opacity(0.65), lineWidth: 0.8))
                    .foregroundStyle(classTint)

                if !airspace.localType.isEmpty {
                    Text(airspace.localType.replacingOccurrences(of: "_", with: " "))
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)

                Button {
                    onFocusOnMap(airspace)
                    dismiss()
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

/// Shared tabular VHF/UHF communication row reused by Airport `Comms` tab and Airspace Detail sheet.
struct PadCommFrequencyRow: View {
    let frequency: CommFrequencyItem

    var body: some View {
        HStack(alignment: .center, spacing: 10) {
            Text(frequency.freqMhz)
                .font(.system(size: 14, weight: .heavy, design: .monospaced))
                .foregroundStyle(PadFplPalette.plannedRoute)
                .frame(minWidth: 74, alignment: .leading)
                .padding(.horizontal, 8)
                .padding(.vertical, 5)
                .background(PadFplPalette.plannedRoute.opacity(0.14), in: RoundedRectangle(cornerRadius: 8, style: .continuous))

            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(frequency.label.uppercased())
                        .font(.system(size: 10, weight: .heavy, design: .monospaced))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1.5)
                        .background(PadFplPalette.surfaceWell, in: Capsule())
                        .foregroundStyle(.primary)

                    if !frequency.callsign.isEmpty {
                        Text(frequency.callsign)
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                    }
                }

                let details = [frequency.sector, frequency.hours, frequency.remark]
                    .filter { !$0.isEmpty }
                    .joined(separator: " · ")
                if !details.isEmpty {
                    Text(details)
                        .font(.system(size: 10.5, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(PadFplPalette.surfaceWell.opacity(0.65), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
    }
}
