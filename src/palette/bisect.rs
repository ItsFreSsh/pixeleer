//! Interval halving along lightness: sort the colors from darkest to
//! lightest, take the two ends, then keep picking the color halfway along the
//! widest remaining gap (½, then ¼ and ¾, then the eighths…).
//!
//! The result is a palette spread evenly over the image's range of light and
//! dark, whatever most of its pixels look like, a bit like posterizing but
//! with colors taken from the photo.

use super::Sample;
use crate::color::{ColorSpace, Vec3};

/// One sample, keyed by Oklab lightness.
#[derive(Clone, Copy)]
struct Keyed {
    lightness: f32,
    index: usize,
}

struct Gap {
    /// Position in `sorted` of the picked colors at either end.
    lo: usize,
    hi: usize,
}

pub(super) fn run(samples: &[Sample], space: ColorSpace, max_colors: usize) -> Vec<Vec3> {
    let mut sorted: Vec<Keyed> = samples
        .iter()
        .enumerate()
        .map(|(index, s)| Keyed {
            lightness: ColorSpace::Oklab.to_vec(space.from_vec(s.v))[0],
            index,
        })
        .collect();
    sorted.sort_by(|a, b| a.lightness.total_cmp(&b.lightness).then(a.index.cmp(&b.index)));

    let (first, last) = (0, sorted.len() - 1);
    if max_colors == 1 {
        let pick = pick_between(&sorted, samples, first, last).unwrap_or(first);
        return vec![samples[sorted[pick].index].v];
    }

    let mut picked = vec![first, last];
    let mut gaps = vec![Gap { lo: first, hi: last }];

    while picked.len() < max_colors {
        // Widest gap that still has colors inside it.
        let Some(widest) = (0..gaps.len())
            .filter(|&g| gaps[g].hi - gaps[g].lo > 1)
            .max_by(|&a, &b| {
                width(&sorted, &gaps[a])
                    .total_cmp(&width(&sorted, &gaps[b]))
                    .then(b.cmp(&a))
            })
        else {
            break;
        };
        let gap = gaps.swap_remove(widest);
        let Some(pick) = pick_between(&sorted, samples, gap.lo, gap.hi) else {
            continue;
        };
        picked.push(pick);
        gaps.push(Gap { lo: gap.lo, hi: pick });
        gaps.push(Gap { lo: pick, hi: gap.hi });
    }

    picked.into_iter().map(|p| samples[sorted[p].index].v).collect()
}

fn width(sorted: &[Keyed], gap: &Gap) -> f32 {
    sorted[gap.hi].lightness - sorted[gap.lo].lightness
}

/// The color halfway (in lightness) between positions `lo` and `hi`.
///
/// Many colors share a lightness, so among those close to the midpoint (within
/// a quarter of the gap) the most used one wins, rather than whichever odd
/// pixel happens to sit exactly there. Falls back to the closest color.
fn pick_between(sorted: &[Keyed], samples: &[Sample], lo: usize, hi: usize) -> Option<usize> {
    if hi - lo < 2 {
        return None;
    }
    let (from, to) = (sorted[lo].lightness, sorted[hi].lightness);
    let middle = (from + to) / 2.0;
    let reach = (to - from) / 4.0;
    let inside = lo + 1..hi;

    let off = |p: usize| (sorted[p].lightness - middle).abs();
    let weight = |p: usize| samples[sorted[p].index].w;

    let near = inside
        .clone()
        .filter(|&p| off(p) <= reach)
        .max_by(|&a, &b| weight(a).total_cmp(&weight(b)).then(off(b).total_cmp(&off(a))));

    near.or_else(|| inside.min_by(|&a, &b| off(a).total_cmp(&off(b))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;

    fn greys(levels: impl IntoIterator<Item = u8>) -> Vec<Sample> {
        levels
            .into_iter()
            .map(|g| Sample {
                v: ColorSpace::Oklab.to_vec(Rgb::new(g, g, g)),
                w: 1.0,
            })
            .collect()
    }

    fn picked_greys(samples: &[Sample], n: usize) -> Vec<u8> {
        let mut out: Vec<u8> = run(samples, ColorSpace::Oklab, n)
            .into_iter()
            .map(|v| ColorSpace::Oklab.from_vec(v).0[0])
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn takes_the_ends_then_halves() {
        let samples = greys(0..=255);
        let two = picked_greys(&samples, 2);
        assert_eq!(two, vec![0, 255]);

        let three = picked_greys(&samples, 3);
        let mid = three[1];
        // Halfway in perceived lightness, which is lighter than 128 in sRGB.
        assert!((90..=130).contains(&mid), "{three:?}");

        let five = picked_greys(&samples, 5);
        assert_eq!(five.len(), 5);
        assert!(
            five.contains(&0) && five.contains(&255) && five.contains(&mid),
            "{five:?}"
        );
    }

    #[test]
    fn prefers_the_most_used_color_near_the_middle() {
        let mut samples = greys([0, 255]);
        let lots = Sample {
            v: ColorSpace::Oklab.to_vec(Rgb::new(200, 60, 40)),
            w: 50.0,
        };
        let odd = Sample {
            v: ColorSpace::Oklab.to_vec(Rgb::new(100, 100, 100)),
            w: 1.0,
        };
        samples.extend([odd, lots]);
        let picked = run(&samples, ColorSpace::Oklab, 3);
        assert!(picked.contains(&lots.v));
    }

    #[test]
    fn stops_when_colors_run_out() {
        let samples = greys([0, 128, 255]);
        assert_eq!(run(&samples, ColorSpace::Oklab, 10).len(), 3);
    }

    #[test]
    fn one_color_is_the_middle() {
        let samples = greys([0, 120, 255]);
        assert_eq!(picked_greys(&samples, 1), vec![120]);
    }
}
