//! Choosing a limited set of colors that represents an image.

mod bisect;
mod kmeans;
mod median_cut;
pub mod presets;

pub use kmeans::KMeansOptions;
pub use presets::Preset;

use crate::color::{ColorSpace, Rgb, Vec3};
use crate::histogram::Histogram;

/// How the palette is chosen.
///
/// With `serde`: `{ "type": "median_cut" }`, `{ "type": "bisect" }`,
/// `{ "type": "kmeans", "max_iterations": 16 }` or
/// `{ "type": "fixed", "colors": ["#000000", "#ffffff"] }`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "snake_case")
)]
pub enum PaletteMethod {
    /// Repeatedly split the group of colors with the most spread in half.
    /// Fast and predictable.
    MedianCut,
    /// Start from median cut, then move each color to the average of the
    /// pixels closest to it until nothing changes. Slower, closer fit.
    #[cfg_attr(feature = "serde", serde(rename = "kmeans"))]
    KMeans(KMeansOptions),
    /// Sort the colors from darkest to lightest, take both ends, then keep
    /// taking the color halfway along the widest gap. Spreads the palette
    /// evenly over light and dark rather than following where most pixels are.
    Bisect,
    /// Use exactly these colors, whatever the image looks like. The color
    /// limit and vividness don't apply.
    Fixed(FixedPalette),
}

/// Options for [`PaletteMethod::Fixed`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FixedPalette {
    /// `1..=256` colors.
    pub colors: Vec<Rgb>,
}

impl PaletteMethod {
    /// Use exactly these colors.
    pub fn fixed(colors: impl IntoIterator<Item = Rgb>) -> Self {
        Self::Fixed(FixedPalette {
            colors: colors.into_iter().collect(),
        })
    }
}

impl Default for PaletteMethod {
    fn default() -> Self {
        Self::KMeans(KMeansOptions::default())
    }
}

/// A histogram entry converted into the working color space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub v: Vec3,
    pub w: f64,
}

/// Pick at most `max_colors` colors for `histogram`.
///
/// `vividness` (`0.0..=1.0`) gives saturated colors extra weight, so small
/// areas of strong color can win a palette slot over large dull areas, and
/// averaged colors lean towards their most saturated members. `0.0` weighs
/// every pixel the same.
///
/// Returns fewer when the image has fewer distinct colors. The result is
/// sorted and has no duplicates.
pub fn extract(
    histogram: &Histogram,
    max_colors: usize,
    method: &PaletteMethod,
    space: ColorSpace,
    vividness: f32,
) -> Vec<Rgb> {
    if let PaletteMethod::Fixed(fixed) = method {
        let mut colors = fixed.colors.clone();
        colors.sort_unstable();
        colors.dedup();
        return colors;
    }
    if histogram.is_empty() || max_colors == 0 {
        return Vec::new();
    }
    if histogram.len() <= max_colors {
        return histogram.entries().iter().map(|e| e.color).collect();
    }

    let samples: Vec<Sample> = histogram
        .entries()
        .iter()
        .map(|e| Sample {
            v: space.to_vec(e.color),
            w: e.count as f64 * vivid_weight(e.color, vividness),
        })
        .collect();

    let centroids = match method {
        PaletteMethod::MedianCut => median_cut::run(&samples, max_colors),
        PaletteMethod::KMeans(opts) => kmeans::run(&samples, max_colors, opts),
        PaletteMethod::Bisect => bisect::run(&samples, space, max_colors),
        PaletteMethod::Fixed(_) => unreachable!("returned above"),
    };

    let mut colors: Vec<Rgb> = centroids.into_iter().map(|v| space.from_vec(v)).collect();
    colors.sort_unstable();
    colors.dedup();
    colors
}

/// Chroma at which a color counts as fully saturated. Oklab chroma runs from
/// 0 (grey) to about 0.32 (pure sRGB primaries); vivid sunset orange is ~0.15.
const VIVID_CHROMA: f32 = 0.1;

/// Extra weight given to fully saturated colors at `vividness == 1.0`.
const VIVID_GAIN: f32 = 24.0;

fn vivid_weight(color: Rgb, vividness: f32) -> f64 {
    if vividness <= 0.0 {
        return 1.0;
    }
    let [_, a, b] = ColorSpace::Oklab.to_vec(color);
    let saturation = ((a * a + b * b).sqrt() / VIVID_CHROMA).min(1.5);
    f64::from(1.0 + VIVID_GAIN * vividness * saturation * saturation)
}

/// Weighted mean of the given samples.
pub(crate) fn weighted_mean<'a>(samples: impl IntoIterator<Item = &'a Sample>) -> Option<Vec3> {
    let mut sum = [0f64; 3];
    let mut weight = 0f64;
    for s in samples {
        for (acc, v) in sum.iter_mut().zip(s.v) {
            *acc += f64::from(v) * s.w;
        }
        weight += s.w;
    }
    (weight > 0.0).then(|| sum.map(|s| (s / weight) as f32))
}

/// A palette color and how much of the image it ended up covering.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PaletteEntry {
    pub color: Rgb,
    /// Pixels that use this color.
    pub pixels: u64,
    /// `pixels` as a fraction of all non-transparent pixels, `0.0..=1.0`.
    pub share: f32,
}

/// The colors an image was reduced to, most used first.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct Palette {
    pub entries: Vec<PaletteEntry>,
}

impl Palette {
    /// Build from parallel slices of colors and pixel counts. Unused colors
    /// are dropped.
    pub fn from_counts(colors: &[Rgb], counts: &[u64]) -> Self {
        let total: u64 = counts.iter().sum();
        let mut entries: Vec<PaletteEntry> = colors
            .iter()
            .zip(counts)
            .filter(|&(_, &n)| n > 0)
            .map(|(&color, &pixels)| PaletteEntry {
                color,
                pixels,
                share: pixels as f32 / total as f32,
            })
            .collect();
        entries.sort_by(|a, b| b.pixels.cmp(&a.pixels).then(a.color.cmp(&b.color)));
        Self { entries }
    }

    pub fn colors(&self) -> impl Iterator<Item = Rgb> + '_ {
        self.entries.iter().map(|e| e.color)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    /// Left half: reds around (200, 30, 30). Right half: blues around (30, 30, 200).
    fn two_clusters() -> Histogram {
        let img = RgbaImage::from_fn(40, 20, |x, y| {
            let jitter = ((x * 7 + y * 13) % 11) as u8;
            if x < 20 {
                Rgba([195 + jitter, 25 + jitter, 30, 255])
            } else {
                Rgba([30, 25 + jitter, 195 + jitter, 255])
            }
        });
        Histogram::from_image(&img, 8)
    }

    fn assert_two_clusters(colors: &[Rgb]) {
        assert_eq!(colors.len(), 2, "{colors:?}");
        let blue = colors.iter().find(|c| c.0[2] > 150).expect("a blue");
        let red = colors.iter().find(|c| c.0[0] > 150).expect("a red");
        assert!(blue.0[0] < 60 && red.0[2] < 60, "{colors:?}");
    }

    #[test]
    fn median_cut_finds_clusters() {
        let colors = extract(
            &two_clusters(),
            2,
            &PaletteMethod::MedianCut,
            ColorSpace::Oklab,
            0.0,
        );
        assert_two_clusters(&colors);
    }

    #[test]
    fn kmeans_finds_clusters() {
        for space in [ColorSpace::Oklab, ColorSpace::Srgb] {
            let colors = extract(&two_clusters(), 2, &PaletteMethod::default(), space, 0.0);
            assert_two_clusters(&colors);
        }
    }

    #[test]
    fn few_colors_are_returned_as_is() {
        let img = RgbaImage::from_fn(3, 1, |x, _| Rgba([x as u8 * 50, 0, 0, 255]));
        let colors = extract(
            &Histogram::from_image(&img, 8),
            10,
            &PaletteMethod::MedianCut,
            ColorSpace::Oklab,
            0.0,
        );
        assert_eq!(
            colors,
            vec![Rgb::new(0, 0, 0), Rgb::new(50, 0, 0), Rgb::new(100, 0, 0)]
        );
    }

    #[test]
    fn respects_max_colors() {
        let img = RgbaImage::from_fn(64, 64, |x, y| Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255]));
        let h = Histogram::from_image(&img, 8);
        for n in [1, 5, 16] {
            for method in [PaletteMethod::MedianCut, PaletteMethod::default()] {
                let colors = extract(&h, n, &method, ColorSpace::Oklab, 0.0);
                assert!(!colors.is_empty() && colors.len() <= n);
            }
        }
    }

    #[test]
    fn vividness_lets_a_small_vivid_area_win_a_slot() {
        // Greys from black to white over 97% of the image, 3% vivid orange.
        let img = RgbaImage::from_fn(100, 10, |x, _| match x {
            0..97 => {
                let v = (x * 255 / 96) as u8;
                Rgba([v, v, v, 255])
            }
            _ => Rgba([250, 120, 20, 255]),
        });
        let h = Histogram::from_image(&img, 8);
        let has_orange = |colors: &[Rgb]| colors.iter().any(|c| c.0[0] > 200 && c.0[2] < 80);

        let plain = extract(&h, 4, &PaletteMethod::default(), ColorSpace::Oklab, 0.0);
        let vivid = extract(&h, 4, &PaletteMethod::default(), ColorSpace::Oklab, 1.0);
        assert!(!has_orange(&plain), "{plain:?}");
        assert!(has_orange(&vivid), "{vivid:?}");
    }

    #[test]
    fn palette_sorted_by_use_without_unused() {
        let colors = [Rgb::new(1, 1, 1), Rgb::new(2, 2, 2), Rgb::new(3, 3, 3)];
        let p = Palette::from_counts(&colors, &[1, 0, 3]);
        assert_eq!(
            p.colors().collect::<Vec<_>>(),
            vec![Rgb::new(3, 3, 3), Rgb::new(1, 1, 1)]
        );
        assert_eq!(p.entries[0].share, 0.75);
    }
}
