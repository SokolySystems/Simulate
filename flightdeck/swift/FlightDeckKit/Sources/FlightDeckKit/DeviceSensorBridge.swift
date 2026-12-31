import Foundation
import QuartzCore

#if os(iOS)
import CoreLocation
import CoreMotion
import UIKit
#elseif os(visionOS)
import CoreMotion
#endif

/// Pilot-selectable SVS attitude fusion policy (`Auto Garmin AHRS -> Own IMU`, `Garmin AHRS + Own Gyro`, `Own IMU Primary`).
public enum SvsAttitudeFusionMode: UInt8, CaseIterable, Identifiable, Sendable {
    case autoPanelThenImu = 0
    case panelPlusImuGyro = 1
    case ownImuPrimary = 2

    public var id: UInt8 { rawValue }

    public var shortTitle: String {
        switch self {
        case .autoPanelThenImu: "Auto (Panel → IMU)"
        case .panelPlusImuGyro: "Panel + Gyro"
        case .ownImuPrimary: "Own IMU Primary"
        }
    }

    public var statusCode: String {
        switch self {
        case .autoPanelThenImu: "auto"
        case .panelPlusImuGyro: "panel_plus_gyro"
        case .ownImuPrimary: "own_imu"
        }
    }

    public var detailSubtitle: String {
        switch self {
        case .autoPanelThenImu:
            "Uses panel / GDL-90 AHRS when present; automatically engages GNSS-aided Own IMU on GNSS-only panels or backup PFD."
        case .panelPlusImuGyro:
            "For rigid panel/glare-shield mounts: fuses 60 Hz Own Gyro angular-rate lead with panel AHRS."
        case .ownImuPrimary:
            "Drives SVS horizon from Own IMU + panel/internal GNSS centripetal turn compensation (Use Cage 0° to zero mount)."
        }
    }
}

/// Vision Pro optical see-through reference frame mode (`Cabin Windshield 6-DoF` vs. `Gravity-Aligned VIO`).
public enum XrReferenceFrameMode: String, CaseIterable, Identifiable, Sendable {
    /// Applies full 3-axis `(heading, pitch, roll)` relative to the calibrated cockpit boresight
    /// (intended for aircraft cockpits in `visionOS` Travel Mode and 6-DoF simulation).
    case cabinWindshield = "Cabin Windshield (6-DoF)"
    /// Assumes `ARKit` `WorldTrackingProvider` `+Y` already tracks Earth gravity (bench / ramp testing),
    /// applying only horizontal `(heading + boresightYaw)` to the outside world.
    case gravityHorizon = "Gravity Horizon (VIO Up)"

    public var id: String { rawValue }
}

/// Thread-safe background dispatch box so `60 Hz` `CMMotionManager` samples bypass `@MainActor`.
private final class ImuDispatchBox: @unchecked Sendable {
    private let lock = NSLock()
    private var callback: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?
    private var magneticHeadingDeg: Double?
    #if os(iOS)
    private var orientation: UIInterfaceOrientation?
    private var validFrom: TimeInterval = 0
    #endif

    let queue: OperationQueue = {
        let q = OperationQueue()
        q.name = "sim.flightdeck.imu"
        q.maxConcurrentOperationCount = 1
        q.qualityOfService = .userInteractive
        return q
    }()

    func setCallback(_ cb: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?) {
        lock.withLock { callback = cb }
    }

    func setMagneticHeading(_ deg: Double?) {
        lock.withLock { magneticHeadingDeg = deg }
    }

    #if os(iOS)
    func setOrientation(_ value: UIInterfaceOrientation?, change: () -> Void) {
        lock.withLock {
            orientation = value
            validFrom = CACurrentMediaTime()
            change()
        }
    }
    #endif

    func snapshot() -> (
        cb: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)?,
        magDeg: Double?
    ) {
        lock.withLock { (callback, magneticHeadingDeg) }
    }

    #if os(iOS)
    func makeIosMotionHandler() -> CMDeviceMotionHandler {
        return { [weak self] motion, _ in
            guard let self, let motion, let nowMs = DeviceSensorBridge.motionTime(motion.timestamp) else { return }
            // Serialize the screen basis change with the Rust ingest. A callback queued
            // before the change cannot seed the new mount.
            self.lock.lock()
            defer { self.lock.unlock() }
            guard let cb = self.callback, let orient = self.orientation, motion.timestamp >= self.validFrom else { return }
            let magDeg = self.magneticHeadingDeg
            // Raw sensor axes (`+X` portrait right, `+Y` portrait top, `+Z` out of screen).
            let rawG = SIMD3<Double>(motion.rotationRate.x, motion.rotationRate.y, motion.rotationRate.z)
            // Specific force `f = a_user - g_gravity` in `g` (`(0, 0, +1)` when resting flat face-up).
            let rawF = SIMD3<Double>(
                motion.userAcceleration.x - motion.gravity.x,
                motion.userAcceleration.y - motion.gravity.y,
                motion.userAcceleration.z - motion.gravity.z
            )
            let gScreen = DeviceSensorBridge.deviceToScreen(rawG, orientation: orient)
            let fScreen = DeviceSensorBridge.deviceToScreen(rawF, orientation: orient)
            cb(
                gScreen.x, gScreen.y, gScreen.z,
                fScreen.x, fScreen.y, fScreen.z,
                magDeg,
                nowMs
            )
        }
    }
    #elseif os(visionOS)
    func makeVisionOsMotionHandler() -> CMDeviceMotionHandler {
        return { [weak self] motion, _ in
            guard let self, let motion else { return }
            let (cb, _) = self.snapshot()
            guard let cb else { return }
            let nowMs = UInt64(max(CACurrentMediaTime() * 1000.0, 0))
            let fx = motion.userAcceleration.x - motion.gravity.x
            let fy = motion.userAcceleration.y - motion.gravity.y
            let fz = motion.userAcceleration.z - motion.gravity.z
            cb(
                motion.rotationRate.x,
                motion.rotationRate.y,
                motion.rotationRate.z,
                fx, fy, fz,
                nil,
                nowMs
            )
        }
    }
    #endif
}

/// Rotation of portrait sensor axes into the presenting window's coordinate system.
struct PadSensorGeometry {
    private var previous: (turns: Int, size: CGSize)?

    mutating func change(turns: Int, size: CGSize) -> Int8? {
        defer { previous = (turns, size) }
        guard let previous else { return 0 }
        // Native bounds are fixed in the screen's natural orientation. A new
        // display invalidates the basis even when a quarter turn arrives too.
        guard size == previous.size else { return 2 }
        switch (turns - previous.turns + 4) % 4 {
        case 1: return 1
        case 3: return -1
        case 0: return nil
        default: return 2
        }
    }
}

/// Convert a Core Location timestamp once. Heading and heartbeat callbacks can replay a fix.
struct DeviceFixClock {
    private var last: (date: Date, ms: UInt64)?

    mutating func timestamp(for fix: Date, utc: Date, sessionMs: UInt64) -> UInt64 {
        if let last, last.date == fix { return last.ms }
        let age = max(0, utc.timeIntervalSince(fix) * 1000)
        let ms = sessionMs - UInt64(min(Double(sessionMs), age.rounded(.up)))
        last = (fix, ms)
        return ms
    }
}

/// Live `60 Hz` onboard IMU (`CMMotionManager`), barometer (`CMAltimeter`), and fallback GPS/compass
/// (`CLLocationManager`) bridge feeding `OwnshipSensorFusion`.
@MainActor
public final class DeviceSensorBridge: NSObject {
    public var onImuSample: (@Sendable (Double, Double, Double, Double, Double, Double, Double?, UInt64) -> Void)? {
        didSet {
            imuBox.setCallback(onImuSample)
        }
    }
    /// Independent raw cabin pressure and Core Motion sample uptime in milliseconds.
    public var onPressure: (@Sendable (Double, UInt64) -> Void)?
    var onRecordedLocation: (([Double?]) -> Void)?
    public var onGnssSample: ((Double, Double, Double?, Double?, Double?, Double?, Double?, Double, UInt64) -> Void)?
    public private(set) var isRunning: Bool = false

    private let imuBox = ImuDispatchBox()

    nonisolated static func motionTime(_ seconds: TimeInterval) -> UInt64? {
        guard seconds.isFinite, seconds >= 0, seconds * 1000 < Double(UInt64.max) else { return nil }
        return UInt64(seconds * 1000)
    }

    nonisolated static func speedKnots(_ metresPerSecond: Double) -> Double? {
        metresPerSecond.isFinite && metresPerSecond >= 0 ? metresPerSecond * 1.943844 : nil
    }

    /// Core Location can supply a horizontal fix without a usable altitude.
    static func mslHeight(_ metres: Double, verticalAccuracy: Double) -> Double? {
        guard verticalAccuracy.isFinite, verticalAccuracy > 0, metres.isFinite else { return nil }
        return metres
    }

    #if os(iOS)
    private let motionManager = CMMotionManager()
    private let altimeter = CMAltimeter()
    private let locationManager = CLLocationManager()
    private var latestMagneticHeadingDeg: Double?
    private var latestTrueHeadingDeg: Double?
    private var pressureRunning = false
    private var usingMotion = false
    private var usingLocation = false
    private var latestValidLocation: CLLocation?
    private var fixClock = DeviceFixClock()
    private var gnssHeartbeatTimer: Timer?
    private var geometry = PadSensorGeometry()
    private var hasOrientation = false
    #elseif os(visionOS)
    private let motionManager = CMMotionManager()
    #endif

    public var latestDeviceHeading: (degrees: Double, isTrue: Bool)? {
        #if os(iOS)
        if let trueDeg = latestTrueHeadingDeg, trueDeg.isFinite {
            return (trueDeg, true)
        }
        if let magDeg = latestMagneticHeadingDeg, magDeg.isFinite {
            return (magDeg, false)
        }
        return nil
        #else
        return nil
        #endif
    }

    public override init() {
        super.init()
        #if os(iOS)
        locationManager.delegate = self
        locationManager.desiredAccuracy = kCLLocationAccuracyBestForNavigation
        locationManager.distanceFilter = kCLDistanceFilterNone
        locationManager.headingFilter = 1.0
        #endif
    }

    private func startPressure() {
        #if os(iOS)
        guard !pressureRunning, CMAltimeter.isRelativeAltitudeAvailable() else { return }
        pressureRunning = true
        let handler = onPressure
        altimeter.startRelativeAltitudeUpdates(to: imuBox.queue) { @Sendable data, _ in
            guard let data, data.timestamp.isFinite, data.timestamp >= 0 else { return }
            let hpa = data.pressure.doubleValue * 10
            let ms = UInt64(data.timestamp * 1000)
            handler?(hpa, ms)
        }
        #endif
    }

    public func start(enableLocationFallback: Bool = true, enableMotion: Bool = true) {
        #if os(iOS)
        if isRunning, usingMotion != enableMotion || usingLocation != enableLocationFallback { stop() }
        usingMotion = enableMotion
        usingLocation = enableLocationFallback
        #endif
        guard !isRunning else { return }
        isRunning = true
        startPressure()
        #if os(iOS)
        if enableMotion, motionManager.isDeviceMotionAvailable {
            motionManager.deviceMotionUpdateInterval = 1.0 / 60.0
            motionManager.startDeviceMotionUpdates(
                using: .xArbitraryZVertical,
                to: imuBox.queue,
                withHandler: imuBox.makeIosMotionHandler()
            )
        }

        if enableLocationFallback {
            let status = locationManager.authorizationStatus
            if status == .notDetermined {
                locationManager.requestWhenInUseAuthorization()
            }
            if status == .authorizedWhenInUse || status == .authorizedAlways || status == .notDetermined {
                locationManager.startUpdatingLocation()
                if CLLocationManager.headingAvailable() {
                    locationManager.startUpdatingHeading()
                }
            }
            gnssHeartbeatTimer?.invalidate()
            gnssHeartbeatTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.emitLatestLocationSampleIfAvailable()
                }
            }
        }
        #elseif os(visionOS)
        if enableMotion, motionManager.isDeviceMotionAvailable {
            motionManager.deviceMotionUpdateInterval = 1.0 / 60.0
            motionManager.startDeviceMotionUpdates(
                to: imuBox.queue,
                withHandler: imuBox.makeVisionOsMotionHandler()
            )
        }
        #endif
    }

    public func stop() {
        guard isRunning else { return }
        isRunning = false
        #if os(iOS)
        gnssHeartbeatTimer?.invalidate()
        gnssHeartbeatTimer = nil
        latestValidLocation = nil
        pressureRunning = false
        motionManager.stopDeviceMotionUpdates()
        altimeter.stopRelativeAltitudeUpdates()
        locationManager.stopUpdatingLocation()
        locationManager.stopUpdatingHeading()
        #elseif os(visionOS)
        motionManager.stopDeviceMotionUpdates()
        #endif
    }

    #if os(iOS)
    func updateGeometry(_ scene: UIWindowScene, opening: Bool, changed: (Int8) -> Void) {
        let orientation = scene.interfaceOrientation
        let turns: Int
        switch orientation {
        case .portrait: turns = 0
        case .landscapeRight: turns = 1
        case .portraitUpsideDown: turns = 2
        case .landscapeLeft: turns = 3
        default:
            if hasOrientation { imuBox.setOrientation(nil) {} }
            hasOrientation = false
            return
        }
        // Screen bounds distinguish a display switch from resizing a multitasking window.
        let delta = geometry.change(turns: turns, size: scene.screen.nativeBounds.size)
        guard let change = delta ?? (opening || !hasOrientation ? 0 : nil) else { return }
        hasOrientation = true
        imuBox.setOrientation(orientation) { changed(change) }
    }

    /// Right-handed (`det = +1`) rotation from iPad hardware portrait axes to active screen axes
    /// (`+X` screen right, `+Y` screen top, `+Z` out of screen).
    nonisolated static func deviceToScreen(_ v: SIMD3<Double>, orientation: UIInterfaceOrientation) -> SIMD3<Double> {
        switch orientation {
        case .landscapeRight:
            // USB-C / Home on right: screen +X = -Y_dev, screen +Y = +X_dev, screen +Z = +Z_dev.
            return SIMD3<Double>(-v.y, v.x, v.z)
        case .landscapeLeft:
            // USB-C / Home on left: screen +X = +Y_dev, screen +Y = -X_dev, screen +Z = +Z_dev.
            return SIMD3<Double>(v.y, -v.x, v.z)
        case .portraitUpsideDown:
            return SIMD3<Double>(-v.x, -v.y, v.z)
        default:
            return v
        }
    }
    #endif
}

#if os(iOS)
extension DeviceSensorBridge: CLLocationManagerDelegate {
    nonisolated public func locationManager(_ manager: CLLocationManager, didUpdateHeading newHeading: CLHeading) {
        let mag = newHeading.magneticHeading
        let trueHdg = newHeading.trueHeading
        guard mag >= 0, mag.isFinite else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.latestMagneticHeadingDeg = mag
            self.latestTrueHeadingDeg = (trueHdg >= 0 && trueHdg.isFinite) ? trueHdg : nil
            self.imuBox.setMagneticHeading(mag)
            // Heading alone is not evidence of a stationary accelerometer.
            self.emitLatestLocationSampleIfAvailable()
        }
    }

    nonisolated public func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let loc = locations.last, loc.horizontalAccuracy >= 0, loc.horizontalAccuracy <= 1_500.0 else {
            return
        }
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.onRecordedLocation?([
                loc.coordinate.latitude, loc.coordinate.longitude,
                Self.mslHeight(loc.altitude, verticalAccuracy: loc.verticalAccuracy),
                loc.verticalAccuracy > 0 ? loc.verticalAccuracy : nil,
                Self.speedKnots(loc.speed), loc.course >= 0 ? loc.course : nil,
                max(0, -loc.timestamp.timeIntervalSinceNow * 1000)
            ])
            self.latestValidLocation = loc
            self.emitLatestLocationSampleIfAvailable()
        }
    }

    @MainActor
    private func emitLatestLocationSampleIfAvailable() {
        guard isRunning, let loc = latestValidLocation else { return }
        let lat = loc.coordinate.latitude
        let lon = loc.coordinate.longitude
        let altM = Self.mslHeight(loc.altitude, verticalAccuracy: loc.verticalAccuracy)
        let gsKt = Self.speedKnots(loc.speed)
        let trkDeg: Double? = (loc.course >= 0 && loc.speed >= 1.2) ? loc.course : nil
        let fixMs = fixClock.timestamp(for: loc.timestamp, utc: Date(), sessionMs: RecordingInstant.sessionNowMs)
        onGnssSample?(
            lat,
            lon,
            altM,
            nil,
            gsKt,
            trkDeg,
            nil,
            loc.verticalAccuracy,
            fixMs
        )
    }
}
#endif
