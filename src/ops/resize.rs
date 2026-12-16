//! Change an image's size. A smooth downscale followed by color reduction
//! and a nearest-neighbour upscale gives pixel art.

use image::RgbaImage;
use image::imageops::{self, FilterType};

use super::{Operation, StepOutput};
use crate::error::{Error, Result};

/// How new pixels are computed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum Filter {
    /// Blend neighbouring pixels. Right for shrinking.
    #[default]
    Smooth,
    /// Copy the nearest pixel: hard square edges. Right for enlarging
    /// pixel art.
    Nearest,
}

/// Resize to `width` pixels wide. `height` defaults to whatever keeps the
/// aspect ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Resize {
    /// `1..=16384`.
    pub width: u32,
    /// `1..=16384`, or `None` to keep the aspect ratio.
    pub height: Option<u32>,
    pub filter: Filter,
}

impl Default for Resize {
    fn default() -> Self {
        Self {
            width: 256,
            height: None,
            filter: Filter::Smooth,
        }
    }
}

pub(super) const MAX_SIDE: u32 = 16384;

impl Resize {
    pub fn new(width: u32) -> Self {
        Self {
            width,
            ..Self::default()
        }
    }

    pub fn height(mut self, height: u32) -> Self {
        self.height = Some(height);
        self
    }

    pub fn filter(mut self, filter: Filter) -> Self {
        self.filter = filter;
        self
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_SIDE).contains(&self.width) {
            return Err(Error::invalid(
                "width",
                format!("must be 1 to {MAX_SIDE}, got {}", self.width),
            ));
        }
        if let Some(height) = self.height
            && !(1..=MAX_SIDE).contains(&height)
        {
            return Err(Error::invalid(
                "height",
                format!("must be 1 to {MAX_SIDE}, got {height}"),
            ));
        }
        Ok(())
    }

    pub fn run(&self, image: &RgbaImage) -> Result<RgbaImage> {
        self.validate()?;
        let (w, h) = image.dimensions();
        if w == 0 || h == 0 {
            return Ok(image.clone());
        }
        let height = self.height.unwrap_or_else(|| {
            ((u64::from(h) * u64::from(self.width) + u64::from(w) / 2) / u64::from(w)).max(1) as u32
        });
        if (self.width, height) == (w, h) {
            return Ok(image.clone());
        }
        let filter = match self.filter {
            Filter::Smooth => FilterType::Triangle,
            Filter::Nearest => FilterType::Nearest,
        };
        Ok(imageops::resize(image, self.width, height, filter))
    }
}

impl Operation for Resize {
    fn validate(&self) -> Result<()> {
        Resize::validate(self)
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
    use image::Rgba;

    #[test]
    fn keeps_aspect_ratio_by_default() {
        let img = RgbaImage::new(400, 300);
        assert_eq!(Resize::new(40).run(&img).unwrap().dimensions(), (40, 30));
        assert_eq!(Resize::new(40).height(7).run(&img).unwrap().dimensions(), (40, 7));
    }

    #[test]
    fn smooth_shrinking_averages_blocks() {
        let img = RgbaImage::from_fn(4, 4, |x, _| {
            if x % 2 == 0 {
                Rgba([0, 0, 0, 255])
            } else {
                Rgba([200, 200, 200, 255])
            }
        });
        let small = Resize::new(1).run(&img).unwrap();
        let v = small.get_pixel(0, 0)[0];
        assert!((80..=120).contains(&v), "{v}");
    }

    #[test]
    fn nearest_enlarging_makes_square_blocks() {
        let img = RgbaImage::from_fn(2, 1, |x, _| Rgba([x as u8 * 255, 0, 0, 255]));
        let big = Resize::new(8)
            .height(4)
            .filter(Filter::Nearest)
            .run(&img)
            .unwrap();
        assert_eq!(big.get_pixel(3, 3)[0], 0);
        assert_eq!(big.get_pixel(4, 0)[0], 255);
    }

    #[test]
    fn rejects_bad_sizes() {
        assert!(Resize::new(0).validate().is_err());
        assert!(Resize::new(10).height(0).validate().is_err());
        assert!(Resize::new(20000).validate().is_err());
    }
}
