use super::*;

#[test]
fn parses_surface_closure_mirror_without_leading_bang() -> Result<(), NmsMirrorError> {
    let json = r#"{
        "id": "KEWR 04/101",
        "facility": "KEWR",
        "element": { "runway": "04L/22R" },
        "status": "closed",
        "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700086400 },
        "cancelled": false
    }"#;
    let NmsWorldNotice::SurfaceClosure(notice) = parse_world_notice_json(json)? else {
        return Err(NmsMirrorError::MissingOrInvalidField("surface_closure"));
    };
    assert_eq!(notice.id, NoticeId::parse("KEWR 04/101")?);
    assert_eq!(notice.facility, FacilityKey::parse("KEWR")?);
    assert_eq!(
        notice.element,
        SurfaceElement::Runway(RunwayKey::parse("04L/22R")?)
    );
    assert_eq!(notice.status, ClosureStatus::Closed);
    assert_eq!(
        notice.valid.from,
        DecimalYear::from_unix_seconds(1_700_000_000)
    );
    assert_eq!(
        notice.valid.until,
        DecimalYear::from_unix_seconds(1_700_086_400)
    );
    assert!(!notice.cancelled);
    Ok(())
}

#[test]
fn parses_sua_activation_and_airspace_key_forms() -> Result<(), NmsMirrorError> {
    let item_json = r#"{
        "notam_id": "!FDC 4/1234",
        "affected_airspace_key": "WALKER LO MOA",
        "world_notice": {
            "id": "FDC 4/1234",
            "airspace": "WALKER LO MOA",
            "kind": "moa",
            "vertical": { "floor": "surface", "ceiling": { "flight_level": 180 } },
            "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700003600 },
            "cancelled": false
        }
    }"#;
    let item: NmsNotamItemMirror =
        serde_json::from_str(item_json).map_err(|_| NmsMirrorError::InvalidJson)?;
    let (key, notice) = parse_notam_item_mirror(&item)?;
    assert_eq!(key, Some(AirspaceKey::parse("WALKER LO MOA")?));
    let Some(NmsWorldNotice::SuaActivation(sua)) = notice else {
        return Err(NmsMirrorError::MissingOrInvalidField("sua_activation"));
    };
    assert_eq!(sua.id, NoticeId::parse("FDC 4/1234")?);
    assert_eq!(sua.airspace, AirspaceKey::parse("WALKER LO MOA")?);
    assert_eq!(sua.kind, SuaKind::Moa);
    assert_eq!(sua.vertical.floor, NoticeAltitude::Surface);
    assert_eq!(sua.vertical.ceiling, NoticeAltitude::FlightLevel(180));
    assert_eq!(
        parse_airspace_key_or_alias("MOA_WALKER_LO")?,
        AirspaceKey::parse("WALKER LO MOA")?
    );
    assert_eq!(
        parse_airspace_key_or_alias("R-4006")?,
        AirspaceKey::parse("R-4006")?
    );
    Ok(())
}

#[test]
fn parses_tfr_circle_and_rejects_inverted_validity() -> Result<(), NmsMirrorError> {
    let json = r#"{
        "id": "FDC 9/9001",
        "kind": "vip",
        "lateral": {
            "circle": {
                "center": { "lat": 40.6895, "lon": -74.1745, "alt_m": 0.0 },
                "radius_m": 5556.0
            }
        },
        "vertical": {
            "floor": "surface",
            "ceiling": { "geometric_msl": 914.4 }
        },
        "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700010800 },
        "cancelled": false
    }"#;
    let NmsWorldNotice::Tfr(tfr) = parse_world_notice_json(json)? else {
        return Err(NmsMirrorError::MissingOrInvalidField("tfr"));
    };
    assert_eq!(tfr.id, NoticeId::parse("FDC 9/9001")?);
    assert_eq!(tfr.kind, TfrKind::Vip);
    assert!(tfr.provenance.is_none());

    let inverted = r#"{
        "id": "FDC 9/9002",
        "facility": "KJFK",
        "element": "aerodrome",
        "status": "restricted",
        "valid": { "from_unix_s": 1700010800, "until_unix_s": 1700000000 }
    }"#;
    assert_eq!(
        parse_world_notice_json(inverted),
        Err(NmsMirrorError::InvalidValidityWindow)
    );
    Ok(())
}
