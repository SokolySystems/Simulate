import AppIntents
import Foundation
import FlightDeckKit

/// Siri / Shortcuts intent: "Area brief November five one" -> normalizes spoken fix (`N51`),
/// uses the pilot's Default aircraft tail number, fetches Leidos briefing, and updates the EFB map + PDF panel.
struct AreaBriefingIntent: AppIntent {
    static let title: LocalizedStringResource = "Get Area Weather Briefing"
    static let description = IntentDescription(
        "Requests a Flight Service area briefing for a spoken or coded airport/fix using your default aircraft."
    )
    static let openAppWhenRun: Bool = false

    @Parameter(
        title: "Airport or Fix",
        requestValueDialog: IntentDialog("Which airport or fix? For example, November five one.")
    )
    var locationSpoken: String

    @Parameter(title: "Radius (NM)")
    var radiusNm: Int?

    func perform() async throws -> some IntentResult & ProvidesDialog {
        let fix = AviationPhoneticParser.normalizeIdentifier(locationSpoken)
        guard !fix.isEmpty else {
            return .result(dialog: "Please say an airport or fix identifier, such as November five one.")
        }

        let fleetStore = AircraftFleetStore()
        let settingsStore = BriefingSettingsStore()
        guard let aircraft = fleetStore.defaultAircraft() else {
            return .result(dialog: "No aircraft is saved yet. Open Sokoly EFB and add one under Account → My Aircraft first.")
        }
        let settings = settingsStore.loadSettings()

        do {
            let bundle = try await LeidosBriefingClient().fetchAreaBriefing(
                fixName: fix,
                radiusNm: radiusNm,
                aircraft: aircraft,
                settings: settings,
                authorizer: try settingsStore.makeAuthorizer(for: settings)
            )
            await MainActor.run {
                BriefingIntentCoordinator.shared.publish(bundle)
            }
            let spoken = await SiriBriefingSummaryHelper.spokenEnglishSummary(for: bundle)
            return .result(dialog: IntentDialog(stringLiteral: spoken))
        } catch {
            return .result(
                dialog: IntentDialog(
                    stringLiteral: "Unable to get Flight Service briefing for \(fix): \(error.localizedDescription)"
                )
            )
        }
    }
}

/// Siri / Shortcuts intent for briefing the currently persisted active route in Sokoly EFB.
struct CurrentRouteBriefingIntent: AppIntent {
    static let title: LocalizedStringResource = "Get Current Route Briefing"
    static let description = IntentDescription(
        "Requests a Flight Service route briefing for your active flight plan using your default aircraft."
    )
    static let openAppWhenRun: Bool = false

    func perform() async throws -> some IntentResult & ProvidesDialog {
        guard let route = RouteSnapshotStore().load() else {
            return .result(dialog: "No active route is saved yet. Open Sokoly EFB and set a departure and destination first.")
        }

        let fleetStore = AircraftFleetStore()
        let settingsStore = BriefingSettingsStore()
        guard let aircraft = fleetStore.defaultAircraft() else {
            return .result(dialog: "No aircraft is saved yet. Open Sokoly EFB and add one under Account → My Aircraft first.")
        }
        let settings = settingsStore.loadSettings()
        let speedKt = max(Int(aircraft.cruiseKtas.rounded()), 45)

        let draft = CurrentRouteBriefingDraft(
            departure: route.departure,
            destination: route.destination,
            routeString: route.routeString,
            // Old snapshots have no distance: keep the previous one-hour assumption for those.
            flightDurationIso: route.distanceNm.map {
                CurrentRouteBriefingDraft.flightDurationIso(distanceNm: $0, speedKt: speedKt)
            } ?? "PT1H",
            altitudeFt: aircraft.defaultCruiseAltitudeFt,
            speedKt: speedKt,
            aircraftTailNumber: aircraft.tailNumber,
            aircraftType: aircraft.icaoType,
            flightRules: aircraft.defaultFlightRules
        )

        do {
            let bundle = try await LeidosBriefingClient().fetchRouteBriefing(
                draft: draft,
                settings: settings,
                authorizer: try settingsStore.makeAuthorizer(for: settings)
            )
            await MainActor.run {
                BriefingIntentCoordinator.shared.publish(bundle)
            }
            let spoken = await SiriBriefingSummaryHelper.spokenEnglishSummary(for: bundle)
            return .result(dialog: IntentDialog(stringLiteral: spoken))
        } catch {
            return .result(
                dialog: IntentDialog(
                    stringLiteral: "Unable to get route briefing for \(route.displayTitle): \(error.localizedDescription)"
                )
            )
        }
    }
}

/// Registers natural-language Siri App Shortcuts for Sokoly EFB briefings.
struct SokolyBriefingShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: AreaBriefingIntent(),
            phrases: [
                "Area brief in \(.applicationName)",
                "Get area weather briefing in \(.applicationName)",
            ],
            shortTitle: "Area Brief",
            systemImageName: "cloud.sun.rain.fill"
        )
        AppShortcut(
            intent: CurrentRouteBriefingIntent(),
            phrases: [
                "Get route briefing in \(.applicationName)",
                "Brief my flight plan in \(.applicationName)",
            ],
            shortTitle: "Route Brief",
            systemImageName: "doc.text.magnifyingglass"
        )
    }
}

/// Computes an AI-enhanced English summary for Siri with a strict 3.5-second timeout and immediate
/// fallback to the Rust deterministic spoken summary.
enum SiriBriefingSummaryHelper {
    static func spokenEnglishSummary(for bundle: LeidosBriefingBundle) async -> String {
        let fallback = bundle.digest.spokenSummary
        let briefingId = bundle.id.uuidString.lowercased()
        let title = bundle.kind.displayTitle
        let planned = BriefingRustBridge.planTourBundle(
            briefingId: briefingId,
            title: title,
            items: bundle.attentionItems,
            route: [],
            keyAirports: bundle.kind.keyAirports,
            cruiseAltitudeFt: nil,
            maxCandidates: 16,
            sessionPtr: nil
        )
        guard let planned else { return fallback }

        let externalConfig = BriefingExternalLLMStore().load()
        let router = BriefingBackendRouter(
            externalBackendProvider: {
                guard externalConfig.isConfigured else { return nil }
                return OpenAICompatibleBriefingBackend(config: externalConfig)
            }
        )

        return await withTaskGroup(of: String?.self) { group in
            group.addTask {
                let tour = await router.generateValidatedTour(
                    title: title,
                    promptBundle: planned.promptBundle,
                    projected: planned.projected
                )
                let summary = tour.overallBriefing.trimmingCharacters(in: .whitespacesAndNewlines)
                return summary.isEmpty ? nil : summary
            }
            group.addTask {
                try? await Task.sleep(for: .seconds(3.5))
                return nil
            }
            for await result in group {
                if let text = result {
                    group.cancelAll()
                    return text
                }
                break
            }
            group.cancelAll()
            return fallback
        }
    }
}
