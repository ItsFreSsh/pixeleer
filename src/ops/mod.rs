//! User-facing operations. Each one is an options struct implementing
//! [`Operation`].

pub mod adjust;
pub mod halftone;
pub mod mosaic;
pub mod outline;
pub mod recolor;
pub mod reduce_colors;
pub mod resize;
pub mod smooth;

use image::RgbaImage;

use crate::error::{Error, Result};
use crate::palette::Palette;
use adjust::Adjust;
use halftone::Halftone;
use mosaic::Mosaic;
use outline::Outline;
use recolor::Recolor;
use reduce_colors::ReduceColors;
use resize::Resize;
use smooth::Smooth;

/// One image-to-image step.
pub trait Operation {
    /// Check the options without touching an image. [`Pipeline`](crate::Pipeline)
    /// validates every step before running any of them.
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput>;
}

/// What an operation produced.
#[derive(Clone, Debug)]
pub struct StepOutput {
    pub image: RgbaImage,
    pub report: Option<Report>,
}

/// Extra data an operation returns besides the image.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "op", rename_all = "snake_case")
)]
pub enum Report {
    ReduceColors { palette: Palette },
    Halftone { palette: Palette },
    Recolor { palette: Palette },
}

impl Report {
    /// The colors the operation left in the image.
    pub fn palette(&self) -> &Palette {
        match self {
            Self::ReduceColors { palette } | Self::Halftone { palette } | Self::Recolor { palette } => {
                palette
            }
        }
    }
}

/// Any operation, for pipelines and (with `serde`) JSON configs.
/// The `op` field selects the variant; the other fields are its options,
/// and missing ones take their defaults.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "op", rename_all = "snake_case")
)]
pub enum Step {
    Adjust(Adjust),
    Halftone(Halftone),
    Mosaic(Mosaic),
    Outline(Outline),
    Recolor(Recolor),
    ReduceColors(ReduceColors),
    Resize(Resize),
    Smooth(Smooth),
}

impl Operation for Step {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Adjust(op) => op.validate(),
            Self::Halftone(op) => op.validate(),
            Self::Mosaic(op) => op.validate(),
            Self::Outline(op) => op.validate(),
            Self::Recolor(op) => op.validate(),
            Self::ReduceColors(op) => op.validate(),
            Self::Resize(op) => op.validate(),
            Self::Smooth(op) => op.validate(),
        }
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        match self {
            Self::Adjust(op) => op.apply(image),
            Self::Halftone(op) => op.apply(image),
            Self::Mosaic(op) => op.apply(image),
            Self::Outline(op) => op.apply(image),
            Self::Recolor(op) => op.apply(image),
            Self::ReduceColors(op) => op.apply(image),
            Self::Resize(op) => op.apply(image),
            Self::Smooth(op) => op.apply(image),
        }
    }
}

macro_rules! steps_from {
    ($($op:ident),*) => {$(
        impl From<$op> for Step {
            fn from(op: $op) -> Self {
                Self::$op(op)
            }
        }
    )*};
}

steps_from!(
    Adjust,
    Halftone,
    Mosaic,
    Outline,
    Recolor,
    ReduceColors,
    Resize,
    Smooth
);

/// `Err` unless `value` is between `min` and `max`.
fn check_range(name: &'static str, value: f32, min: f32, max: f32) -> Result<()> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(Error::invalid(
            name,
            format!("must be {min} to {max}, got {value}"),
        ))
    }
}
