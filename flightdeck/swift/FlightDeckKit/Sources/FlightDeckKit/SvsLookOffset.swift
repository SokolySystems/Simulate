import Foundation

/// Chase orbit and first-person head look use separate gesture lifetimes.
public struct SvsLookOffset: Equatable, Sendable {
    public init() {}

    public var automaticReturn = true
    public private(set) var releasedAt: ContinuousClock.Instant?

    public mutating func beginLook() {
        releasedAt = nil
    }

    public mutating func dragLook(dx: Double, dy: Double) {
        yawDeg = min(max(yawDeg + dx * 0.22, -170), 170)
        pitchDeg = min(max(pitchDeg - dy * 0.18, -45), 35)
    }

    public mutating func endLook(temporary: Bool, cancelled: Bool) {
        guard temporary && automaticReturn else { return }
        if cancelled {
            reset()
        } else if yawDeg != 0 || pitchDeg != 0 {
            releasedAt = .now
        }
    }

    public private(set) var yawDeg: Double = 0.0
    public private(set) var pitchDeg: Double = 0.0
    public var chaseDistanceMeters: Double = 220.0

    public var isNonDefault: Bool {
        abs(yawDeg) > 0.5 || abs(pitchDeg) > 0.5 || abs(chaseDistanceMeters - 220.0) > 4.0
    }

    /// A new drag invalidates the previous release even if its timer already fired.
    public mutating func returnIfCurrent(_ release: ContinuousClock.Instant) {
        if automaticReturn && releasedAt == release {
            reset()
        }
    }

    public mutating func reset() {
        releasedAt = nil
        yawDeg = 0.0
        pitchDeg = 0.0
        chaseDistanceMeters = 220.0
    }
}
