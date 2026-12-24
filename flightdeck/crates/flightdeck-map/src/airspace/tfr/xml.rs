//! FAA merged boundaries and vertical limits. A missing graphic is never a circle at a city.

use super::schedule::{Schedule, schedules};
use flightbag_core::{AltitudeDatum, VerticalLimit};
use roxmltree::{Document, Node, ParsingOptions};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(remote = "AltitudeDatum")]
enum Datum {
    Surface,
    Agl,
    Msl,
    FlightLevel,
    Unlimited,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "VerticalLimit")]
struct Limit {
    #[serde(with = "Datum")]
    datum: AltitudeDatum,
    value_ft: i32,
    exclusive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Area {
    pub location: String,
    pub label: String,
    #[serde(with = "Limit")]
    pub lower: VerticalLimit,
    #[serde(with = "Limit")]
    pub upper: VerticalLimit,
    pub ring: Vec<[f64; 2]>,
    pub schedules: Option<Vec<Schedule>>,
}

pub(super) fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|n| n.has_tag_name(name))
}

pub(super) fn field<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name)?.text().map(str::trim)
}

pub(super) fn areas(xml: &str, id: &str) -> Option<Vec<Area>> {
    if xml.len() > 2_000_000 {
        return None;
    }
    let options = ParsingOptions {
        nodes_limit: 100_000,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(xml, options).ok()?;
    let group = child(doc.root_element(), "Group")?;
    let notice = child(child(group, "Add")?, "Not")?;
    let uid = child(notice, "NotUid")?;
    let year: u16 = field(uid, "dateIndexYear")?.parse().ok()?;
    let sequence: u16 = field(uid, "noSeqNo")?.parse().ok()?;
    if field(uid, "txtNameAcctFac")? != "FDC" || format!("{}/{sequence:04}", year % 10) != id {
        return None;
    }
    let place = child(notice, "AffLocGroup")
        .and_then(|n| field(n, "txtNameCity"))
        .unwrap_or("FAA");
    // An omitted area can be an exception to a larger one. A partial drawing
    // cannot stand in for the full restriction or supersede a briefing item.
    let areas = child(notice, "TfrNot")?
        .children()
        .filter(|n| n.has_tag_name("TFRAreaGroup"))
        .map(|group| area(notice, group, place))
        .collect::<Option<Vec<_>>>();
    Some(areas.unwrap_or_default())
}

fn area(notice: Node<'_, '_>, group: Node<'_, '_>, location: &str) -> Option<Area> {
    let bounds = child(group, "aseTFRArea")?;
    let lower = limit(bounds, false)?;
    let upper = limit(bounds, true)?;
    if upper.datum == AltitudeDatum::Surface
        || (upper.datum == lower.datum
            || matches!(lower.datum, AltitudeDatum::Surface | AltitudeDatum::Agl)
                && matches!(upper.datum, AltitudeDatum::Surface | AltitudeDatum::Agl))
            && lower.value_ft >= upper.value_ft
    {
        return None;
    }
    let mut merged = group.children().filter(|n| n.has_tag_name("abdMergedArea"));
    let ring = polygon(merged.next()?)?;
    if merged.next().is_some() {
        return None;
    }
    Some(Area {
        location: location.to_owned(),
        label: field(bounds, "txtName").unwrap_or_default().to_owned(),
        lower,
        upper,
        ring,
        schedules: schedules(notice, bounds),
    })
}

fn limit(area: Node<'_, '_>, upper: bool) -> Option<VerticalLimit> {
    let side = if upper { "Upper" } else { "Lower" };
    let value = |key: &str| field(area, &format!("{key}{side}"));
    let reference = value("codeDistVer")?;
    let amount = value("valDistVer");
    let exclusive = match value("codeExclVer") {
        Some("EXCLUDE") => true,
        Some("INCLUDE") | None => false,
        _ => return None,
    };
    if upper
        && (matches!(reference, "UNL" | "UNLTD" | "UNLIMITED")
            || matches!(amount, Some("UNL" | "UNLTD" | "UNLIMITED")))
    {
        return Some(VerticalLimit::unlimited(0));
    }
    let number: i32 = amount?.parse().ok()?;
    let limit = match (value("uomDistVer")?, reference) {
        // XNOTAM uses ALT for both pressure levels and heights in feet MSL.
        ("FL", "ALT" | "HEI" | "STD") if (1..=999).contains(&number) => {
            VerticalLimit::flight_level(u16::try_from(number).ok()?)
        }
        ("FT", "HEI") if number >= 0 => VerticalLimit::agl_ft(number),
        ("FT", "ALT") => VerticalLimit::msl_ft(number),
        _ => return None,
    };
    Some(limit.with_exclusive(exclusive))
}

fn polygon(merged: Node<'_, '_>) -> Option<Vec<[f64; 2]>> {
    // The FAA has already merged arcs and exclusions. Skipping a bad vertex
    // would join unrelated boundaries with an invented chord.
    let mut ring: Vec<_> = merged
        .children()
        .filter(|n| n.has_tag_name("Avx"))
        .map(vertex)
        .collect::<Option<_>>()?;
    if ring.len() < 4 || ring.first() != ring.last() {
        return None;
    }
    let mut twice_area = 0.0;
    for [[x1, y1], [x2, y2]] in ring.array_windows::<2>() {
        if (x2 - x1).abs() > 180.0 {
            return None;
        }
        twice_area += x1 * y2 - x2 * y1;
    }
    if twice_area.abs() < 1e-12 {
        return None;
    }
    if twice_area < 0.0 {
        ring.reverse();
    }
    Some(ring)
}

fn vertex(node: Node<'_, '_>) -> Option<[f64; 2]> {
    if field(node, "codeType")? != "GRC" || field(node, "codeDatum")? != "WGE" {
        return None;
    }
    let lon = ordinate(field(node, "geoLong")?, 'E', 'W', 180.0)?;
    let lat = ordinate(field(node, "geoLat")?, 'N', 'S', 90.0)?;
    Some([lon, lat])
}

fn ordinate(value: &str, positive: char, negative: char, max: f64) -> Option<f64> {
    let (raw, sign) = if let Some(raw) = value.strip_suffix(positive) {
        (raw, 1.0)
    } else {
        (value.strip_suffix(negative)?, -1.0)
    };
    let magnitude = raw.parse::<f64>().ok()?;
    (0.0..=max).contains(&magnitude).then_some(sign * magnitude)
}
