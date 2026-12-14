//! Replacing every pixel with a palette color.

use std::collections::HashMap;

use image::RgbaImage;

use crate::color::{ColorSpace, Rgb, Vec3, nearest, to_u8};

/// How pixels between two palette colors are handled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum Dither {
    /// Each pixel takes its nearest color: flat areas, visible banding.
    #[default]
    None,
    /// Spread each pixel's error onto its neighbours, so gradients come out
    /// as a fine mix of palette colors.
    FloydSteinberg,
    /// Nudge each pixel by a fixed 8×8 Bayer pattern before matching:
    /// a regular cross-hatch texture with a retro look. Unlike
    /// Floyd–Steinberg, a pixel's result doesn't depend on its neighbours.
    Ordered,
}

#[rustfmt::skip]
const BAYER_8: [[u8; 8]; 8] = [
    [ 0, 32,  8, 40,  2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44,  4, 36, 14, 46,  6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [ 3, 35, 11, 43,  1, 33,  9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47,  7, 39, 13, 45,  5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

/// How far ordered dithering pushes a channel: the average sRGB distance
/// from each palette color to its nearest neighbour, so the pattern can
/// just reach the next color.
fn ordered_spread(palette: &[Rgb]) -> f32 {
    if palette.len() < 2 {
        return 0.0;
    }
    let rgb: Vec<Vec3> = palette.iter().map(|&c| ColorSpace::Srgb.to_vec(c)).collect();
    let total: f32 = rgb
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            rgb.iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, &b)| crate::color::distance_sq(a, b))
                .fold(f32::INFINITY, f32::min)
                .sqrt()
        })
        .sum();
    total / rgb.len() as f32
}

/// The result of [`remap`].
#[derive(Clone, Debug)]
pub struct Remapped {
    pub image: RgbaImage,
    /// Pixels per palette color, in palette order.
    pub counts: Vec<u64>,
}

/// Finds the nearest palette color, caching answers per input color.
struct Matcher<'a> {
    palette: &'a [Rgb],
    points: Vec<Vec3>,
    space: ColorSpace,
    cache: HashMap<Rgb, usize>,
}

impl<'a> Matcher<'a> {
    fn new(palette: &'a [Rgb], space: ColorSpace) -> Self {
        let points = palette.iter().map(|&c| space.to_vec(c)).collect();
        Self {
            palette,
            points,
            space,
            cache: HashMap::new(),
        }
    }

    fn index(&mut self, c: Rgb) -> usize {
        *self
            .cache
            .entry(c)
            .or_insert_with(|| nearest(&self.points, self.space.to_vec(c)))
    }
}

/// Map each non-transparent pixel of `image` to a color of `palette`,
/// comparing colors in `space`. Alpha is kept. With an empty palette the
/// image is returned unchanged.
pub fn remap(image: &RgbaImage, palette: &[Rgb], space: ColorSpace, dither: Dither) -> Remapped {
    let mut out = image.clone();
    let mut counts = vec![0u64; palette.len()];
    if palette.is_empty() {
        return Remapped { image: out, counts };
    }
    let mut matcher = Matcher::new(palette, space);

    match dither {
        Dither::None => {
            for p in out.pixels_mut() {
                if p[3] == 0 {
                    continue;
                }
                let i = matcher.index(Rgb([p[0], p[1], p[2]]));
                counts[i] += 1;
                let [r, g, b] = matcher.palette[i].0;
                p.0 = [r, g, b, p[3]];
            }
        }
        Dither::Ordered => {
            let spread = ordered_spread(palette);
            for (x, y, p) in out.enumerate_pixels_mut() {
                if p[3] == 0 {
                    continue;
                }
                let threshold = (f32::from(BAYER_8[y as usize % 8][x as usize % 8]) + 0.5) / 64.0 - 0.5;
                let nudged = Rgb([0, 1, 2].map(|c| to_u8(f32::from(p[c]) + threshold * spread)));
                let i = matcher.index(nudged);
                counts[i] += 1;
                let [r, g, b] = matcher.palette[i].0;
                p.0 = [r, g, b, p[3]];
            }
        }
        Dither::FloydSteinberg => {
            let width = out.width() as usize;
            // Error carried into the current and next row, padded by one
            // pixel on each side so edges need no special cases.
            let mut row = vec![[0f32; 3]; width + 2];
            let mut next = vec![[0f32; 3]; width + 2];
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let p = out.get_pixel_mut(x, y);
                    if p[3] == 0 {
                        continue;
                    }
                    let xi = x as usize + 1;
                    let want: Vec3 = [0, 1, 2].map(|c| (f32::from(p[c]) + row[xi][c]).clamp(0.0, 255.0));
                    let i = matcher.index(Rgb(want.map(to_u8)));
                    counts[i] += 1;
                    let got = matcher.palette[i].0;
                    p.0 = [got[0], got[1], got[2], p[3]];

                    for c in 0..3 {
                        let err = want[c] - f32::from(got[c]);
                        row[xi + 1][c] += err * 7.0 / 16.0;
                        next[xi - 1][c] += err * 3.0 / 16.0;
                        next[xi][c] += err * 5.0 / 16.0;
                        next[xi + 1][c] += err * 1.0 / 16.0;
                    }
                }
                std::mem::swap(&mut row, &mut next);
                next.fill([0.0; 3]);
            }
        }
    }
    Remapped { image: out, counts }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::collections::HashSet;

    fn gradient() -> RgbaImage {
        RgbaImage::from_fn(64, 8, |x, _| {
            let v = (x * 4) as u8;
            Rgba([v, v, v, 255])
        })
    }

    #[test]
    fn output_uses_only_palette_colors() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        for dither in [Dither::None, Dither::FloydSteinberg, Dither::Ordered] {
            let r = remap(&gradient(), &palette, ColorSpace::Oklab, dither);
            let used: HashSet<Rgb> = r.image.pixels().map(|p| Rgb([p[0], p[1], p[2]])).collect();
            assert!(used.iter().all(|c| palette.contains(c)), "{dither:?}");
            assert_eq!(r.counts.iter().sum::<u64>(), 64 * 8);
        }
    }

    #[test]
    fn dithering_keeps_average_brightness() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        let img = RgbaImage::from_pixel(32, 32, Rgba([64, 64, 64, 255]));
        let flat = remap(&img, &palette, ColorSpace::Srgb, Dither::None);
        let dithered = remap(&img, &palette, ColorSpace::Srgb, Dither::FloydSteinberg);
        assert_eq!(flat.counts, vec![32 * 32, 0]);
        let white_share = dithered.counts[1] as f32 / (32.0 * 32.0);
        assert!((white_share - 64.0 / 255.0).abs() < 0.03, "{white_share}");
    }

    #[test]
    fn ordered_dithering_mixes_colors_in_a_fixed_pattern() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        let img = RgbaImage::from_pixel(16, 16, Rgba([128, 128, 128, 255]));
        let a = remap(&img, &palette, ColorSpace::Srgb, Dither::Ordered);
        let white_share = a.counts[1] as f32 / 256.0;
        assert!((white_share - 0.5).abs() < 0.1, "{white_share}");
        // The pattern repeats every 8 pixels.
        assert_eq!(a.image.get_pixel(1, 2), a.image.get_pixel(9, 10));
    }

    #[test]
    fn keeps_alpha_and_skips_transparent() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([10, 10, 10, 0]));
        img.put_pixel(1, 0, Rgba([250, 250, 250, 100]));
        let r = remap(&img, &[Rgb::new(255, 255, 255)], ColorSpace::Oklab, Dither::None);
        assert_eq!(r.image.get_pixel(0, 0), &Rgba([10, 10, 10, 0]));
        assert_eq!(r.image.get_pixel(1, 0), &Rgba([255, 255, 255, 100]));
        assert_eq!(r.counts, vec![1]);
    }
}
