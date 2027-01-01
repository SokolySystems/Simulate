import Foundation
import Testing
@testable import FlightDeckKit

@MainActor
@Suite("HUD altimeter")
struct AltimetryTests {
    @Test("A dial action updates the full frame, and a new session has no selection")
    func dialAndRelaunch() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        let pressure = Data([1, 12, 0, 12, 0, 34, 0, 0, 0, 128, 59, 69])
        _ = controller.ingestConnextBytes(pressure, nowMs: 1_000)
        _ = controller.stepPadFrame(nowMs: 1_000)
        #expect(controller.hudAltimetry?.setting == nil)
        #expect(controller.dialAltimeter(.inches, value: 3012, nowMs: 1_100))
        let frame = try #require(controller.hudAltimetry)
        #expect(frame.reference == .baro)
        #expect(frame.setting?.inHg == 30.12)
        let feet = try #require(frame.feet)
        #expect(abs(feet - 3183) <= 1)
        #expect(controller.dialAltimeter(.standard, nowMs: 1_110))
        #expect(controller.hudAltimetry?.reference == .standard)
        #expect(controller.hudAltimetry?.feet == 3000)
        let second = FlightDeckController(body: .earthWgs84Egm96)
        _ = second.stepPadFrame(nowMs: 1_200)
        #expect(second.hudAltimetry?.setting == nil)
    }

    @Test("Use GPS clears the selection in the cockpit and recorder")
    func useGps() throws {
        let controller = FlightDeckController(body: .earthWgs84Egm96)
        #expect(controller.dialAltimeter(.hectopascals, value: 1020, nowMs: 1000))
        let selected = try #require(controller.hudAltimetry?.setting)
        #expect(selected.hpa == 1020)
        #expect(controller.dialAltimeter(.useGps, nowMs: 1100))
        let frame = try #require(controller.hudAltimetry)
        #expect(frame.reference == .msl)
        #expect(frame.setting == nil)
        var state = ConnextRecordingState()
        state.observeAltimetry(frame, cabin: nil)
        #expect(!state.json().contains("baro_setting_hpa"))
        #expect(!state.json().contains("baro_standard"))
    }

    @Test("The unit survives a round trip and applies to every pressure row and Use")
    func pressureUnits() throws {
        let data = Data(#"{"class":"MSL","source":"gps","reports":[],"station":{"id":"KSMQ","observed":100,"distance_nm":1,"in_hg":30.12,"hpa":1020},"field":{"id":"KSMQ","elevation_ft":100,"in_hg":29.92,"hpa":1013.25},"dial":{"in_hg":30.12,"hpa":1019.98,"standard":false},"offer_std":false}"#.utf8)
        let frame = try #require(HudAltimetry.decode(data))
        let station = try #require(frame.station)
        let field = try #require(frame.field)
        for unit in [AltimeterUnit.inHg, .hpa] {
            let restored = try #require(AltimeterUnit(rawValue: unit.rawValue))
            let metric = unit == .hpa
            #expect(restored.text(station) == (metric ? "1020 hPa" : "30.12 inHg"))
            #expect(restored.text(field) == (metric ? "1013 hPa" : "29.92 inHg"))
            #expect(restored.text(frame.dial) == restored.text(station))
            let command = try #require(restored.accept(station))
            #expect(command.action == (metric ? .hectopascals : .inches))
            #expect(command.value == (metric ? 1020 : 3012))
        }
    }

    @Test("An unfamiliar reference never reuses the previous altitude")
    func unknownReference() {
        let bytes = Data(#"{"class":"FUTURE","source":"gps","reports":[],"feet":3000,"dial":{"in_hg":29.92,"hpa":1013.2,"standard":false},"offer_std":false}"#.utf8)
        #expect(HudAltimetry.decode(bytes) == nil)
    }

    @Test("Receiver comparisons require a known finding")
    func receiverDetails() throws {
        var status = PanelAndSurveillanceStatus()
        status.readAltimetry(["cabin": ["behaviour": "Pressurized", "finding": "CabinLeak", "differential_psi": 5.1] as [String: Any]])
        let details = try #require(status.cabin)
        #expect(details.finding == .cabinLeak)
        #expect(details.differentialPsi == 5.1)
        status.readAltimetry(["cabin": ["behaviour": "Outside", "finding": "NewKind"]])
        #expect(status.cabin == nil)
        status.readAltimetry(["cabin": ["behaviour": "Unknown"]])
        #expect(status.cabin?.finding == nil)
        status.readAltimetry([:])
        #expect(status.cabin == nil)
    }

    @Test("The recorder keeps the exact dial, clears it and records a silent finding")
    func recordedSelection() throws {
        let bytes = Data(#"{"class":"BARO","source":"panel","reports":[],"feet":3183,"setting":{"in_hg":30.12,"hpa":1019.98,"standard":false},"dial":{"in_hg":30.12,"hpa":1019.98,"standard":false},"offer_std":false}"#.utf8)
        let tape = try #require(HudAltimetry.decode(bytes))
        let cabin = try JSONDecoder().decode(CabinDetails.self, from: Data(#"{"behaviour":"Outside","finding":"Vent","delta_ft":-70}"#.utf8))
        var state = ConnextRecordingState()
        state.observeAltimetry(tape, cabin: cabin)
        #expect(state.json().contains(#""baro_setting_hpa":1019.98"#))
        #expect(state.json().contains(#""cabin_finding":"Vent""#))
        state.observeAltimetry(nil, cabin: nil)
        #expect(!state.json().contains("baro_setting_hpa"))
        #expect(!state.json().contains("cabin_finding"))
    }
}

@MainActor
@Suite("Altitude in the dock")
struct DockAltitudeTests {
    private let observation = #"{"class":"BARO","source":"device","feet":3183,"setting":{"in_hg":30.12,"hpa":1019.98,"standard":false},"notice":"panelLost","dial":{"in_hg":30.12,"hpa":1019.98,"standard":false},"offer_std":false,"reports":[{"id":"AAA","observed":100,"distance_nm":1,"in_hg":30.12,"hpa":1020,"token":12,"age_minutes":5,"in_use":true}]}"#

    @Test("The dock names device pressure and speaks the same advisory as the dial")
    func deviceAndPanel() throws {
        let tape = try #require(HudAltimetry.decode(Data(observation.utf8)))
        #expect(tape.altitudeLabel(unit: .inHg, device: "iPhone") == "Baro 30.12 iPhone")
        #expect(tape.note(device: "iPad") == "Panel altitude lost, using iPad")
        #expect(tape.notice?.acknowledgement == .acknowledgeLoss)
        let panel = observation.replacingOccurrences(of: "device", with: "panel")
            .replacingOccurrences(of: "panelLost", with: "pressureDifference")
            .replacingOccurrences(of: #""feet":3183"#, with: #""feet":3183,"difference_ft":240"#)
        let installed = try #require(HudAltimetry.decode(Data(panel.utf8)))
        #expect(installed.altitudeLabel(unit: .inHg, device: "iPad") == "Baro 30.12")
        #expect(installed.note(device: "iPhone") == "Panel and iPhone altitude differ by 240 ft. Check altimeter and static system.")
        #expect(installed.notice?.acknowledgement == .acknowledgeDifference)
        let airborne = panel.replacingOccurrences(of: #""difference_ft":240"#, with: #""difference_ft":350,"offset_change":true"#)
        let shift = try #require(HudAltimetry.decode(Data(airborne.utf8)))
        #expect(shift.note(device: "iPad") == "Panel and iPad altitude difference changed by 350 ft. Check altimeter and static system.")
    }

    @Test("STD and GPS labels follow the reference, even with a local setting retained")
    func references() throws {
        let standard = observation.replacingOccurrences(of: "BARO", with: "STD")
            .replacingOccurrences(of: "false", with: "true")
        let tape = try #require(HudAltimetry.decode(Data(standard.utf8)))
        #expect(tape.altitudeLabel(unit: .inHg, device: "iPad") == "STD iPad")
        let gps = observation.replacingOccurrences(of: "BARO", with: "MSL")
            .replacingOccurrences(of: "device", with: "gps")
            .replacingOccurrences(of: "panelLost", with: "Cabin pressure differs from outside, showing GPS")
        let fallback = try #require(HudAltimetry.decode(Data(gps.utf8)))
        #expect(fallback.altitudeLabel(unit: .inHg, device: "iPad") == "GPS altitude")
        #expect(fallback.notice?.acknowledgement?.rawValue == 11)
        let missing = gps.replacingOccurrences(of: "showing GPS", with: "GPS unavailable")
            .replacingOccurrences(of: #""feet":3183"#, with: #""feet":null"#)
        let blank = try #require(HudAltimetry.decode(Data(missing.utf8)))
        #expect(blank.feet == nil)
        #expect(blank.altitudeLabel(unit: .inHg, device: "iPhone") == "GPS altitude")
        #expect(blank.notice?.acknowledgement?.rawValue == 12)
        #expect(HudAltimetry.Notice.check.acknowledgement == nil)
    }

    @Test("A report tap uses the exact observation shown in either unit")
    func stationTap() throws {
        let tape = try #require(HudAltimetry.decode(Data(observation.utf8)))
        let station = try #require(tape.reports.first)
        #expect(station.inUse == true)
        #expect(station.ageMinutes == 5)
        #expect(AltimeterUnit.hpa.accept(station)?.action == .reportHpa)
        #expect(AltimeterUnit.inHg.accept(station)?.action == .reportInches)
        #expect(AltimeterUnit.inHg.accept(station)?.value == 12)
    }

    @Test("Missing, unknown and inconsistent origins fail closed")
    func unknownSource() {
        for source in ["unknown", "gps"] {
            let bad = observation.replacingOccurrences(of: "device", with: source)
            #expect(HudAltimetry.decode(Data(bad.utf8)) == nil)
        }
        let missing = observation.replacingOccurrences(of: #""source":"device","#, with: "")
        #expect(HudAltimetry.decode(Data(missing.utf8)) == nil)
    }

    @Test("Only the source and diagnostic flags accompany the existing pilot setting")
    func recording() throws {
        let tape = try #require(HudAltimetry.decode(Data(observation.utf8)))
        var state = ConnextRecordingState()
        state.observeAltimetry(tape, cabin: nil)
        #expect(state.altitude_source == "device")
        #expect(!state.json().contains("3183"))
        #expect(!state.json().contains("panel_ft"))
    }
}
