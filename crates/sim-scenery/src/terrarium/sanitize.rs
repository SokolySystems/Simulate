use std::collections::VecDeque;

use super::TerrariumTile;

const EARTH_MIN_PHYSICAL_M: f32 = -11_500.0;
const EARTH_MAX_PHYSICAL_M: f32 = 9_500.0;
const DEEP_VOID_SEED_M: f32 = -450.0;
const DEEP_CLIFF_M: f32 = 200.0;
const COASTAL_VOID_SEED_M: f32 = -150.0;
const COASTAL_CLIFF_M: f32 = 140.0;
const HIGH_ZOOM_FRINGE_M: f32 = -50.0;

impl TerrariumTile {
    /// Detects and inpaints Mapzen Terrarium nodata voids (`-32_768 m` / resampled coastal
    /// cliffs) for a Web Mercator tile at `zoom`, preserving smooth deep-ocean bathymetry and
    /// real relief. Returns the number of replaced texels (`0` when the tile is already clean).
    pub fn sanitize_nodata(&mut self, zoom: u8) -> usize {
        if !self.has_potential_voids(zoom) {
            return 0;
        }
        let width = self.width as usize;
        let height = self.height as usize;
        if width == 0 || height == 0 || self.heights_m.len() != width.saturating_mul(height) {
            return 0;
        }
        let (mut void_mask, mut queue, mut replaced) = self.seed_void_mask(zoom, width, height);
        if queue.is_empty() {
            return 0;
        }
        self.flood_void_fringe(
            zoom,
            width,
            height,
            &mut void_mask,
            &mut queue,
            &mut replaced,
        );
        self.inpaint_wavefront(width, height, &mut void_mask);
        replaced
    }

    fn has_potential_voids(&self, zoom: u8) -> bool {
        self.heights_m.iter().any(|&h| {
            !h.is_finite()
                || !(EARTH_MIN_PHYSICAL_M..=EARTH_MAX_PHYSICAL_M).contains(&h)
                || (zoom >= 9 && h < DEEP_VOID_SEED_M)
                || (zoom >= 11 && h < COASTAL_VOID_SEED_M)
        })
    }

    fn seed_void_mask(
        &self,
        zoom: u8,
        width: usize,
        height: usize,
    ) -> (Vec<bool>, VecDeque<usize>, usize) {
        let len = self.heights_m.len();
        let mut void_mask = vec![false; len];
        let mut queue = VecDeque::new();
        let mut replaced = 0_usize;

        for (idx, &h) in self.heights_m.iter().enumerate() {
            let x = idx % width;
            let y = idx / width;
            let is_seed = is_physical_void(h) || self.is_cliff_void(zoom, x, y, width, height, h);
            if is_seed && let Some(slot) = void_mask.get_mut(idx) {
                *slot = true;
                queue.push_back(idx);
                replaced = replaced.wrapping_add(1);
            }
        }
        (void_mask, queue, replaced)
    }

    fn is_cliff_void(
        &self,
        zoom: u8,
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        h: f32,
    ) -> bool {
        let deep = zoom >= 9 && h < DEEP_VOID_SEED_M;
        let coastal = zoom >= 11 && h < COASTAL_VOID_SEED_M;
        if !deep && !coastal {
            return false;
        }
        neighbors_4(x, y, width, height)
            .into_iter()
            .flatten()
            .filter_map(|nidx| self.heights_m.get(nidx).copied())
            .any(|nh| {
                nh.is_finite()
                    && ((deep && nh - h > DEEP_CLIFF_M) || (coastal && nh - h > COASTAL_CLIFF_M))
            })
    }

    fn flood_void_fringe(
        &self,
        zoom: u8,
        width: usize,
        height: usize,
        void_mask: &mut [bool],
        queue: &mut VecDeque<usize>,
        replaced: &mut usize,
    ) {
        let fringe_limit = if zoom >= 10 {
            HIGH_ZOOM_FRINGE_M
        } else {
            DEEP_VOID_SEED_M
        };
        while let Some(idx) = queue.pop_front() {
            let x = idx % width;
            let y = idx / width;
            for nidx in neighbors_4(x, y, width, height).into_iter().flatten() {
                let already_void = void_mask.get(nidx).copied().unwrap_or(true);
                let nh = self.heights_m.get(nidx).copied().unwrap_or(0.0);
                if !already_void
                    && (!nh.is_finite() || nh < fringe_limit)
                    && let Some(slot) = void_mask.get_mut(nidx)
                {
                    *slot = true;
                    queue.push_back(nidx);
                    *replaced = replaced.wrapping_add(1);
                }
            }
        }
    }

    fn inpaint_wavefront(&mut self, width: usize, height: usize, void_mask: &mut [bool]) {
        let len = void_mask.len();
        let mut wave = VecDeque::new();
        let mut queued = vec![false; len];

        for (idx, &is_void) in void_mask.iter().enumerate() {
            if !is_void {
                continue;
            }
            let x = idx % width;
            let y = idx / width;
            let touches_valid = neighbors_4(x, y, width, height)
                .into_iter()
                .flatten()
                .any(|nidx| void_mask.get(nidx) == Some(&false));
            if touches_valid && let Some(q) = queued.get_mut(idx) {
                *q = true;
                wave.push_back(idx);
            }
        }

        while let Some(idx) = wave.pop_front() {
            let x = idx % width;
            let y = idx / width;
            let mut sum = 0.0_f64;
            let mut count = 0_u32;
            for nidx in neighbors_4(x, y, width, height).into_iter().flatten() {
                if void_mask.get(nidx) == Some(&false)
                    && let Some(&nh) = self.heights_m.get(nidx)
                    && nh.is_finite()
                {
                    sum += f64::from(nh);
                    count = count.wrapping_add(1);
                }
            }
            if count > 0 {
                if let Some(h) = self.heights_m.get_mut(idx) {
                    *h = (sum / f64::from(count)) as f32;
                }
                if let Some(v) = void_mask.get_mut(idx) {
                    *v = false;
                }
                for nidx in neighbors_4(x, y, width, height).into_iter().flatten() {
                    if void_mask.get(nidx) == Some(&true)
                        && queued.get(nidx) == Some(&false)
                        && let Some(q) = queued.get_mut(nidx)
                    {
                        *q = true;
                        wave.push_back(nidx);
                    }
                }
            }
        }

        for (idx, &still_void) in void_mask.iter().enumerate() {
            if still_void && let Some(h) = self.heights_m.get_mut(idx) {
                *h = 0.0;
            }
        }
    }
}

fn is_physical_void(h: f32) -> bool {
    !h.is_finite() || !(EARTH_MIN_PHYSICAL_M..=EARTH_MAX_PHYSICAL_M).contains(&h)
}

fn neighbors_4(x: usize, y: usize, width: usize, height: usize) -> [Option<usize>; 4] {
    [
        (x > 0).then(|| y.saturating_mul(width).saturating_add(x.saturating_sub(1))),
        (x.wrapping_add(1) < width)
            .then(|| y.saturating_mul(width).saturating_add(x.wrapping_add(1))),
        (y > 0).then(|| y.saturating_sub(1).saturating_mul(width).saturating_add(x)),
        (y.wrapping_add(1) < height)
            .then(|| y.wrapping_add(1).saturating_mul(width).saturating_add(x)),
    ]
}
