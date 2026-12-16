//! Exact PDF vector runway polygon similarity fitting for `APD` charts.

use std::collections::{HashMap, HashSet};

use super::models::{
    ApdTokenPointsInput, ApdVectorSolveInput, GeorefRegistration, PdfPoint, PdfRunwayPolyInput,
    Similarity2D, SurveyedRunwaySegmentInput, fit_similarity_points,
};

struct WorldSeg<'a> {
    end_a: &'a str,
    end_b: &'a str,
    a_en: (f64, f64),
    b_en: (f64, f64),
    out_a: (f64, f64),
    out_b: (f64, f64),
    length_m: f64,
}

#[derive(Clone, Copy)]
struct MatchScore {
    segments: usize,
    labels: usize,
    neg_rms: f64,
    cardinal: f64,
}

impl MatchScore {
    fn is_better_than(self, other: Self) -> bool {
        (self.segments, self.labels) > (other.segments, other.labels)
            || ((self.segments, self.labels) == (other.segments, other.labels)
                && (self.neg_rms > other.neg_rms
                    || (self.neg_rms == other.neg_rms && self.cardinal > other.cardinal)))
    }
}

/// Computes `WGS-84` ellipsoid local metres per degree `(lon, lat)` at `lat_deg`.
#[must_use]
pub fn wgs84_meters_per_degree(lat_deg: f64) -> (f64, f64) {
    let phi = lat_deg.to_radians();
    let a = 6_378_137.0_f64;
    let e2 = 0.006_694_379_990_141_316_5_f64;
    let s = phi.sin();
    let w = (1.0 - e2 * s * s).max(1e-9).sqrt();
    let m_lat = (a * (1.0 - e2)) / (w * w * w) * (std::f64::consts::PI / 180.0);
    let m_lon = ((a / w) * phi.cos() * (std::f64::consts::PI / 180.0)).max(1_000.0);
    (m_lon, m_lat)
}

fn build_world_segments(
    segments: &[SurveyedRunwaySegmentInput],
    ref_lon_deg: f64,
    ref_lat_deg: f64,
    scale: (f64, f64),
) -> Vec<WorldSeg<'_>> {
    let mut out = Vec::new();
    for s in segments {
        let a_en = (
            (s.lon_a - ref_lon_deg) * scale.0,
            (s.lat_a - ref_lat_deg) * scale.1,
        );
        let b_en = (
            (s.lon_b - ref_lon_deg) * scale.0,
            (s.lat_b - ref_lat_deg) * scale.1,
        );
        let len = (b_en.0 - a_en.0).hypot(b_en.1 - a_en.1);
        if len < 150.0 {
            continue;
        }
        let ua = ((a_en.0 - b_en.0) / len, (a_en.1 - b_en.1) / len);
        out.push(WorldSeg {
            end_a: &s.end_a,
            end_b: &s.end_b,
            a_en,
            b_en,
            out_a: ua,
            out_b: (-ua.0, -ua.1),
            length_m: len,
        });
    }
    out
}

fn fit_from_two_segments(
    p0: PdfPoint,
    p1: PdfPoint,
    w_a: (f64, f64),
    w_b: (f64, f64),
) -> Option<Similarity2D> {
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    let d2 = dx * dx + dy * dy;
    if d2 < 2000.0 {
        return None;
    }
    let de = w_b.0 - w_a.0;
    let dn = w_b.1 - w_a.1;
    let a = (dx * de + dy * dn) / d2;
    let b = (dx * dn - dy * de) / d2;
    let s = a.hypot(b);
    if !(1.5..=32.0).contains(&s) {
        return None;
    }
    Some(Similarity2D {
        a,
        b,
        tx: w_a.0 - (a * p0.x - b * p0.y),
        ty: w_a.1 - (b * p0.x + a * p0.y),
    })
}

fn greedy_match_seed<'a>(
    seed: Similarity2D,
    pdf_runways: &[PdfRunwayPolyInput],
    world_segs: &'a [WorldSeg<'a>],
) -> (Vec<(PdfPoint, f64, f64)>, Vec<&'a WorldSeg<'a>>) {
    let mut used_pdf = HashSet::new();
    let mut pairs = Vec::new();
    let mut matched_world = Vec::new();
    for cand_w in world_segs {
        let tol_m = 35.0_f64.max(0.04 * cand_w.length_m);
        let mut best: Option<(usize, bool, f64)> = None;
        for (idx, p) in pdf_runways.iter().enumerate() {
            if used_pdf.contains(&idx) {
                continue;
            }
            let e0 = seed.eval(p.p0.x, p.p0.y);
            let e1 = seed.eval(p.p1.x, p.p1.y);
            let d_dir = (e0.0 - cand_w.a_en.0)
                .hypot(e0.1 - cand_w.a_en.1)
                .max((e1.0 - cand_w.b_en.0).hypot(e1.1 - cand_w.b_en.1));
            if d_dir < tol_m && best.is_none_or(|b| d_dir < b.2) {
                best = Some((idx, false, d_dir));
            }
            let d_flip = (e1.0 - cand_w.a_en.0)
                .hypot(e1.1 - cand_w.a_en.1)
                .max((e0.0 - cand_w.b_en.0).hypot(e0.1 - cand_w.b_en.1));
            if d_flip < tol_m && best.is_none_or(|b| d_flip < b.2) {
                best = Some((idx, true, d_flip));
            }
        }
        if let Some((idx, rev, _)) = best
            && let Some(p) = pdf_runways.get(idx)
        {
            used_pdf.insert(idx);
            let (pa, pb) = if rev { (p.p1, p.p0) } else { (p.p0, p.p1) };
            pairs.push((pa, cand_w.a_en.0, cand_w.a_en.1));
            pairs.push((pb, cand_w.b_en.0, cand_w.b_en.1));
            matched_world.push(cand_w);
        }
    }
    (pairs, matched_world)
}

fn count_label_matches(
    refined: Similarity2D,
    matched_world: &[&WorldSeg<'_>],
    token_map: &HashMap<&str, &[PdfPoint]>,
) -> usize {
    let mut label_matches = 0_usize;
    for mw in matched_world {
        for (desig, thr, out) in [(mw.end_a, mw.a_en, mw.out_a), (mw.end_b, mw.b_en, mw.out_b)] {
            let pts = token_map.get(desig).copied().unwrap_or(&[]);
            let hit = pts.iter().any(|pt| {
                let pr = refined.eval(pt.x, pt.y);
                let de = pr.0 - thr.0;
                let dn = pr.1 - thr.1;
                let cross = (-out.1 * de + out.0 * dn).abs();
                let along = out.0 * de + out.1 * dn;
                cross <= 48.0 && (-60.0..=900.0).contains(&along)
            });
            if hit {
                label_matches = label_matches.wrapping_add(1);
            }
        }
    }
    label_matches
}

fn evaluate_seed(
    seed: Similarity2D,
    pdf_runways: &[PdfRunwayPolyInput],
    world_segs: &[WorldSeg<'_>],
    token_map: &HashMap<&str, &[PdfPoint]>,
) -> Option<(MatchScore, Similarity2D)> {
    let (pairs, matched_world) = greedy_match_seed(seed, pdf_runways, world_segs);
    if matched_world.is_empty() || (world_segs.len() > 1 && matched_world.len() < 2) {
        return None;
    }
    let refined = fit_similarity_points(&pairs)?;
    let sq_sum: f64 = pairs
        .iter()
        .map(|&(p, east, north)| {
            let pred = refined.eval(p.x, p.y);
            let d = (pred.0 - east).hypot(pred.1 - north);
            d * d
        })
        .sum();
    let rms = (sq_sum / pairs.len() as f64).sqrt();
    if !rms.is_finite() || rms > 28.0 {
        return None;
    }
    let labels = count_label_matches(refined, &matched_world, token_map);
    let scale_len = refined.a.hypot(refined.b).max(1e-6);
    let cos_rot = refined.a / scale_len;
    let sin_rot = refined.b / scale_len;
    let cardinal = cos_rot.abs().max(sin_rot.abs()) + if cos_rot > 0.7 { 0.5 } else { 0.0 };
    let score = MatchScore {
        segments: matched_world.len(),
        labels,
        neg_rms: -rms,
        cardinal,
    };
    Some((score, refined))
}

fn token_map_from_slice(items: &[ApdTokenPointsInput]) -> HashMap<&str, &[PdfPoint]> {
    let mut map = HashMap::with_capacity(items.len());
    for item in items {
        map.insert(item.designator.as_str(), item.points.as_slice());
    }
    map
}

/// Solves `APD` corner registration by matching PDF runway polygons against surveyed segments.
#[must_use]
pub fn solve_apd_from_vector_runways(input: &ApdVectorSolveInput) -> Option<GeorefRegistration> {
    if input.pdf_runways.is_empty() || input.runway_segments.is_empty() {
        return None;
    }
    let scale = wgs84_meters_per_degree(input.ref_lat_deg);
    if !scale.0.is_finite() || !scale.1.is_finite() || scale.0.abs() < 1e-6 || scale.1.abs() < 1e-6
    {
        return None;
    }
    let world_segs = build_world_segments(
        &input.runway_segments,
        input.ref_lon_deg,
        input.ref_lat_deg,
        scale,
    );
    if world_segs.is_empty() {
        return None;
    }
    let token_map = token_map_from_slice(&input.token_points);
    let mut best: Option<(MatchScore, Similarity2D)> = None;

    for poly in &input.pdf_runways {
        if poly.length_pt <= 0.0 {
            continue;
        }
        for w_seg in &world_segs {
            let ratio = w_seg.length_m / poly.length_pt;
            if !(1.5..=32.0).contains(&ratio) {
                continue;
            }
            for reversed in [false, true] {
                let (src0, src1) = if reversed {
                    (poly.p1, poly.p0)
                } else {
                    (poly.p0, poly.p1)
                };
                let Some(seed) = fit_from_two_segments(src0, src1, w_seg.a_en, w_seg.b_en) else {
                    continue;
                };
                if let Some((score, refined)) =
                    evaluate_seed(seed, &input.pdf_runways, &world_segs, &token_map)
                    && best.is_none_or(|b| score.is_better_than(b.0))
                {
                    best = Some((score, refined));
                }
            }
        }
    }

    let (_, winner) = best?;
    Some(winner.to_registration(
        input.media_box,
        input.ref_lon_deg,
        input.ref_lat_deg,
        scale.0,
        scale.1,
    ))
}
