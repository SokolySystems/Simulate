use super::*;

#[test]
fn only_active_cycle_has_a_pmtiles_template() {
    let hash = "a".repeat(64);
    let manifest = json!({
        "effective_from_utc":"2026-11-26T09:01:00Z","effective_until_utc":"2026-12-24T09:01:00Z",
        "airspace_pmtiles":{"sha256_hex":hash,"min_zoom":2,"max_zoom":10,"bounds":[-180,-14,180,82]}
    })
    .to_string();
    let source = |time| active_source(&manifest, "https://example.com/efb/", time);
    let from = parse_utc("2026-11-26T09:01:00Z").unwrap().unix_seconds();
    let until = parse_utc("2026-12-24T09:01:00Z").unwrap().unix_seconds();
    assert!(source(from - 1.).is_none());
    let live = source(from).unwrap();
    assert_eq!(
        live["tiles"][0],
        format!("pmtiles://https://example.com/efb/airspace-{hash}.pmtiles/{{z}}/{{x}}/{{y}}")
    );
    assert_eq!(live["maxzoom"], 10);
    assert!(source(until).is_none());
    assert!(active_source("null", "https://example.com/", from).is_none());
}
