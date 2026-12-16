//! Flatten texture while keeping edges sharp.

use std::collections::VecDeque;

use image::{Rgba, RgbaImage};

use super::{Operation, StepOutput};
use crate::color::to_u8;
use crate::error::{Error, Result};

/// A Kuwahara filter: each pixel takes the average of the calmest of the four
/// squares it is a corner of, or a blend where several are about as calm. Texture melts into flat areas, but nothing is
/// averaged across an edge, so shapes stay crisp and look painted.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Smooth {
    /// How far each square reaches in pixels, `1..=64`. Detail smaller than
    /// this disappears.
    pub radius: u32,
}

impl Default for Smooth {
    fn default() -> Self {
        Self { radius: 4 }
    }
}

const MAX_RADIUS: u32 = 64;

/// Running totals over the visible pixels of an area.
#[derive(Clone, Copy, Default)]
struct Sums {
    pixels: u32,
    rgb: [u32; 3],
    luma: u64,
    luma_sq: u64,
}

impl Sums {
    fn of(p: &Rgba<u8>) -> Self {
        if p[3] == 0 {
            return Self::default();
        }
        let rgb = [p[0], p[1], p[2]].map(u32::from);
        let luma = u64::from((rgb[0] * 2 + rgb[1] * 5 + rgb[2]) / 8);
        Self {
            pixels: 1,
            rgb,
            luma,
            luma_sq: luma * luma,
        }
    }

    fn add(&mut self, o: &Self) {
        self.pixels += o.pixels;
        for c in 0..3 {
            self.rgb[c] += o.rgb[c];
        }
        self.luma += o.luma;
        self.luma_sq += o.luma_sq;
    }

    fn remove(&mut self, o: &Self) {
        self.pixels -= o.pixels;
        for c in 0..3 {
            self.rgb[c] -= o.rgb[c];
        }
        self.luma -= o.luma;
        self.luma_sq -= o.luma_sq;
    }

    fn square(&self) -> Square {
        if self.pixels == 0 {
            return Square {
                variance: f32::INFINITY,
                mean: [0.0; 3],
            };
        }
        let n = f64::from(self.pixels);
        let mean = self.luma as f64 / n;
        Square {
            variance: (self.luma_sq as f64 / n - mean * mean) as f32,
            mean: self.rgb.map(|v| v as f32 / self.pixels as f32),
        }
    }
}

#[derive(Clone, Copy)]
struct Square {
    variance: f32,
    mean: [f32; 3],
}

/// Average the squares, the calmest counting far more than the rest. Picking
/// only the calmest would leave speckles wherever two are nearly equal.
fn blend(squares: [Square; 4]) -> [u8; 3] {
    /// Variance too small to see.
    const CALM: f32 = 4.0;
    let calmest = squares.iter().map(|s| s.variance).fold(f32::INFINITY, f32::min);
    let mut total = 0.0;
    let mut sum = [0.0; 3];
    for square in squares {
        let weight = ((calmest + CALM) / (square.variance + CALM)).powi(4);
        // A square without visible pixels has infinite variance.
        if square.variance.is_finite() {
            total += weight;
            for c in 0..3 {
                sum[c] += square.mean[c] * weight;
            }
        }
    }
    sum.map(|v| to_u8(v / total))
}

impl Smooth {
    pub fn new(radius: u32) -> Self {
        Self { radius }
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_RADIUS).contains(&self.radius) {
            return Err(Error::invalid(
                "radius",
                format!("must be 1 to {MAX_RADIUS}, got {}", self.radius),
            ));
        }
        Ok(())
    }

    pub fn run(&self, image: &RgbaImage) -> Result<RgbaImage> {
        self.validate()?;
        let mut out = image.clone();
        let (width, height) = (image.width() as usize, image.height() as usize);
        let radius = self.radius as usize;

        // `squares[i][x + radius]` is the square starting at column `x` of a
        // row, for the rows from `y - radius` to `y`. Sliding sums keep the
        // work per pixel the same for every radius, and only these rows are in
        // memory. Squares are cut off at the image's edges.
        let mut squares: VecDeque<Vec<Square>> = VecDeque::with_capacity(radius + 1);
        let mut columns = vec![Sums::default(); width];
        let slide = |columns: &mut [Sums], top: isize| {
            let mut add_row = |y: isize, add: bool| {
                if (0..height as isize).contains(&y) {
                    for (x, column) in columns.iter_mut().enumerate() {
                        let sums = Sums::of(image.get_pixel(x as u32, y as u32));
                        if add {
                            column.add(&sums);
                        } else {
                            column.remove(&sums);
                        }
                    }
                }
            };
            add_row(top + radius as isize, true);
            add_row(top - 1, false);

            let mut sums = Sums::default();
            (0..width + radius)
                .map(|right| {
                    if right < width {
                        sums.add(&columns[right]);
                    }
                    if right > radius {
                        sums.remove(&columns[right - radius - 1]);
                    }
                    sums.square()
                })
                .collect::<Vec<_>>()
        };

        for top in -(radius as isize)..0 {
            squares.push_back(slide(&mut columns, top));
        }

        for y in 0..height {
            squares.push_back(slide(&mut columns, y as isize));
            if squares.len() > radius + 1 {
                squares.pop_front();
            }
            let (above, below) = (&squares[0], &squares[radius]);
            for x in 0..width {
                let p = out.get_pixel_mut(x as u32, y as u32);
                if p[3] == 0 {
                    continue;
                }
                let [r, g, b] = blend([above[x], above[x + radius], below[x], below[x + radius]]);
                p.0 = [r, g, b, p[3]];
            }
        }
        Ok(out)
    }
}

impl Operation for Smooth {
    fn validate(&self) -> Result<()> {
        Smooth::validate(self)
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        Ok(StepOutput {
            image: self.run(&image)?,
            report: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noisy dark left half, noisy bright right half.
    fn noisy_edge() -> RgbaImage {
        RgbaImage::from_fn(40, 30, |x, y| {
            let noise = ((x * 7 + y * 13) % 20) as u8;
            let v = if x < 20 { 30 + noise } else { 200 + noise };
            Rgba([v, v, v, 255])
        })
    }

    /// The filter written the slow, obvious way.
    fn reference(image: &RgbaImage, radius: i64) -> RgbaImage {
        let (w, h) = (i64::from(image.width()), i64::from(image.height()));
        let square = |left: i64, top: i64| {
            let mut sums = Sums::default();
            for y in top.max(0)..=(top + radius).min(h - 1) {
                for x in left.max(0)..=(left + radius).min(w - 1) {
                    sums.add(&Sums::of(image.get_pixel(x as u32, y as u32)));
                }
            }
            sums.square()
        };
        RgbaImage::from_fn(image.width(), image.height(), |x, y| {
            let (x, y) = (i64::from(x), i64::from(y));
            let corners = [(x - radius, y - radius), (x, y - radius), (x - radius, y), (x, y)];
            let [r, g, b] = blend(corners.map(|(left, top)| square(left, top)));
            Rgba([r, g, b, 255])
        })
    }

    #[test]
    fn matches_the_plain_definition() {
        for radius in [1, 3, 7, 35] {
            let fast = Smooth::new(radius).run(&noisy_edge()).unwrap();
            assert_eq!(
                fast,
                reference(&noisy_edge(), i64::from(radius)),
                "radius {radius}"
            );
        }
    }

    #[test]
    fn flattens_texture_but_keeps_the_edge() {
        let out = Smooth::new(4).run(&noisy_edge()).unwrap();
        assert!(out.get_pixel(19, 15)[0] < 60);
        assert!(out.get_pixel(20, 15)[0] > 190);
        let row: Vec<u8> = (0..20).map(|x| out.get_pixel(x, 15)[0]).collect();
        let range = row.iter().max().unwrap() - row.iter().min().unwrap();
        assert!(range < 10, "{row:?}");
    }

    #[test]
    fn transparent_pixels_are_ignored() {
        let image = RgbaImage::from_fn(6, 6, |x, _| {
            if x < 3 {
                Rgba([255, 0, 0, 0])
            } else {
                Rgba([10, 20, 30, 255])
            }
        });
        assert_eq!(Smooth::new(2).run(&image).unwrap(), image);
    }

    #[test]
    fn rejects_bad_radius() {
        assert!(Smooth::new(0).validate().is_err());
        assert!(Smooth::new(65).validate().is_err());
    }
}
