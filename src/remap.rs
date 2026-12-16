//! Replacing every pixel with a palette color.

use std::collections::HashMap;

use image::RgbaImage;

use crate::blue_noise;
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
    /// Error diffusion that spreads only three quarters of the error: more
    /// contrast and cleaner highlights and shadows, like early Macs.
    Atkinson,
    /// Like `Ordered`, but nudged by noise without visible structure: an
    /// even film-like grain instead of a cross-hatch.
    BlueNoise,
}

/// Where an error goes: pixels right, rows down, share of the error.
type Kernel = [(isize, usize, f32)];

const FLOYD_STEINBERG: &Kernel = &[
    (1, 0, 7.0 / 16.0),
    (-1, 1, 3.0 / 16.0),
    (0, 1, 5.0 / 16.0),
    (1, 1, 1.0 / 16.0),
];

const ATKINSON: &Kernel = &[
    (1, 0, 1.0 / 8.0),
    (2, 0, 1.0 / 8.0),
    (-1, 1, 1.0 / 8.0),
    (0, 1, 1.0 / 8.0),
    (1, 1, 1.0 / 8.0),
    (0, 2, 1.0 / 8.0),
];

/// The furthest a [`Kernel`] reaches sideways.
const REACH: usize = 2;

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
/// comparing colors in `space`. `strength` (`0.0..=1.0`) scales the
/// dithering; at 0 every style looks like [`Dither::None`]. Alpha is kept.
/// With an empty palette the image is returned unchanged.
pub fn remap(
    image: &RgbaImage,
    palette: &[Rgb],
    space: ColorSpace,
    dither: Dither,
    strength: f32,
) -> Remapped {
    let mut out = image.clone();
    let mut counts = vec![0u64; palette.len()];
    if palette.is_empty() {
        return Remapped { image: out, counts };
    }
    let mut matcher = Matcher::new(palette, space);
    let spread = ordered_spread(palette) * strength;

    match dither {
        Dither::None => by_threshold(&mut out, &mut matcher, &mut counts, |_, _| 0.0),
        Dither::Ordered => by_threshold(&mut out, &mut matcher, &mut counts, |x, y| {
            ((f32::from(BAYER_8[y as usize % 8][x as usize % 8]) + 0.5) / 64.0 - 0.5) * spread
        }),
        Dither::BlueNoise => {
            let noise = blue_noise::thresholds();
            by_threshold(&mut out, &mut matcher, &mut counts, |x, y| {
                noise[blue_noise::index(x, y)] * spread
            });
        }
        Dither::FloydSteinberg => diffuse(&mut out, &mut matcher, &mut counts, FLOYD_STEINBERG, strength),
        Dither::Atkinson => diffuse(&mut out, &mut matcher, &mut counts, ATKINSON, strength),
    }
    Remapped { image: out, counts }
}

/// Match every pixel after adding `nudge(x, y)` to its channels.
fn by_threshold(
    out: &mut RgbaImage,
    matcher: &mut Matcher,
    counts: &mut [u64],
    nudge: impl Fn(u32, u32) -> f32,
) {
    for (x, y, p) in out.enumerate_pixels_mut() {
        if p[3] == 0 {
            continue;
        }
        let by = nudge(x, y);
        let i = matcher.index(Rgb([0, 1, 2].map(|c| to_u8(f32::from(p[c]) + by))));
        counts[i] += 1;
        let [r, g, b] = matcher.palette[i].0;
        p.0 = [r, g, b, p[3]];
    }
}

/// Match every pixel, passing `strength` of its error on as `kernel` says.
fn diffuse(out: &mut RgbaImage, matcher: &mut Matcher, counts: &mut [u64], kernel: &Kernel, strength: f32) {
    // Errors carried into the current and the next two rows, padded on each
    // side so edges need no special cases.
    let mut rows = [(); 3].map(|()| vec![[0f32; 3]; out.width() as usize + 2 * REACH]);
    for y in 0..out.height() {
        for x in 0..out.width() {
            let p = out.get_pixel_mut(x, y);
            if p[3] == 0 {
                continue;
            }
            let xi = x as usize + REACH;
            let want: Vec3 = [0, 1, 2].map(|c| (f32::from(p[c]) + rows[0][xi][c]).clamp(0.0, 255.0));
            let i = matcher.index(Rgb(want.map(to_u8)));
            counts[i] += 1;
            let got = matcher.palette[i].0;
            p.0 = [got[0], got[1], got[2], p[3]];

            for &(dx, dy, share) in kernel {
                let cell = &mut rows[dy][xi.wrapping_add_signed(dx)];
                for c in 0..3 {
                    cell[c] += (want[c] - f32::from(got[c])) * share * strength;
                }
            }
        }
        rows.rotate_left(1);
        rows[2].fill([0.0; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::collections::HashSet;

    const ALL: [Dither; 5] = [
        Dither::None,
        Dither::FloydSteinberg,
        Dither::Ordered,
        Dither::Atkinson,
        Dither::BlueNoise,
    ];

    #[test]
    fn strength_zero_turns_dithering_off() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        let flat = remap(&gradient(), &palette, ColorSpace::Srgb, Dither::None, 1.0);
        for dither in ALL {
            let r = remap(&gradient(), &palette, ColorSpace::Srgb, dither, 0.0);
            assert_eq!(r.image, flat.image, "{dither:?}");
        }
    }

    #[test]
    fn blue_noise_mixes_colors_evenly() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        let img = RgbaImage::from_pixel(64, 64, Rgba([128, 128, 128, 255]));
        let r = remap(&img, &palette, ColorSpace::Srgb, Dither::BlueNoise, 1.0);
        let white_share = r.counts[1] as f32 / 4096.0;
        assert!((white_share - 0.5).abs() < 0.05, "{white_share}");
    }

    fn gradient() -> RgbaImage {
        RgbaImage::from_fn(64, 8, |x, _| {
            let v = (x * 4) as u8;
            Rgba([v, v, v, 255])
        })
    }

    #[test]
    fn output_uses_only_palette_colors() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        for dither in ALL {
            let r = remap(&gradient(), &palette, ColorSpace::Oklab, dither, 1.0);
            let used: HashSet<Rgb> = r.image.pixels().map(|p| Rgb([p[0], p[1], p[2]])).collect();
            assert!(used.iter().all(|c| palette.contains(c)), "{dither:?}");
            assert_eq!(r.counts.iter().sum::<u64>(), 64 * 8);
        }
    }

    #[test]
    fn dithering_keeps_average_brightness() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        let img = RgbaImage::from_pixel(32, 32, Rgba([64, 64, 64, 255]));
        let flat = remap(&img, &palette, ColorSpace::Srgb, Dither::None, 1.0);
        let dithered = remap(&img, &palette, ColorSpace::Srgb, Dither::FloydSteinberg, 1.0);
        assert_eq!(flat.counts, vec![32 * 32, 0]);
        let white_share = dithered.counts[1] as f32 / (32.0 * 32.0);
        assert!((white_share - 64.0 / 255.0).abs() < 0.03, "{white_share}");
    }

    #[test]
    fn ordered_dithering_mixes_colors_in_a_fixed_pattern() {
        let palette = [Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)];
        let img = RgbaImage::from_pixel(16, 16, Rgba([128, 128, 128, 255]));
        let a = remap(&img, &palette, ColorSpace::Srgb, Dither::Ordered, 1.0);
        let white_share = a.counts[1] as f32 / 256.0;
        assert!((white_share - 0.5).abs() < 0.1, "{white_share}");
        // The pattern repeats every 8 pixels.
        assert_eq!(a.image.get_pixel(1, 2), a.image.get_pixel(9, 10));
    }

    #[test]
    fn keeps_alpha_and_skips_transparent() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([10, 10, 10, 0]));
        img.put_pixel(1, 0, Rgba([250, 250, 250, 100]));
        let r = remap(
            &img,
            &[Rgb::new(255, 255, 255)],
            ColorSpace::Oklab,
            Dither::None,
            1.0,
        );
        assert_eq!(r.image.get_pixel(0, 0), &Rgba([10, 10, 10, 0]));
        assert_eq!(r.image.get_pixel(1, 0), &Rgba([255, 255, 255, 100]));
        assert_eq!(r.counts, vec![1]);
    }
}
