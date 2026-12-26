import Foundation
import simd

/// Shared GPU buffer sizing and safety helpers for the Pass 2 SSI stereo Metal renderer,
/// keeping every per-eye transient draw buffer inside triple-buffered `MTLBuffer` storage
/// and strictly enforcing Metal's `4096 B` `setVertexBytes` limit.
public enum XrSsiBufferLayout {
    /// Maximum byte payload allowed for inline `setVertexBytes` / `setFragmentBytes`.
    public static let maxInlineBytes = 4096
    /// Maximum vertices per eye per frame for AA capsule/ribbon line segments.
    public static let maxCapsuleVertices = 16_384
    /// Maximum vertices per eye per frame for filled triangles (fallback sphere, d-TPP, markers).
    public static let maxFillVertices = 4_096
    /// Maximum vertices per eye per frame for translucent glass clip rim geometry.
    public static let maxRimVertices = 4_096
    /// Maximum textured quad vertices per eye per frame (d-TPP plate draping).
    public static let maxTexVertices = 64
    /// Number of rotating frame slots in flight.
    public static let slotsInFlight = 3
    /// Maximum stereo eyes rendered per compositor frame.
    public static let maxEyes = 2

    /// Clamps a requested vertex count cleanly into `[0, capacity]`.
    public static func clampedVertexCount(_ requested: Int, capacity: Int) -> Int {
        guard capacity > 0, requested > 0 else { return 0 }
        return min(requested, capacity)
    }

    /// Computes total buffer bytes for `vertexCount` vertices of size `stride` (clamped non-negative).
    public static func byteSize(vertexCount: Int, stride: Int) -> Int {
        guard vertexCount > 0, stride > 0 else { return 0 }
        return vertexCount * stride
    }

    /// Returns whether `byteCount` safely fits within Metal's inline `4096 B` limit.
    public static func fitsInlineMetalBytes(_ byteCount: Int) -> Bool {
        byteCount >= 0 && byteCount <= maxInlineBytes
    }
}

/// Computed transform and scale binding shared 1:1 between Pass 1 MapLibre terrain,
/// Pass 2 SSI overlays, and WGS-84 ground tap raycasting during `VR Planning`.
public struct XrVrPlanningPlacement: Sendable {
    /// Geographic anchor latitude (`degrees`, sourced from `ssiFrame.centerLatDeg`).
    public let anchorLatDeg: Double
    /// Geographic anchor longitude (`degrees`, sourced from `ssiFrame.centerLonDeg`).
    public let anchorLonDeg: Double
    /// Geographic anchor altitude (`metres` above datum, sourced from `ssiFrame.centerAltM`).
    public let anchorAltM: Double
    /// Transform mapping SSI ENU metres `(east, north, up)` into ARKit world coordinates.
    public let worldFromSceneEnu: simd_float4x4
    /// Effective camera altitude (`metres`) above the anchor corresponding to `zoomScaleMPerM`.
    public let vrCameraHeightM: Double
    /// Scale factor mapping ENU metres into render-space metres (keeping distant Earth inside float range).
    public let sceneScale: Float

    /// Creates a placement binding.
    public init(
        anchorLatDeg: Double,
        anchorLonDeg: Double,
        anchorAltM: Double,
        worldFromSceneEnu: simd_float4x4,
        vrCameraHeightM: Double,
        sceneScale: Float
    ) {
        self.anchorLatDeg = anchorLatDeg
        self.anchorLonDeg = anchorLonDeg
        self.anchorAltM = anchorAltM
        self.worldFromSceneEnu = worldFromSceneEnu
        self.vrCameraHeightM = vrCameraHeightM
        self.sceneScale = sceneScale
    }
}

/// Shared camera transform and ground-raycast math for `VR Planning` mode, strictly anchored
/// to `XrSsiRenderFrame`'s center coordinates (independent of live ownship position).
public enum XrVrPlanningCamera {
    /// Orthonormal rotation mapping ENU `(E, N, U)` to right-handed scene space `(E, U, -N)`.
    public static let sceneFromEnuMatrix = simd_float4x4(
        columns: (
            SIMD4<Float>(1.0, 0.0, 0.0, 0.0),
            SIMD4<Float>(0.0, 0.0, -1.0, 0.0),
            SIMD4<Float>(0.0, 1.0, 0.0, 0.0),
            SIMD4<Float>(0.0, 0.0, 0.0, 1.0)
        )
    )

    /// Computes the shared `VR Planning` transform placing `ssiFrame`'s center directly beneath
    /// `headOrigin` at the zoomed orbital/tactical height and orbit orientation.
    public static func compute(
        headOrigin: SIMD3<Float>,
        qBoresight: simd_quatf,
        ssiFrame: XrSsiRenderFrame
    ) -> XrVrPlanningPlacement {
        let degToRad = Float.pi / 180.0
        let vrCameraHeightM = min(max(ssiFrame.zoomScaleMPerM * 0.55, 1_200.0), 14_000_000.0)
        let sceneScale = Float(min(1.0, 1_000.0 / vrCameraHeightM))

        let qTilt = simd_quatf(angle: ssiFrame.tiltDeg * degToRad, axis: SIMD3<Float>(1.0, 0.0, 0.0))
        let qYaw = simd_quatf(angle: -ssiFrame.yawOffsetDeg * degToRad, axis: SIMD3<Float>(0.0, 1.0, 0.0))
        let qOrbit = simd_normalize(qBoresight * qTilt * qYaw)

        let anchorWorld = headOrigin + qOrbit.act(SIMD3<Float>(0.0, -1.0, 0.0)) * Float(vrCameraHeightM) * sceneScale
        let translate = simd_float4x4(
            columns: (
                SIMD4<Float>(1.0, 0.0, 0.0, 0.0),
                SIMD4<Float>(0.0, 1.0, 0.0, 0.0),
                SIMD4<Float>(0.0, 0.0, 1.0, 0.0),
                SIMD4<Float>(anchorWorld.x, anchorWorld.y, anchorWorld.z, 1.0)
            )
        )
        let scale = simd_float4x4(
            columns: (
                SIMD4<Float>(sceneScale, 0.0, 0.0, 0.0),
                SIMD4<Float>(0.0, sceneScale, 0.0, 0.0),
                SIMD4<Float>(0.0, 0.0, sceneScale, 0.0),
                SIMD4<Float>(0.0, 0.0, 0.0, 1.0)
            )
        )
        let worldFromSceneEnu = translate * simd_float4x4(qOrbit) * scale * sceneFromEnuMatrix

        return XrVrPlanningPlacement(
            anchorLatDeg: ssiFrame.centerLatDeg,
            anchorLonDeg: ssiFrame.centerLonDeg,
            anchorAltM: ssiFrame.centerAltM,
            worldFromSceneEnu: worldFromSceneEnu,
            vrCameraHeightM: vrCameraHeightM,
            sceneScale: sceneScale
        )
    }

    /// Intersects a world-space ray against the WGS-84 ellipsoid using `placement`'s exact
    /// transform so taps align 1:1 with the rendered Pass 1 Earth and Pass 2 overlays.
    public static func raycastGroundLatLon(
        rayOriginWorld: SIMD3<Float>,
        rayDirWorld: SIMD3<Float>,
        placement: XrVrPlanningPlacement
    ) -> (latDeg: Double, lonDeg: Double)? {
        let dirLen = simd_length(rayDirWorld)
        guard dirLen.isFinite, dirLen > 1e-6 else { return nil }
        let enuFromWorld = simd_inverse(placement.worldFromSceneEnu)
        let originEnu4 = enuFromWorld * SIMD4<Float>(rayOriginWorld.x, rayOriginWorld.y, rayOriginWorld.z, 1.0)
        let dirEnu4 = enuFromWorld * SIMD4<Float>(rayDirWorld.x, rayDirWorld.y, rayDirWorld.z, 0.0)

        let originEnu = SIMD3<Double>(Double(originEnu4.x), Double(originEnu4.y), Double(originEnu4.z))
        let dirEnu = SIMD3<Double>(Double(dirEnu4.x), Double(dirEnu4.y), Double(dirEnu4.z))
        guard simd_length(dirEnu) > 1e-9 else { return nil }

        let degToRad = Double.pi / 180.0
        let lat = placement.anchorLatDeg * degToRad
        let lon = placement.anchorLonDeg * degToRad
        let sinLat = sin(lat)
        let cosLat = cos(lat)
        let sinLon = sin(lon)
        let cosLon = cos(lon)

        let east = SIMD3<Double>(-sinLon, cosLon, 0.0)
        let north = SIMD3<Double>(-sinLat * cosLon, -sinLat * sinLon, cosLat)
        let up = SIMD3<Double>(cosLat * cosLon, cosLat * sinLon, sinLat)

        let anchorEcef = XrSsiMath.geodeticToEcef(
            latDeg: placement.anchorLatDeg,
            lonDeg: placement.anchorLonDeg,
            heightM: placement.anchorAltM
        )
        let originEcef = anchorEcef + east * originEnu.x + north * originEnu.y + up * originEnu.z
        let dirEcef = east * dirEnu.x + north * dirEnu.y + up * dirEnu.z

        return XrSsiMath.rayIntersectWgs84Ellipsoid(rayOriginEcef: originEcef, rayDirEcef: dirEcef)
    }
}

/// Prevents accidental exits from `ImmersiveSpace` during hand manipulation by requiring an
/// empty-space double-tap away from the SSI outside `VR Planning`, with a post-hand cooldown.
public struct XrSpatialMenuGate: Sendable {
    /// Cooldown (`seconds`) after active hand interaction before taps can open Preflight.
    public static let handCooldownSec: TimeInterval = 0.45
    /// Maximum interval (`seconds`) between two empty-space taps to open Preflight.
    public static let doubleTapWindowSec: TimeInterval = 0.40

    /// Timestamp (`seconds`) of the most recent active hand manipulation.
    public var lastHandInteractionTime: TimeInterval = -100.0
    /// Timestamp (`seconds`) of the most recent eligible empty-space single tap.
    public var lastEmptyTapTime: TimeInterval = -100.0

    /// Creates a menu gate initialized in its ready state.
    public init(
        lastHandInteractionTime: TimeInterval = -100.0,
        lastEmptyTapTime: TimeInterval = -100.0
    ) {
        self.lastHandInteractionTime = lastHandInteractionTime
        self.lastEmptyTapTime = lastEmptyTapTime
    }

    /// Records active hand manipulation so subsequent release events cannot dismiss XR.
    public mutating func noteHandInteraction(nowTime: TimeInterval) {
        lastHandInteractionTime = nowTime
        lastEmptyTapTime = -100.0
    }

    /// Evaluates whether a spatial tap at `nowTime` should open the Pre-Flight companion window.
    public mutating func shouldOpenPreflight(
        nowTime: TimeInterval,
        rayHitsSsi: Bool,
        isVrPlanning: Bool
    ) -> Bool {
        if nowTime - lastHandInteractionTime < Self.handCooldownSec {
            return false
        }
        if !rayHitsSsi && !isVrPlanning {
            let elapsed = nowTime - lastEmptyTapTime
            if elapsed >= 0.0 && elapsed <= Self.doubleTapWindowSec {
                lastEmptyTapTime = -100.0
                return true
            }
            lastEmptyTapTime = nowTime
            return false
        }
        lastEmptyTapTime = -100.0
        return false
    }
}

/// Tight symmetric sub-frustum camera targeting the floating 35 cm `SSI` sphere so `100%` of
/// Pass 2's `1024x1024` render target texels cover the sphere instead of the wide stereo eye FOV.
public struct XrSsiSubfrustum: Sendable {
    /// Column-major transform from sub-eye space (`+X` right, `+Y` up, `-Z` forward) to world space.
    public let worldFromSubEye: simd_float4x4
    /// Inverse of ``worldFromSubEye``.
    public let subViewFromWorld: simd_float4x4
    /// Finite reversed-Z projection matching `(subTangents, near, far)`.
    public let subProjection: simd_float4x4
    /// All four POSITIVE half-angle tangents `[left, right, top, bottom]` matching `maplibre_visionos`.
    public let subTangents: SIMD4<Float>
    /// Symmetric half-angle tangent (`tan(asin(padding * radius / distance))`).
    public let tanHalf: Float
    /// Near plane in world metres tightly bracketing the front of the SSI sphere.
    public let near: Float
    /// Far plane in world metres tightly bracketing the back of the SSI sphere.
    public let far: Float
}

/// Placement result for the Pass 2 floating SSI MapLibre globe/slice across local and whole-Earth zoom.
public struct XrSsiGlobePlacement: Sendable {
    /// World-space surface anchor position handed to `maplibre_visionos_render_frame`.
    public let anchorWorld: SIMD3<Float>
    /// Uniform world metres per real Earth metre (`1.0 / zoomScaleMPerM`, undistorted everywhere).
    public let effectiveScale: Float
    /// Continuous local `+up` offset (`0 < surfaceOffsetM <= sphereRadiusM`) gluing the surface anchor
    /// inside the bubble across the entire zoom range from d-TPP approach plates to whole-Earth.
    public let surfaceOffsetM: Float
    /// Normalized curvature framing factor (`surfaceOffsetM / sphereRadiusM`, `1.0` for whole-Earth).
    public let centerBlend: Float
    /// Column-major `world_from_scene` matrix converting ENU metres at the anchor into ARKit world.
    public let worldFromSceneEnu: simd_float4x4
}

/// Pure math builders for tight HD SSI sub-frustum rendering and whole-Earth globe placement.
public enum XrSsiSubfrustumBuilder {
    /// WGS-84 mean spherical Earth radius (`metres`) used for table-globe framing.
    public static let earthRadiusMeters = Float(RouteLegMetrics.earthRadiusMeters)
    /// `zoom_scale_m_per_m` where a full Earth sphere fits snugly inside the `0.175 m` radius SSI shell.
    public static let wholeEarthFitZoomMPerM: Double = 36_405_765.0
    /// Recommended zoom-out preset (`~31.8 cm` Earth diameter inside the `35 cm` glass shell).
    public static let worldPresetZoomMPerM: Double = 40_000_000.0
    /// Recommended local terminal-area slice preset (`~31.5 km` radius).
    public static let localPresetZoomMPerM: Double = 180_000.0

    /// Builds a finite reversed-Z projection matrix (`z = 1` at `-near`, `z = 0` at `-far`).
    public static func finiteReversedZProjection(
        tanHalf: Float,
        near: Float,
        far: Float
    ) -> simd_float4x4 {
        let t = max(tanHalf, 1e-4)
        let n = max(near, 1e-4)
        let f = max(far, n + 0.01)
        let a = n / (f - n)
        let b = (f * n) / (f - n)
        return simd_float4x4(
            columns: (
                SIMD4<Float>(1.0 / t, 0.0, 0.0, 0.0),
                SIMD4<Float>(0.0, 1.0 / t, 0.0, 0.0),
                SIMD4<Float>(0.0, 0.0, a, -1.0),
                SIMD4<Float>(0.0, 0.0, b, 0.0)
            )
        )
    }

    /// Computes a tight symmetric sub-frustum centered straight on `sphereCenterWorld` from `worldFromEye`.
    public static func compute(
        worldFromEye: simd_float4x4,
        sphereCenterWorld: SIMD3<Float>,
        sphereRadiusM: Float = XrSsiMath.defaultSsiRadiusM,
        paddingFactor: Float = 1.15
    ) -> XrSsiSubfrustum? {
        let eyeOrigin = SIMD3<Float>(worldFromEye.columns.3.x, worldFromEye.columns.3.y, worldFromEye.columns.3.z)
        let toCenter = sphereCenterWorld - eyeOrigin
        let dist = simd_length(toCenter)
        let r = max(sphereRadiusM, 0.05)
        guard dist.isFinite, dist > r * 0.5 else { return nil }

        let forward = toCenter / dist
        let eyeUp = simd_normalize(SIMD3<Float>(worldFromEye.columns.1.x, worldFromEye.columns.1.y, worldFromEye.columns.1.z))
        let eyeRight = simd_normalize(SIMD3<Float>(worldFromEye.columns.0.x, worldFromEye.columns.0.y, worldFromEye.columns.0.z))
        let upRef = abs(simd_dot(forward, eyeUp)) < 0.98 ? eyeUp : eyeRight
        let right = simd_normalize(simd_cross(forward, upRef))
        let up = simd_normalize(simd_cross(right, forward))

        let worldFromSubEye = simd_float4x4(
            columns: (
                SIMD4<Float>(right.x, right.y, right.z, 0.0),
                SIMD4<Float>(up.x, up.y, up.z, 0.0),
                SIMD4<Float>(-forward.x, -forward.y, -forward.z, 0.0),
                SIMD4<Float>(eyeOrigin.x, eyeOrigin.y, eyeOrigin.z, 1.0)
            )
        )
        let sinHalf = min(max((r * max(paddingFactor, 1.0)) / dist, 0.02), 0.92)
        let tanHalf = sinHalf / sqrt(max(1.0 - sinHalf * sinHalf, 1e-6))
        let near = max(0.05, dist - r * 1.45)
        let far = dist + r * 1.45
        let subProjection = finiteReversedZProjection(tanHalf: tanHalf, near: near, far: far)
        return XrSsiSubfrustum(
            worldFromSubEye: worldFromSubEye,
            subViewFromWorld: simd_inverse(worldFromSubEye),
            subProjection: subProjection,
            subTangents: SIMD4<Float>(repeating: tanHalf),
            tanHalf: tanHalf,
            near: near,
            far: far
        )
    }

    /// Computes a cabin-fixed SSI orientation so local `+Y` (surface normal out of the Earth/map face
    /// at `ssiCenterWorld`) ALWAYS points from `ssiCenterWorld` to the cabin design-eye
    /// (`cabinOriginWorld`) using `cabinUpWorld = qBoresight.act(SIMD3(0, 1, 0))`, making the SSI
    /// completely invariant to head rotation or tilt. Positive `tiltDeg` pitches the top edge away
    /// into a 3D oblique perspective while keeping map text upright.
    public static func cabinFixedRotation(
        cabinOriginWorld: SIMD3<Float>,
        ssiCenterWorld: SIMD3<Float>,
        cabinUpWorld: SIMD3<Float>,
        bearingDeg: Float,
        tiltDeg: Float = 0.0
    ) -> simd_quatf {
        let toEye = cabinOriginWorld - ssiCenterWorld
        let dist = simd_length(toEye)
        let yAxis = (dist.isFinite && dist > 1e-4) ? (toEye / dist) : SIMD3<Float>(0, 0, 1)
        let upLen = simd_length(cabinUpWorld)
        let upSeed = (upLen.isFinite && upLen > 1e-4) ? (cabinUpWorld / upLen) : SIMD3<Float>(0, 1, 0)
        // Project cabin up orthogonal to face normal; fall back if looking straight down/up.
        var projUp = upSeed - yAxis * simd_dot(upSeed, yAxis)
        if simd_length_squared(projUp) < 1e-5 {
            let fallback = abs(yAxis.z) < 0.9 ? SIMD3<Float>(0, 0, -1) : SIMD3<Float>(1, 0, 0)
            projUp = fallback - yAxis * simd_dot(fallback, yAxis)
        }
        let faceUp = simd_normalize(projUp)
        // Right-handed basis: +X = East (right), +Y = Out of map toward cabin eye, +Z = South (down on map).
        let zAxis = -faceUp
        let xAxis = simd_normalize(simd_cross(yAxis, zAxis))
        let qFace = simd_normalize(simd_quatf(simd_float3x3(columns: (xAxis, yAxis, zAxis))))
        let tiltRad = tiltDeg * (Float.pi / 180.0)
        // Right-hand rule about +X (right): negative angle tilts local -Z (top edge) away from eye.
        let qTilt = simd_quatf(angle: -tiltRad, axis: SIMD3<Float>(1, 0, 0))
        let bearingRad = bearingDeg * (Float.pi / 180.0)
        let qBearing = simd_quatf(angle: bearingRad, axis: SIMD3<Float>(0, 1, 0))
        return simd_normalize(qFace * qTilt * qBearing)
    }

    /// Legacy alias forwarding to ``cabinFixedRotation(cabinOriginWorld:ssiCenterWorld:cabinUpWorld:bearingDeg:)``.
    @available(*, deprecated, renamed: "cabinFixedRotation(cabinOriginWorld:ssiCenterWorld:cabinUpWorld:bearingDeg:)")
    public static func headFacingRotation(
        headOriginWorld: SIMD3<Float>,
        ssiCenterWorld: SIMD3<Float>,
        referenceUpWorld: SIMD3<Float>,
        bearingDeg: Float
    ) -> simd_quatf {
        cabinFixedRotation(
            cabinOriginWorld: headOriginWorld,
            ssiCenterWorld: ssiCenterWorld,
            cabinUpWorld: referenceUpWorld,
            bearingDeg: bearingDeg
        )
    }

    /// Smooth radial feather (`1.0` inside `0.76 * radius` fading to `0.0` at `radius`) used
    /// when displaying a local/regional curved slice (`edgeFadeActive == true`) with no cage.
    public static func radialEdgeFade(
        distanceM: Float,
        radiusM: Float,
        edgeFadeActive: Bool
    ) -> Float {
        guard edgeFadeActive else { return 1.0 }
        let t = min(max(distanceM / max(radiusM, 0.05), 0.0), 1.0)
        let u = min(max((t - 0.76) / (1.0 - 0.76), 0.0), 1.0)
        let smooth = u * u * (3.0 - 2.0 * u)
        return 1.0 - smooth
    }

    /// Computes Pass 2 `world_from_scene` with exact zero-jump continuous `vertical-perspective`
    /// globe math across the entire zoom range (`1_500..=45_000_000 m/m`):
    /// - `effectiveScale` is always pure undistorted `1.0 / zoomScaleMPerM` (no clamp, no dead zone).
    /// - When the scaled Earth fits inside `sphereRadiusM` (`R_s <= r`), `surfaceOffsetM = R_s` so
    ///   Earth's center sits exactly at `ssiCenterWorld`.
    /// - When zoomed in past whole-Earth (`R_s > r`), `surfaceOffsetM = r * (r / R_s)` glides
    ///   `C0`-continuously down toward `0` while never exceeding `r`.
    public static func ssiGlobePlacement(
        ssiCenterWorld: SIMD3<Float>,
        qSsiWorld: simd_quatf,
        sphereRadiusM: Float = XrSsiMath.defaultSsiRadiusM,
        zoomScaleMPerM: Double
    ) -> XrSsiGlobePlacement {
        let clampedZoom = max(zoomScaleMPerM, 1.0)
        let r = max(sphereRadiusM, 0.05)
        let effectiveScale = Float(max(1.0 / clampedZoom, 1e-9))
        let globeRadiusScaled = earthRadiusMeters * effectiveScale

        let surfaceOffsetM: Float = (globeRadiusScaled <= r)
            ? globeRadiusScaled
            : (r * (r / globeRadiusScaled))
        let centerBlend = min(max(surfaceOffsetM / r, 0.0), 1.0)
        let anchorWorld = ssiCenterWorld + qSsiWorld.act(SIMD3<Float>(0.0, surfaceOffsetM, 0.0))

        var translate = matrix_identity_float4x4
        translate.columns.3 = SIMD4<Float>(anchorWorld.x, anchorWorld.y, anchorWorld.z, 1.0)
        var scaleMat = matrix_identity_float4x4
        scaleMat.columns.0.x = effectiveScale
        scaleMat.columns.1.y = effectiveScale
        scaleMat.columns.2.z = effectiveScale
        let worldFromSceneEnu = translate * simd_float4x4(qSsiWorld) * scaleMat * XrVrPlanningCamera.sceneFromEnuMatrix

        return XrSsiGlobePlacement(
            anchorWorld: anchorWorld,
            effectiveScale: effectiveScale,
            surfaceOffsetM: surfaceOffsetM,
            centerBlend: centerBlend,
            worldFromSceneEnu: worldFromSceneEnu
        )
    }
}

/// Cabin-fixed contextual `N-UP / HDG-UP` frosted glass pill geometry positioned right beside the
/// SSI's upper-right edge, with ray-quad hit testing and smooth gaze-triggered fade timing.
public struct XrSsiOrientationButtonGeometry: Sendable {
    /// Pill width in world metres (`~8.2 cm`).
    public static let defaultWidthM: Float = 0.082
    /// Pill height in world metres (`~3.0 cm`).
    public static let defaultHeightM: Float = 0.030
    /// Fade-in duration (`seconds`) when gaze enters SSI or button.
    public static let fadeInDurationSec: Float = 0.15
    /// Hold duration (`seconds`) after gaze leaves before fading out.
    public static let holdDurationSec: Float = 0.60
    /// Fade-out duration (`seconds`) after hold expires.
    public static let fadeOutDurationSec: Float = 0.25

    /// World-space center of the button quad.
    public let centerWorld: SIMD3<Float>
    /// Unit right axis (`+X`) of the button quad in world space.
    public let rightWorld: SIMD3<Float>
    /// Unit up axis (`+Y`) of the button quad in world space.
    public let upWorld: SIMD3<Float>
    /// Unit outward face normal (`+Z`) pointing toward the cabin design-eye.
    public let normalWorld: SIMD3<Float>
    /// Width of the quad in metres.
    public let widthM: Float
    /// Height of the quad in metres.
    public let heightM: Float

    /// Creates a button quad right beside the SSI's upper-right edge in the **unrotated** cabin-facing
    /// SSI frame (`qFace` computed with `bearingDeg: 0`), so twisting the map never spins the button.
    public init(
        ssiCenterWorld: SIMD3<Float>,
        qSsiFaceUnrotated: simd_quatf,
        ssiRadiusM: Float = XrSsiMath.defaultSsiRadiusM,
        widthM: Float = defaultWidthM,
        heightM: Float = defaultHeightM
    ) {
        let right = simd_normalize(qSsiFaceUnrotated.act(SIMD3<Float>(1, 0, 0)))
        // In cabinFixedRotation, local +Y is face normal (toward cabin eye) and local -Z is face up.
        let up = simd_normalize(qSsiFaceUnrotated.act(SIMD3<Float>(0, 0, -1)))
        let normal = simd_normalize(qSsiFaceUnrotated.act(SIMD3<Float>(0, 1, 0)))
        let offset = right * (ssiRadiusM + 0.048) + up * (ssiRadiusM * 0.58)
        self.centerWorld = ssiCenterWorld + offset
        self.rightWorld = right
        self.upWorld = up
        self.normalWorld = normal
        self.widthM = max(widthM, 0.02)
        self.heightM = max(heightM, 0.01)
    }

    /// World-space corners `[topLeft, topRight, bottomRight, bottomLeft]` for Metal quad rendering.
    public var cornersWorld: [SIMD3<Float>] {
        let hw = widthM * 0.5
        let hh = heightM * 0.5
        return [
            centerWorld - rightWorld * hw + upWorld * hh,
            centerWorld + rightWorld * hw + upWorld * hh,
            centerWorld + rightWorld * hw - upWorld * hh,
            centerWorld - rightWorld * hw - upWorld * hh,
        ]
    }

    /// Tests whether a world-space ray intersects this button quad (with optional padding in metres).
    public func intersect(
        rayOriginWorld: SIMD3<Float>,
        rayDirWorld: SIMD3<Float>,
        paddingM: Float = 0.008
    ) -> Bool {
        let dirLen = simd_length(rayDirWorld)
        guard dirLen.isFinite, dirLen > 1e-6 else { return false }
        let d = rayDirWorld / dirLen
        let denom = simd_dot(d, normalWorld)
        guard abs(denom) > 1e-5 else { return false }
        let t = simd_dot(centerWorld - rayOriginWorld, normalWorld) / denom
        guard t >= 0.0 else { return false }
        let hit = rayOriginWorld + d * t
        let local = hit - centerWorld
        let u = simd_dot(local, rightWorld)
        let v = simd_dot(local, upWorld)
        return abs(u) <= (widthM * 0.5 + paddingM) && abs(v) <= (heightM * 0.5 + paddingM)
    }
}

/// Smooth gaze-triggered visibility state for the contextual `N-UP / HDG-UP` pill (`0.15 s` fade-in,
/// `0.60 s` hold after gaze leaves, `0.25 s` fade-out).
public struct XrSsiOrientationButtonFade: Equatable, Sendable {
    /// Current opacity in `[0, 1]`.
    public private(set) var alpha: Float = 0.0
    /// Remaining hold timer (`seconds`) after gaze leaves SSI/button.
    public private(set) var holdRemainingSec: Float = 0.0

    /// Creates a hidden fade controller.
    public init() {}

    /// Advances visibility by `dtSec` given whether the pilot is gazing at SSI or the button.
    @discardableResult
    public mutating func update(dtSec: Float, isGazed: Bool) -> Float {
        let dt = max(dtSec.isFinite ? dtSec : 0.0, 0.0)
        if isGazed {
            holdRemainingSec = XrSsiOrientationButtonGeometry.holdDurationSec
            alpha = min(alpha + dt / XrSsiOrientationButtonGeometry.fadeInDurationSec, 1.0)
        } else {
            var remaining = dt
            if holdRemainingSec > 0.0 {
                let consumed = min(holdRemainingSec, remaining)
                holdRemainingSec -= consumed
                remaining -= consumed
            }
            if remaining > 0.0 {
                alpha = max(alpha - remaining / XrSsiOrientationButtonGeometry.fadeOutDurationSec, 0.0)
            }
        }
        return alpha
    }
}

/// Shared HWD/SSI placement, declutter limits, off-axis traffic cue specs, and ownship silhouette
/// decoded from Rust `flightdeck_session_hwd_config_json`.
public struct XrHwdCockpitConfig: Codable, Equatable, Sendable {
    /// Cabin-relative elevation angle of the SSI center (`deg`, negative = below eye line).
    public var ssiPitchDeg: Float
    /// Cabin-relative azimuth angle of the SSI center (`deg`, positive = right of nose).
    public var ssiYawDeg: Float
    /// Distance from cabin eye reference origin to SSI center (`m`).
    public var ssiDistanceM: Float
    /// Physical radius of the floating SSI bubble (`m`).
    public var ssiRadiusM: Float
    /// Horizontal range limit for airspace volumes in the main conformal XR window (`NM`).
    public var airspaceMainMaxRangeNm: Float
    /// Vertical separation limit for airspace volumes in the main conformal XR window (`ft`).
    public var airspaceMainMaxVerticalFt: Float
    /// Horizontal range limit for airspace rings rendered inside the floating SSI (`NM`).
    public var airspaceSsiMaxRangeNm: Float
    /// Horizontal range limit for traffic targets in the main conformal XR window (`NM`).
    public var trafficMainMaxRangeNm: Float
    /// Vertical separation limit for traffic targets in the main conformal XR window (`ft`).
    public var trafficMainMaxVerticalFt: Float
    /// Maximum number of traffic targets displayed in the main conformal XR window.
    public var trafficMainMaxCount: Int
    /// Horizontal range limit for traffic markers inside the floating SSI (`NM`).
    public var trafficSsiMaxRangeNm: Float
    /// Maximum number of traffic markers displayed inside the floating SSI.
    public var trafficSsiMaxCount: Int
    /// Horizontal distance limit for deduplicated 3D runway overlays (`m`).
    public var runwayMaxRangeM: Float
    /// Maximum number of deduplicated 3D runway overlays emitted per frame.
    public var runwayMaxCount: Int
    /// Minimum numeric threat tier (`0=Other, 1=Proximate, 2=TA, 3=RA`) for off-axis chevrons.
    public var offAxisCueMinThreat: UInt8
    /// Normalized screen-space ring radius (`NDC`) for peripheral off-axis traffic chevrons.
    public var offAxisCueRingNdcRadius: Float
    /// Peripheral off-axis chevron glyph size (`px`).
    public var offAxisCueSizePx: Float
    /// Maximum number of simultaneous peripheral off-axis traffic chevrons.
    public var offAxisCueMaxCount: Int
    /// 18-vertex swept aircraft silhouette normalized to `[-1, 1]`, nose at `(0, -1)`.
    public var ownshipSilhouetteNorm: [[Float]]

    /// Creates a config with default HWD/SSI placement and AC 25-11B declutter limits.
    public init(
        ssiPitchDeg: Float = -25.0,
        ssiYawDeg: Float = 30.0,
        ssiDistanceM: Float = 0.78,
        ssiRadiusM: Float = 0.175,
        airspaceMainMaxRangeNm: Float = 15.0,
        airspaceMainMaxVerticalFt: Float = 5_000.0,
        airspaceSsiMaxRangeNm: Float = 35.0,
        trafficMainMaxRangeNm: Float = 10.0,
        trafficMainMaxVerticalFt: Float = 3_000.0,
        trafficMainMaxCount: Int = 12,
        trafficSsiMaxRangeNm: Float = 25.0,
        trafficSsiMaxCount: Int = 16,
        runwayMaxRangeM: Float = 24_000.0,
        runwayMaxCount: Int = 8,
        offAxisCueMinThreat: UInt8 = 2,
        offAxisCueRingNdcRadius: Float = 0.78,
        offAxisCueSizePx: Float = 11.0,
        offAxisCueMaxCount: Int = 3,
        ownshipSilhouetteNorm: [[Float]] = CdtiSpriteProvider.ownshipSilhouetteNormalized.map { [$0.0, $0.1] }
    ) {
        self.ssiPitchDeg = ssiPitchDeg
        self.ssiYawDeg = ssiYawDeg
        self.ssiDistanceM = ssiDistanceM
        self.ssiRadiusM = ssiRadiusM
        self.airspaceMainMaxRangeNm = airspaceMainMaxRangeNm
        self.airspaceMainMaxVerticalFt = airspaceMainMaxVerticalFt
        self.airspaceSsiMaxRangeNm = airspaceSsiMaxRangeNm
        self.trafficMainMaxRangeNm = trafficMainMaxRangeNm
        self.trafficMainMaxVerticalFt = trafficMainMaxVerticalFt
        self.trafficMainMaxCount = trafficMainMaxCount
        self.trafficSsiMaxRangeNm = trafficSsiMaxRangeNm
        self.trafficSsiMaxCount = trafficSsiMaxCount
        self.runwayMaxRangeM = runwayMaxRangeM
        self.runwayMaxCount = runwayMaxCount
        self.offAxisCueMinThreat = offAxisCueMinThreat
        self.offAxisCueRingNdcRadius = offAxisCueRingNdcRadius
        self.offAxisCueSizePx = offAxisCueSizePx
        self.offAxisCueMaxCount = offAxisCueMaxCount
        self.ownshipSilhouetteNorm = ownshipSilhouetteNorm
    }

    enum CodingKeys: String, CodingKey {
        case ssiPitchDeg = "ssi_pitch_deg"
        case ssiYawDeg = "ssi_yaw_deg"
        case ssiDistanceM = "ssi_distance_m"
        case ssiRadiusM = "ssi_radius_m"
        case airspaceMainMaxRangeNm = "airspace_main_max_range_nm"
        case airspaceMainMaxVerticalFt = "airspace_main_max_vertical_ft"
        case airspaceSsiMaxRangeNm = "airspace_ssi_max_range_nm"
        case trafficMainMaxRangeNm = "traffic_main_max_range_nm"
        case trafficMainMaxVerticalFt = "traffic_main_max_vertical_ft"
        case trafficMainMaxCount = "traffic_main_max_count"
        case trafficSsiMaxRangeNm = "traffic_ssi_max_range_nm"
        case trafficSsiMaxCount = "traffic_ssi_max_count"
        case runwayMaxRangeM = "runway_max_range_m"
        case runwayMaxCount = "runway_max_count"
        case offAxisCueMinThreat = "off_axis_cue_min_threat"
        case offAxisCueRingNdcRadius = "off_axis_cue_ring_ndc_radius"
        case offAxisCueSizePx = "off_axis_cue_size_px"
        case offAxisCueMaxCount = "off_axis_cue_max_count"
        case ownshipSilhouetteNorm = "ownship_silhouette_norm"
    }

    /// Decodes from Rust `snake_case` JSON, falling back to safe defaults for any omitted field.
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = XrHwdCockpitConfig()
        ssiPitchDeg = try c.decodeIfPresent(Float.self, forKey: .ssiPitchDeg) ?? d.ssiPitchDeg
        ssiYawDeg = try c.decodeIfPresent(Float.self, forKey: .ssiYawDeg) ?? d.ssiYawDeg
        ssiDistanceM = try c.decodeIfPresent(Float.self, forKey: .ssiDistanceM) ?? d.ssiDistanceM
        ssiRadiusM = try c.decodeIfPresent(Float.self, forKey: .ssiRadiusM) ?? d.ssiRadiusM
        airspaceMainMaxRangeNm = try c.decodeIfPresent(Float.self, forKey: .airspaceMainMaxRangeNm) ?? d.airspaceMainMaxRangeNm
        airspaceMainMaxVerticalFt = try c.decodeIfPresent(Float.self, forKey: .airspaceMainMaxVerticalFt) ?? d.airspaceMainMaxVerticalFt
        airspaceSsiMaxRangeNm = try c.decodeIfPresent(Float.self, forKey: .airspaceSsiMaxRangeNm) ?? d.airspaceSsiMaxRangeNm
        trafficMainMaxRangeNm = try c.decodeIfPresent(Float.self, forKey: .trafficMainMaxRangeNm) ?? d.trafficMainMaxRangeNm
        trafficMainMaxVerticalFt = try c.decodeIfPresent(Float.self, forKey: .trafficMainMaxVerticalFt) ?? d.trafficMainMaxVerticalFt
        trafficMainMaxCount = try c.decodeIfPresent(Int.self, forKey: .trafficMainMaxCount) ?? d.trafficMainMaxCount
        trafficSsiMaxRangeNm = try c.decodeIfPresent(Float.self, forKey: .trafficSsiMaxRangeNm) ?? d.trafficSsiMaxRangeNm
        trafficSsiMaxCount = try c.decodeIfPresent(Int.self, forKey: .trafficSsiMaxCount) ?? d.trafficSsiMaxCount
        runwayMaxRangeM = try c.decodeIfPresent(Float.self, forKey: .runwayMaxRangeM) ?? d.runwayMaxRangeM
        runwayMaxCount = try c.decodeIfPresent(Int.self, forKey: .runwayMaxCount) ?? d.runwayMaxCount
        offAxisCueMinThreat = try c.decodeIfPresent(UInt8.self, forKey: .offAxisCueMinThreat) ?? d.offAxisCueMinThreat
        offAxisCueRingNdcRadius = try c.decodeIfPresent(Float.self, forKey: .offAxisCueRingNdcRadius) ?? d.offAxisCueRingNdcRadius
        offAxisCueSizePx = try c.decodeIfPresent(Float.self, forKey: .offAxisCueSizePx) ?? d.offAxisCueSizePx
        offAxisCueMaxCount = try c.decodeIfPresent(Int.self, forKey: .offAxisCueMaxCount) ?? d.offAxisCueMaxCount
        ownshipSilhouetteNorm = try c.decodeIfPresent([[Float]].self, forKey: .ownshipSilhouetteNorm) ?? d.ownshipSilhouetteNorm
    }

    /// Computes the cabin-relative SSI anchor offset `[right, up, -forward]` in metres.
    public func ssiAnchorOffsetCabinM() -> SIMD3<Float> {
        let p = ssiPitchDeg * (.pi / 180.0)
        let y = ssiYawDeg * (.pi / 180.0)
        let cosP = cosf(p)
        return SIMD3<Float>(
            ssiDistanceM * cosP * sinf(y),
            ssiDistanceM * sinf(p),
            -ssiDistanceM * cosP * cosf(y)
        )
    }
}
