//! Draw every pixel as a little picture.

use image::{Rgba, RgbaImage};

use super::resize::MAX_SIDE;
use super::{Operation, StepOutput};
use crate::color::{Rgb, lightness, shade};
use crate::error::{Error, Result};
use crate::font::{self, Glyph};

/// What each pixel is drawn as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum Tile {
    /// A building brick with a stud, seen from above.
    #[default]
    Brick,
    /// A cross of thread on cloth.
    CrossStitch,
    /// A character on a dark screen: the lighter the color, the fuller
    /// the character.
    Ascii,
}

impl Tile {
    /// Width of a tile relative to its height.
    pub fn aspect(self) -> f32 {
        match self {
            Self::Brick | Self::CrossStitch => 1.0,
            Self::Ascii => 0.75,
        }
    }

    /// How many rows of tiles fit a `width` × `height` image that is
    /// `columns` tiles across.
    pub fn rows(self, columns: u32, width: u32, height: u32) -> u32 {
        let rows = columns as f32 * self.aspect() * height as f32 / width.max(1) as f32;
        (rows.round() as u32).max(1)
    }
}

/// Enlarge a small image to `width` × `height`, drawing each pixel as a
/// [`Tile`]. Shrink with [`Resize`](crate::Resize) and reduce colors first.
/// Bricks and stitches also use lighter and darker shades of their color.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct Mosaic {
    pub tile: Tile,
    /// Width of the result, `1..=16384`.
    pub width: u32,
    /// Height of the result, `1..=16384`.
    pub height: u32,
    /// What [`Tile::Ascii`] draws with, in any order: printable ASCII and
    /// `░▒▓█`. The fuller a character looks, the lighter the colors it gets.
    /// Include a space to leave the darkest areas empty.
    pub characters: String,
}

impl Default for Mosaic {
    fn default() -> Self {
        Self {
            tile: Tile::default(),
            width: 1024,
            height: 1024,
            characters: DEFAULT_CHARACTERS.to_owned(),
        }
    }
}

const CLOTH: Rgb = Rgb::new(236, 230, 217);
const SCREEN: Rgb = Rgb::new(12, 12, 14);

/// The characters [`Tile::Ascii`] uses unless told otherwise.
pub const DEFAULT_CHARACTERS: &str = " .-:+=*%#@";

impl Mosaic {
    pub fn new(tile: Tile, width: u32, height: u32) -> Self {
        Self {
            tile,
            width,
            height,
            ..Self::default()
        }
    }

    pub fn characters(mut self, characters: impl Into<String>) -> Self {
        self.characters = characters.into();
        self
    }

    /// The characters' shapes from emptiest to fullest.
    fn glyphs(&self) -> Result<Vec<Glyph>> {
        let mut glyphs = Vec::new();
        for character in self.characters.chars() {
            let glyph = Glyph::of(character)
                .ok_or_else(|| Error::invalid("characters", format!("can't draw `{character}`")))?;
            if !glyphs.contains(&glyph) {
                glyphs.push(glyph);
            }
        }
        if glyphs.is_empty() {
            return Err(Error::invalid("characters", "must have at least one"));
        }
        glyphs.sort_by_key(|glyph| glyph.fullness());
        Ok(glyphs)
    }

    pub fn validate(&self) -> Result<()> {
        for (name, side) in [("width", self.width), ("height", self.height)] {
            if !(1..=MAX_SIDE).contains(&side) {
                return Err(Error::invalid(
                    name,
                    format!("must be 1 to {MAX_SIDE}, got {side}"),
                ));
            }
        }
        self.glyphs().map(|_| ())
    }

    pub fn run(&self, grid: &RgbaImage) -> Result<RgbaImage> {
        self.validate()?;
        let glyphs = self.glyphs()?;
        let (columns, rows) = grid.dimensions();
        if columns == 0 || rows == 0 {
            return Ok(grid.clone());
        }
        let (darkest, lightest) = grid
            .pixels()
            .filter(|p| p[3] > 0)
            .map(|p| lightness(Rgb([p[0], p[1], p[2]])))
            .fold((1f32, 0f32), |(min, max), l| (min.min(l), max.max(l)));

        // Work out each tile's shades once instead of for every pixel.
        let tiles: Vec<Shades> = grid
            .pixels()
            .map(|p| {
                let color = Rgb([p[0], p[1], p[2]]);
                let last = glyphs.len() - 1;
                let full = (lightness(color) - darkest) / (lightest - darkest).max(0.01);
                Shades {
                    color,
                    // At least dark grey, so black tiles keep their shape.
                    light: shade(color, (0.28 - lightness(color)).max(0.09)),
                    dark: shade(color, -0.1),
                    glow: shade(color, 0.4 * (1.0 - lightness(color))),
                    character: glyphs[((full * last as f32).round() as usize).min(last)],
                    alpha: p[3],
                }
            })
            .collect();

        // Which tile a pixel falls in, and where in it, from 0 to 1.
        let place = |at: u32, size: u32, count: u32| {
            let position = (at as f32 + 0.5) * count as f32 / size as f32;
            let index = (position as u32).min(count - 1);
            (index, position - index as f32)
        };
        Ok(RgbaImage::from_fn(self.width, self.height, |x, y| {
            let (column, u) = place(x, self.width, columns);
            let (row, v) = place(y, self.height, rows);
            let tile = &tiles[(row * columns + column) as usize];
            let [r, g, b] = match self.tile {
                Tile::Brick => brick(tile, u, v),
                Tile::CrossStitch => stitch(tile, u, v),
                Tile::Ascii => character(tile, u, v),
            }
            .0;
            Rgba([r, g, b, tile.alpha])
        }))
    }
}

struct Shades {
    color: Rgb,
    light: Rgb,
    dark: Rgb,
    glow: Rgb,
    character: Glyph,
    alpha: u8,
}

/// Lit from the top left.
fn brick(tile: &Shades, u: f32, v: f32) -> Rgb {
    const EDGE: f32 = 0.06;
    const STUD: f32 = 0.31;
    let (x, y) = (u - 0.5, v - 0.5);
    let from_centre = x.hypot(y);
    if from_centre < STUD {
        // A rim that is bright towards the light and dark away from it.
        return match (from_centre > STUD - 0.07, x + y) {
            (true, side) if side < -0.12 => tile.light,
            (true, side) if side > 0.12 => tile.dark,
            _ => tile.color,
        };
    }
    let shadow = (x - 0.07).hypot(y - 0.07) < STUD;
    if shadow || u > 1.0 - EDGE || v > 1.0 - EDGE {
        tile.dark
    } else if u < EDGE || v < EDGE {
        tile.light
    } else {
        tile.color
    }
}

/// One thread from each corner, the rising one on top.
fn stitch(tile: &Shades, u: f32, v: f32) -> Rgb {
    const THREAD: f32 = 0.3;
    const GAP: f32 = 0.03;
    if !(GAP..1.0 - GAP).contains(&u) || !(GAP..1.0 - GAP).contains(&v) {
        return CLOTH;
    }
    let (rising, falling) = (u + v - 1.0, u - v);
    if rising.abs() < THREAD {
        if rising > THREAD * 0.45 {
            tile.dark
        } else {
            tile.color
        }
    } else if falling.abs() < THREAD {
        if rising.abs() < THREAD * 1.35 {
            tile.dark
        } else if falling > THREAD * 0.45 {
            tile.light
        } else {
            tile.color
        }
    } else {
        CLOTH
    }
}

fn character(tile: &Shades, u: f32, v: f32) -> Rgb {
    let dot = ((u * font::WIDTH as f32) as usize).min(font::WIDTH - 1);
    let line = ((v * font::HEIGHT as f32) as usize).min(font::HEIGHT - 1);
    if tile.character.is_set(dot, line) {
        // Brighter than the color itself: thin characters on a dark screen
        // already look darker.
        tile.glow
    } else {
        SCREEN
    }
}

impl Operation for Mosaic {
    fn validate(&self) -> Result<()> {
        Mosaic::validate(self)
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

    fn checkers() -> RgbaImage {
        RgbaImage::from_fn(4, 3, |x, y| {
            if (x + y) % 2 == 0 {
                Rgba([200, 40, 40, 255])
            } else {
                Rgba([40, 40, 200, 255])
            }
        })
    }

    #[test]
    fn every_tile_shows_its_color() {
        for tile in [Tile::Brick, Tile::CrossStitch] {
            let out = Mosaic::new(tile, 83, 61).run(&checkers()).unwrap();
            assert_eq!(out.dimensions(), (83, 61));
            for (column, row, want) in checkers().enumerate_pixels() {
                let x = ((column as f32 + 0.5) * 83.0 / 4.0) as u32;
                let y = ((row as f32 + 0.5) * 61.0 / 3.0) as u32;
                assert_eq!(out.get_pixel(x, y), want, "{tile:?} {column} {row}");
            }
        }
    }

    #[test]
    fn black_bricks_keep_their_studs() {
        let black = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 255]));
        let out = Mosaic::new(Tile::Brick, 20, 20).run(&black).unwrap();
        assert!(out.pixels().any(|p| p[0] > 25));
    }

    #[test]
    fn lighter_colors_get_fuller_characters() {
        let grid = RgbaImage::from_fn(3, 1, |x, _| {
            let v = [10, 120, 250][x as usize];
            Rgba([v, v, v, 255])
        });
        let out = Mosaic::new(Tile::Ascii, 18, 8).run(&grid).unwrap();
        let dots = |column: u32| {
            (0..8)
                .flat_map(|y| (0..6).map(move |x| (column * 6 + x, y)))
                .filter(|&(x, y)| out.get_pixel(x, y).0[..3] != SCREEN.0)
                .count()
        };
        assert_eq!(dots(0), 0);
        assert!(dots(0) < dots(1) && dots(1) < dots(2));
    }

    #[test]
    fn characters_are_ordered_by_fullness() {
        let of = |characters: &str| {
            let mosaic = Mosaic::new(Tile::Ascii, 1, 1).characters(characters);
            mosaic.glyphs().unwrap()
        };
        let glyphs = |characters: &str| {
            characters
                .chars()
                .map(|c| Glyph::of(c).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(of("█.@ .░"), glyphs(" .░@█"));
        assert_eq!(of(DEFAULT_CHARACTERS), glyphs(DEFAULT_CHARACTERS));
    }

    #[test]
    fn rejects_characters_it_cannot_draw() {
        for characters in ["", "až"] {
            let mosaic = Mosaic::new(Tile::Ascii, 8, 8).characters(characters);
            assert!(mosaic.validate().is_err(), "{characters:?}");
        }
    }

    #[test]
    fn counts_rows_by_tile_shape() {
        assert_eq!(Tile::Brick.rows(80, 800, 600), 60);
        assert_eq!(Tile::Ascii.rows(80, 800, 600), 45);
        assert_eq!(Tile::Brick.rows(10, 5000, 10), 1);
    }
}
