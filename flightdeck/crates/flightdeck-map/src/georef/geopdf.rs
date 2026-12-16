//! ISO 32000-1 GeoPDF `/VP` affine corner solver (`BBox`, `LPTS`, `GPTS`).

use super::models::{GeoPdfViewportInput, GeorefBox, GeorefRegistration, solve_linear_3x3};

fn fit_affine_2d(samples: &[(f64, f64, f64)]) -> Option<(f64, f64, f64)> {
    let mut ata = [[0.0_f64; 3]; 3];
    let mut atb = [0.0_f64; 3];
    for &(x, y, z) in samples {
        let row = [1.0, x, y];
        for r in 0..3 {
            let rr = row.get(r).copied().unwrap_or(0.0);
            if let Some(br) = atb.get_mut(r) {
                *br += rr * z;
            }
            if let Some(ata_r) = ata.get_mut(r) {
                for c in 0..3 {
                    let rc = row.get(c).copied().unwrap_or(0.0);
                    if let Some(cell) = ata_r.get_mut(c) {
                        *cell += rr * rc;
                    }
                }
            }
        }
    }
    solve_linear_3x3(ata, atb, 1e-12)
}

/// Solves a single ISO 32000-1 GeoPDF `/VP` dictionary into `[NW, NE, SE, SW]` `WGS-84` corners.
#[must_use]
pub fn solve_geopdf_viewport(input: &GeoPdfViewportInput) -> Option<GeorefRegistration> {
    let [bx0, by0, bx1, by1] = input.bbox;
    let x_min = bx0.min(bx1);
    let x_max = bx0.max(bx1);
    let y_min = by0.min(by1);
    let y_max = by0.max(by1);
    let width = x_max - x_min;
    let height = y_max - y_min;
    if width <= 10.0 || height <= 10.0 {
        return None;
    }

    let pair_count = (input.lpts.len() / 2).min(input.gpts.len() / 2);
    if pair_count < 3 {
        return None;
    }

    let mut lon_samples = Vec::with_capacity(pair_count);
    let mut lat_samples = Vec::with_capacity(pair_count);
    for k in 0..pair_count {
        let u = input.lpts.get(k * 2).copied()?;
        let v = input.lpts.get(k * 2 + 1).copied()?;
        let lat = input.gpts.get(k * 2).copied()?;
        let lon = input.gpts.get(k * 2 + 1).copied()?;
        if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 {
            return None;
        }
        let px = x_min + u * width;
        let py = y_min + v * height;
        lon_samples.push((px, py, lon));
        lat_samples.push((px, py, lat));
    }

    let lon_c = fit_affine_2d(&lon_samples)?;
    let lat_c = fit_affine_2d(&lat_samples)?;
    let eval = |x: f64, y: f64| -> (f64, f64) {
        (
            lon_c.0 + lon_c.1 * x + lon_c.2 * y,
            lat_c.0 + lat_c.1 * x + lat_c.2 * y,
        )
    };
    let nw = eval(x_min, y_max);
    let ne = eval(x_max, y_max);
    let se = eval(x_max, y_min);
    let sw = eval(x_min, y_min);
    let ctr = eval(0.5 * (x_min + x_max), 0.5 * (y_min + y_max));
    let corners = [nw.0, nw.1, ne.0, ne.1, se.0, se.1, sw.0, sw.1];
    if !corners.iter().all(|v| v.is_finite()) || !ctr.0.is_finite() || !ctr.1.is_finite() {
        return None;
    }

    Some(GeorefRegistration {
        corners_lon_lat: corners,
        center_latitude_deg: ctr.1,
        center_longitude_deg: ctr.0,
        viewport_box: GeorefBox {
            x_min,
            y_min,
            x_max,
            y_max,
        },
    })
}
