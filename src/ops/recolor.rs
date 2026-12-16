//! Swap an image's colors for another palette.

use std::collections::HashMap;

use image::RgbaImage;

use super::{Operation, Report, StepOutput};
use crate::color::{Rgb, lightness};
use crate::error::{Error, Result};
use crate::palette::Palette;

/// Line the image's colors up from dark to light and give them the colors of
/// `palette`, lined up the same way. Shapes stay readable whatever the new
/// hues are. Meant for images that were already reduced to a few colors.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Recolor {
    /// `1..=256` colors, in any order. If the image has more, neighbouring
    /// ones merge; if it has fewer, they spread out over the palette.
    pub palette: Vec<Rgb>,
}

impl Default for Recolor {
    fn default() -> Self {
        Self {
            palette: vec![Rgb::new(0, 0, 0), Rgb::new(255, 255, 255)],
        }
    }
}

fn dark_to_light(colors: impl IntoIterator<Item = Rgb>) -> Vec<Rgb> {
    let mut colors: Vec<Rgb> = colors.into_iter().collect();
    colors.sort_by(|&a, &b| lightness(a).total_cmp(&lightness(b)).then(a.cmp(&b)));
    colors.dedup();
    colors
}

impl Recolor {
    pub fn new(palette: impl IntoIterator<Item = Rgb>) -> Self {
        Self {
            palette: palette.into_iter().collect(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=256).contains(&self.palette.len()) {
            return Err(Error::invalid(
                "palette",
                format!("must have 1 to 256 colors, got {}", self.palette.len()),
            ));
        }
        Ok(())
    }

    pub fn run(&self, mut image: RgbaImage) -> Result<(RgbaImage, Palette)> {
        self.validate()?;
        let mut pixels: HashMap<Rgb, u64> = HashMap::new();
        for p in image.pixels().filter(|p| p[3] > 0) {
            *pixels.entry(Rgb([p[0], p[1], p[2]])).or_default() += 1;
        }

        let to = dark_to_light(self.palette.iter().copied());
        let from = dark_to_light(pixels.keys().copied());
        let steps = from.len().saturating_sub(1).max(1);
        let mut counts = vec![0; to.len()];
        let swaps: HashMap<Rgb, Rgb> = from
            .iter()
            .enumerate()
            .map(|(i, color)| {
                let target = (i * (to.len() - 1) + steps / 2) / steps;
                counts[target] += pixels[color];
                (*color, to[target])
            })
            .collect();

        for p in image.pixels_mut().filter(|p| p[3] > 0) {
            let [r, g, b] = swaps[&Rgb([p[0], p[1], p[2]])].0;
            p.0 = [r, g, b, p[3]];
        }
        Ok((image, Palette::from_counts(&to, &counts)))
    }
}

impl Operation for Recolor {
    fn validate(&self) -> Result<()> {
        Recolor::validate(self)
    }

    fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
        let (image, palette) = self.run(image)?;
        Ok(StepOutput {
            image,
            report: Some(Report::Recolor { palette }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn greys(values: &[u8]) -> RgbaImage {
        RgbaImage::from_fn(values.len() as u32, 1, |x, _| {
            let v = values[x as usize];
            Rgba([v, v, v, 255])
        })
    }

    const DARK: Rgb = Rgb::new(40, 0, 60);
    const MID: Rgb = Rgb::new(220, 60, 60);
    const LIGHT: Rgb = Rgb::new(255, 240, 150);

    fn colors(image: &RgbaImage) -> Vec<Rgb> {
        image.pixels().map(|p| Rgb([p[0], p[1], p[2]])).collect()
    }

    #[test]
    fn maps_dark_to_dark_and_light_to_light() {
        let (image, palette) = Recolor::new([LIGHT, DARK, MID])
            .run(greys(&[250, 5, 120, 120]))
            .unwrap();
        assert_eq!(colors(&image), [LIGHT, DARK, MID, MID]);
        assert_eq!(palette.entries[0].color, MID);
        assert_eq!(palette.entries[0].pixels, 2);
    }

    #[test]
    fn handles_palettes_of_other_sizes() {
        let (fewer, _) = Recolor::new([LIGHT, DARK])
            .run(greys(&[0, 80, 160, 250]))
            .unwrap();
        assert_eq!(colors(&fewer), [DARK, DARK, LIGHT, LIGHT]);

        let (more, palette) = Recolor::new([LIGHT, MID, DARK]).run(greys(&[0, 250])).unwrap();
        assert_eq!(colors(&more), [DARK, LIGHT]);
        assert_eq!(palette.len(), 2);

        assert!(Recolor::new([]).validate().is_err());
    }
}
