//! Open landing-gear bays: a lower skin lofted with a rectangular opening, the bay's
//! interior walls and ceiling behind it, and two doors that close the opening flush. The
//! doors carry a hinge axis along the bay whose length is the angle they open through;
//! the renderer swings them open with the gear.
//!
//! AN 01-75FF-2 (P-38L-1 erection and maintenance instructions) describes the main
//! doors: "two doors, hinged to the lower channels of the forward boom, operate
//! automatically with the landing gear movement". No manual states the doors' stations.
//! They are scaled, to about `3 in`, from the doors drawn hanging open on the manuals'
//! station figures against the figures' own station ticks: main doors station 164 to
//! 265 on AN 01-75FF-2 figure 4 and 161 to 263 on T.O. 01-75FG-2 (Lightning I) figure 2,
//! nose doors station 42 to 148 on the latter. Those agree with what the gear needs:
//! the nose wheel hangs at station 54.9 and stows about station 133, and the main leg
//! swings aft about its pivot at station `179 7/8` (stated) inside the forward boom,
//! which ends at station 265 (stated). The nose opening's width is fitted to the depth its
//! doors hang in a photograph; the main openings' is assumed from the 36 in tyre.
//! AN 01-75F-2 does not draw the bays.

use glam::{DMat4, DVec3, Vec3};

use crate::drawing::fs_to_y;
use crate::mesh::{Inside, MeshBuilder, P38MeshPrim, P38PartRole, part};
use crate::stations::{NEUTRAL_GRAY, WHEEL_WELL_ZINC};

/// A gear bay opening in a lower skin.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bay {
    /// Forward and aft edges of the opening, fuselage stations.
    pub(crate) fs: (f32, f32),
    /// Lateral centre of the opening, metres.
    pub(crate) centre_x: f32,
    /// Half-width of the opening, metres.
    pub(crate) half_width: f32,
}

/// Rows of the skin around a bay: the given stations plus the opening's edges and a few
/// rows across it, ordered forward to aft.
fn rows_y(stations_y: &[f32], bay: Bay) -> Vec<f32> {
    let (y_fwd, y_aft) = (fs_to_y(bay.fs.0), fs_to_y(bay.fs.1));
    let mut ys: Vec<f32> = stations_y
        .iter()
        .copied()
        .filter(|y| (*y - y_fwd).abs() > 0.02 && (*y - y_aft).abs() > 0.02)
        .chain((0..=4).map(|i| y_fwd + (y_aft - y_fwd) * (i as f32 / 4.0)))
        .collect();
    ys.extend((1..24).map(|i| y_fwd + (y_aft - y_fwd) * (i as f32 / 24.0)));
    ys.sort_by(|a, b| b.total_cmp(a));
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    ys
}

/// Lofts a lower skin into `skin` through `stations_y` (`point(y, column)` gives column
/// `0..=columns` of the arc at `y`) with `bay` left open, and returns the bay's interior
/// and door prims under `path`.
pub(crate) fn skin_with_bay(
    skin: &mut MeshBuilder,
    path: &str,
    stations_y: &[f32],
    columns: usize,
    point: impl Fn(f32, usize) -> Vec3,
    bay: Bay,
    inside: Inside,
) -> Vec<P38MeshPrim> {
    let ys = rows_y(stations_y, bay);
    let mut grid: Vec<Vec<Vec3>> = ys
        .iter()
        .map(|&y| (0..=columns).map(|c| point(y, c)).collect())
        .collect();
    let (y_fwd, y_aft) = (fs_to_y(bay.fs.0), fs_to_y(bay.fs.1));
    let r_fwd = ys
        .iter()
        .position(|y| (*y - y_fwd).abs() < 1e-6)
        .unwrap_or(0);
    let r_aft = ys
        .iter()
        .position(|y| (*y - y_aft).abs() < 1e-6)
        .unwrap_or(0);
    let mid_row = grid.get((r_fwd + r_aft) / 2).cloned().unwrap_or_default();
    let open: Vec<usize> = (0..=columns)
        .filter(|&c| {
            mid_row
                .get(c)
                .is_some_and(|p| (p.x - bay.centre_x).abs() < bay.half_width)
        })
        .collect();
    let (Some(&c_a), Some(&c_b)) = (open.first(), open.last()) else {
        skin.loft_open(&grid, inside);
        return Vec::new();
    };
    // Keep the hinges straight even where the fuselage tapers.
    // Otherwise the aft edge of a nominally wide opening pinches the tyre.
    for row in grid.iter_mut().take(r_aft + 1).skip(r_fwd) {
        fair_opening(row, c_a, c_b, bay);
        hinge_channels(row, c_a, c_b, bay);
    }
    let rows = |from: usize, to: usize, c0: usize, c1: usize| -> Vec<Vec<Vec3>> {
        grid.iter()
            .skip(from)
            .take(to + 1 - from)
            .map(|row| row.iter().skip(c0).take(c1 + 1 - c0).copied().collect())
            .collect()
    };
    // A strip beside the opening does not surround the body's axis, so it is oriented
    // from the middle of the full rows it was cut from.
    let beside = rows(r_fwd, r_aft, 0, columns);
    let count = beside.iter().map(Vec::len).sum::<usize>().max(1);
    let middle = beside.iter().flatten().copied().sum::<Vec3>() / count as f32;
    skin.loft_open(&rows(0, r_fwd, 0, columns), inside);
    skin.loft_open(&rows(r_fwd, r_aft, 0, c_a), Inside::Point(middle));
    skin.loft_open(&rows(r_fwd, r_aft, c_b, columns), Inside::Point(middle));
    skin.loft_open(&rows(r_aft, grid.len() - 1, 0, columns), inside);
    let opening = rows(r_fwd, r_aft, c_a, c_b);
    bay_prims(path, &opening, bay)
}

// Re-sample the original body arc at each channel and crown the doors
// over the unloaded tyre. The relief is estimated from the stowed envelope.
fn fair_opening(row: &mut [Vec3], a: usize, b: usize, bay: Bay) {
    let arc = row.to_vec();
    let Some((left, right)) = arc.get(a).zip(arc.get(b)) else {
        return;
    };
    let sign = (right.x - left.x).signum();
    let Some((start, end)) = arc.first().zip(arc.last()) else {
        return;
    };
    let last = row.len().saturating_sub(1);
    let lo = bay.centre_x - sign * bay.half_width;
    let hi = bay.centre_x + sign * bay.half_width;
    let along = |i: usize, from: usize, to: usize| (i - from) as f32 / (to - from).max(1) as f32;
    for (i, p) in row.iter_mut().enumerate() {
        let x = if i < a {
            start.x + (lo - start.x) * along(i, 0, a)
        } else if i > b {
            hi + (end.x - hi) * along(i, b, last)
        } else {
            lo + (hi - lo) * along(i, a, b)
        };
        if let Some([u, v]) = arc
            .windows(2)
            .find(|w| matches!(w,[u,v] if (x-u.x)*(x-v.x)<=0.0 && (v.x-u.x).abs()>1e-6))
        {
            *p = u.lerp(*v, (x - u.x) / (v.x - u.x));
        }
        if (a..=b).contains(&i) && bay.centre_x != 0.0 {
            let lateral = ((p.x - bay.centre_x) / bay.half_width).abs();
            let crown = 1.0 - ((p.y + 2.31) / 0.75).powi(2);
            p.z -= 0.078 * crown.max(0.0) * (1.0 - lateral.powi(4)).max(0.0);
        }
    }
}

// The channels are straight in 3D. Fair the station arc onto the two rails,
// preserving both the centre of the keel and the join with the upper shell.
// Heights fit the lower arc near the forward and aft suspension points.
fn hinge_channels(row: &mut [Vec3], a: usize, b: usize, bay: Bay) {
    let end = row.len().saturating_sub(1);
    for hinge in [a, b] {
        let Some(&p) = row.get(hinge) else { continue };
        let z = if bay.centre_x == 0.0 {
            -0.661 + 0.032 * p.y
        } else {
            let outer = p.x.abs() > bay.centre_x.abs();
            if outer {
                -0.478 - 0.107 * p.y
            } else {
                -0.502 - 0.092 * p.y
            }
        };
        let (lo, hi) = if hinge == a {
            (0, (a + b) / 2)
        } else {
            ((a + b) / 2, end)
        };
        for (i, point) in row.iter_mut().enumerate().take(hi + 1).skip(lo) {
            let length = if i < hinge { hinge - lo } else { hi - hinge };
            let t = 1.0 - i.abs_diff(hinge) as f32 / length.max(1) as f32;
            point.z += (z - p.z) * t.powi(3);
        }
    }
}

/// Crown of the nose wheel housing under the forward lip of the seat.
/// Rounded shoulders clear the unloaded wheel without raising the footwells.
pub(crate) fn nose_well_roof(x: f32, y: f32) -> f32 {
    let arch = -0.096 - 1.96 * (y - 0.18).powi(2);
    // The aft screws of the sloping trim stand sit over the forward
    // quadrant of the tyre at about FS 125. The local crown follows
    // that roll-off. Blend out at the shoulders where the runners sit.
    let toe = ((y - 0.248) / 0.097).min((0.486 - y) / 0.107).clamp(0., 1.);
    let crown = (1. - (x / 0.130).powi(2)).max(0.);
    let relief = 0.0230 * toe * toe * (3. - 2. * toe) * crown * crown;
    (arch - 3.0 * x.powi(2) - relief).max(-0.332)
}

// Sample the curved roof more closely than the door seam. Subdivide
// the same chords on the walls and leave the door hinges untouched.
fn vault_rows(opening: &[Vec<Vec3>], bay: Bay) -> Vec<Vec<Vec3>> {
    if bay.centre_x != 0.0 {
        return opening.to_vec();
    }
    let mut rows = Vec::new();
    for pair in opening.windows(2) {
        let [a, b] = pair else { continue };
        let steps = match (a.first(), b.first()) {
            (Some(p), Some(q)) if p.y > 0.22 && q.y < 0.49 => ((p.y - q.y) / 0.020).ceil() as usize,
            _ => 1,
        };
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            rows.push(a.iter().zip(b).map(|(&u, &v)| u.lerp(v, t)).collect());
        }
    }
    rows.extend(opening.last().cloned());
    rows
}

/// The bay's interior (walls and ceiling) and its two doors, from the opening's grid
/// (rows forward to aft, columns across).
fn bay_prims(path: &str, opening: &[Vec<Vec3>], bay: Bay) -> Vec<P38MeshPrim> {
    let lowest = opening
        .iter()
        .flatten()
        .map(|p| p.z)
        .fold(f32::INFINITY, f32::min);
    let up = |p: Vec3| {
        let z = if bay.centre_x == 0.0 {
            nose_well_roof(p.x, p.y)
        } else {
            // Nest the main tyre crown inside the rounded top of the boom.
            let x = (p.x - bay.centre_x).abs();
            let arch = (0.519 - 1.05 * (p.y + 2.30).powi(2)).max(0.10);
            (arch - 1.4 * x.powi(2)).max(0.063)
        };
        Vec3::new(p.x, p.y, z)
    };
    let vault = vault_rows(opening, bay);
    let edge = |pick: fn(&Vec<Vec3>) -> Option<&Vec3>| -> Vec<Vec3> {
        vault.iter().filter_map(|r| pick(r).copied()).collect()
    };
    let (left, right) = (edge(|r| r.first()), edge(|r| r.last()));
    let raise = |pts: &[Vec3]| pts.iter().map(|&p| up(p)).collect::<Vec<_>>();
    let mut interior = MeshBuilder::new();
    let centre = Vec3::new(
        bay.centre_x,
        0.5 * (fs_to_y(bay.fs.0) + fs_to_y(bay.fs.1)),
        lowest,
    );
    for wall in [&left, &right] {
        interior.loft_open(&[wall.clone(), raise(wall)], Inside::Point(centre));
    }
    let roof: Vec<_> = vault.iter().map(|r| raise(r)).collect();
    interior.loft_open(&roof, Inside::Point(centre));
    for row in [opening.first(), opening.last()].into_iter().flatten() {
        let mut ring = row.clone();
        ring.extend(row.iter().rev().map(|&p| up(p)));
        interior.polygon(&ring, Vec3::Z);
    }
    let mut interior = part(
        &format!("{path}/BayInterior"),
        P38PartRole::CabinExterior,
        WHEEL_WELL_ZINC,
        DMat4::IDENTITY,
        interior,
    );
    interior.double_sided = true;
    let mut prims = vec![interior];
    let columns = opening.first().map_or(0, Vec::len);
    let mid = columns / 2;
    for (name, from, to) in [("A", 0, mid), ("B", mid, columns.saturating_sub(1))] {
        prims.extend(door(
            &format!("{path}/GearDoor{name}"),
            opening,
            from,
            to,
            from == 0,
        ));
    }
    prims
}

/// One door: the skin patch between opening columns `from..=to`, hinged on its outer
/// edge (`from` when `hinge_first`, else `to`).
fn door(
    path: &str,
    opening: &[Vec<Vec3>],
    from: usize,
    to: usize,
    hinge_first: bool,
) -> [P38MeshPrim; 2] {
    let hinge_col = if hinge_first { from } else { to };
    let free_col = if hinge_first { to } else { from };
    let mid_row = opening.get(opening.len() / 2);
    let pivot = mid_row
        .and_then(|r| r.get(hinge_col))
        .copied()
        .unwrap_or(Vec3::ZERO);
    let free = mid_row
        .and_then(|r| r.get(free_col))
        .copied()
        .unwrap_or(pivot);
    let local: Vec<Vec<Vec3>> = opening
        .iter()
        .map(|r| {
            r.iter()
                .skip(from)
                .take(to + 1 - from)
                .map(|&p| p - pivot)
                .collect()
        })
        .collect();
    let mut mesh = MeshBuilder::new();
    mesh.loft_open(&local, Inside::Point(Vec3::new(0.0, 0.0, 1.0)));
    let rest = DMat4::from_translation(pivot.as_dvec3());
    let mut prim = part(path, P38PartRole::CabinExterior, NEUTRAL_GRAY, rest, mesh);
    // Opening swings the free edge down until it hangs straight under the hinge, as the
    // doors do in photographs: about +y when the door reaches towards +x. The axis
    // carries that angle, radians, as its length.
    let reach = free - pivot;
    let hang = reach.x.abs().atan2((-reach.z).max(0.0));
    let sign = if reach.x > 0.0 { 1.0 } else { -1.0 };
    let rail = opening
        .first()
        .and_then(|row| row.get(hinge_col))
        .map_or(DVec3::Y, |p| (*p - pivot).as_dvec3().normalize_or(DVec3::Y));
    let axis = rail * f64::from(sign * hang);
    prim.custom_hinge_axis = Some(axis);
    let mut liner = part(
        &format!("{path}Liner"),
        P38PartRole::CabinExterior,
        WHEEL_WELL_ZINC,
        rest,
        door_liner(&local),
    );
    liner.custom_hinge_axis = Some(axis);
    [prim, liner]
}

// Give the rendered door a separately shaded inside and a return at its edge.
// This is a visual shell, not a measured skin gauge or a reconstruction of
// the hidden ribs. Its depth is bounded by the existing stowed-tread check.
// Keep the exterior skin and hinge line on the original loft.
const DOOR_VISUAL_THICKNESS_M: f32 = 0.0006;

fn door_liner(outer: &[Vec<Vec3>]) -> MeshBuilder {
    let inward = Vec3::Z * DOOR_VISUAL_THICKNESS_M;
    let inner: Vec<Vec<Vec3>> = outer
        .iter()
        .map(|row| row.iter().map(|&p| p + inward).collect())
        .collect();
    let mut shell = MeshBuilder::new();
    shell.loft_open(&inner, Inside::Point(-Vec3::Z));
    let row_centre = |row: &[Vec3]| row.iter().copied().sum::<Vec3>() / row.len().max(1) as f32;
    let (Some(front), Some(aft)) = (outer.first(), outer.last()) else {
        return shell;
    };
    for (row, out) in [(front, Vec3::Y), (aft, -Vec3::Y)] {
        for edge in row.windows(2) {
            if let [a, b] = edge {
                shell.polygon(&[*a, *b, *b + inward, *a + inward], out);
            }
        }
    }
    for pair in outer.windows(2) {
        if let [a, b] = pair {
            for (a_edge, b_edge) in [(a.first(), b.first()), (a.last(), b.last())] {
                if let Some((&p, &q)) = a_edge.zip(b_edge) {
                    let out = (p + q - row_centre(a) - row_centre(b)).with_z(0.0);
                    shell.polygon(&[p, q, q + inward, p + inward], out);
                }
            }
        }
    }
    shell
}

/// The nose-gear bay in the gondola keel (stations scaled from the Lightning I station
/// figure); the ceiling stays under the cockpit floor.
pub(crate) const NOSE_BAY: Bay = Bay {
    fs: (42.0, 148.0),
    centre_x: 0.0,
    // Each door hangs about 15 in below the keel in the 339th FS photograph of 43-2239
    // (to about 3 in), which the doors of an opening this wide do.
    half_width: 10.75 * 0.0254,
};

/// The main-gear bay under the boom on `side` (stations the mean of the two manuals'
/// figures); the wheel hangs `3 in` outboard of the boom centreline (`198 in` tread on
/// `96 in` booms).
pub(crate) fn main_bay(side: f32) -> Bay {
    Bay {
        fs: (162.5, 264.0),
        centre_x: side * (crate::stations::BOOM_X + 0.75 * 0.0254),
        half_width: 11.6 * 0.0254,
    }
}
