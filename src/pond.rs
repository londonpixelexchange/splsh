//! The water: heights on a grid, and the wave rule that moves them.
//!
//! Same wave rule as the TeleBASIC pond, but with real numbers for the
//! heights, so no rounding tricks are needed:
//!     new = damping * ((L + R + U + D) / 2 - old)

use crate::colour::{FADES, LEVELS};

/// With --pool 1: how much lighter the pool of light is at most.
pub const POOL_LIGHT: f64 = 9.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edges {
    /// The water outside the window is held flat, so waves bounce back upside down.
    Reflect,
    /// The water is damped more and more towards the border, as if the pond went on.
    Absorb,
    /// A wave that leaves one side comes back in on the opposite side.
    Wrap,
}

impl Edges {
    pub const ALL: [Edges; 3] = [Edges::Reflect, Edges::Absorb, Edges::Wrap];

    pub fn name(self) -> &'static str {
        match self {
            Edges::Reflect => "reflect",
            Edges::Absorb => "absorb",
            Edges::Wrap => "wrap",
        }
    }

    pub fn from_name(name: &str) -> Edges {
        Edges::ALL
            .into_iter()
            .find(|e| e.name() == name)
            .expect("known edges")
    }

    pub fn next(self) -> Edges {
        let i = Edges::ALL.iter().position(|&e| e == self).unwrap();
        Edges::ALL[(i + 1) % Edges::ALL.len()]
    }
}

pub struct Pond {
    pub w: usize,
    pub h: usize,
    damping: f64,
    edges: Edges,
    cur: Vec<f64>,
    old: Vec<f64>,
    settled: bool,
    zero_row: Vec<f64>,
    k: Vec<f64>,
    pool: Option<Vec<f64>>,
    fade: Option<Vec<usize>>,
}

/// How much lighter each cell looks, row after row: a soft pool of light up
/// and to the left that fades away.
pub fn pool_of_light(w: usize, h: usize, strength: f64) -> Vec<f64> {
    let (wf, hf) = (w as f64, h as f64);
    let (cx, cy) = (0.3 * (wf - 1.0), 0.25 * (hf - 1.0));
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f64 - cx) / wf).hypot(0.6 * (y as f64 - cy) / hf);
            out.push(strength * POOL_LIGHT * (0.5 - 1.3 * d));
        }
    }
    out
}

/// How far each cell fades towards the background, row after row, as a step
/// from 0 (not at all) to FADES - 1 (all background). Nothing in the middle,
/// most in the corners; a bigger amount spreads further in.
pub fn vignette_fades(w: usize, h: usize, amount: f64) -> Vec<usize> {
    let hw = (w.max(2) - 1) as f64 / 2.0;
    let hh = (h.max(2) - 1) as f64 / 2.0;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (ex, ey) = ((x as f64 - hw) / hw, (y as f64 - hh) / hh);
            let corners = ((ex * ex + ey * ey) / 2.0).powf(1.5);
            out.push(((1.0 - (-1.6 * amount * corners).exp()) * (FADES - 1) as f64 + 0.5) as usize);
        }
    }
    out
}

impl Pond {
    pub fn new(w: usize, h: usize, damping: f64, edges: Edges) -> Pond {
        let n = w * h;
        let mut pond = Pond {
            w,
            h,
            damping,
            edges,
            cur: vec![0.0; n],
            old: vec![0.0; n],
            settled: true,
            zero_row: vec![0.0; w],
            k: Vec::new(),
            pool: None,
            fade: None,
        };
        pond.set_edges(edges);
        pond
    }

    /// The edges, and each cell's damping to go with them.
    pub fn set_edges(&mut self, edges: Edges) {
        let (w, h, k) = (self.w, self.h, self.damping);
        self.edges = edges;
        self.k = if edges == Edges::Absorb {
            // a sponge round the border: damping grows smoothly towards the edge
            let band = (w.min(h) / 5).max(3) as i64;
            let mut ks = Vec::with_capacity(w * h);
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let d = x.min(y).min(w as i64 - 1 - x).min(h as i64 - 1 - y);
                    let f = ((band - d) as f64 / band as f64).max(0.0);
                    ks.push(k * (1.0 - 0.35 * f * f));
                }
            }
            ks
        } else {
            vec![k; w * h]
        };
    }

    pub fn drop(&mut self, x: i64, y: i64, radius: f64) {
        self.drop_with(x, y, radius, 20.0);
    }

    pub fn drop_with(&mut self, x: i64, y: i64, radius: f64, strength: f64) {
        let (w, h, r) = (self.w as i64, self.h as i64, radius as i64);
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f64).sqrt();
                if d >= radius {
                    continue;
                }
                let (mut xx, mut yy) = (x + dx, y + dy);
                if self.edges == Edges::Wrap {
                    xx = xx.rem_euclid(w);
                    yy = yy.rem_euclid(h);
                }
                if (0..w).contains(&xx) && (0..h).contains(&yy) {
                    let v = strength * 0.5 * (1.0 + (std::f64::consts::PI * d / radius).cos());
                    self.cur[yy as usize * self.w + xx as usize] = v;
                    self.settled = false;
                }
            }
        }
    }

    pub fn settled(&self) -> bool {
        self.settled
    }

    pub fn step(&mut self) {
        if self.settled {
            return;
        }
        let (w, h) = (self.w, self.h);
        let wrap = self.edges == Edges::Wrap;
        let cur = &self.cur;
        // Each update reads only its own old height, so overwrite it in place.
        for y in 0..h {
            let start = y * w;
            let row = &cur[start..start + w];
            let above = if y > 0 {
                &cur[start - w..start]
            } else if wrap {
                &cur[cur.len() - w..]
            } else {
                &self.zero_row[..w]
            };
            let below = if y + 1 < h {
                &cur[start + w..start + 2 * w]
            } else if wrap {
                &cur[..w]
            } else {
                &self.zero_row[..w]
            };
            let old = &mut self.old[start..start + w];
            let k = &self.k[start..start + w];
            let update = |x: usize, left: f64, right: f64, prev: f64| {
                let sum = left + right + above[x] + below[x];
                let v = (sum * 0.5 - prev) * k[x];
                if v.abs() < 1e-4 { 0.0 } else { v }
            };
            let left = if wrap { row[w - 1] } else { 0. };
            let right = if wrap { row[0] } else { 0. };
            old[0] = update(0, left, row.get(1).copied().unwrap_or(right), old[0]);
            for x in 1..w - 1 {
                old[x] = update(x, row[x - 1], row[x + 1], old[x]);
            }
            if w > 1 {
                old[w - 1] = update(w - 1, row[w - 2], right, old[w - 1]);
            }
        }
        std::mem::swap(&mut self.old, &mut self.cur);
        // A flat surface can still move if the preceding heights were nonzero.
        self.settled = self.cur.iter().chain(&self.old).all(|&v| v == 0.0);
    }

    pub fn quiet(&self) -> bool {
        self.settled || !self.cur.iter().any(|v| v.abs() >= 0.05)
    }

    pub fn dripping_paused(&self) -> bool {
        !self.settled && self.cur.iter().any(|v| v.abs() > 0.5)
    }

    #[cfg(test)]
    pub fn peak(&self) -> f64 {
        if self.settled {
            return 0.0;
        }
        self.cur.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    pub fn set_pool(&mut self, strength: f64, vignette: f64) {
        self.pool = (strength != 0.0).then(|| pool_of_light(self.w, self.h, strength));
        self.fade = (vignette != 0.0).then(|| {
            vignette_fades(self.w, self.h, vignette)
                .into_iter()
                .map(|f| f * LEVELS)
                .collect()
        });
    }

    /// Colour-table steps in row order, reusing the frame buffer.
    pub fn levels(&self, out: &mut Vec<usize>) {
        let scale = (LEVELS - 1) as f64 / 40.0;
        let top = (LEVELS - 1) as i64;
        out.clear();
        out.extend(self.cur.iter().enumerate().map(|(i, &height)| {
            let v = self.pool.as_ref().map_or(height, |p| height + p[i]);
            let step = (((v + 20.0) * scale + 0.5) as i64).clamp(0, top) as usize;
            step + self.fade.as_ref().map_or(0, |f| f[i])
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_water_stays_still() {
        let mut p = Pond::new(20, 10, 0.98, Edges::Reflect);
        for _ in 0..10 {
            p.step();
        }
        assert_eq!(p.peak(), 0.0);
    }

    #[test]
    fn a_drop_spreads_and_dies_away() {
        for edges in Edges::ALL {
            let mut p = Pond::new(40, 30, 0.98, edges);
            p.drop(20, 15, 4.5);
            assert!(p.peak() > 19.0);
            for _ in 0..2000 {
                p.step();
            }
            assert_eq!(p.peak(), 0.0, "{}", edges.name());
        }
    }

    #[test]
    fn drops_off_the_edge_are_clipped_or_wrapped() {
        let mut p = Pond::new(10, 10, 0.98, Edges::Reflect);
        p.drop(0, 0, 4.5);
        p.drop(-3, 50, 4.5);
        let mut q = Pond::new(10, 10, 0.98, Edges::Wrap);
        q.drop(0, 0, 4.5);
        assert!(q.cur[9 * 10 + 9] > 0.0); // came round the corner
    }

    #[test]
    fn flat_surface_can_still_have_momentum() {
        let mut p = Pond::new(1, 1, 0.98, Edges::Reflect);
        p.drop(0, 0, 1.0);
        p.step();
        assert!(p.quiet());
        assert!(!p.settled());
        p.step();
        assert!(p.dripping_paused());
    }

    #[test]
    fn tiny_ponds() {
        for edges in Edges::ALL {
            let mut p = Pond::new(1, 1, 0.98, edges);
            p.set_pool(1.0, 3.0);
            p.drop(0, 0, 4.5);
            p.step();
            p.levels(&mut Vec::new());
        }
    }
}
