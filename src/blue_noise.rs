//! A tiling blue-noise pattern, made once on first use.
//!
//! Blue noise spreads its values so that close ones are never next to each
//! other, which leaves grain without clumps or a visible grid. Made with
//! Ulichney's void-and-cluster method.

use std::sync::OnceLock;

/// Side of the tile. A power of two, so it wraps with a mask.
const SIDE: usize = 64;
const AREA: usize = SIDE * SIDE;
const SIGMA: f32 = 1.5;

/// The place of pixel `(x, y)` in [`thresholds`].
pub(crate) fn index(x: u32, y: u32) -> usize {
    (y as usize % SIDE) * SIDE + x as usize % SIDE
}

/// Evenly spread values between -0.5 and 0.5, one per pixel of the tile.
pub(crate) fn thresholds() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        ranks()
            .into_iter()
            .map(|rank| (rank as f32 + 0.5) / AREA as f32 - 0.5)
            .collect()
    })
}

/// A set of pixels, and how crowded it is around every pixel of the tile.
#[derive(Clone)]
struct Pattern {
    on: Vec<bool>,
    crowding: Vec<f32>,
    falloff: Vec<f32>,
}

impl Pattern {
    fn new() -> Self {
        let falloff = (0..AREA)
            .map(|i| {
                let wrapped = |d: usize| d.min(SIDE - d) as f32;
                let (dx, dy) = (wrapped(i % SIDE), wrapped(i / SIDE));
                (-(dx * dx + dy * dy) / (2.0 * SIGMA * SIGMA)).exp()
            })
            .collect();
        Self {
            on: vec![false; AREA],
            crowding: vec![0.0; AREA],
            falloff,
        }
    }

    fn set(&mut self, at: usize, on: bool) {
        self.on[at] = on;
        let sign = if on { 1.0 } else { -1.0 };
        let (x, y) = (at % SIDE, at / SIDE);
        for (i, crowding) in self.crowding.iter_mut().enumerate() {
            let dx = (i % SIDE + SIDE - x) % SIDE;
            let dy = (i / SIDE + SIDE - y) % SIDE;
            *crowding += sign * self.falloff[dy * SIDE + dx];
        }
    }

    /// The set pixel with the most set pixels around it.
    fn tightest_cluster(&self) -> usize {
        self.pick(true, |a, b| a > b)
    }

    /// The unset pixel with the fewest set pixels around it.
    fn largest_void(&self) -> usize {
        self.pick(false, |a, b| a < b)
    }

    fn pick(&self, on: bool, better: impl Fn(f32, f32) -> bool) -> usize {
        let mut candidates = (0..AREA).filter(|&i| self.on[i] == on);
        let first = candidates
            .next()
            .expect("the pattern is never empty or full here");
        candidates.fold(first, |best, i| {
            if better(self.crowding[i], self.crowding[best]) {
                i
            } else {
                best
            }
        })
    }
}

/// Every pixel's place in an order that keeps any first part evenly spread.
fn ranks() -> Vec<usize> {
    let mut start = Pattern::new();
    let initial = AREA / 10;
    let mut seed = 0x2545_f491u32;
    let mut count = 0;
    while count < initial {
        // xorshift: any fixed scatter will do.
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let at = seed as usize % AREA;
        if !start.on[at] {
            start.set(at, true);
            count += 1;
        }
    }
    // Move pixels from clusters into voids until that changes nothing.
    for _ in 0..AREA {
        let from = start.tightest_cluster();
        start.set(from, false);
        let to = start.largest_void();
        start.set(to, true);
        if from == to {
            break;
        }
    }

    let mut ranks = vec![0; AREA];
    let mut shrinking = start.clone();
    for rank in (0..initial).rev() {
        let at = shrinking.tightest_cluster();
        shrinking.set(at, false);
        ranks[at] = rank;
    }
    for rank in initial..AREA {
        let at = start.largest_void();
        start.set(at, true);
        ranks[at] = rank;
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rank_appears_once() {
        let mut ranks = ranks();
        ranks.sort_unstable();
        assert!(ranks.into_iter().eq(0..AREA));
    }

    #[test]
    fn neighbours_differ_more_than_in_random_noise() {
        let t = thresholds();
        let total: f32 = (0..SIDE as u32)
            .flat_map(|y| (0..SIDE as u32).map(move |x| (x, y)))
            .map(|(x, y)| (t[index(x, y)] - t[index(x + 1, y)]).abs())
            .sum();
        // Independent random values differ by a third on average.
        assert!(total / AREA as f32 > 0.36, "{}", total / AREA as f32);
    }
}
