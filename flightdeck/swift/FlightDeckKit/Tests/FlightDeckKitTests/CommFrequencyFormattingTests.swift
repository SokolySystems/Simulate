import Foundation
import Testing
@testable import FlightDeckKit

@Suite("CommFrequencyItem ForeFlight-style formatting")
struct CommFrequencyFormattingTests {
    @Test("KCDW tower, clearance, ground, ATIS, ASOS, STAR, and UHF format cleanly")
    func kcdwFormatting() {
        let tower = CommFrequencyItem(
            role: "TWR",
            label: "Tower",
            freqMhz: "119.80",
            freqKhz: 119_800,
            callsign: "CALDWELL",
            hours: "0700-2300"
        )
        #expect(tower.bucket == .tower)
        #expect(tower.displayTitle == "Caldwell Tower")
        #expect(tower.formattedHours == "0700-2300")
        #expect(tower.formattedPhones.isEmpty)
        #expect(!tower.isUhf)

        let gnd = CommFrequencyItem(
            role: "GND",
            label: "Ground",
            freqMhz: "121.90",
            freqKhz: 121_900,
            callsign: "CALDWELL",
            hours: "0700-2300"
        )
        #expect(gnd.bucket == .ground)
        #expect(gnd.displayTitle == "Caldwell Ground")

        let clearance = CommFrequencyItem(
            role: "CLNC",
            label: "Clearance Delivery",
            freqMhz: "121.10",
            freqKhz: 121_100,
            callsign: "CALDWELL",
            hours: "0700-2300",
            remark: "Tel: 800-645-3206 · Newark Approach (when ATCT closed)"
        )
        #expect(clearance.bucket == .clearance)
        #expect(clearance.displayTitle == "Caldwell Clearance Delivery")
        #expect(clearance.formattedPhones == ["(800) 645-3206"])
        #expect(clearance.detailSubtitle == "Newark Approach (when ATCT closed)")
        #expect(clearance.formattedHours == "0700-2300")

        let asos = CommFrequencyItem(
            role: "AWOS",
            label: "AWOS / ASOS",
            freqMhz: "135.50",
            freqKhz: 135_500,
            callsign: "ASOS",
            remark: "Tel: 631-594-4523"
        )
        #expect(asos.bucket == .weather)
        #expect(asos.displayTitle == "ASOS")
        #expect(asos.formattedPhones == ["(631) 594-4523"])
        #expect(asos.detailSubtitle == nil)

        let atis = CommFrequencyItem(
            role: "ATIS",
            label: "ATIS",
            freqMhz: "135.50",
            freqKhz: 135_500,
            callsign: "CALDWELL",
            hours: "24",
            remark: "Tel: 631-594-4523"
        )
        #expect(atis.displayTitle == "ATIS")
        #expect(atis.formattedHours == nil)
        #expect(atis.formattedPhones == ["(631) 594-4523"])

        let datis = CommFrequencyItem(
            role: "ATIS",
            label: "ATIS",
            freqMhz: "134.825",
            freqKhz: 134_825,
            callsign: "NEWARK",
            sector: "D-ATIS",
            hours: "24",
            remark: "Tel: 973-824-4417"
        )
        #expect(datis.isDatis)
        #expect(datis.displayTitle == "D-ATIS")
        #expect(datis.detailSubtitle == nil)

        let apch = CommFrequencyItem(
            role: "APCH",
            label: "Approach",
            freqMhz: "132.80",
            freqKhz: 132_800,
            callsign: "NEWARK",
            sector: "JAIKE STAR"
        )
        #expect(apch.bucket == .approach)
        #expect(apch.displayTitle == "Newark Approach")
        #expect(apch.detailSubtitle == "JAIKE STAR")

        let uhf = CommFrequencyItem(
            role: "APCH",
            label: "Approach",
            freqMhz: "379.90",
            freqKhz: 379_900,
            callsign: "NEWARK",
            sector: "JAIKE STAR"
        )
        #expect(uhf.isUhf)
    }

    @Test("Non-towered phone-only clearance entry hides MHz badge and preserves GCO note")
    func phoneOnlyClearance() {
        let phoneCd = CommFrequencyItem(
            role: "CLNC",
            label: "Clearance Delivery",
            freqMhz: "",
            freqKhz: 0,
            callsign: "Newark Approach",
            sector: "Phone",
            hours: "",
            remark: "Tel: 800-645-3206 · if una via GCO"
        )
        #expect(phoneCd.bucket == .clearance)
        #expect(phoneCd.isPhoneOnly)
        #expect(phoneCd.displayFrequency == "")
        #expect(phoneCd.displayTitle == "Newark Approach")
        #expect(phoneCd.formattedPhones == ["(800) 645-3206"])
        #expect(phoneCd.detailSubtitle == "if una via GCO")
    }
}
