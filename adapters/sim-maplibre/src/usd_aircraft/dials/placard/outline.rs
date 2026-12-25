//! Printed vector artwork. Horizontal integration keeps fine diagonals and
//! counters visible even on a heavily minified plate. Alpha is lamp emission.

use sim_indicate::FaceBake;

/// Fill endpoint pairs in normalized atlas coordinates with an even-odd rule.
/// Invalid artwork falls back to the plate's ordinary text.
pub(super) fn print(
    edges: &[[f32; 2]],
    width: u32,
    height: u32,
    colors: [[u8; 3]; 2],
) -> Option<FaceBake> {
    let (segments, tail) = edges.as_chunks::<2>();
    if !tail.is_empty()
        || segments.is_empty()
        || segments.len() > 8192
        || edges.iter().flatten().any(|n| !(0.0..=1.0).contains(n))
    {
        return None;
    }
    let [paper, ink] = colors.map(|c| c.map(f32::from));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    let mut coverage = vec![0.0_f32; width as usize];
    let mut xs = Vec::new();
    for row in 0..height {
        coverage.fill(0.);
        for sub in 0..4 {
            let y = (row as f32 + (sub as f32 + 0.5) * 0.25) / height as f32;
            xs.clear();
            for &[[x0, y0], [x1, y1]] in segments {
                if (y0 > y) != (y1 > y) {
                    xs.push((x0 + (x1 - x0) * ((y - y0) / (y1 - y0))) * width as f32);
                }
            }
            xs.sort_unstable_by(f32::total_cmp);
            let (runs, unmatched) = xs.as_chunks::<2>();
            if !unmatched.is_empty() {
                return None;
            }
            for &[left, right] in runs {
                let first = left.floor() as usize;
                let end = right.ceil().min(width as f32) as usize;
                for (i, alpha) in coverage.get_mut(first..end)?.iter_mut().enumerate() {
                    let x = (first + i) as f32;
                    *alpha += 0.25 * (right.min(x + 1.) - left.max(x));
                }
            }
        }
        for &a in &coverage {
            for (bg, fg) in paper.into_iter().zip(ink) {
                rgba.push((bg + a * (fg - bg)).round() as u8);
            }
            rgba.push(0);
        }
    }
    Some(FaceBake {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_stay_unprinted_and_edges_have_fractional_coverage() {
        let edges = [
            [0.125, 0.],
            [0.125, 1.],
            [0.875, 1.],
            [0.875, 0.],
            [0.375, 1.],
            [0.375, 0.],
            [0.625, 0.],
            [0.625, 1.],
        ];
        let colors = [[0; 3], [200; 3]];
        let face = print(&edges, 8, 1, colors);
        let red = face.map(|f| f.rgba.into_iter().step_by(4).collect::<Vec<_>>());
        assert_eq!(red, Some(vec![0, 200, 200, 0, 0, 200, 200, 0]));
        let small = print(&edges, 4, 1, colors);
        assert!(small.is_some_and(|f| f.rgba == [100, 100, 100, 0].repeat(4)));
        assert!(print(&[[0., 0.]], 8, 1, colors).is_none());
    }
}
