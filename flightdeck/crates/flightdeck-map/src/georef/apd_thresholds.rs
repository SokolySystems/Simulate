//! Surveyed runway threshold 2D similarity RANSAC solver for `APD` charts.

use super::models::{
    ApdThresholdCandidateInput, ApdThresholdSolveInput, GeorefRegistration, PdfPoint, Similarity2D,
    fit_similarity_points, solve_linear_3x3,
};

struct LocalTarget<'a> {
    east_m: f64,
    north_m: f64,
    thresh_east_m: f64,
    thresh_north_m: f64,
    out_east: f64,
    out_north: f64,
    pdf_pts: &'a [PdfPoint],
}

impl LocalTarget<'_> {
    fn has_ray(&self) -> bool {
        self.out_east.hypot(self.out_north) > 0.5
    }
}

fn candidate_error_m(sim: Similarity2D, pt: PdfPoint, target: &LocalTarget<'_>) -> Option<f64> {
    let pred = sim.eval(pt.x, pt.y);
    if target.has_ray() {
        let de = pred.0 - target.thresh_east_m;
        let dn = pred.1 - target.thresh_north_m;
        let cross = (-target.out_north * de + target.out_east * dn).abs();
        let along = target.out_east * de + target.out_north * dn;
        if cross > 34.0 || !(-35.0..=1_050.0).contains(&along) {
            return None;
        }
        return Some(cross.hypot(0.03 * (along - 220.0)));
    }
    let err = (pred.0 - target.east_m).hypot(pred.1 - target.north_m);
    (err <= 65.0).then_some(err)
}

fn add_normal_equation(m: &mut [[f64; 3]; 3], v: &mut [f64; 3], row: [f64; 3], rhs: f64, w: f64) {
    for i in 0..3 {
        let ri = row.get(i).copied().unwrap_or(0.0);
        if let Some(vi) = v.get_mut(i) {
            *vi += w * ri * rhs;
        }
        if let Some(mi) = m.get_mut(i) {
            for j in 0..3 {
                let rj = row.get(j).copied().unwrap_or(0.0);
                if let Some(cell) = mi.get_mut(j) {
                    *cell += w * ri * rj;
                }
            }
        }
    }
}

fn fit_north_up_2d(pairs: &[(PdfPoint, &LocalTarget<'_>)]) -> Option<Similarity2D> {
    if pairs.len() < 2 {
        return None;
    }
    if pairs.iter().all(|(_, t)| t.has_ray()) {
        let mut m = [[0.0_f64; 3]; 3];
        let mut v = [0.0_f64; 3];
        for &(p, t) in pairs {
            add_normal_equation(
                &mut m,
                &mut v,
                [
                    -t.out_north * p.x + t.out_east * p.y,
                    -t.out_north,
                    t.out_east,
                ],
                -t.out_north * t.thresh_east_m + t.out_east * t.thresh_north_m,
                1.0,
            );
            add_normal_equation(
                &mut m,
                &mut v,
                [
                    t.out_east * p.x + t.out_north * p.y,
                    t.out_east,
                    t.out_north,
                ],
                t.out_east * t.thresh_east_m + t.out_north * t.thresh_north_m + 220.0,
                0.002,
            );
        }
        if let Some((s, tx, ty)) = solve_linear_3x3(m, v, 1e-7)
            && s > 2.0
            && s < 25.0
        {
            return Some(Similarity2D {
                a: s,
                b: 0.0,
                tx,
                ty,
            });
        }
    }
    let n = pairs.len() as f64;
    let mx = pairs.iter().map(|(p, _)| p.x).sum::<f64>() / n;
    let my = pairs.iter().map(|(p, _)| p.y).sum::<f64>() / n;
    let me = pairs.iter().map(|(_, t)| t.east_m).sum::<f64>() / n;
    let mn = pairs.iter().map(|(_, t)| t.north_m).sum::<f64>() / n;
    let (mut denom, mut num_s) = (0.0, 0.0);
    for &(p, t) in pairs {
        let (dx, dy) = (p.x - mx, p.y - my);
        denom += dx * dx + dy * dy;
        num_s += dx * (t.east_m - me) + dy * (t.north_m - mn);
    }
    if denom <= 100.0 {
        return None;
    }
    let s = num_s / denom;
    (s > 2.0 && s < 25.0).then_some(Similarity2D {
        a: s,
        b: 0.0,
        tx: me - s * mx,
        ty: mn - s * my,
    })
}

fn hypotheses_for_pair(
    p_a: PdfPoint,
    t_a: &LocalTarget<'_>,
    p_b: PdfPoint,
    t_b: &LocalTarget<'_>,
    base_scale: f64,
    north_up_only: bool,
) -> Vec<Similarity2D> {
    if !north_up_only {
        let raw = [
            (p_a, t_a.east_m, t_a.north_m),
            (p_b, t_b.east_m, t_b.north_m),
        ];
        return fit_similarity_points(&raw).into_iter().collect();
    }
    let mut out = Vec::new();
    if let Some(direct) = fit_north_up_2d(&[(p_a, t_a), (p_b, t_b)]) {
        out.push(direct);
    }
    if t_a.has_ray() && t_b.has_ray() {
        let det = (-t_a.out_north) * t_b.out_east - t_a.out_east * (-t_b.out_north);
        if det.abs() > 0.22 {
            for mult in [0.92, 1.04, 1.18, 1.34, 1.50] {
                let s = base_scale * mult;
                if !(2.2..=24.0).contains(&s) {
                    continue;
                }
                let r1 = (-t_a.out_north * t_a.thresh_east_m + t_a.out_east * t_a.thresh_north_m)
                    - s * (-t_a.out_north * p_a.x + t_a.out_east * p_a.y);
                let r2 = (-t_b.out_north * t_b.thresh_east_m + t_b.out_east * t_b.thresh_north_m)
                    - s * (-t_b.out_north * p_b.x + t_b.out_east * p_b.y);
                let tx = (r1 * t_b.out_east - t_a.out_east * r2) / det;
                let ty = ((-t_a.out_north) * r2 - r1 * (-t_b.out_north)) / det;
                out.push(Similarity2D {
                    a: s,
                    b: 0.0,
                    tx,
                    ty,
                });
            }
        }
    }
    out
}

fn score_inliers<'a>(
    sim: Similarity2D,
    targets: &'a [LocalTarget<'a>],
) -> (Vec<(PdfPoint, &'a LocalTarget<'a>)>, f64) {
    let mut inliers = Vec::new();
    let mut sq_err_sum = 0.0;
    for item in targets {
        let mut best: Option<(PdfPoint, f64)> = None;
        for &cand_pt in item.pdf_pts {
            if let Some(err) = candidate_error_m(sim, cand_pt, item)
                && err.is_finite()
                && best.is_none_or(|b| err < b.1)
            {
                best = Some((cand_pt, err));
            }
        }
        if let Some((pt, err)) = best {
            inliers.push((pt, item));
            sq_err_sum += err * err;
        }
    }
    (inliers, sq_err_sum)
}

fn solve_ransac(
    targets: &[LocalTarget<'_>],
    north_up_only: bool,
    max_rms_m: f64,
    min_inliers: usize,
) -> Option<Similarity2D> {
    let mut best_inliers: Vec<(PdfPoint, &LocalTarget<'_>)> = Vec::new();
    let mut best_rms_m = f64::INFINITY;

    for (i, end_a) in targets.iter().enumerate() {
        for end_b in targets.iter().skip(i.wrapping_add(1)) {
            let world_dist = (end_b.east_m - end_a.east_m).hypot(end_b.north_m - end_a.north_m);
            if world_dist < 550.0 {
                continue;
            }
            for &p_a in end_a.pdf_pts {
                for &p_b in end_b.pdf_pts {
                    let pdf_dist = (p_b.x - p_a.x).hypot(p_b.y - p_a.y);
                    if pdf_dist < 45.0 {
                        continue;
                    }
                    let scale = world_dist / pdf_dist;
                    if !(1.8..=24.0).contains(&scale) {
                        continue;
                    }
                    for sim in hypotheses_for_pair(p_a, end_a, p_b, end_b, scale, north_up_only) {
                        let (inliers, sq_err_sum) = score_inliers(sim, targets);
                        if inliers.len() >= min_inliers {
                            let rms = (sq_err_sum / inliers.len() as f64).sqrt();
                            if inliers.len() > best_inliers.len()
                                || (inliers.len() == best_inliers.len() && rms < best_rms_m)
                            {
                                best_inliers = inliers;
                                best_rms_m = rms;
                            }
                        }
                    }
                }
            }
        }
    }

    if best_inliers.len() < min_inliers {
        return None;
    }
    let refined = if north_up_only {
        fit_north_up_2d(&best_inliers)
    } else {
        let pts: Vec<(PdfPoint, f64, f64)> = best_inliers
            .iter()
            .map(|&(p, t)| (p, t.east_m, t.north_m))
            .collect();
        fit_similarity_points(&pts)
    }?;
    let refined_sq: f64 = best_inliers
        .iter()
        .map(|&(pt, t)| match candidate_error_m(refined, pt, t) {
            Some(err) => err * err,
            None => 10_000.0,
        })
        .sum();
    let refined_rms = (refined_sq / best_inliers.len() as f64).sqrt();
    (refined_rms.is_finite() && refined_rms <= max_rms_m).then_some(refined)
}

fn build_targets(
    candidates: &[ApdThresholdCandidateInput],
    ref_lon_deg: f64,
    ref_lat_deg: f64,
    m_per_deg_lon: f64,
    m_per_deg_lat: f64,
) -> Vec<LocalTarget<'_>> {
    candidates
        .iter()
        .filter(|c| !c.pdf_points.is_empty())
        .map(|c| LocalTarget {
            east_m: (c.label_lon_deg - ref_lon_deg) * m_per_deg_lon,
            north_m: (c.label_lat_deg - ref_lat_deg) * m_per_deg_lat,
            thresh_east_m: (c.lon_deg - ref_lon_deg) * m_per_deg_lon,
            thresh_north_m: (c.lat_deg - ref_lat_deg) * m_per_deg_lat,
            out_east: c.outbound_east,
            out_north: c.outbound_north,
            pdf_pts: &c.pdf_points,
        })
        .collect()
}

/// Solves `APD` corner registration from matched runway designator text positions via RANSAC.
#[must_use]
pub fn solve_apd_from_thresholds(input: &ApdThresholdSolveInput) -> Option<GeorefRegistration> {
    let cos_lat = input.ref_lat_deg.to_radians().cos().max(0.15);
    let m_per_deg_lat = 111_132.0;
    let m_per_deg_lon = 111_320.0 * cos_lat;
    let targets = build_targets(
        &input.candidates,
        input.ref_lon_deg,
        input.ref_lat_deg,
        m_per_deg_lon,
        m_per_deg_lat,
    );
    if targets.len() < 3 {
        return None;
    }
    let winner =
        solve_ransac(&targets, true, 55.0, 3).or_else(|| solve_ransac(&targets, false, 28.0, 4))?;
    Some(winner.to_registration(
        input.media_box,
        input.ref_lon_deg,
        input.ref_lat_deg,
        m_per_deg_lon,
        m_per_deg_lat,
    ))
}
