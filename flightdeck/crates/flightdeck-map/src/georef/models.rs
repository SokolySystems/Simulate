//! Shared serializable request/response models and small 2D linear algebra helpers for georeferencing.

use serde::{Deserialize, Serialize};

/// Axis-aligned rectangle in PDF user-space points (`[x_min, y_min, x_max, y_max]`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeorefBox {
    /// Minimum X coordinate in PDF points.
    pub x_min: f64,
    /// Minimum Y coordinate in PDF points.
    pub y_min: f64,
    /// Maximum X coordinate in PDF points.
    pub x_max: f64,
    /// Maximum Y coordinate in PDF points.
    pub y_max: f64,
}

impl GeorefBox {
    /// Width of the rectangle in PDF points.
    #[must_use]
    pub fn width(&self) -> f64 {
        self.x_max - self.x_min
    }

    /// Height of the rectangle in PDF points.
    #[must_use]
    pub fn height(&self) -> f64 {
        self.y_max - self.y_min
    }

    /// Midpoint `(x, y)` of the rectangle in PDF points.
    #[must_use]
    pub fn midpoint(&self) -> (f64, f64) {
        (
            0.5 * (self.x_min + self.x_max),
            0.5 * (self.y_min + self.y_max),
        )
    }
}

/// Solved `WGS-84` quad corners `[NW, NE, SE, SW]`, center, and PDF box.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeorefRegistration {
    /// Eight `f64` coordinates `[nwLon, nwLat, neLon, neLat, seLon, seLat, swLon, swLat]` in degrees.
    pub corners_lon_lat: [f64; 8],
    /// Center latitude in degrees (`WGS-84`).
    pub center_latitude_deg: f64,
    /// Center longitude in degrees (`WGS-84`).
    pub center_longitude_deg: f64,
    /// Solved PDF planview bounding box in user-space points.
    pub viewport_box: GeorefBox,
}

/// ISO 32000-1 GeoPDF `/VP` arrays (`BBox`, `Measure.LPTS`, `Measure.GPTS`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeoPdfViewportInput {
    /// Four-element `/BBox` `[x0, y0, x1, y1]` in PDF points.
    pub bbox: [f64; 4],
    /// Normalized `/LPTS` pairs `[u0, v0, u1, v1, ...]`.
    pub lpts: Vec<f64>,
    /// Geographic `/GPTS` pairs `[lat0, lon0, lat1, lon1, ...]` in degrees.
    pub gpts: Vec<f64>,
}

/// 2D point in PDF user-space coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPoint {
    /// X coordinate in PDF points.
    pub x: f64,
    /// Y coordinate in PDF points.
    pub y: f64,
}

/// Extracted PDF runway centerline segment from filled PDF vector polygons.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfRunwayPolyInput {
    /// First centerline endpoint in PDF points.
    pub p0: PdfPoint,
    /// Second centerline endpoint in PDF points.
    pub p1: PdfPoint,
    /// Segment length in PDF points.
    pub length_pt: f64,
}

/// Surveyed runway centerline segment in `WGS-84`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurveyedRunwaySegmentInput {
    /// Runway designator at endpoint A.
    pub end_a: String,
    /// Runway designator at endpoint B.
    pub end_b: String,
    /// Endpoint A longitude in degrees.
    pub lon_a: f64,
    /// Endpoint A latitude in degrees.
    pub lat_a: f64,
    /// Endpoint B longitude in degrees.
    pub lon_b: f64,
    /// Endpoint B latitude in degrees.
    pub lat_b: f64,
}

/// Extracted PDF label candidate centers for a single runway end designator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApdTokenPointsInput {
    /// Runway designator matching `end_a` or `end_b`.
    pub designator: String,
    /// Extracted candidate token centers in PDF points.
    pub points: Vec<PdfPoint>,
}

/// Input payload for vector runway polygon `APD` similarity fitting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApdVectorSolveInput {
    /// Runway polygons extracted from PDF content stream.
    pub pdf_runways: Vec<PdfRunwayPolyInput>,
    /// Surveyed runway segments at the airport.
    pub runway_segments: Vec<SurveyedRunwaySegmentInput>,
    /// Candidate PDF label locations keyed by runway designator.
    pub token_points: Vec<ApdTokenPointsInput>,
    /// Reference datum latitude in degrees.
    pub ref_lat_deg: f64,
    /// Reference datum longitude in degrees.
    pub ref_lon_deg: f64,
    /// PDF page `/MediaBox` bounds in user-space points.
    pub media_box: GeorefBox,
}

/// Runway threshold label candidate for RANSAC `APD` georeferencing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApdThresholdCandidateInput {
    /// Runway designator.
    pub designator: String,
    /// Surveyed pavement-end longitude in degrees.
    pub lon_deg: f64,
    /// Surveyed pavement-end latitude in degrees.
    pub lat_deg: f64,
    /// Outbound runway label anchor longitude in degrees.
    pub label_lon_deg: f64,
    /// Outbound runway label anchor latitude in degrees.
    pub label_lat_deg: f64,
    /// Outbound unit East component (`0` if unknown).
    pub outbound_east: f64,
    /// Outbound unit North component (`0` if unknown).
    pub outbound_north: f64,
    /// Matched PDF text bounding-box centers.
    pub pdf_points: Vec<PdfPoint>,
}

/// Input payload for threshold RANSAC `APD` georeferencing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApdThresholdSolveInput {
    /// Runway threshold candidates with matched PDF positions.
    pub candidates: Vec<ApdThresholdCandidateInput>,
    /// Reference datum latitude in degrees.
    pub ref_lat_deg: f64,
    /// Reference datum longitude in degrees.
    pub ref_lon_deg: f64,
    /// PDF page `/MediaBox` bounds in user-space points.
    pub media_box: GeorefBox,
}

/// Single graticule tick measurement pairing PDF axis coordinate with signed degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraticuleTickSample {
    /// PDF coordinate (`midY` for parallels, `midX` for meridians).
    pub pos: f64,
    /// Signed geographic coordinate in degrees.
    pub deg: f64,
}

/// Input payload for neatline graticule linear `APD` georeferencing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApdGraticuleSolveInput {
    /// Measured latitude parallel ticks.
    pub lat_ticks: Vec<GraticuleTickSample>,
    /// Measured longitude meridian ticks.
    pub lon_ticks: Vec<GraticuleTickSample>,
    /// PDF page `/MediaBox` bounds in user-space points.
    pub media_box: GeorefBox,
}

/// 2D similarity transform mapping PDF points `(x, y)` to local ENU metres `(east, north)`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Similarity2D {
    pub a: f64,
    pub b: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Similarity2D {
    pub(super) fn eval(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x - self.b * y + self.tx,
            self.b * x + self.a * y + self.ty,
        )
    }

    pub(super) fn to_registration(
        self,
        media: GeorefBox,
        ref_lon_deg: f64,
        ref_lat_deg: f64,
        scale_lon_m_per_deg: f64,
        scale_lat_m_per_deg: f64,
    ) -> GeorefRegistration {
        let to_ll = |x: f64, y: f64| -> (f64, f64) {
            let (e, n) = self.eval(x, y);
            (
                ref_lon_deg + e / scale_lon_m_per_deg,
                ref_lat_deg + n / scale_lat_m_per_deg,
            )
        };
        let nw = to_ll(media.x_min, media.y_max);
        let ne = to_ll(media.x_max, media.y_max);
        let se = to_ll(media.x_max, media.y_min);
        let sw = to_ll(media.x_min, media.y_min);
        let (mx, my) = media.midpoint();
        let ctr = to_ll(mx, my);
        GeorefRegistration {
            corners_lon_lat: [nw.0, nw.1, ne.0, ne.1, se.0, se.1, sw.0, sw.1],
            center_latitude_deg: ctr.1,
            center_longitude_deg: ctr.0,
            viewport_box: media,
        }
    }
}

pub(super) fn fit_similarity_points(pairs: &[(PdfPoint, f64, f64)]) -> Option<Similarity2D> {
    if pairs.len() < 2 {
        return None;
    }
    let n = pairs.len() as f64;
    let mx = pairs.iter().map(|(p, _, _)| p.x).sum::<f64>() / n;
    let my = pairs.iter().map(|(p, _, _)| p.y).sum::<f64>() / n;
    let me = pairs.iter().map(|(_, e, _)| *e).sum::<f64>() / n;
    let mn = pairs.iter().map(|(_, _, north)| *north).sum::<f64>() / n;
    let (mut denom, mut num_a, mut num_b) = (0.0, 0.0, 0.0);
    for &(p, east, north) in pairs {
        let (dx, dy) = (p.x - mx, p.y - my);
        let (de, dn) = (east - me, north - mn);
        denom += dx * dx + dy * dy;
        num_a += dx * de + dy * dn;
        num_b += dx * dn - dy * de;
    }
    if denom <= 100.0 {
        return None;
    }
    let (a, b) = (num_a / denom, num_b / denom);
    Some(Similarity2D {
        a,
        b,
        tx: me - (a * mx - b * my),
        ty: mn - (b * mx + a * my),
    })
}

pub(super) fn solve_linear_3x3(
    mut a: [[f64; 3]; 3],
    mut b: [f64; 3],
    min_pivot: f64,
) -> Option<(f64, f64, f64)> {
    for col in 0_usize..3 {
        let mut piv = col;
        for row in col.wrapping_add(1)..3 {
            let cur = a
                .get(row)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0.0)
                .abs();
            let best = a
                .get(piv)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0.0)
                .abs();
            if cur > best {
                piv = row;
            }
        }
        let piv_val = a
            .get(piv)
            .and_then(|r| r.get(col))
            .copied()
            .unwrap_or(0.0)
            .abs();
        if piv_val < min_pivot {
            return None;
        }
        if piv != col {
            a.swap(col, piv);
            b.swap(col, piv);
        }
        let diag = a.get(col).and_then(|r| r.get(col)).copied().unwrap_or(0.0);
        if let Some(row_col) = a.get_mut(col) {
            for c in col..3 {
                if let Some(cell) = row_col.get_mut(c) {
                    *cell /= diag;
                }
            }
        }
        if let Some(bc) = b.get_mut(col) {
            *bc /= diag;
        }
        let pivot_row = a.get(col).copied().unwrap_or([0.0; 3]);
        let pivot_b = b.get(col).copied().unwrap_or(0.0);
        for row in 0..3 {
            if row == col {
                continue;
            }
            let factor = a.get(row).and_then(|r| r.get(col)).copied().unwrap_or(0.0);
            if let Some(r_mut) = a.get_mut(row) {
                for c in col..3 {
                    let pv = pivot_row.get(c).copied().unwrap_or(0.0);
                    if let Some(cell) = r_mut.get_mut(c) {
                        *cell -= factor * pv;
                    }
                }
            }
            if let Some(br) = b.get_mut(row) {
                *br -= factor * pivot_b;
            }
        }
    }
    let x0 = b.first().copied().unwrap_or(f64::NAN);
    let x1 = b.get(1).copied().unwrap_or(f64::NAN);
    let x2 = b.get(2).copied().unwrap_or(f64::NAN);
    (x0.is_finite() && x1.is_finite() && x2.is_finite()).then_some((x0, x1, x2))
}
