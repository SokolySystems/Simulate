import SwiftUI
import FlightDeckKit

enum PadIcaoReferenceSection: String, CaseIterable, Identifiable {
    case comNav = "Field 10a"
    case surveillance = "Field 10b"
    case general = "Items 7, 9, 18 & 19"

    var id: String { rawValue }
}

struct PadIcaoCodeReferenceSheet: View {
    let catalog: IcaoCodeCatalog
    @State var section: PadIcaoReferenceSection
    @State private var searchText: String = ""
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                if !trimmedQuery.isEmpty {
                    let matches = filteredGroups
                    if matches.isEmpty {
                        ContentUnavailableView.search(text: searchText)
                    } else {
                        ForEach(matches, id: \.title) { group in
                            Section(group.title) {
                                ForEach(group.docs) { docRow($0) }
                            }
                        }
                    }
                } else {
                    switch section {
                    case .comNav:
                        let common = catalog.comNav.filter(\.common)
                        let extended = catalog.comNav.filter { !$0.common }
                        if !common.isEmpty {
                            Section("Common Com / Nav / Approach Codes") {
                                ForEach(common) { docRow($0) }
                            }
                        }
                        if !extended.isEmpty {
                            Section("Data Link, SATVOICE & Legacy Codes") {
                                ForEach(extended) { docRow($0) }
                            }
                        }
                    case .surveillance:
                        Section("None / Inoperative") {
                            docRow(catalog.surveillanceNil)
                        }
                        Section("Transponders") {
                            ForEach(catalog.transponder) { docRow($0) }
                        }
                        Section("1090 MHz Extended Squitter ADS-B") {
                            ForEach(catalog.adsb1090) { docRow($0) }
                        }
                        Section("978 MHz UAT ADS-B") {
                            ForEach(catalog.adsbUat) { docRow($0) }
                        }
                        Section("VDL Mode 4 ADS-B") {
                            ForEach(catalog.adsbVdl4) { docRow($0) }
                        }
                        Section("ADS-C Data Link") {
                            ForEach(catalog.adsc) { docRow($0) }
                        }
                    case .general:
                        Section("Wake Turbulence (Item 9)") {
                            ForEach(catalog.wakeTurbulence) { docRow($0) }
                        }
                        Section("Flight Plan Field Rules") {
                            ForEach(catalog.fieldGuides) { docRow($0) }
                        }
                    }
                }
            }
            .safeAreaInset(edge: .top) {
                if trimmedQuery.isEmpty {
                    Picker("Reference Section", selection: $section) {
                        ForEach(PadIcaoReferenceSection.allCases) { sec in
                            Text(sec.rawValue).tag(sec)
                        }
                    }
                    .pickerStyle(.segmented)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 8)
                    .background(.bar)
                }
            }
            .searchable(
                text: $searchText,
                placement: .navigationBarDrawer(displayMode: .always),
                prompt: "Search code or meaning (e.g. B2, WAAS, Mode S)"
            )
            .navigationTitle("ICAO Flight Plan Guide")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }

    private var trimmedQuery: String {
        searchText.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var filteredGroups: [(title: String, docs: [IcaoCodeDoc])] {
        let groups: [(String, [IcaoCodeDoc])] = [
            ("Wake Turbulence (Item 9)", catalog.wakeTurbulence),
            ("Flight Plan Field Rules", catalog.fieldGuides),
            ("Field 10a Com/Nav", catalog.comNav),
            ("Field 10b NIL", [catalog.surveillanceNil]),
            ("Field 10b Transponders", catalog.transponder),
            ("Field 10b 1090ES ADS-B", catalog.adsb1090),
            ("Field 10b UAT ADS-B", catalog.adsbUat),
            ("Field 10b VDL Mode 4 ADS-B", catalog.adsbVdl4),
            ("Field 10b ADS-C", catalog.adsc),
        ]
        return groups.compactMap { title, docs in
            let hits = docs.filter { matchesQuery($0) }
            return hits.isEmpty ? nil : (title, hits)
        }
    }

    private func matchesQuery(_ doc: IcaoCodeDoc) -> Bool {
        doc.code.localizedCaseInsensitiveContains(trimmedQuery)
            || doc.title.localizedCaseInsensitiveContains(trimmedQuery)
            || doc.detail.localizedCaseInsensitiveContains(trimmedQuery)
            || doc.reference.localizedCaseInsensitiveContains(trimmedQuery)
    }

    @ViewBuilder
    private func docRow(_ doc: IcaoCodeDoc) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text(doc.code)
                .font(.caption.monospaced().bold())
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .frame(minWidth: 52)
                .background(Color.accentColor.opacity(0.14), in: RoundedRectangle(cornerRadius: 6))
                .foregroundStyle(Color.accentColor)
            VStack(alignment: .leading, spacing: 3) {
                Text(doc.title)
                    .font(.subheadline.weight(.semibold))
                Text(doc.detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Text(doc.reference)
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
            }
        }
        .padding(.vertical, 2)
    }
}
