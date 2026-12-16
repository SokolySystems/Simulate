use super::*;

#[test]
fn parses_externally_tagged_surface_closure_from_readme_fixture() -> Result<(), NmsMirrorError> {
    let json = r#"{
        "surface_closure": {
            "id": "EWR 12/045",
            "facility": "KEWR",
            "element": { "runway": "04L/22R" },
            "status": "closed",
            "valid": { "from_unix_s": 1797393600, "until_unix_s": 1797458400 },
            "cancelled": false
        }
    }"#;
    let NmsWorldNotice::SurfaceClosure(notice) = parse_world_notice_json(json)? else {
        return Err(NmsMirrorError::MissingOrInvalidField("surface_closure"));
    };
    assert_eq!(notice.id, NoticeId::parse("EWR 12/045")?);
    assert_eq!(notice.facility, FacilityKey::parse("KEWR")?);
    assert_eq!(
        notice.element,
        SurfaceElement::Runway(RunwayKey::parse("04L/22R")?)
    );
    assert_eq!(notice.status, ClosureStatus::Closed);
    assert_eq!(
        notice.valid.from,
        DecimalYear::from_unix_seconds(1_797_393_600)
    );
    assert_eq!(
        notice.valid.until,
        DecimalYear::from_unix_seconds(1_797_458_400)
    );
    assert!(!notice.cancelled);
    Ok(())
}

#[test]
fn parses_externally_tagged_sua_activation_and_airspace_keys() -> Result<(), NmsMirrorError> {
    let item_json = r#"{
        "notam_id": "!FDC 4/1234",
        "affected_airspace_key": "WALKER LO MOA",
        "world_notice": {
            "sua_activation": {
                "id": "FDC 4/1234",
                "airspace": "WALKER LO MOA",
                "kind": "moa",
                "vertical": { "floor": "surface", "ceiling": { "flight_level": 180 } },
                "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700003600 },
                "cancelled": false
            }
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
fn parses_tfr_circle_and_polygon_and_rejects_untagged_or_inverted() -> Result<(), NmsMirrorError> {
    let circle_json = r#"{
        "tfr": {
            "id": "FDC 9/9001",
            "kind": "vip",
            "lateral": {
                "circle": {
                    "latitude_deg": 40.6895,
                    "longitude_deg": -74.1745,
                    "radius_m": 5556.0
                }
            },
            "vertical": {
                "floor": "surface",
                "ceiling": { "geometric_msl": 914.4 }
            },
            "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700010800 },
            "cancelled": false
        }
    }"#;
    let NmsWorldNotice::Tfr(tfr) = parse_world_notice_json(circle_json)? else {
        return Err(NmsMirrorError::MissingOrInvalidField("tfr"));
    };
    assert_eq!(tfr.id, NoticeId::parse("FDC 9/9001")?);
    assert_eq!(tfr.kind, TfrKind::Vip);
    assert_eq!(
        tfr.lateral,
        LateralShape::Circle {
            center: GeodeticPosition::wgs84(40.6895, -74.1745, 0.0),
            radius_m: 5556.0,
        }
    );
    assert!(tfr.provenance.is_none());

    let poly_json = r#"{
        "tfr": {
            "id": "FDC 9/9003",
            "kind": "security_defense",
            "lateral": {
                "polygon": {
                    "vertices": [[40.6, -74.2], [40.7, -74.2], [40.7, -74.1]]
                }
            },
            "vertical": { "floor": "surface", "ceiling": { "flight_level": 999 } },
            "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700010800 },
            "cancelled": false
        }
    }"#;
    let NmsWorldNotice::Tfr(poly) = parse_world_notice_json(poly_json)? else {
        return Err(NmsMirrorError::MissingOrInvalidField("tfr"));
    };
    assert_eq!(poly.kind, TfrKind::SecurityDefense);
    assert!(matches!(poly.lateral, LateralShape::Polygon { ref vertices } if vertices.len() == 3));
    Ok(())
}

#[test]
fn rejects_untagged_world_notice_and_inverted_validity() {
    let untagged = r#"{
        "id": "EWR 12/045",
        "facility": "KEWR",
        "element": "aerodrome",
        "status": "closed",
        "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700010800 }
    }"#;
    assert_eq!(
        parse_world_notice_json(untagged),
        Err(NmsMirrorError::MissingOrInvalidField("notice_variant"))
    );

    let inverted = r#"{
        "surface_closure": {
            "id": "FDC 9/9002",
            "facility": "KJFK",
            "element": "aerodrome",
            "status": "restricted",
            "valid": { "from_unix_s": 1700010800, "until_unix_s": 1700000000 }
        }
    }"#;
    assert_eq!(
        parse_world_notice_json(inverted),
        Err(NmsMirrorError::InvalidValidityWindow)
    );
}
