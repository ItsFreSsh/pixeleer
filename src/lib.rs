//! # pixeleer
//!
//! An image-processing toolkit. Every feature is an [`Operation`]: a plain
//! options struct with sensible defaults that turns one RGBA image into
//! another, optionally reporting extra data (for example the palette it used).
//!
//! Operations can be called directly or chained in a [`Pipeline`]. With the
//! `serde` feature, a pipeline can be built from JSON such as
//!
//! ```json
//! { "steps": [ { "op": "reduce_colors", "colors": 8, "dither": "floyd_steinberg" } ] }
//! ```
//!
//! ## Layout
//!
//! - [`color`]: the [`Rgb`] type and the color spaces distances are measured in.
//! - [`histogram`]: counting the colors of an image.
//! - [`palette`]: choosing a limited set of colors ([`PaletteMethod`]).
//! - [`remap`]: replacing each pixel with a palette color ([`Dither`]).
//! - [`ops`]: the user-facing operations and their options.
//! - [`pipeline`]: running several operations in a row.
//! - [`io`]: decoding and encoding image files.
//!
//! ## Adding a feature
//!
//! Add a module under `ops/` with an options struct implementing
//! [`Operation`], then a variant on [`Step`] (and on [`Report`] if it returns
//! data). Building blocks shared between operations belong in their own
//! top-level module, the way [`palette`] and [`remap`] are.

mod blue_noise;
pub mod color;
pub mod error;
mod font;
pub mod histogram;
pub mod io;
pub mod ops;
pub mod palette;
pub mod pipeline;
pub mod remap;

pub use color::{ColorSpace, Rgb};
pub use error::{Error, Result};
pub use ops::adjust::Adjust;
pub use ops::halftone::Halftone;
pub use ops::mosaic::{DEFAULT_CHARACTERS, Mosaic, Tile};
pub use ops::outline::{Edges, Outline};
pub use ops::recolor::Recolor;
pub use ops::reduce_colors::{ReduceColors, Reduced};
pub use ops::resize::{Filter, Resize};
pub use ops::smooth::Smooth;
pub use ops::{Operation, Report, Step, StepOutput};
pub use palette::{FixedPalette, KMeansOptions, Palette, PaletteEntry, PaletteMethod, Preset};
pub use pipeline::{Pipeline, PipelineOutput};
pub use remap::Dither;

/// Re-export so callers use the same `image` version as pixeleer.
pub use image;

/// Reduce `image` to at most `options.colors` colors.
///
/// Shorthand for converting to RGBA and calling [`ReduceColors::run`].
pub fn reduce_colors(image: &image::DynamicImage, options: &ReduceColors) -> Result<Reduced> {
    options.run(&image.to_rgba8())
}
