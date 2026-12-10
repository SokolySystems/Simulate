import Foundation
import Observation

/// Coordinates briefings requested via Siri / AppIntents / Spotlight into the live EFB UI.
@MainActor
@Observable
public final class BriefingIntentCoordinator {
    public static let shared = BriefingIntentCoordinator()

    /// Incremented whenever an AppIntent delivers a new `LeidosBriefingBundle`.
    public private(set) var deliveryRevision: UInt64 = 0
    /// Most recent briefing bundle delivered from AppIntents / Siri.
    public private(set) var pendingBundle: LeidosBriefingBundle?

    private init() {}

    public func publish(_ bundle: LeidosBriefingBundle) {
        pendingBundle = bundle
        deliveryRevision &+= 1
    }

    public func consumePendingBundle() -> LeidosBriefingBundle? {
        let out = pendingBundle
        pendingBundle = nil
        return out
    }
}
