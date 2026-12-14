//! Running several operations in a row.

use image::{DynamicImage, RgbaImage};

use crate::error::Result;
use crate::ops::{Operation, Report, Step};

/// An ordered list of steps.
///
/// ```
/// use pixeleer::{Dither, Pipeline, ReduceColors};
/// use pixeleer::image::{DynamicImage, RgbaImage};
///
/// let photo = DynamicImage::ImageRgba8(RgbaImage::new(4, 4));
/// let out = Pipeline::new()
///     .then(ReduceColors::new(8).dither(Dither::FloydSteinberg))
///     .run(&photo)
///     .unwrap();
/// assert_eq!(out.reports.len(), 1);
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pipeline {
    pub steps: Vec<Step>,
}

/// The final image and every report, in step order.
#[derive(Clone, Debug)]
pub struct PipelineOutput {
    pub image: RgbaImage,
    pub reports: Vec<Report>,
}

impl Pipeline {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a step.
    pub fn then(mut self, step: impl Into<Step>) -> Self {
        self.steps.push(step.into());
        self
    }

    /// Validate every step.
    pub fn validate(&self) -> Result<()> {
        self.steps.iter().try_for_each(Operation::validate)
    }

    /// Validate all steps, then apply them in order.
    pub fn run(&self, image: &DynamicImage) -> Result<PipelineOutput> {
        self.validate()?;
        let mut image = image.to_rgba8();
        let mut reports = Vec::new();
        for step in &self.steps {
            let out = step.apply(image)?;
            image = out.image;
            reports.extend(out.report);
        }
        Ok(PipelineOutput { image, reports })
    }
}
