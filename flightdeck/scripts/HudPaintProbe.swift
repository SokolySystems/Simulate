// Standalone macOS benchmark. Feed the output of the flightdeck-core hud_probe example on stdin.
import Foundation
import IndicateAppleDisplay
import QuartzCore

private struct Atlas: GlyphAtlas {
    var cellWidth = 0
    var cellHeight = 0
    var advance = 0
    var glyphs = [UInt32: [UInt8]]()
    func rows(for scalar: UInt32) -> [UInt8]? { glyphs[scalar] }
}

@main
struct HudPaintProbe {
    @MainActor
    static func main() async throws {
        var scenes = [[UInt8]]()
        for _ in 0..<2 {
            guard let line = readLine() else { throw CocoaError(.fileReadCorruptFile) }
            scenes.append(try JSONDecoder().decode([UInt8].self, from: Data(line.utf8)))
        }
        var atlas = Atlas()
        while let line = readLine(), let bracket = line.firstIndex(of: "[") {
            let fields = line[..<bracket].split(separator: " ").compactMap { Int($0) }
            guard fields.count == 4 else { throw CocoaError(.fileReadCorruptFile) }
            atlas.cellWidth = fields[0]
            atlas.cellHeight = fields[1]
            atlas.advance = fields[2]
            atlas.glyphs[UInt32(fields[3])] = try JSONDecoder().decode([UInt8].self, from: Data(line[bracket...].utf8))
        }
        let size = CGSize(width: 1280, height: 960)
        for scene in scenes {
            let requirements = PanelRequirements(
                id: "hud", title: "HUD", criticalLayers: [], frameMin: size, frameMax: size, canonicalFrame: size
            )
            let display = PanelDisplay(
                requirements: requirements,
                producer: ClosureSceneProducer { _ in SceneFrame(bytes: scene, generation: 1) },
                atlas: atlas, background: nil
            )
            for (width, height) in [(2000, 1400), (2732, 2048)] {
                var times = [Double]()
                for n in 0..<65 {
                    let start = CACurrentMediaTime()
                    let result = display.renderBlocking(pixelWidth: width, pixelHeight: height, nowMs: start * 1000)
                    guard !result.showingFailure, result.image != nil else { throw CocoaError(.fileReadCorruptFile) }
                    if n >= 5 { times.append((CACurrentMediaTime() - start) * 1000) }
                }
                times.sort()
                print(scene.count, width, height, "median, p95 ms", times[30], times[56])
            }
            // Pad the producer by 1.5 ticks. Total work also includes paint.
            let slow = PanelDisplay(
                requirements: requirements,
                producer: ClosureSceneProducer { _ in
                    Thread.sleep(forTimeInterval: 0.025)
                    return SceneFrame(bytes: scene, generation: 1)
                }, atlas: atlas, background: nil
            )
            let worker = PanelRenderWorker(display: slow)
            let start = CACurrentMediaTime()
            for tick in 0..<120 {
                worker.submit(pixelWidth: 2000, pixelHeight: 1400, nowMs: CACurrentMediaTime() * 1000) { _ in }
                try await Task.sleep(for: .seconds(max(0, start + Double(tick + 1) / 60 - CACurrentMediaTime())))
            }
            print("2s steady state", worker.snapshot.counters)
            worker.invalidate()
        }
        // Exact fractional simulation in half-ticks. Completion before a simultaneous submit.
        for duration in [2, 3] {
            var accepted = 0
            for end in stride(from: duration, through: 1200, by: duration) {
                if (end - duration) / 2 == (end - 1) / 2 { accepted += 1 }
            }
            print(Double(duration) / 2, "ticks", accepted, "current results in 10 s")
        }
    }
}
