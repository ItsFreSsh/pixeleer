//! Brightness, contrast, saturation and warmth.

use image::RgbaImage;

use super::{Operation, StepOutput, check_range};
use crate::color::to_u8;
use crate::error::Result;

/// Basic corrections, each `-1.0..=1.0` with 0 changing nothing. Useful
/// before reducing colors, since flat or dark photos leave little to pick from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Adjust {
    /// Lifts or lowers the midtones; black and white stay put.
    pub brightness: f32,
    /// Pushes tones away from or towards middle grey.
    pub contrast: f32,
    /// -1 is black and white.
    pub saturation: f32,
    /// Towards orange or towards blue.
    pub warmth: f32,
}

impl Adjust {
    pub fn validate(&self) -> Result<()> {
        check_range("brightness", self.brightness, -1.0, 1.0)?;
        check_range("contrast", self.contrast, -1.0, 1.0)?;
        check_range("saturation", self.saturation, -1.0, 1.0)?;
        check_range("warmth", self.warmth, -1.0, 1.0)
    }

    pub fn run(&self, mut image: RgbaImage) -> Result<RgbaImage> {
        self.validate()?;
        if *self == Self::default() {
            return Ok(image);
        }

        let gamma = (-self.brightness * 1.2).exp2();
        let gain = (self.contrast * 1.5).exp2();
        let curve = |tint: f32| -> [f32; 256] {
            std::array::from_fn(|i| {
                let v = (i as f32 / 255.0).powf(gamma) * tint;
                ((v - 0.5) * gain + 0.5).clamp(0.0, 1.0) * 255.0
            })
        };
        let curves = [
            curve(1.0 + 0.2 * self.warmth),
            curve(1.0),
            curve(1.0 - 0.2 * self.warmth),
        ];
        let saturation = if self.saturation > 0.0 {
            1.0 + 1.5 * self.saturation
        } else {
            1.0 + self.saturation
        };

        for p in image.pixels_mut().filter(|p| p[3] > 0) {
            let [r, g, b] = [0, 1, 2].map(|c| curves[c][usize::from(p[c])]);
            let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let [r, g, b] = [r, g, b].map(|v| to_u8(grey + (v - grey) * saturation));
            p.0 = [r, g, b, p[3]];
        }
        Ok(image)
    }
}

impl Operation for Adjust {
    fn validate(&self) -> Result<()> {
        Adjust::validate(self)
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        Ok(StepOutput {
            image: self.run(image)?,
            report: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn adjusted(adjust: Adjust, color: [u8; 4]) -> [u8; 4] {
        let image = RgbaImage::from_pixel(1, 1, Rgba(color));
        adjust.run(image).unwrap().get_pixel(0, 0).0
    }

    #[test]
    fn brightness_moves_midtones_only() {
        let up = Adjust {
            brightness: 0.5,
            ..Adjust::default()
        };
        assert!(adjusted(up, [100, 100, 100, 255])[0] > 110);
        assert_eq!(adjusted(up, [0, 0, 0, 255]), [0, 0, 0, 255]);
        assert_eq!(adjusted(up, [255, 255, 255, 255]), [255, 255, 255, 255]);
    }

    #[test]
    fn contrast_spreads_tones() {
        let up = Adjust {
            contrast: 0.5,
            ..Adjust::default()
        };
        assert!(adjusted(up, [90, 90, 90, 255])[0] < 90);
        assert!(adjusted(up, [170, 170, 170, 255])[0] > 170);
    }

    #[test]
    fn no_saturation_is_grey() {
        let grey = Adjust {
            saturation: -1.0,
            ..Adjust::default()
        };
        let [r, g, b, _] = adjusted(grey, [200, 40, 90, 255]);
        assert!(r == g && g == b);
    }

    #[test]
    fn warmth_trades_blue_for_red() {
        let warm = Adjust {
            warmth: 0.5,
            ..Adjust::default()
        };
        let [r, _, b, _] = adjusted(warm, [120, 120, 120, 255]);
        assert!(r > 120 && b < 120);
    }

    #[test]
    fn transparent_pixels_are_left_alone() {
        let dark = Adjust {
            brightness: -1.0,
            ..Adjust::default()
        };
        assert_eq!(adjusted(dark, [120, 120, 120, 0]), [120, 120, 120, 0]);
    }

    #[test]
    fn rejects_out_of_range_values() {
        let wrong = Adjust {
            warmth: 1.5,
            ..Adjust::default()
        };
        assert!(wrong.validate().is_err());
    }
}
