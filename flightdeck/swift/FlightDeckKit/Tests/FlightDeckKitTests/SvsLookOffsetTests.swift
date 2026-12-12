import Testing
import FlightDeckKit

@Suite("Screen glance")
struct SvsLookOffsetTests {
    @Test @MainActor
    func dragSupersedesPendingReturn() throws {
        #expect(FlightDeckController.glanceHold == .seconds(3))
        var look = SvsLookOffset()
        look.beginLook()
        look.dragLook(dx: 1000, dy: -500)
        #expect(look.yawDeg == 170 && look.pitchDeg == 35)
        look.endLook(temporary: true, cancelled: false)
        let first = try #require(look.releasedAt)
        look.beginLook()
        look.dragLook(dx: -40, dy: 10)
        look.returnIfCurrent(first)
        #expect(look.isNonDefault && look.releasedAt == nil)
        look.endLook(temporary: true, cancelled: false)
        let last = try #require(look.releasedAt)
        look.returnIfCurrent(last)
        #expect(look == SvsLookOffset())
    }

    @Test
    func cancellationAndPersistentLook() {
        var look = SvsLookOffset()
        look.beginLook()
        look.dragLook(dx: 60, dy: 50)
        look.endLook(temporary: true, cancelled: true)
        #expect(look == SvsLookOffset())
        for auto in [true, false] {
            look.automaticReturn = auto
            look.beginLook()
            look.dragLook(dx: 100, dy: 0)
            look.endLook(temporary: !auto, cancelled: false)
            #expect(look.isNonDefault && look.releasedAt == nil)
            look.reset()
            #expect(!look.isNonDefault && look.automaticReturn == auto)
        }
    }
}
