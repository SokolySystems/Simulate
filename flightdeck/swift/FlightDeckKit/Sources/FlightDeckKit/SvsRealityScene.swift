import CoreGraphics
import CoreText
import Foundation
import RealityKit
import simd

#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

/// Component attached to interactive 3D ADS-B traffic entities so spatial tap designates a target.
public struct SvsTrafficHitComponent: Component, Equatable, Sendable {
    public var trackId: UInt64
    public var callsign: String

    public init(trackId: UInt64, callsign: String) {
        self.trackId = trackId
        self.callsign = callsign
    }
}

/// Builds and updates the conformal Mixed-Reality `RealityKit` scene for Apple Vision Pro:
/// - **Synthetic Terrain + Runways + 3° HITS Glideslope Gates** (`opacity <= 0.85` -> `>= 15%` passthrough)
/// - **3D Controlled / SUA / TFR Airspace Curtains, Rims & Floating Labels**
/// - **3D Directional ADS-B Airframe Chevrons, Co-Altitude Stems, CPA Markers & Two-Line Data Blocks**
/// - **Collimated 3D Unit-Sphere HWD Symbology & Head-Pose Off-Boresight Target Cueing**
@MainActor
public final class SvsRealityScene {
    private static var didRegisterComponents = false

    /// Root entity added to `RealityView`.
    public let rootEntity = Entity()

    /// Conformal optical collimation scale (`1 m ENU -> 0.04 m` optical shell):
    /// preserves every true angular bearing, horizon dip, glideslope, and traffic line-of-sight
    /// from `(0, 0, 0)` while keeping `25 NM` (`46 km` -> `1,850 m`) inside the headset far clip plane.
    public var collimationScale: Float = 0.04

    /// Eye-level offset (`metres`) relative to `ImmersiveSpace` origin (`~1.50 m` default, updated dynamically from `WorldTrackingProvider` device anchor).
    public var cockpitEyeHeightM: Float = 1.50

    /// Full 3D pilot eye position (`metres`) in `ImmersiveSpace` when live `WorldTrackingProvider` anchor is available.
    public var cockpitEyePositionM: SIMD3<Float>?

    let worldAlignedRoot = Entity()
    let cabinBoresightGroup = Entity()
    let terrainGroup = Entity()
    let runwayGroup = Entity()
    let airspaceGroup = Entity()
    let trafficGroup = Entity()
    let hwdSphereGroup = Entity()
    let offAxisGroup = Entity()

    let unitBox: MeshResource
    let unitSphere: MeshResource
    let unitPlane: MeshResource

    /// Pooled 3D ADS-B traffic entity bundle reused in-place across 90 Hz frames.
    struct TrafficEntityNode {
        let container: Entity
        let symbolHolder: Entity
        let symbolCard: ModelEntity
        let velocityLeader: ModelEntity
        let altitudeStem: ModelEntity
        var billboardKey: String
        var velocityColorKey: String
        var stemColorKey: String
        var lastCollisionRadius: Float
        var lastCallsign: String
    }

    /// Pooled off-boresight HWD perimeter cue bundle (up to 3 slots).
    struct OffAxisCueNode {
        let holder: Entity
        let segA: ModelEntity
        let segB: ModelEntity
        let labelHolder: Entity
        let labelCard: ModelEntity
        var segColorKey: String
        var labelKey: String
    }

    var placardMaterialCache: [String: UnlitMaterial] = [:]
    var solidMaterialCache: [String: UnlitMaterial] = [:]
    var trafficNodes: [UInt64: TrafficEntityNode] = [:]
    var offAxisNodes: [OffAxisCueNode] = []
    var hwdStrokeNodes: [ModelEntity] = []
    private var lastHwdSignature: Int = 0
    private var lastHwdColorKey: String = ""
    private var lastHeavyOwnshipLatDeg: Double?
    private var lastHeavyOwnshipLonDeg: Double?
    private var lastHeavyOwnshipAltM: Double?
    private var lastTerrainVertexCount: Int = -1
    private var lastRunwaySignature: Int = 0
    private var lastAirspaceSignature: Int = 0
    private var lastRunwayOpacity: Float = -1.0
    private var lastTerrainOpacity: Float = -1.0
    private var lastAirspaceFillOpacity: Float = -1.0
    private var lastAirspaceRimOpacity: Float = -1.0
    private var lastWaterlineOpacity: Float = -1.0
    private var hasBuiltHeavyGeometry: Bool = false

    /// Active 3D traffic containers rendered in `trafficGroup`.
    public var trafficEntityCount: Int { trafficGroup.children.count }
    /// Active off-boresight HWD gaze-perimeter cues rendered in `offAxisGroup`.
    public var offAxisCueCount: Int { offAxisNodes.filter(\.holder.isEnabled).count }

    /// Returns the pooled traffic container's `ObjectIdentifier` for `trackId`, if currently active.
    public func trafficEntityIdentifier(for trackId: UInt64) -> ObjectIdentifier? {
        trafficNodes[trackId].map { ObjectIdentifier($0.container) }
    }

    public init() {
        Self.registerComponentsIfNeeded()
        self.unitBox = MeshResource.generateBox(size: 1.0)
        self.unitSphere = .generateSphere(radius: 1.0)
        self.unitPlane = .generatePlane(width: 1.0, height: 1.0)

        rootEntity.name = "svs.root"
        worldAlignedRoot.name = "svs.worldAligned"
        cabinBoresightGroup.name = "svs.cabinBoresight"
        terrainGroup.name = "svs.terrain"
        runwayGroup.name = "svs.runways"
        airspaceGroup.name = "svs.airspaces"
        trafficGroup.name = "svs.traffic"
        hwdSphereGroup.name = "svs.hwdSphere"
        offAxisGroup.name = "svs.hwd.offAxisCues"

        worldAlignedRoot.addChild(terrainGroup)
        worldAlignedRoot.addChild(runwayGroup)
        worldAlignedRoot.addChild(airspaceGroup)
        worldAlignedRoot.addChild(trafficGroup)
        worldAlignedRoot.addChild(hwdSphereGroup)
        rootEntity.addChild(worldAlignedRoot)
        rootEntity.addChild(cabinBoresightGroup)
        rootEntity.addChild(offAxisGroup)
    }

    public static func registerComponentsIfNeeded() {
        guard !didRegisterComponents else { return }
        SvsTrafficHitComponent.registerComponent()
        #if os(visionOS)
        BillboardComponent.registerComponent()
        #endif
        didRegisterComponents = true
    }

    /// Resolves a tapped `Entity` (or ancestor) to an ``SvsTrafficHitComponent``.
    public static func resolveTrafficHit(from entity: Entity?) -> SvsTrafficHitComponent? {
        var cur = entity
        while let e = cur {
            if let hit = e.components[SvsTrafficHitComponent.self] {
                return hit
            }
            cur = e.parent
        }
        return nil
    }

    /// Updates the 3D XR scene from `frame` using a full 3-DoF `boresightQuat` (`qArkitFromCabin`),
    /// strictly enforcing `virtualTerrainOpacity <= 0.85`.
    ///
    /// In `.cabinWindshield` mode (the aviation see-through default), `worldAlignedRoot` applies full
    /// 3-axis conformal aircraft attitude (`heading`, `pitch`, `roll`) relative to `boresightQuat`
    /// so outside terrain, runways, Class B rims, HWD horizon, and TCAS targets bank and pitch `1:1`
    /// with the real Earth seen through the windshield while `cabinBoresightGroup` holds the green
    /// `-W-` aircraft nose waterline fixed on the airframe nose.
    public func update(
        with frame: FlightDeckFrame,
        designatedTrackId: UInt64?,
        headPose: PilotHeadPose = PilotHeadPose(),
        declutterMode: TrafficXrDeclutterMode = .all,
        showAltitudeStems: Bool = true,
        showOffAxisCues: Bool = true,
        xrFrameMode: XrReferenceFrameMode = .cabinWindshield,
        boresightQuat: simd_quatf
    ) {
        let headingDeg = Float(frame.ownship.trueHeadingDeg ?? frame.ownship.groundTrackTrueDeg ?? 0.0)
        let pitchDeg = Float(frame.ownship.pitchDeg ?? 0.0)
        let rollDeg = Float(frame.ownship.rollDeg ?? 0.0)
        let headingRad = headingDeg * (.pi / 180.0)
        let pitchRad = pitchDeg * (.pi / 180.0)
        let rollRad = rollDeg * (.pi / 180.0)

        // Align collimation origin `(0, 0, 0)` directly to the pilot's instantaneous eye position
        // so the 2.4 m HWD horizon (`0°`) and all conformal 3D traffic lines-of-sight have zero parallax error.
        rootEntity.position = cockpitEyePositionM ?? SIMD3<Float>(0, cockpitEyeHeightM, 0)

        let qBoresightLen = simd_length(boresightQuat.vector)
        let qBoresight = (qBoresightLen.isFinite && qBoresightLen > 1e-6)
            ? simd_quatf(vector: boresightQuat.vector / qBoresightLen)
            : simd_quatf(ix: 0, iy: 0, iz: 0, r: 1)
        cabinBoresightGroup.orientation = qBoresight
        rebuildCabinWaterlineIfNeeded(opacity: frame.blend.symbologyOpacity)

        let qYaw = simd_quatf(angle: headingRad, axis: SIMD3<Float>(0, 1, 0))
        switch xrFrameMode {
        case .cabinWindshield:
            let qPitch = simd_quatf(angle: -pitchRad, axis: SIMD3<Float>(1, 0, 0))
            let qRoll = simd_quatf(angle: rollRad, axis: SIMD3<Float>(0, 0, 1))
            worldAlignedRoot.orientation = qBoresight * qRoll * qPitch * qYaw
        case .gravityHorizon:
            worldAlignedRoot.orientation = qBoresight * qYaw
        }

        // Enforce the non-negotiable >= 15% real-world passthrough safety floor.
        let safeTerrainOpacity = min(
            max(frame.blend.virtualTerrainOpacity, 0.0),
            SvsBlendWeights.maxVirtualOpacity
        )
        terrainGroup.isEnabled = safeTerrainOpacity > 0.005

        let usesEntityOpacity: Bool
        if #available(macOS 15.0, iOS 18.0, visionOS 2.0, *) {
            terrainGroup.components.set(OpacityComponent(opacity: safeTerrainOpacity))
            usesEntityOpacity = true
        } else {
            usesEntityOpacity = false
        }

        updateHeavyGeometryIfNeeded(
            frame: frame,
            safeTerrainOpacity: safeTerrainOpacity,
            usesEntityOpacity: usesEntityOpacity
        )

        rebuildTrafficXr(
            frame.traffic,
            designatedTrackId: designatedTrackId,
            declutterMode: declutterMode,
            showAltitudeStems: showAltitudeStems,
            opacity: frame.blend.symbologyOpacity
        )
        rebuildOffBoresightCues(
            frame.traffic,
            designatedTrackId: designatedTrackId,
            headPose: headPose,
            qBoresight: qBoresight,
            enabled: showOffAxisCues,
            opacity: frame.blend.symbologyOpacity
        )
        rebuildHwdUnitSphere(
            frame.instruments.hwd3dStrokesEnu,
            opacity: frame.blend.symbologyOpacity
        )
    }

    /// Backwards-compatible overload accepting a horizontal `boresightYawRad` offset.
    public func update(
        with frame: FlightDeckFrame,
        designatedTrackId: UInt64?,
        headPose: PilotHeadPose = PilotHeadPose(),
        declutterMode: TrafficXrDeclutterMode = .all,
        showAltitudeStems: Bool = true,
        showOffAxisCues: Bool = true,
        xrFrameMode: XrReferenceFrameMode = .cabinWindshield,
        boresightYawRad: Float = 0.0
    ) {
        update(
            with: frame,
            designatedTrackId: designatedTrackId,
            headPose: headPose,
            declutterMode: declutterMode,
            showAltitudeStems: showAltitudeStems,
            showOffAxisCues: showOffAxisCues,
            xrFrameMode: xrFrameMode,
            boresightQuat: simd_quatf(angle: -boresightYawRad, axis: SIMD3<Float>(0, 1, 0))
        )
    }

    private func updateHeavyGeometryIfNeeded(
        frame: FlightDeckFrame,
        safeTerrainOpacity: Float,
        usesEntityOpacity: Bool
    ) {
        let curLat = frame.ownship.latitudeDeg
        let curLon = frame.ownship.longitudeDeg
        let curAlt = frame.ownship.altitudeMslM
        var movedFar = false
        if let lat1 = lastHeavyOwnshipLatDeg, let lon1 = lastHeavyOwnshipLonDeg,
           let lat2 = curLat, let lon2 = curLon {
            let dM = Self.distanceMeters(
                lat1: lat1, lon1: lon1, alt1: lastHeavyOwnshipAltM ?? 0.0,
                lat2: lat2, lon2: lon2, alt2: curAlt ?? 0.0
            )
            movedFar = dM > 120.0
        } else if (curLat != nil) != (lastHeavyOwnshipLatDeg != nil) {
            movedFar = true
        }

        let terrainVerts = frame.terrain.positionsEnuM.count
        let rwySig = Self.computeRunwaySignature(frame.terrain.runways)
        let aspSig = Self.computeAirspaceSignature(frame.airspaces)
        let terrainOpacityDelta = abs(safeTerrainOpacity - lastTerrainOpacity)
        let crossedWireThreshold = (lastTerrainOpacity <= 0.28) != (safeTerrainOpacity <= 0.28)
        let crossedSeeThrough = (lastTerrainOpacity <= 0.35) != (safeTerrainOpacity <= 0.35)
        let terrainToggled = (lastTerrainOpacity <= 0.005) != (safeTerrainOpacity <= 0.005)
        let terrainChanged = !hasBuiltHeavyGeometry
            || movedFar
            || terrainVerts != lastTerrainVertexCount
            || terrainToggled
            || crossedWireThreshold
            || (!usesEntityOpacity && terrainOpacityDelta > 0.005)
        let runwaysChanged = !hasBuiltHeavyGeometry
            || movedFar
            || rwySig != lastRunwaySignature
            || abs(frame.blend.symbologyOpacity - lastRunwayOpacity) > 0.02
        let airspacesChanged = !hasBuiltHeavyGeometry
            || movedFar
            || aspSig != lastAirspaceSignature
            || crossedSeeThrough
            || abs(frame.blend.airspaceFillOpacity - lastAirspaceFillOpacity) > 0.01
            || abs(frame.blend.airspaceRimOpacity - lastAirspaceRimOpacity) > 0.01

        guard terrainChanged || runwaysChanged || airspacesChanged else { return }

        hasBuiltHeavyGeometry = true
        lastHeavyOwnshipLatDeg = curLat
        lastHeavyOwnshipLonDeg = curLon
        lastHeavyOwnshipAltM = curAlt

        if terrainChanged {
            lastTerrainVertexCount = terrainVerts
            lastTerrainOpacity = safeTerrainOpacity
            rebuildTerrain(
                frame.terrain,
                safeTerrainOpacity: safeTerrainOpacity,
                usesEntityOpacity: usesEntityOpacity
            )
        }
        if runwaysChanged {
            lastRunwaySignature = rwySig
            lastRunwayOpacity = frame.blend.symbologyOpacity
            rebuildRunways(frame.terrain.runways, symbologyOpacity: frame.blend.symbologyOpacity)
        }
        if airspacesChanged {
            lastAirspaceSignature = aspSig
            lastAirspaceFillOpacity = frame.blend.airspaceFillOpacity
            lastAirspaceRimOpacity = frame.blend.airspaceRimOpacity
            rebuildAirspaces(
                frame.airspaces,
                safeTerrainOpacity: safeTerrainOpacity,
                fillOpacity: frame.blend.airspaceFillOpacity,
                rimOpacity: frame.blend.airspaceRimOpacity
            )
        }
    }

    /// Renders a crisp unboxed HUD green aircraft nose waterline (`—v—` `-W-`) fixed at `2.4 m`
    /// along the calibrated cockpit nose so pitch/bank against the conformal Earth horizon is unmistakable.
    private func rebuildCabinWaterlineIfNeeded(opacity: Float) {
        guard abs(opacity - lastWaterlineOpacity) > 0.02 || cabinBoresightGroup.children.isEmpty else {
            return
        }
        lastWaterlineOpacity = opacity
        cabinBoresightGroup.children.removeAll()
        let actRgb = Self.rgbFloat(AvionicsColorSystem.active)
        let green = SIMD4<Float>(actRgb.x, actRgb.y, actRgb.z, min(max(opacity * 0.90, 0.25), 0.95))
        let z: Float = -2.4
        let holder = Entity()
        holder.name = "svs.cabin.waterline"
        // Standard aviation HUD `-W-` boresight reference symbol (`[-0.075..-0.028]`, V-dip, `[+0.028..+0.075]`).
        let strokes: [(SIMD3<Float>, SIMD3<Float>)] = [
            (SIMD3<Float>(-0.078, 0.0, z), SIMD3<Float>(-0.028, 0.0, z)),
            (SIMD3<Float>(-0.028, 0.0, z), SIMD3<Float>(-0.014, -0.015, z)),
            (SIMD3<Float>(-0.014, -0.015, z), SIMD3<Float>(0.0, -0.004, z)),
            (SIMD3<Float>(0.0, -0.004, z), SIMD3<Float>(0.014, -0.015, z)),
            (SIMD3<Float>(0.014, -0.015, z), SIMD3<Float>(0.028, 0.0, z)),
            (SIMD3<Float>(0.028, 0.0, z), SIMD3<Float>(0.078, 0.0, z)),
        ]
        for (a, b) in strokes {
            if let seg = makeBarSegment(from: a, to: b, thickness: 0.0036, rgba: green) {
                holder.addChild(seg)
            }
        }
        cabinBoresightGroup.addChild(holder)
    }

    /// Converts local ENU metres `(east, north, up)` to collimated `RealityKit` coordinates `(east, up, -north) * scale`.
    public func enuToScene(_ enu: SIMD3<Float>) -> SIMD3<Float> {
        SIMD3<Float>(enu.x, enu.z, -enu.y) * collimationScale
    }

    private func rebuildTerrain(
        _ terrain: TerrainSurfaceMesh,
        safeTerrainOpacity: Float,
        usesEntityOpacity: Bool
    ) {
        terrainGroup.children.removeAll()
        guard safeTerrainOpacity > 0.005,
              terrain.positionsEnuM.count >= 4,
              terrain.indices.count >= 3 else {
            return
        }
        let vCount = terrain.positionsEnuM.count
        let side = Int(Float(vCount).squareRoot().rounded())
        let positions = terrain.positionsEnuM.map(enuToScene)

        // In Natural See-Through mode (`safeTerrainOpacity <= 0.28`), render a sparse conformal ridge wireframe
        // grid instead of a solid green carpet so the real cockpit, hands, and ground remain completely clear.
        if safeTerrainOpacity <= 0.28, side * side == vCount, side >= 4 {
            let wireHolder = Entity()
            wireHolder.name = "svs.terrain.wireGrid"
            let step = max(side / 8, 2)
            let gridRgba = SIMD4<Float>(0.28, 0.86, 0.56, usesEntityOpacity ? 0.85 : safeTerrainOpacity)
            for r in Swift.stride(from: 0, to: side, by: step) {
                for c in Swift.stride(from: 0, to: side - step, by: step) {
                    let a = positions[r * side + c]
                    let b = positions[r * side + min(c + step, side - 1)]
                    let d = max(simd_length(0.5 * (a + b)), 3.0)
                    if let seg = makeBarSegment(from: a, to: b, thickness: min(max(d * 0.0014, 0.02), 0.35), rgba: gridRgba) {
                        wireHolder.addChild(seg)
                    }
                }
            }
            for c in Swift.stride(from: 0, to: side, by: step) {
                for r in Swift.stride(from: 0, to: side - step, by: step) {
                    let a = positions[r * side + c]
                    let b = positions[min(r + step, side - 1) * side + c]
                    let d = max(simd_length(0.5 * (a + b)), 3.0)
                    if let seg = makeBarSegment(from: a, to: b, thickness: min(max(d * 0.0014, 0.02), 0.35), rgba: gridRgba) {
                        wireHolder.addChild(seg)
                    }
                }
            }
            terrainGroup.addChild(wireHolder)
            return
        }

        let normals = terrain.normalsEnu.map { SIMD3<Float>($0.x, $0.z, -$0.y) }
        var uvs: [SIMD2<Float>] = []
        uvs.reserveCapacity(vCount)
        if side * side == vCount, side > 1 {
            let denom = Float(side - 1)
            for idx in 0..<vCount {
                let r = Float(idx / side)
                let c = Float(idx % side)
                uvs.append(SIMD2<Float>(c / denom, 1.0 - (r / denom)))
            }
        } else {
            uvs = Array(repeating: .zero, count: vCount)
        }

        var desc = MeshDescriptor(name: "svs.terrain.patch")
        desc.positions = MeshBuffers.Positions(positions)
        if normals.count == vCount {
            desc.normals = MeshBuffers.Normals(normals)
        }
        desc.textureCoordinates = MeshBuffers.TextureCoordinates(uvs)
        desc.primitives = .triangles(terrain.indices)
        guard let mesh = try? MeshResource.generate(from: [desc]) else { return }

        let matAlpha = usesEntityOpacity ? 1.0 : safeTerrainOpacity
        let material = makeTerrainMaterial(colors: terrain.colorsRgba, side: side, opacity: matAlpha)
        let entity = ModelEntity(mesh: mesh, materials: [material])
        entity.name = "svs.terrain.mesh"
        terrainGroup.addChild(entity)
    }

    private func rebuildRunways(_ runways: [RunwayOverlay3D], symbologyOpacity: Float) {
        runwayGroup.children.removeAll()
        let cmdRgb = Self.rgbFloat(AvionicsColorSystem.commanded)
        let actRgb = Self.rgbFloat(AvionicsColorSystem.active)
        let cyan = SIMD4<Float>(cmdRgb.x, cmdRgb.y, cmdRgb.z, symbologyOpacity * 0.90)
        let green = SIMD4<Float>(actRgb.x, actRgb.y, actRgb.z, symbologyOpacity * 0.82)

        for rwy in runways where rwy.cornersEnuM.count == 4 {
            let pts = rwy.cornersEnuM.map(enuToScene)
            for i in 0..<4 {
                let next = (i + 1) % 4
                if let edge = makeBarSegment(from: pts[i], to: pts[next], thickness: 0.06, rgba: cyan) {
                    runwayGroup.addChild(edge)
                }
            }
            if rwy.centerlineEnuM.count == 2 {
                let c0 = enuToScene(rwy.centerlineEnuM[0])
                let c1 = enuToScene(rwy.centerlineEnuM[1])
                if let cl = makeBarSegment(from: c0, to: c1, thickness: 0.04, rgba: cyan) {
                    runwayGroup.addChild(cl)
                }
            }
            for gate in rwy.glideslopeGatesEnuM where gate.count == 4 {
                let gPts = gate.map(enuToScene)
                for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                    if let bar = makeBarSegment(from: gPts[a], to: gPts[b], thickness: 0.045, rgba: green) {
                        runwayGroup.addChild(bar)
                    }
                }
            }
            let rwyLabelPos = pts[0] + SIMD3<Float>(0, 1.5, 0)
            runwayGroup.addChild(
                makeUnboxedTextEntity(
                    primaryLine: rwy.label,
                    secondaryLine: nil,
                    position: rwyLabelPos,
                    heightMeters: max(simd_length(rwyLabelPos) * 0.019, 0.30),
                    rgb: cmdRgb
                )
            )
        }
    }

    private func rebuildAirspaces(
        _ volumes: [AirspaceVolumeMesh],
        safeTerrainOpacity: Float,
        fillOpacity: Float,
        rimOpacity: Float
    ) {
        airspaceGroup.children.removeAll()
        guard fillOpacity > 0.01 || rimOpacity > 0.01 else { return }
        let seeThroughMode = safeTerrainOpacity <= 0.35

        for vol in volumes {
            let isHazardVolume = vol.style == .tfr || vol.style == .suaActive
            // In Natural See-Through mode, keep normal Class B/C/D/E completely wall-free (wire rims only)
            // so real sky/clouds are never tinted blue; show subtle translucent curtains only on active TFR/SUA or IMC SVS.
            let showWallFill = isHazardVolume || !seeThroughMode
            if showWallFill, !vol.wallPositionsEnuM.isEmpty, !vol.wallIndices.isEmpty {
                var desc = MeshDescriptor(name: "svs.airspace.\(vol.airspaceKey)")
                desc.positions = MeshBuffers.Positions(vol.wallPositionsEnuM.map(enuToScene))
                desc.primitives = .triangles(vol.wallIndices)
                if let mesh = try? MeshResource.generate(from: [desc]) {
                    let baseWall = isHazardVolume ? min(fillOpacity * 0.75, 0.20) : min(fillOpacity * 0.45, 0.12)
                    let mat = makeSolidMaterial(
                        rgb: vol.rgb,
                        alpha: vol.active ? baseWall : baseWall * 0.4
                    )
                    let wallEntity = ModelEntity(mesh: mesh, materials: [mat])
                    wallEntity.name = "svs.airspace.wall.\(vol.airspaceKey)"
                    airspaceGroup.addChild(wallEntity)
                }
            }

            let rimAlphaScale: Float = seeThroughMode ? 0.52 : 0.82
            let rimRgba = SIMD4<Float>(
                vol.rgb.x,
                vol.rgb.y,
                vol.rgb.z,
                (vol.active ? rimOpacity : rimOpacity * 0.45) * rimAlphaScale
            )
            let strideStep = max(vol.rimSegmentsEnuM.count / 36, 1)
            for idx in Swift.stride(from: 0, to: vol.rimSegmentsEnuM.count, by: strideStep) {
                let (aEnu, bEnu) = vol.rimSegmentsEnuM[idx]
                let a = enuToScene(aEnu)
                let b = enuToScene(bEnu)
                let dist = max(simd_length(0.5 * (a + b)), 4.0)
                if let bar = makeBarSegment(
                    from: a,
                    to: b,
                    thickness: min(max(dist * 0.0014, 0.03), 0.55),
                    rgba: rimRgba
                ) {
                    airspaceGroup.addChild(bar)
                }
            }

            if isHazardVolume || vol.ownshipInside || !seeThroughMode {
                let anchorPos = enuToScene(vol.labelAnchorEnuM)
                let anchorDist = max(simd_length(anchorPos), 6.0)
                let labelHeight = min(max(anchorDist * 0.018, 0.35), 9.5)
                let label = makeUnboxedTextEntity(
                    primaryLine: vol.label,
                    secondaryLine: nil,
                    position: anchorPos + SIMD3<Float>(0, labelHeight * 0.7, 0),
                    heightMeters: labelHeight,
                    rgb: vol.rgb
                )
                label.name = "svs.airspace.label.\(vol.airspaceKey)"
                airspaceGroup.addChild(label)
            }
        }
    }

    private func rebuildHwdUnitSphere(
        _ strokesEnu: [(SIMD3<Float>, SIMD3<Float>)],
        opacity: Float
    ) {
        let actRgb = Self.rgbFloat(AvionicsColorSystem.active)
        let hudGreen = SIMD4<Float>(actRgb.x, actRgb.y, actRgb.z, opacity * 0.80)
        let colorKey = Self.solidColorKey(rgb: actRgb, alpha: hudGreen.w)
        var hasher = Hasher()
        hasher.combine(strokesEnu.count)
        for (a, b) in strokesEnu {
            hasher.combine(Int((a.x * 1_000.0).rounded()))
            hasher.combine(Int((a.y * 1_000.0).rounded()))
            hasher.combine(Int((a.z * 1_000.0).rounded()))
            hasher.combine(Int((b.x * 1_000.0).rounded()))
            hasher.combine(Int((b.y * 1_000.0).rounded()))
            hasher.combine(Int((b.z * 1_000.0).rounded()))
        }
        let sig = hasher.finalize()
        if sig == lastHwdSignature && colorKey == lastHwdColorKey {
            return
        }
        lastHwdSignature = sig
        lastHwdColorKey = colorKey

        let radius: Float = 2.4
        let mat = makeSolidMaterial(rgb: actRgb, alpha: hudGreen.w)
        var used = 0
        for (aEnu, bEnu) in strokesEnu {
            let p0 = SIMD3<Float>(aEnu.x, aEnu.z, -aEnu.y) * radius
            let p1 = SIMD3<Float>(bEnu.x, bEnu.z, -bEnu.y) * radius
            let delta = p1 - p0
            let len = simd_length(delta)
            guard len > 1e-4, len.isFinite else { continue }
            let bar: ModelEntity
            if used < hwdStrokeNodes.count {
                bar = hwdStrokeNodes[used]
            } else {
                bar = ModelEntity(mesh: unitBox, materials: [mat])
                hwdStrokeNodes.append(bar)
                hwdSphereGroup.addChild(bar)
            }
            bar.isEnabled = true
            let rot = simd_quatf(from: SIMD3<Float>(0, 1, 0), to: delta / len)
            bar.transform = Transform(
                scale: SIMD3<Float>(0.0028, len, 0.0028),
                rotation: rot,
                translation: 0.5 * (p0 + p1)
            )
            bar.model?.materials = [mat]
            used += 1
        }
        for idx in used..<hwdStrokeNodes.count {
            hwdStrokeNodes[idx].isEnabled = false
        }
    }

    func updateBarSegment(
        _ bar: ModelEntity,
        from a: SIMD3<Float>,
        to b: SIMD3<Float>,
        thickness: Float,
        rgba: SIMD4<Float>,
        cachedColorKey: inout String
    ) -> Bool {
        let delta = b - a
        let len = simd_length(delta)
        guard len > 1e-4, len.isFinite else {
            bar.isEnabled = false
            return false
        }
        bar.isEnabled = true
        let rot = simd_quatf(from: SIMD3<Float>(0, 1, 0), to: delta / len)
        bar.transform = Transform(
            scale: SIMD3<Float>(thickness, len, thickness),
            rotation: rot,
            translation: 0.5 * (a + b)
        )
        let rgb = SIMD3<Float>(rgba.x, rgba.y, rgba.z)
        let newKey = Self.solidColorKey(rgb: rgb, alpha: rgba.w)
        if cachedColorKey != newKey {
            cachedColorKey = newKey
            bar.model?.materials = [makeSolidMaterial(rgb: rgb, alpha: rgba.w)]
        }
        return true
    }

    static func solidColorKey(rgb: SIMD3<Float>, alpha: Float) -> String {
        let clampedAlpha = min(max(alpha, 0.02), 1.0)
        return "\(Int((rgb.x * 255).rounded()))|\(Int((rgb.y * 255).rounded()))|\(Int((rgb.z * 255).rounded()))|\(Int((clampedAlpha * 100).rounded()))"
    }

    private static func distanceMeters(
        lat1: Double, lon1: Double, alt1: Double,
        lat2: Double, lon2: Double, alt2: Double
    ) -> Double {
        let ground = RouteLegMetrics.between(lat1Deg: lat1, lon1Deg: lon1, lat2Deg: lat2, lon2Deg: lon2)
        return hypot(ground.distanceMeters, alt2 - alt1)
    }

    private static func computeRunwaySignature(_ runways: [RunwayOverlay3D]) -> Int {
        var hasher = Hasher()
        hasher.combine(runways.count)
        for r in runways {
            hasher.combine(r.label)
            hasher.combine(r.glideslopeGatesEnuM.count)
        }
        return hasher.finalize()
    }

    private static func computeAirspaceSignature(_ volumes: [AirspaceVolumeMesh]) -> Int {
        var hasher = Hasher()
        hasher.combine(volumes.count)
        for v in volumes {
            hasher.combine(v.airspaceKey)
            hasher.combine(v.active)
            hasher.combine(v.ownshipInside)
        }
        return hasher.finalize()
    }

    func makeBarSegment(
        from a: SIMD3<Float>,
        to b: SIMD3<Float>,
        thickness: Float,
        rgba: SIMD4<Float>
    ) -> ModelEntity? {
        let delta = b - a
        let len = simd_length(delta)
        guard len > 1e-4, len.isFinite else { return nil }
        let dir = delta / len
        let rot = simd_quatf(from: SIMD3<Float>(0, 1, 0), to: dir)
        let mat = makeSolidMaterial(rgb: SIMD3<Float>(rgba.x, rgba.y, rgba.z), alpha: rgba.w)
        let bar = ModelEntity(mesh: unitBox, materials: [mat])
        bar.transform = Transform(
            scale: SIMD3<Float>(thickness, len, thickness),
            rotation: rot,
            translation: 0.5 * (a + b)
        )
        return bar
    }

    func makeSolidMaterial(rgb: SIMD3<Float>, alpha: Float) -> UnlitMaterial {
        let clampedAlpha = min(max(alpha, 0.02), 1.0)
        let key = "\(Int((rgb.x * 255).rounded()))|\(Int((rgb.y * 255).rounded()))|\(Int((rgb.z * 255).rounded()))|\(Int((clampedAlpha * 100).rounded()))"
        if let cached = solidMaterialCache[key] {
            return cached
        }
        #if canImport(UIKit)
        let color = UIColor(
            red: CGFloat(rgb.x),
            green: CGFloat(rgb.y),
            blue: CGFloat(rgb.z),
            alpha: 1.0
        )
        #elseif canImport(AppKit)
        let color = NSColor(
            srgbRed: CGFloat(rgb.x),
            green: CGFloat(rgb.y),
            blue: CGFloat(rgb.z),
            alpha: 1.0
        )
        #endif
        var mat = UnlitMaterial(color: color)
        if clampedAlpha < 0.999 {
            mat.blending = .transparent(opacity: .init(floatLiteral: clampedAlpha))
        }
        if solidMaterialCache.count > 192 {
            solidMaterialCache.removeAll(keepingCapacity: true)
        }
        solidMaterialCache[key] = mat
        return mat
    }

    private func makeTerrainMaterial(
        colors: [SIMD4<UInt8>],
        side: Int,
        opacity: Float
    ) -> UnlitMaterial {
        if side >= 2, colors.count == side * side,
           let cgImage = Self.makeGridCgImage(colors: colors, width: side, height: side),
           let tex = try? TextureResource.generate(from: cgImage, options: .init(semantic: .color)) {
            var mat = UnlitMaterial()
            mat.color = .init(tint: .white, texture: .init(tex))
            if opacity < 0.999 {
                mat.blending = .transparent(opacity: .init(floatLiteral: opacity))
            }
            return mat
        }
        return makeSolidMaterial(rgb: SIMD3<Float>(0.18, 0.45, 0.28), alpha: opacity)
    }

    static func rgbFloat(_ token: AvionicsRgb) -> SIMD3<Float> {
        SIMD3<Float>(Float(token.redUnit), Float(token.greenUnit), Float(token.blueUnit))
    }

    private static func makeGridCgImage(
        colors: [SIMD4<UInt8>],
        width: Int,
        height: Int
    ) -> CGImage? {
        var raw = [UInt8]()
        raw.reserveCapacity(width * height * 4)
        for c in colors {
            raw.append(c.x)
            raw.append(c.y)
            raw.append(c.z)
            raw.append(255)
        }
        guard let provider = CGDataProvider(data: Data(raw) as CFData) else { return nil }
        return CGImage(
            width: width,
            height: height,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: width * 4,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
            provider: provider,
            decode: nil,
            shouldInterpolate: true,
            intent: .defaultIntent
        )
    }
}
