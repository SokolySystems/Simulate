import SwiftUI
import FlightDeckKit

/// Settings most pilots never need: which IPFS gateway downloads go through first, and a
/// clock override for checking how expired editions are handled.
struct PadDownloadsAdvancedView: View {
    let store: AeroDataPackStore

    private static let gateways: [(label: String, url: String)] = [
        ("Automatic", ""),
        ("Filebase", "https://ipfs.filebase.io/ipfs"),
        ("dweb.link", "https://dweb.link/ipfs"),
        ("ipfs.io", "https://ipfs.io/ipfs"),
    ]

    var body: some View {
        @Bindable var store = store
        Form {
            Section {
                Picker("Gateway", selection: $store.customIpfsGatewayBaseUrl) {
                    ForEach(Self.gateways, id: \.url) { gateway in
                        Text(gateway.label).tag(gateway.url)
                    }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            } header: {
                Text("IPFS Gateway")
            } footer: {
                Text("Automatic tries Filebase, then dweb.link and ipfs.io, and falls back to the GitHub release. Every download is verified the same way whichever gateway serves it.")
            }

            if !store.legacyChartPacks.isEmpty {
                Section {
                    LabeledContent(
                        "Whole-US Sectional & tile caches",
                        value: PadDownloadProductStyle.size(store.legacyChartPacks.reduce(Int64(0)) { $0 + $1.sizeBytes })
                    )
                    Button("Remove Older Chart Data", role: .destructive) { store.removeLegacyChartPacks() }
                } header: {
                    Text("Older Chart Data")
                } footer: {
                    Text("Charts in a format this app no longer downloads. Sectional sheets replace them.")
                }
            }

            Section {
                Picker("Clock", selection: clockBinding) {
                    Text("Live").tag(ClockChoice.live)
                    Text("13 Nov 2026").tag(ClockChoice.beforeCutover)
                    Text("25 Dec 2026").tag(ClockChoice.afterExpiry)
                }
                .pickerStyle(.segmented)
            } header: {
                Text("Validity Check")
            } footer: {
                Text("Pretends it is another date, to confirm that expired editions stop being drawn. Set back to Live before flight.")
            }
        }
        .navigationTitle("Advanced")
        .navigationBarTitleDisplayMode(.inline)
    }

    private enum ClockChoice: Hashable {
        case live, beforeCutover, afterExpiry

        var date: Date? {
            switch self {
            case .live: nil
            case .beforeCutover: AiracCycleGrid.parseIso8601Utc("2026-11-13T12:00:00Z")
            case .afterExpiry: AiracCycleGrid.parseIso8601Utc("2026-12-25T12:00:00Z")
            }
        }
    }

    private var clockBinding: Binding<ClockChoice> {
        Binding {
            switch store.referenceUtcOverride {
            case nil: .live
            case ClockChoice.beforeCutover.date: .beforeCutover
            default: .afterExpiry
            }
        } set: { choice in
            store.setReferenceUtcOverride(choice.date)
        }
    }
}
