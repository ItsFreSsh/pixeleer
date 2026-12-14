//! Reduce an image to a small number of colors.

use image::RgbaImage;

use super::{Operation, Report, StepOutput};
use crate::color::ColorSpace;
use crate::error::{Error, Result};
use crate::histogram::Histogram;
use crate::palette::{self, Palette, PaletteMethod};
use crate::remap::{self, Dither};

/// Options for color reduction.
///
/// ```
/// use pixeleer::{ColorSpace, Dither, PaletteMethod, ReduceColors};
///
/// let options = ReduceColors::new(8)
///     .method(PaletteMethod::MedianCut)
///     .color_space(ColorSpace::Oklab)
///     .dither(Dither::FloydSteinberg);
/// # assert!(options.validate().is_ok());
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct ReduceColors {
    /// Maximum number of colors in the result, `1..=256`.
    pub colors: u16,
    /// How the palette is chosen.
    pub method: PaletteMethod,
    /// Space colors are averaged and compared in.
    pub color_space: ColorSpace,
    /// How pixels are mapped to the palette.
    pub dither: Dither,
    /// Extra weight for saturated colors when choosing the palette,
    /// `0.0..=1.0`. Keeps small vivid areas (a sunset edge, a red coat) from
    /// being averaged into duller neighbours.
    pub vividness: f32,
    /// Bits per channel kept when grouping similar colors before choosing
    /// the palette, `1..=8`. Lower is faster; 8 uses every exact color.
    pub histogram_bits: u8,
}

impl Default for ReduceColors {
    fn default() -> Self {
        Self {
            colors: 10,
            method: PaletteMethod::default(),
            color_space: ColorSpace::default(),
            dither: Dither::default(),
            vividness: 0.0,
            histogram_bits: 6,
        }
    }
}

/// The reduced image and the palette it uses.
#[derive(Clone, Debug)]
pub struct Reduced {
    pub image: RgbaImage,
    pub palette: Palette,
}

impl ReduceColors {
    pub fn new(colors: u16) -> Self {
        Self {
            colors,
            ..Self::default()
        }
    }

    pub fn method(mut self, method: PaletteMethod) -> Self {
        self.method = method;
        self
    }

    pub fn color_space(mut self, space: ColorSpace) -> Self {
        self.color_space = space;
        self
    }

    pub fn dither(mut self, dither: Dither) -> Self {
        self.dither = dither;
        self
    }

    pub fn vividness(mut self, vividness: f32) -> Self {
        self.vividness = vividness;
        self
    }

    pub fn histogram_bits(mut self, bits: u8) -> Self {
        self.histogram_bits = bits;
        self
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=256).contains(&self.colors) {
            return Err(Error::invalid(
                "colors",
                format!("must be 1 to 256, got {}", self.colors),
            ));
        }
        if !(0.0..=1.0).contains(&self.vividness) {
            return Err(Error::invalid(
                "vividness",
                format!("must be 0 to 1, got {}", self.vividness),
            ));
        }
        if !(1..=8).contains(&self.histogram_bits) {
            return Err(Error::invalid(
                "histogram_bits",
                format!("must be 1 to 8, got {}", self.histogram_bits),
            ));
        }
        Ok(())
    }

    /// Reduce `image`. Fully transparent pixels are left alone and don't
    /// influence the palette.
    pub fn run(&self, image: &RgbaImage) -> Result<Reduced> {
        self.validate()?;
        let histogram = Histogram::from_image(image, self.histogram_bits);
        let colors = palette::extract(
            &histogram,
            usize::from(self.colors),
            &self.method,
            self.color_space,
            self.vividness,
        );
        let remapped = remap::remap(image, &colors, self.color_space, self.dither);
        Ok(Reduced {
            image: remapped.image,
            palette: Palette::from_counts(&colors, &remapped.counts),
        })
    }
}

impl Operation for ReduceColors {
    fn validate(&self) -> Result<()> {
        ReduceColors::validate(self)
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        let Reduced { image, palette } = self.run(&image)?;
        Ok(StepOutput {
            image,
            report: Some(Report::ReduceColors { palette }),
        })
    }
}
