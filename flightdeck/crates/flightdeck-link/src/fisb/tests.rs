use super::dlac::encode_dlac_text;
use super::{FisBDecodedEvent, FisBUplinkDecoder};
use crate::gdl90::{Gdl90Decoder, Gdl90Message, encode_uat_uplink_frame};

fn build_unsegmented_apdu(product_id: u16, hour: u8, min: u8, payload: &[u8]) -> Vec<u8> {
    let mut apdu = Vec::with_capacity(4 + payload.len());
    apdu.push(((product_id >> 6) & 0x1f) as u8);
    apdu.push((((product_id & 0x3f) << 2) & 0xfc) as u8); // S=0, fmt=0
    let b2 = (u32::from(hour) << 2) | (u32::from(min) >> 4);
    let b3 = (u32::from(min) & 0x0f) << 4;
    apdu.push(b2 as u8);
    apdu.push(b3 as u8);
    apdu.extend_from_slice(payload);
    apdu
}

fn build_uplink_432(apdus: &[&[u8]]) -> Vec<u8> {
    let mut uplink = vec![0_u8; 432];
    uplink[6] = 0x20; // app_data_valid = true
    let mut off = 8_usize;
    for apdu in apdus {
        let len = apdu.len();
        uplink[off] = (len >> 1) as u8;
        uplink[off + 1] = ((len & 1) << 7) as u8; // frame_type = 0 (FIS-B)
        uplink[off + 2..off + 2 + len].copy_from_slice(apdu);
        off += 2 + len;
    }
    uplink
}

#[test]
fn gdl90_0x07_roundtrips_into_fisb_413_metar() {
    let dlac = encode_dlac_text("METAR KJFK 141851Z 31014G22KT 10SM FEW050 08/M04 A3012\x1e");
    let apdu = build_unsegmented_apdu(413, 18, 55, &dlac);
    let uplink = build_uplink_432(&[&apdu]);
    let framed = encode_uat_uplink_frame(&uplink);

    let mut gdl = Gdl90Decoder::new();
    let msgs = gdl.ingest(&framed);
    assert_eq!(msgs.len(), 1);
    let Gdl90Message::UatUplink(raw_uplink) = &msgs[0] else {
        panic!("expected UatUplink");
    };
    let mut fisb = FisBUplinkDecoder::new();
    let events = fisb.ingest_uplink(raw_uplink);
    assert_eq!(events.len(), 1);
    let FisBDecodedEvent::TextReports {
        product_id,
        reports,
        ..
    } = &events[0]
    else {
        panic!("expected TextReports");
    };
    assert_eq!(*product_id, 413);
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].report_type.as_deref(), Some("METAR"));
    assert_eq!(reports[0].location.as_deref(), Some("KJFK"));
    assert_eq!(reports[0].issue_time.as_deref(), Some("141851Z"));
    assert!(reports[0].text.contains("31014G22KT"));
}
