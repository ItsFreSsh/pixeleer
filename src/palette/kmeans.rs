//! K-means refinement, seeded from median cut so results are deterministic.

use super::{Sample, median_cut};
use crate::color::{Vec3, nearest};

/// Options for [`PaletteMethod::KMeans`](super::PaletteMethod::KMeans).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct KMeansOptions {
    /// Upper bound on refinement passes; stops early once stable.
    /// `0` gives plain median cut.
    pub max_iterations: u32,
}

impl Default for KMeansOptions {
    fn default() -> Self {
        Self { max_iterations: 16 }
    }
}

pub(super) fn run(samples: &[Sample], n: usize, opts: &KMeansOptions) -> Vec<Vec3> {
    let mut centroids = median_cut::run(samples, n);
    let k = centroids.len();
    let mut assignment = vec![usize::MAX; samples.len()];

    for _ in 0..opts.max_iterations {
        let mut changed = false;
        for (slot, s) in assignment.iter_mut().zip(samples) {
            let c = nearest(&centroids, s.v);
            if *slot != c {
                *slot = c;
                changed = true;
            }
        }
        if !changed {
            break;
        }

        let mut sums = vec![[0f64; 4]; k];
        for (&c, s) in assignment.iter().zip(samples) {
            for axis in 0..3 {
                sums[c][axis] += f64::from(s.v[axis]) * s.w;
            }
            sums[c][3] += s.w;
        }
        for (centroid, sum) in centroids.iter_mut().zip(&sums) {
            // An empty cluster keeps its old position.
            if sum[3] > 0.0 {
                *centroid = [0, 1, 2].map(|a| (sum[a] / sum[3]) as f32);
            }
        }
    }
    centroids
}
