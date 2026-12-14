//! Opt-in host transport for the Aviation Weather Center METAR endpoint.
//! Flight simulation and rendering never block on a network request.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use sim_geo::Geodetic;
use sim_weather::{AwcMetar, AwcMetarSimExt};

pub(super) type Report = Result<AwcMetar, &'static str>;

pub(super) fn request(pos: Geodetic, now_s: i64) -> Receiver<Report> {
    let (send, recv) = channel();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let start = std::thread::Builder::new()
            .name("live-wx".into())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| "WORKER UNAVAILABLE")
                    .and_then(|rt| rt.block_on(fetch(pos, now_s)));
                drop(send.send(result));
            });
        if let Err(err) = start {
            tracing::warn!(%err, "cannot start weather worker");
        }
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        drop(send.send(fetch(pos, now_s).await));
    });
    recv
}

#[cfg(not(target_arch = "wasm32"))]
fn origin() -> Result<String, &'static str> {
    Ok("https://aviationweather.gov".to_owned())
}

#[cfg(target_arch = "wasm32")]
fn origin() -> Result<String, &'static str> {
    // AWC requires a server-side relay for browser clients. Use the same origin
    // so a deployment can restrict the proxy to this single read-only endpoint.
    web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .ok_or("NO AWC RELAY")
}

async fn fetch(pos: Geodetic, now_s: i64) -> Report {
    let builder = reqwest::Client::builder();
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder.user_agent(concat!("Simulate-flight/", env!("CARGO_PKG_VERSION")));
    let client = builder.build().map_err(|_| "NETWORK UNAVAILABLE")?;
    let base = origin()?;
    let mut nearest: Option<AwcMetar> = None;
    let mut reason = "NO RECENT STATION";
    for bbox in bounding_boxes(&pos) {
        let url = format!("{base}/api/data/metar?bbox={bbox}&format=json");
        match response(&client, &url, &pos, now_s).await {
            Ok(Some(m))
                if nearest
                    .as_ref()
                    .is_none_or(|n| m.distance_m(&pos) < n.distance_m(&pos)) =>
            {
                nearest = Some(m);
            }
            Err(err) => reason = err,
            _ => {}
        }
    }
    nearest.ok_or(reason)
}

async fn response(
    client: &reqwest::Client,
    url: &str,
    pos: &Geodetic,
    now_s: i64,
) -> Result<Option<AwcMetar>, &'static str> {
    const MAX_BYTES: usize = 1_048_576;
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|_| "NETWORK UNAVAILABLE")?;
    match resp.status().as_u16() {
        204 => return Ok(None),
        429 => return Err("AWC RATE LIMIT"),
        200 => {}
        _ => return Err("AWC UNAVAILABLE"),
    }
    if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        return Err("RESPONSE TOO LARGE");
    }
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = {
        let mut resp = resp;
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| "INCOMPLETE REPORT")? {
            if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
                return Err("RESPONSE TOO LARGE");
            }
            bytes.extend_from_slice(&chunk);
        }
        bytes
    };
    #[cfg(target_arch = "wasm32")]
    let bytes = resp.bytes().await.map_err(|_| "INCOMPLETE REPORT")?;
    if bytes.len() > MAX_BYTES {
        return Err("RESPONSE TOO LARGE");
    }
    AwcMetar::nearest_from_json(&bytes, pos, now_s).map_err(|_| "INVALID AWC RESPONSE")
}

// The API takes south, west, north, east. Round the *simulation* location
// to a tenth of a degree and split boxes that would straddle the dateline.
pub(super) fn bounding_boxes(pos: &Geodetic) -> Vec<String> {
    let lat = (pos.lat_rad.to_degrees() * 10.0).round() / 10.0;
    let lon = (pos.lon_rad.to_degrees() * 10.0).round() / 10.0;
    let south = (lat - 0.9).max(-90.0);
    let north = (lat + 0.9).min(90.0);
    let bbox = |w: f64, e: f64| format!("{south:.1},{w:.2},{north:.1},{e:.2}");
    // Bound a spherical cap of radius 0.9 degrees (90 km plus rounding).
    // A cap which reaches the pole can contain stations at any longitude.
    if north >= 90.0 || south <= -90.0 {
        return vec![bbox(-180.0, 180.0)];
    }
    let dx = (0.9_f64.to_radians().sin() / lat.to_radians().cos())
        .asin()
        .to_degrees();
    let (west, east) = (lon - dx, lon + dx);
    if west < -180.0 {
        vec![bbox(-180.0, east), bbox(west + 360.0, 180.0)]
    } else if east > 180.0 {
        vec![bbox(west, 180.0), bbox(-180.0, east - 360.0)]
    } else {
        vec![bbox(west, east)]
    }
}
