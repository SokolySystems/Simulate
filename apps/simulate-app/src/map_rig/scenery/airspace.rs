//! Resolve the staged iPad archive beside the browser app for its active AIRAC window.

use serde_json::{Value, json};
use sim_navigate::trial::parse_utc;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
pub(super) fn bundled_source() -> Option<Value> {
    let text = include_str!(concat!(env!("OUT_DIR"), "/airspace.json"));
    let base = web_sys::window()?.location().href().ok()?;
    let dir = web_sys::Url::new_with_base(".", &base).ok()?.href();
    active_source(text, &dir, js_sys::Date::now() / 1000.0)
}

fn active_source(manifest: &str, directory: &str, now: f64) -> Option<Value> {
    let data: Value = serde_json::from_str(manifest).ok()?;
    let time = |key: &str| Some(parse_utc(data.get(key)?.as_str()?).ok()?.unix_seconds());
    if !(time("effective_from_utc")?..time("effective_until_utc")?).contains(&now) {
        return None;
    }
    let pack = data.get("airspace_pmtiles")?;
    let hash = pack.get("sha256_hex")?.as_str()?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(json!({
        "type":"vector",
        "tiles":[format!("pmtiles://{directory}airspace-{hash}.pmtiles/{{z}}/{{x}}/{{y}}")],
        "minzoom":pack.get("min_zoom")?.as_u64()?,
        "maxzoom":pack.get("max_zoom")?.as_u64()?,
        "bounds":pack.get("bounds")?,
    }))
}
