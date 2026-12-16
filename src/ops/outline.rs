//! Dark lines along the edges of shapes.

use image::imageops::{self, FilterType};
use image::{GrayImage, Luma, RgbaImage};

use super::{Operation, StepOutput, check_range};
use crate::color::Rgb;
use crate::error::{Error, Result};

/// Draw lines where the image changes sharply, for a cartoon look.
///
/// When combined with color reduction, call [`Outline::detect`] on the image
/// before reducing it and [`Edges::draw`] on the result. Otherwise every dot
/// of dithering counts as an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Outline {
    /// Width of the lines in pixels, `1..=64`. Also the size of the detail
    /// that is ignored.
    pub thickness: u32,
    /// `0.0..=1.0`. Higher also outlines softer edges.
    pub sensitivity: f32,
    pub color: Rgb,
}

impl Default for Outline {
    fn default() -> Self {
        Self {
            thickness: 2,
            sensitivity: 0.5,
            color: Rgb::new(0, 0, 0),
        }
    }
}

const MAX_THICKNESS: u32 = 64;

/// The change in a channel that starts a line at the lowest and highest
/// sensitivity.
const STARTS_AT: (f32, f32) = (140.0, 15.0);

/// A started line continues along edges down to this part of that change.
const CONTINUES_AT: f32 = 0.4;

/// Where lines go, found by [`Outline::detect`].
#[derive(Clone, Debug)]
pub struct Edges(GrayImage);

impl Edges {
    /// Draw the lines on an image of the same size. Fully transparent pixels
    /// are left alone.
    pub fn draw(&self, image: &mut RgbaImage, color: Rgb) {
        let [r, g, b] = color.0;
        for (p, edge) in image.pixels_mut().zip(self.0.pixels()) {
            if edge[0] > 0 && p[3] > 0 {
                p.0 = [r, g, b, p[3]];
            }
        }
    }
}

impl Outline {
    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_THICKNESS).contains(&self.thickness) {
            return Err(Error::invalid(
                "thickness",
                format!("must be 1 to {MAX_THICKNESS}, got {}", self.thickness),
            ));
        }
        check_range("sensitivity", self.sensitivity, 0.0, 1.0)
    }

    /// Find the edges of `image`.
    pub fn detect(&self, image: &RgbaImage) -> Result<Edges> {
        self.validate()?;
        let (low, high) = STARTS_AT;
        let start = low + (high - low) * self.sensitivity;
        let (width, height) = image.dimensions();
        if self.thickness == 1 || width == 0 || height == 0 {
            return Ok(Edges(thin_edges(image, start)));
        }

        // Look for one-pixel lines on a copy shrunk by the thickness, then
        // enlarge those smoothly and keep the middle of the blur.
        let small = imageops::resize(
            image,
            width.div_ceil(self.thickness),
            height.div_ceil(self.thickness),
            FilterType::Triangle,
        );
        let lines = thin_edges(&small, start);
        let mut lines = imageops::resize(&lines, width, height, FilterType::Triangle);
        for p in lines.pixels_mut() {
            p[0] = if p[0] > 110 { 255 } else { 0 };
        }
        Ok(Edges(lines))
    }

    pub fn run(&self, mut image: RgbaImage) -> Result<RgbaImage> {
        self.detect(&image)?.draw(&mut image, self.color);
        Ok(image)
    }
}

impl Operation for Outline {
    fn validate(&self) -> Result<()> {
        Outline::validate(self)
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        Ok(StepOutput {
            image: self.run(image)?,
            report: None,
        })
    }
}

/// Canny edge detection: one-pixel-wide lines that begin where the image
/// changes by at least `start` and run on along weaker edges.
fn thin_edges(image: &RgbaImage, start: f32) -> GrayImage {
    let (width, height) = image.dimensions();
    let mut edges = GrayImage::new(width, height);
    if width == 0 || height == 0 {
        return edges;
    }
    let at = |x: i64, y: i64| (y * i64::from(width) + x) as usize;
    let inside = |x: i64, y: i64| (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y);

    // Strength of the change at each pixel, and the direction across it.
    let mut strength = vec![0f32; at(0, i64::from(height))];
    let mut across = vec![(0i64, 0i64); strength.len()];
    for y in 0..i64::from(height) {
        for x in 0..i64::from(width) {
            let pixel = |dx: i64, dy: i64| {
                image.get_pixel(
                    (x + dx).clamp(0, i64::from(width) - 1) as u32,
                    (y + dy).clamp(0, i64::from(height) - 1) as u32,
                )
            };
            let around = [
                pixel(-1, -1),
                pixel(0, -1),
                pixel(1, -1),
                pixel(-1, 0),
                pixel(1, 0),
                pixel(-1, 1),
                pixel(0, 1),
                pixel(1, 1),
            ];
            if around.iter().any(|p| p[3] == 0) {
                continue;
            }
            for c in 0..3 {
                let [nw, n, ne, w, e, sw, s, se] = around.map(|p| f32::from(p[c]));
                let gx = (ne + 2.0 * e + se - nw - 2.0 * w - sw) / 4.0;
                let gy = (sw + 2.0 * s + se - nw - 2.0 * n - ne) / 4.0;
                let size = gx.hypot(gy);
                if size > strength[at(x, y)] {
                    strength[at(x, y)] = size;
                    // Round to one of the eight neighbours; tan(22.5°) ≈ 0.414.
                    let unit = |a: f32, b: f32| {
                        if a.abs() > 0.414 * b.abs() {
                            a.signum() as i64
                        } else {
                            0
                        }
                    };
                    across[at(x, y)] = (unit(gx, gy), unit(gy, gx));
                }
            }
        }
    }

    let strength_at = |x: i64, y: i64| if inside(x, y) { strength[at(x, y)] } else { 0.0 };
    let is_peak = |x: i64, y: i64| {
        let (dx, dy) = across[at(x, y)];
        let here = strength[at(x, y)];
        // Strict on one side only, so two equal neighbours leave one line. Pick
        // the side by position, not by which side is brighter.
        let (dx, dy) = if (dy, dx) < (0, 0) { (-dx, -dy) } else { (dx, dy) };
        here > strength_at(x - dx, y - dy) && here >= strength_at(x + dx, y + dy)
    };

    let mut open = Vec::new();
    for y in 0..i64::from(height) {
        for x in 0..i64::from(width) {
            if strength[at(x, y)] < start || edges.get_pixel(x as u32, y as u32)[0] > 0 || !is_peak(x, y) {
                continue;
            }
            edges.put_pixel(x as u32, y as u32, Luma([255]));
            open.push((x, y));
            while let Some((x, y)) = open.pop() {
                for (dx, dy) in [
                    (-1, -1),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ] {
                    let (x, y) = (x + dx, y + dy);
                    if inside(x, y)
                        && strength[at(x, y)] >= start * CONTINUES_AT
                        && edges.get_pixel(x as u32, y as u32)[0] == 0
                        && is_peak(x, y)
                    {
                        edges.put_pixel(x as u32, y as u32, Luma([255]));
                        open.push((x, y));
                    }
                }
            }
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn halves() -> RgbaImage {
        RgbaImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                Rgba([60, 60, 60, 255])
            } else {
                Rgba([200, 200, 200, 255])
            }
        })
    }

    fn line_columns(image: &RgbaImage, y: u32) -> Vec<u32> {
        (0..image.width())
            .filter(|&x| image.get_pixel(x, y)[0] == 0)
            .collect()
    }

    #[test]
    fn draws_one_line_along_an_edge() {
        for thickness in [1, 2, 4] {
            let outline = Outline {
                thickness,
                ..Outline::default()
            };
            let out = outline.run(halves()).unwrap();
            let columns = line_columns(&out, 10);
            assert!(
                columns.len().abs_diff(thickness as usize) <= 1 && !columns.is_empty(),
                "thickness {thickness}: {columns:?}"
            );
            assert!(
                columns.iter().all(|x| x.abs_diff(20) <= thickness + 1),
                "{columns:?}"
            );
        }
    }

    #[test]
    fn sensitivity_decides_which_edges_count() {
        let soft = RgbaImage::from_fn(40, 20, |x, _| {
            let v = if x < 20 { 100 } else { 140 };
            Rgba([v, v, v, 255])
        });
        let run = |sensitivity| {
            let outline = Outline {
                thickness: 1,
                sensitivity,
                ..Outline::default()
            };
            line_columns(&outline.run(soft.clone()).unwrap(), 10).len()
        };
        assert_eq!(run(0.2), 0);
        assert_eq!(run(1.0), 1);
    }

    #[test]
    fn tiny_images_work() {
        for (w, h) in [(0, 0), (1, 1), (3, 1)] {
            let image = RgbaImage::from_pixel(w, h, Rgba([9, 9, 9, 255]));
            assert_eq!(Outline::default().run(image.clone()).unwrap(), image);
        }
    }
}
