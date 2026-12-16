//! Neatline graticule tick linear regression solver for `APD` charts.

use std::collections::BTreeMap;

use super::models::{ApdGraticuleSolveInput, GeorefRegistration, GraticuleTickSample};

fn fit_linear_1d(samples: &[GraticuleTickSample]) -> Option<(f64, f64)> {
    let mut by_value: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    for s in samples {
        if !s.pos.is_finite() || !s.deg.is_finite() {
            continue;
        }
        let bucket = (s.deg * 6_000.0).round() as i64;
        by_value.entry(bucket).or_default().push(s.pos);
    }
    if by_value.len() < 2 {
        return None;
    }
    let mut pts = Vec::with_capacity(by_value.len());
    for (bucket, mut positions) in by_value {
        positions.sort_by(f64::total_cmp);
        let med = positions.get(positions.len() / 2).copied()?;
        pts.push((med, bucket as f64 / 6_000.0));
    }
    let n = pts.len() as f64;
    let mean_x = pts.iter().map(|(x, _)| *x).sum::<f64>() / n;
    let mean_y = pts.iter().map(|(_, y)| *y).sum::<f64>() / n;
    let (mut num, mut den) = (0.0, 0.0);
    for &(x, y) in &pts {
        num += (x - mean_x) * (y - mean_y);
        den += (x - mean_x) * (x - mean_x);
    }
    if den <= 200.0 {
        return None;
    }
    let slope = num / den;
    let intercept = mean_y - slope * mean_x;
    (slope.is_finite() && intercept.is_finite()).then_some((intercept, slope))
}

/// Solves `APD` corner registration from latitude/longitude neatline graticule ticks.
#[must_use]
pub fn solve_apd_from_graticule(input: &ApdGraticuleSolveInput) -> Option<GeorefRegistration> {
    let (lat_intercept, lat_slope) = fit_linear_1d(&input.lat_ticks)?;
    let (lon_intercept, lon_slope) = fit_linear_1d(&input.lon_ticks)?;
    if lat_slope <= 1e-6 || lon_slope <= 1e-6 {
        return None;
    }
    let (mid_x, mid_y) = input.media_box.midpoint();
    let mid_lat = lat_intercept + lat_slope * mid_y;
    let cos_lat = mid_lat.to_radians().cos().max(0.15);
    let m_per_pt_y = lat_slope * 111_132.0;
    let m_per_pt_x = lon_slope * 111_320.0 * cos_lat;
    let ratio = m_per_pt_x / m_per_pt_y.max(1e-6);
    if !(0.85..=1.18).contains(&ratio) || !(1.5..=45.0).contains(&m_per_pt_y) {
        return None;
    }

    let lon_at = |x: f64| lon_intercept + lon_slope * x;
    let lat_at = |y: f64| lat_intercept + lat_slope * y;
    let x0 = input.media_box.x_min;
    let x1 = input.media_box.x_max;
    let y0 = input.media_box.y_min;
    let y1 = input.media_box.y_max;
    Some(GeorefRegistration {
        corners_lon_lat: [
            lon_at(x0),
            lat_at(y1),
            lon_at(x1),
            lat_at(y1),
            lon_at(x1),
            lat_at(y0),
            lon_at(x0),
            lat_at(y0),
        ],
        center_latitude_deg: lat_at(mid_y),
        center_longitude_deg: lon_at(mid_x),
        viewport_box: input.media_box,
    })
}
