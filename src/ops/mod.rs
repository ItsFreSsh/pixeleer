//! User-facing operations. Each one is an options struct implementing
//! [`Operation`].

pub mod reduce_colors;
pub mod resize;

use image::RgbaImage;

use crate::error::Result;
use crate::palette::Palette;
use reduce_colors::ReduceColors;
use resize::Resize;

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
    ReduceColors(ReduceColors),
    Resize(Resize),
}

impl Operation for Step {
    fn validate(&self) -> Result<()> {
        match self {
            Self::ReduceColors(op) => op.validate(),
            Self::Resize(op) => op.validate(),
        }
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        match self {
            Self::ReduceColors(op) => op.apply(image),
            Self::Resize(op) => op.apply(image),
        }
    }
}

impl From<Resize> for Step {
    fn from(op: Resize) -> Self {
        Self::Resize(op)
    }
}

impl From<ReduceColors> for Step {
    fn from(op: ReduceColors) -> Self {
        Self::ReduceColors(op)
    }
}
