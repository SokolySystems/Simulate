import CoreGraphics
import Foundation
import IndicateAppleDisplay
import Metal
import Testing
#if os(iOS)
import UIKit
#endif
@testable import FlightDeckKit

@Suite("Pad HUD frame contract")
struct PadHudTests {
    private func envelope(_ id: UInt8, _ commands: [UInt8] = []) -> [UInt8] {
        [0x50, 1, 0, id, 1, 0, 0] + commands + [2, 0, 0, 0x51, 1, 0, id]
    }

    private var scene: [UInt8] {
        [1] + envelope(1) + envelope(2) + envelope(4)
    }

    @Test func validationAndCriticalLayersCoverGoodPixels() {
        for (bytes, reason) in [([UInt8(1), 0x20], DisplayReason.sceneFraming),
                                ([1] + envelope(1) + envelope(4), .sceneCriticalLayersMissing),
                                ([1] + envelope(2) + envelope(4), .sceneCriticalLayersMissing),
                                ([1] + envelope(1) + envelope(2), .sceneCriticalLayersMissing),
                                ([1] + envelope(1) + envelope(2) + envelope(4, [0xfe, 0, 0]), .unknownOpcode)] {
            let gate = PadHudGate(nowMs: 0)
            var paints = 0
            let good = gate.submit(SceneFrame(bytes: scene, generation: 1), nowMs: 1) { _ in
                paints += 1
                return .encoded
            }
            #expect(good?.showFailure == false)
            let failure = gate.submit(SceneFrame(bytes: bytes, generation: 2), nowMs: 2) { _ in
                paints += 1
                return .encoded
            }
            #expect(failure?.showFailure == true && failure?.reason == reason)
            #expect(paints == 1)
            #expect(FailurePage.image(pixelWidth: 640, pixelHeight: 360, reason: reason) != nil)
        }
    }

    @Test @MainActor func realGlanceRecoveryRetainsItsMiniatureAttitude() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, fplStoreBaseDir: folder.path)
        controller.sourceMode = .connextLiveTcp
        controller.ingestDeviceGnss(latitudeDeg: 0, longitudeDeg: 0, gnssAltitudeM: 21, groundSpeedKt: 1, nowMs: 1)
        controller.ingestDeviceImu(gxRps: 0, gyRps: 0, gzRps: 0, fxG: 0, fyG: 0, fzG: 1, nowMs: 1)
        try #require(controller.cageAttitudeZero())
        for n in 1...50 {
            let angle = Double(n) * 0.02
            controller.ingestDeviceImu(gxRps: 1, gyRps: 0, gzRps: 0, fxG: 0, fyG: sin(angle),
                                       fzG: cos(angle), nowMs: UInt64(1 + 20 * n))
        }
        controller.setFpvLookOffset(active: true, yawDeg: 45)
        let frame = try #require(controller.stepPadFrame(nowMs: 1001))
        let scene = try #require(controller.padHudFrame(generation: frame.generation, fieldOfView: 0.8))
        let report = try SceneValidator.validate(scene.bytes)
        #expect(!report.layersPresent.contains(.attitude))
        let display = PadHudGate(nowMs: 0).submit(scene, nowMs: 1) { _ in .encoded }
        #expect(display?.showFailure == false)
    }

    @Test func stalledEvenWithoutRenderRequestsAndThirtyAdvancesToRecover() {
        let gate = PadHudGate(nowMs: 0)
        let same = SceneFrame(bytes: scene, generation: 1)
        gate.monitor(true)
        _ = gate.submit(same, nowMs: 0) { _ in .encoded }
        for tick in 1...4 {
            #expect(!gate.checkDeadline(nowMs: Double(tick * 250)))
        }
        _ = gate.submit(same, nowMs: 1100) { _ in .encoded }
        #expect(gate.checkDeadline(nowMs: 1250))
        #expect(gate.display.reason == .liveness)
        for n in 2...30 {
            let frame = SceneFrame(bytes: scene, generation: UInt32(n))
            for _ in 0..<2 {
                let display = gate.submit(frame, nowMs: 1260 + Double(n)) { _ in .encoded }
                #expect(display?.showFailure == true)
            }
        }
        let recovered = gate.submit(SceneFrame(bytes: scene, generation: 31), nowMs: 1320) { _ in .encoded }
        #expect(recovered?.showFailure == false)
        let nilScene = gate.submit(nil, nowMs: 1330) { _ in .encoded }
        #expect(nilScene?.showFailure == true)
        let badPaint = gate.submit(same, nowMs: 1340) { _ in throw SceneRenderError.textWithoutAtlas }
        #expect(badPaint?.reason == .glyphAsset)
    }

    @Test func skippedPresentationsDoNotFeedTheWatchdogOrRecovery() {
        let gate = PadHudGate(nowMs: 0)
        gate.monitor(true)
        func frame(_ n: Int) -> SceneFrame { SceneFrame(bytes: scene, generation: UInt32(n)) }
        _ = gate.submit(frame(1), nowMs: 0) { _ in .encoded }
        for n in 1...5 {
            let skipped = gate.submit(frame(n + 1), nowMs: Double(250 * n)) { _ in .skipped }
            #expect(skipped == nil)
            #expect(!gate.display.showFailure)
            let trip = gate.checkDeadline(nowMs: Double(250 * n))
            #expect(trip == (n == 5))
        }
        #expect(gate.display.reason == .liveness)
        for n in 1...29 {
            _ = gate.submit(frame(2 * n), nowMs: Double(1250 + n)) { _ in .encoded }
            _ = gate.submit(frame(2 * n + 1), nowMs: Double(1250 + n)) { _ in .skipped }
            #expect(gate.display.showFailure)
        }
        _ = gate.submit(frame(60), nowMs: 1280) { _ in .encoded }
        #expect(!gate.display.showFailure)
        let invalid = SceneFrame(bytes: [1] + envelope(2) + envelope(4), generation: 61)
        let missing = gate.submit(invalid, nowMs: 1281) { _ in .skipped }
        #expect(missing?.reason == .sceneCriticalLayersMissing)
    }

    @Test @MainActor func busySlotsSkipButSceneOverflowFails() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, fplStoreBaseDir: folder.path)
        let device = try #require(MTLCreateSystemDefaultDevice())
        let painter = try PadHudPainter(device: device, atlas: controller.glyphAtlas)
        let queue = try #require(device.makeCommandQueue())
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: 128, height: 96, mipmapped: false)
        descriptor.usage = .renderTarget
        let texture = try #require(device.makeTexture(descriptor: descriptor))
        let gate = PadHudGate(nowMs: 0)
        var pending: [MTLCommandBuffer] = []
        for n in 1...4 {
            let command = try #require(queue.makeCommandBuffer())
            let frame = SceneFrame(bytes: patternedScene(), generation: UInt32(n))
            let state = gate.submit(frame, nowMs: Double(n)) { bytes in
                try painter.draw(bytes, into: texture, command: command, room: CGSize(width: 128, height: 96), clear: true)
            }
            #expect((state == nil) == (n == 4))
            #expect(!gate.display.showFailure)
            if n < 4 { pending.append(command) }
        }
        for command in pending { command.commit() }
        for command in pending { command.waitUntilCompleted() }

        // 68 legal 250-glyph runs exceed the per-scene item buffer.
        var run: [UInt8] = [0x30, 7, 1, 0, 0, 128, 65, 0]
        run += Array(repeating: 0, count: 8)
        run += Array(repeating: 65, count: 250)
        let commands = Array(Array(repeating: run, count: 68).joined())
        let overflow = [1] + envelope(1, commands) + envelope(2) + envelope(4)
        _ = try SceneValidator.validate(overflow)
        let command = try #require(queue.makeCommandBuffer())
        let result = gate.submit(SceneFrame(bytes: overflow, generation: 5), nowMs: 5) { bytes in
            try painter.draw(bytes, into: texture, command: command, room: CGSize(width: 128, height: 96), clear: true)
        }
        #expect(result?.reason == .contextUnavailable)
        #expect(gate.display.showFailure)
    }

    @Test @MainActor func startupAndPendingAlignmentUseInstrumentMissingAttitude() throws {
        for (motion, position) in [(false, false), (false, true), (true, false), (true, true)] {
            let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
            defer { try? FileManager.default.removeItem(at: folder) }
            let controller = FlightDeckController(body: .earthWgs84Egm96, fplStoreBaseDir: folder.path)
            controller.sourceMode = .connextLiveTcp
            if position {
                controller.ingestDeviceGnss(latitudeDeg: 0, longitudeDeg: 0, gnssAltitudeM: 21, groundSpeedKt: 1, nowMs: 1)
            }
            if motion {
                for ms in stride(from: 1, through: 201, by: 20) {
                    controller.ingestDeviceImu(gxRps: 0, gyRps: 0, gzRps: 0, fxG: 0, fyG: 1, fzG: 0, nowMs: UInt64(ms))
                }
            }
            let gate = PadHudGate(nowMs: 0)
            for yaw in [0.0, 45.0] {
                controller.setFpvLookOffset(active: true, yawDeg: yaw)
                let frame = try #require(controller.stepPadFrame(nowMs: 201))
                #expect(frame.ownship.gnssValid == position)
                #expect(frame.ownship.pitchDeg == nil && frame.ownship.rollDeg == nil)
                let emitted = try #require(controller.padHudFrame(generation: frame.generation, fieldOfView: 0.8))
                var words: [String] = []
                let state = gate.submit(emitted, nowMs: 201) { bytes in
                    var decoder = try SceneDecoder(bytes)
                    while let command = try decoder.next() {
                        if case .text(_, _, _, _, let run) = command { words.append(String(decoding: run, as: UTF8.self)) }
                    }
                    _ = try SceneRenderer(atlas: controller.glyphAtlas).image(
                        bytes, pixelWidth: 640, pixelHeight: 480,
                        logicalFrame: CGRect(origin: .zero, size: HudRegistration.designFrame)
                    )
                    return .encoded
                }
                #expect(state?.showFailure == false)
                #expect(words.contains("ATT MISSING"))
                #expect(words.contains { $0.hasPrefix("GLANCE") } == (yaw != 0))
                if yaw != 0 { try verifyReducedGlanceMarkers(emitted) }
            }
        }
    }

    private func verifyReducedGlanceMarkers(_ emitted: SceneFrame) throws {
        let report = try SceneValidator.validate(emitted.bytes)
        #expect(!report.layersPresent.contains(.attitude))
        for marker in ["AIRCRAFT ATTITUDE", "GLANCE PRIMARY FLIGHT REDUCED", "ATT MISSING"] {
            var bytes = Data(emitted.bytes)
            let range = try #require(bytes.range(of: Data(marker.utf8)))
            bytes.replaceSubrange(range, with: repeatElement(UInt8(32), count: range.count))
            let corrupted = SceneFrame(bytes: Array(bytes), generation: emitted.generation)
            let gate = PadHudGate(nowMs: 0)
            let rejected = gate.submit(corrupted, nowMs: 1) { _ in .encoded }
            #expect(rejected?.reason == .sceneCriticalLayersMissing)
        }
    }

    #if os(iOS)
    @Test func quarterTurnsMatchScreenVectors() {
        let v = SIMD3<Double>(1, 2, 3)
        #expect(DeviceSensorBridge.deviceToScreen(v, orientation: .portrait) == v)
        #expect(DeviceSensorBridge.deviceToScreen(v, orientation: .landscapeRight) == SIMD3(-2, 1, 3))
        #expect(DeviceSensorBridge.deviceToScreen(v, orientation: .landscapeLeft) == SIMD3(2, -1, 3))
        #expect(DeviceSensorBridge.deviceToScreen(v, orientation: .portraitUpsideDown) == SIMD3(-1, -2, 3))
    }
    #endif

    @Test func sceneAxesAndClock() {
        var screen = PadSensorGeometry()
        #expect(screen.change(turns: 0, size: CGSize(width: 400, height: 800)) == 0)
        #expect(screen.change(turns: 1, size: CGSize(width: 400, height: 800)) == 1)
        #expect(screen.change(turns: 0, size: CGSize(width: 400, height: 800)) == -1)
        #expect(screen.change(turns: 0, size: CGSize(width: 750, height: 800)) == 2)
        #expect(screen.change(turns: 0, size: CGSize(width: 750, height: 800)) == nil)
        #expect(screen.change(turns: 2, size: CGSize(width: 750, height: 800)) == 2)
        // A fold can report a simultaneous quarter turn in either direction.
        #expect(screen.change(turns: 3, size: CGSize(width: 400, height: 800)) == 2)
        #expect(screen.change(turns: 2, size: CGSize(width: 750, height: 800)) == 2)
        #expect(DeviceSensorBridge.motionTime(12.345) == 12345)
        #expect(DeviceSensorBridge.motionTime(.nan) == nil)
        #expect(PadReadingState(rawValue: 99) == nil)
        var status = PanelAndSurveillanceStatus()
        status.navSource = "OWN GPS"
        status.attitudeSource = "OWN IMU"
        #expect(status.svsSources(device: "iPhone").text == "Position and attitude from this iPhone")
    }

    private func patternedScene() -> [UInt8] {
        func floats(_ values: Float...) -> [UInt8] {
            values.flatMap { value in withUnsafeBytes(of: value.bitPattern.littleEndian) { Array($0) } }
        }
        var commands: [UInt8] = [0x10, 4, 0, 36, 190, 241, 255, 0x11, 8, 0, 252, 110, 40, 255]
        commands += floats(5)
        commands += [0x40, 16, 0] + floats(40, 60, 780, 750)
        commands += [0x23, 17, 0, 3] + floats(12, 88, 210, 95)
        commands += [0x24, 13, 0, 3] + floats(760, 200, 99)
        // Scene v1 emits dashes as separated line segments.
        for x in stride(from: 15, to: 950, by: 40) {
            commands += [0x20, 16, 0] + floats(Float(x), 320, Float(x + 23), 320)
        }
        commands += [0x03, 8, 0] + floats(470, 430)
        commands += [0x04, 4, 0] + floats(0.27)
        commands += [0x30, 16, 0] + floats(60) + [5] + floats(0, 0) + Array("123".utf8)
        commands += [0x22, 25, 0, 1] + floats(0, 60, 150, 150, -80, 130)
        return [1] + envelope(1, commands) + envelope(2) + envelope(4)
    }

    @Test @MainActor func offscreenForwardGlanceAndPrimitives() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let controller = FlightDeckController(body: .earthWgs84Egm96, fplStoreBaseDir: folder.path)
        controller.sourceMode = .connextLiveTcp
        controller.ingestDeviceGnss(latitudeDeg: 0, longitudeDeg: 0, gnssAltitudeM: 21, groundSpeedKt: 1, nowMs: 1)
        let device = try #require(MTLCreateSystemDefaultDevice())
        let painter = try PadHudPainter(device: device, atlas: controller.glyphAtlas)
        let queue = try #require(device.makeCommandQueue())
        for yaw in [0.0, 45.0] {
            controller.setFpvLookOffset(active: true, yawDeg: yaw)
            let frame = try #require(controller.stepPadFrame(nowMs: 10))
            let scene = try #require(controller.padHudFrame(generation: frame.generation, fieldOfView: 0.8))
            #expect(controller.padHudFrame(generation: frame.generation &+ 1, fieldOfView: 0.8) == nil)
            for bytes in [scene.bytes, patternedScene()] {
                try compare(bytes, painter, controller.glyphAtlas, queue, overTerrain: false)
                try compare(bytes, painter, controller.glyphAtlas, queue, overTerrain: true)
            }
        }
    }

    private func compare(
        _ bytes: [UInt8], _ painter: PadHudPainter, _ atlas: InstrumentGlyphAtlas, _ queue: MTLCommandQueue,
        overTerrain: Bool
    ) throws {
        let w = 1280, h = 960
        let image = try SceneRenderer(atlas: atlas).image(
            bytes, pixelWidth: w, pixelHeight: h, logicalFrame: CGRect(x: 0, y: 0, width: w, height: h),
            background: overTerrain ? CGColor(red: 0, green: 0, blue: 1, alpha: 1) : nil
        )
        let format = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        let cpu = try #require(CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                                         space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: format))
        cpu.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        let pixels = try #require(cpu.data).assumingMemoryBound(to: UInt8.self)
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: w, height: h, mipmapped: false)
        descriptor.usage = .renderTarget
        descriptor.storageMode = .shared
        let texture = try #require(queue.device.makeTexture(descriptor: descriptor))
        let command = try #require(queue.makeCommandBuffer())
        if overTerrain {
            let terrain = MTLRenderPassDescriptor()
            terrain.colorAttachments[0].texture = texture
            terrain.colorAttachments[0].loadAction = .clear
            terrain.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 1, 1)
            terrain.colorAttachments[0].storeAction = .store
            let pass = try #require(command.makeRenderCommandEncoder(descriptor: terrain))
            pass.endEncoding()
        }
        let result = try painter.draw(bytes, into: texture, command: command, room: CGSize(width: w, height: h), clear: !overTerrain)
        try #require(result == .encoded)
        command.commit()
        command.waitUntilCompleted()
        #expect(command.status == .completed)
        var gpu = [UInt8](repeating: 0, count: w * h * 4)
        gpu.withUnsafeMutableBytes { raw in
            if let base = raw.baseAddress {
                texture.getBytes(base, bytesPerRow: w * 4, from: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0)
            }
        }
        // Premultiplied BGRA. Count only ink, including extra pixels and missing dashes.
        var error = 0, ink = 0, outliers = 0
        for i in stride(from: 0, to: gpu.count, by: 4) {
            if overTerrain {
                if pixels[i] == 255 && pixels[i + 1] == 0 && pixels[i + 2] == 0 &&
                    gpu[i] == 255 && gpu[i + 1] == 0 && gpu[i + 2] == 0 && gpu[i + 3] == 255 { continue }
            } else if gpu[i + 3] == 0 && pixels[i + 3] == 0 { continue }
            ink += 1
            var worst = 0
            for j in i..<(i + 4) {
                let delta = abs(Int(pixels[j]) - Int(gpu[j]))
                error += delta
                worst = max(worst, delta)
            }
            if worst > 80 { outliers += 1 }
        }
        #expect(ink > 1000)
        #expect(error < ink * 4 * 16)
        #expect(outliers * 100 < ink * 4)
    }
}
