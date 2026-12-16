//! Print-style dots.

use std::f32::consts::PI;

use image::RgbaImage;

use super::reduce_colors::{ReduceColors, Reduced};
use super::{Operation, Report, StepOutput, check_range};
use crate::color::{ColorSpace, Rgb, distance_sq, from_linear, lightness, to_linear};
use crate::error::Result;
use crate::palette::Palette;

/// Draw the image as a screen of dots on paper, like a comic or a risograph.
///
/// The lightest palette color is the paper. Each dot gets the palette color
/// and size that together come closest to that spot of the image.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Halftone {
    /// Distance between dots in pixels, `2..=512`.
    pub cell: f32,
    /// How far the screen is turned, in degrees, `-90.0..=90.0`.
    pub angle: f32,
    /// How the palette is chosen. Its dithering is ignored.
    pub reduce: ReduceColors,
}

impl Default for Halftone {
    fn default() -> Self {
        Self {
            cell: 8.0,
            angle: 30.0,
            reduce: ReduceColors::new(4),
        }
    }
}

/// Dot sizes tried for each color.
const SIZES: usize = 24;

/// What a full-size dot has to gain in likeness over the smallest one. Keeps
/// visible dots where a color could also fill its whole cell.
const SIZE_COST: f32 = 0.006;

/// A color and the radius to draw it with, as a share of the cell.
#[derive(Clone, Copy)]
struct Dot {
    ink: usize,
    radius: f32,
}

/// The share of its cell that a dot covers. Past half a cell it is cut off at
/// the sides, and at `0.5f32.sqrt()` it fills the corners.
fn coverage(radius: f32) -> f32 {
    let circle = PI * radius * radius;
    if radius <= 0.5 {
        return circle;
    }
    let cut_off = radius * radius * (0.5 / radius).acos() - 0.5 * (radius * radius - 0.25).sqrt();
    circle - 4.0 * cut_off
}

/// The radius at which a dot covers `share` of its cell.
fn radius_for(share: f32) -> f32 {
    if share >= 1.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 0.5f32.sqrt());
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if coverage(middle) < share {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

impl Halftone {
    pub fn validate(&self) -> Result<()> {
        check_range("cell", self.cell, 2.0, 512.0)?;
        check_range("angle", self.angle, -90.0, 90.0)?;
        self.reduce.validate()
    }

    pub fn run(&self, image: &RgbaImage) -> Result<Reduced> {
        self.validate()?;
        let mut inks = self.reduce.choose_palette(image)?;
        inks.sort_by(|&a, &b| lightness(b).total_cmp(&lightness(a)));
        if inks.is_empty() {
            return Ok(Reduced {
                image: image.clone(),
                palette: Palette::default(),
            });
        }

        // The turned screen, shifted so every cell index is positive.
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (width, height) = (image.width() as f32, image.height() as f32);
        let turn = |x: f32, y: f32| ((x * cos + y * sin) / self.cell, (y * cos - x * sin) / self.cell);
        let corners = [
            turn(0.0, 0.0),
            turn(width, 0.0),
            turn(0.0, height),
            turn(width, height),
        ];
        let bounds = |values: [f32; 4]| {
            let min = values.into_iter().fold(f32::INFINITY, f32::min).floor() - 1.0;
            let max = values.into_iter().fold(f32::NEG_INFINITY, f32::max).ceil() + 1.0;
            (min, (max - min) as usize + 1)
        };
        let (left, columns) = bounds(corners.map(|c| c.0));
        let (top, rows) = bounds(corners.map(|c| c.1));
        let place = |x: u32, y: u32| {
            let (u, v) = turn(x as f32 + 0.5, y as f32 + 0.5);
            let (u, v) = (u - left, v - top);
            let from_centre = (u.fract() - 0.5).hypot(v.fract() - 0.5);
            (v as usize * columns + u as usize, from_centre)
        };

        // Average the light in each cell.
        let mut light = vec![([0f32; 3], 0f32); columns * rows];
        for (x, y, p) in image.enumerate_pixels().filter(|(_, _, p)| p[3] > 0) {
            let (sum, pixels) = &mut light[place(x, y).0];
            for c in 0..3 {
                sum[c] += to_linear(p[c]);
            }
            *pixels += 1.0;
        }

        let looks = looks(&inks);
        let dots: Vec<Dot> = light
            .into_iter()
            .map(|(sum, pixels)| {
                if pixels == 0.0 {
                    return Dot { ink: 0, radius: 0.0 };
                }
                let want = ColorSpace::Oklab.to_vec(from_linear(sum.map(|v| v / pixels)));
                let cost = |look: &Look| distance_sq(look.color, want) + look.cost;
                looks
                    .iter()
                    .min_by(|a, b| cost(a).total_cmp(&cost(b)))
                    .map_or(Dot { ink: 0, radius: 0.0 }, |look| look.dot)
            })
            .collect();

        let mut out = image.clone();
        let mut counts = vec![0u64; inks.len()];
        for (x, y, p) in out.enumerate_pixels_mut().filter(|(_, _, p)| p[3] > 0) {
            let (cell, from_centre) = place(x, y);
            let ink = if from_centre < dots[cell].radius {
                dots[cell].ink
            } else {
                0
            };
            counts[ink] += 1;
            let [r, g, b] = inks[ink].0;
            p.0 = [r, g, b, p[3]];
        }
        Ok(Reduced {
            image: out,
            palette: Palette::from_counts(&inks, &counts),
        })
    }
}

/// How a dot on paper looks from a distance.
struct Look {
    color: [f32; 3],
    cost: f32,
    dot: Dot,
}

/// Every ink at every size. The first ink is the paper.
fn looks(inks: &[Rgb]) -> Vec<Look> {
    // Mixed by channel value, not by light: that's darker than the eye would
    // blend them, which leaves dots visible in the shadows.
    let paper = ColorSpace::Srgb.to_vec(inks[0]);
    let mut looks = vec![Look {
        color: ColorSpace::Oklab.to_vec(inks[0]),
        cost: 0.0,
        dot: Dot { ink: 0, radius: 0.0 },
    }];
    for (ink, &color) in inks.iter().enumerate().skip(1) {
        let color = ColorSpace::Srgb.to_vec(color);
        looks.extend((1..=SIZES).map(|size| {
            let share = size as f32 / SIZES as f32;
            let mixed = [0, 1, 2].map(|c| paper[c] + (color[c] - paper[c]) * share);
            Look {
                color: ColorSpace::Oklab.to_vec(ColorSpace::Srgb.from_vec(mixed)),
                cost: SIZE_COST * share,
                dot: Dot {
                    ink,
                    radius: radius_for(share),
                },
            }
        }));
    }
    looks
}

impl Operation for Halftone {
    fn validate(&self) -> Result<()> {
        Halftone::validate(self)
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        let Reduced { image, palette } = self.run(&image)?;
        Ok(StepOutput {
            image,
            report: Some(Report::Halftone { palette }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::PaletteMethod;
    use image::Rgba;

    const BLACK: Rgb = Rgb::new(0, 0, 0);
    const WHITE: Rgb = Rgb::new(255, 255, 255);

    fn black_share(grey: u8) -> f32 {
        let halftone = Halftone {
            reduce: ReduceColors::default().method(PaletteMethod::fixed([BLACK, WHITE])),
            ..Halftone::default()
        };
        let image = RgbaImage::from_pixel(160, 120, Rgba([grey, grey, grey, 255]));
        let out = halftone.run(&image).unwrap();
        let black = out.palette.entries.iter().find(|e| e.color == BLACK);
        black.map_or(0.0, |e| e.share)
    }

    #[test]
    fn darker_areas_get_bigger_dots() {
        assert_eq!(black_share(255), 0.0);
        assert!(black_share(0) > 0.99);
        let (light, dark) = (black_share(200), black_share(90));
        assert!(0.05 < light && light < dark && dark < 0.95, "{light} {dark}");
    }

    #[test]
    fn keeps_transparency_and_accepts_empty_images() {
        let image = RgbaImage::from_pixel(9, 9, Rgba([50, 60, 70, 0]));
        assert_eq!(Halftone::default().run(&image).unwrap().image, image);
        assert!(Halftone::default().run(&RgbaImage::new(0, 0)).is_ok());
    }

    #[test]
    fn rejects_bad_options() {
        for (cell, angle) in [(1.0, 0.0), (8.0, 120.0)] {
            let halftone = Halftone {
                cell,
                angle,
                ..Halftone::default()
            };
            assert!(halftone.validate().is_err());
        }
    }
}
