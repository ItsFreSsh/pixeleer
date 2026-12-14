//! Median cut: split the color group with the most spread, at its median,
//! until there are enough groups. Each group's average becomes a color.

use super::{Sample, weighted_mean};
use crate::color::Vec3;

struct Bucket {
    indices: Vec<usize>,
    mean: Vec3,
    /// Weighted sum of squared deviations per axis.
    spread: [f64; 3],
}

impl Bucket {
    fn new(indices: Vec<usize>, samples: &[Sample]) -> Self {
        let mean = weighted_mean(indices.iter().map(|&i| &samples[i])).unwrap_or_default();
        let mut spread = [0f64; 3];
        for &i in &indices {
            let s = &samples[i];
            for axis in 0..3 {
                let d = f64::from(s.v[axis] - mean[axis]);
                spread[axis] += s.w * d * d;
            }
        }
        Self {
            indices,
            mean,
            spread,
        }
    }

    fn error(&self) -> f64 {
        self.spread.iter().sum()
    }

    /// Split along the axis with the most spread, at the weighted median.
    fn split(mut self, samples: &[Sample]) -> (Self, Self) {
        let axis = (0..3)
            .max_by(|&a, &b| self.spread[a].total_cmp(&self.spread[b]))
            .unwrap_or(0);
        self.indices
            .sort_by(|&a, &b| samples[a].v[axis].total_cmp(&samples[b].v[axis]));

        let half: f64 = self.indices.iter().map(|&i| samples[i].w).sum::<f64>() / 2.0;
        let mut acc = 0.0;
        let mut cut = self.indices.len() / 2;
        for (pos, &i) in self.indices.iter().enumerate() {
            acc += samples[i].w;
            if acc >= half {
                cut = pos + 1;
                break;
            }
        }
        // Both halves must keep at least one sample.
        let cut = cut.clamp(1, self.indices.len() - 1);
        let right = self.indices.split_off(cut);
        (Self::new(self.indices, samples), Self::new(right, samples))
    }
}

/// At most `n` centroids for `samples` (fewer if they can't be split further).
pub(super) fn run(samples: &[Sample], n: usize) -> Vec<Vec3> {
    if samples.is_empty() || n == 0 {
        return Vec::new();
    }
    let mut buckets = vec![Bucket::new((0..samples.len()).collect(), samples)];
    while buckets.len() < n {
        let Some(i) = buckets
            .iter()
            .enumerate()
            .filter(|(_, b)| b.indices.len() > 1 && b.error() > 0.0)
            .max_by(|a, b| a.1.error().total_cmp(&b.1.error()))
            .map(|(i, _)| i)
        else {
            break;
        };
        let (left, right) = buckets.swap_remove(i).split(samples);
        buckets.push(left);
        buckets.push(right);
    }
    buckets.into_iter().map(|b| b.mean).collect()
}
