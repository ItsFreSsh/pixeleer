//! Colors and the spaces they are compared in.

use std::fmt;
use std::sync::OnceLock;

/// An 8-bit sRGB color. Serializes as a `#rrggbb` hex string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b])
    }

    /// `#rrggbb`, lowercase.
    pub fn hex(self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// Parse `#rrggbb` or `rrggbb`.
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#').unwrap_or(s);
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let part = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Self([part(0)?, part(2)?, part(4)?]))
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Rgb {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Rgb {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Rgb::from_hex(&s).ok_or_else(|| serde::de::Error::custom(format!("invalid hex color `{s}`")))
    }
}

/// A color as three floats in some [`ColorSpace`].
pub type Vec3 = [f32; 3];

/// The space colors are averaged and compared in.
///
/// `Oklab` is perceptually uniform: equal distances look like equal
/// differences, so palettes follow what the eye sees. `Srgb` is the raw
/// channel values, which tends to over-split dark tones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum ColorSpace {
    Srgb,
    #[default]
    Oklab,
}

impl ColorSpace {
    /// Convert an sRGB color into this space.
    pub fn to_vec(self, c: Rgb) -> Vec3 {
        match self {
            Self::Srgb => c.0.map(f32::from),
            Self::Oklab => srgb_to_oklab(c),
        }
    }

    /// Convert back to sRGB, rounding and clamping out-of-gamut values.
    pub fn from_vec(self, v: Vec3) -> Rgb {
        match self {
            Self::Srgb => Rgb(v.map(to_u8)),
            Self::Oklab => oklab_to_srgb(v),
        }
    }
}

/// Squared Euclidean distance.
pub fn distance_sq(a: Vec3, b: Vec3) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// Index of the point closest to `v`. `points` must not be empty.
pub(crate) fn nearest(points: &[Vec3], v: Vec3) -> usize {
    let mut best = 0;
    let mut best_d = f32::INFINITY;
    for (i, &p) in points.iter().enumerate() {
        let d = distance_sq(p, v);
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    best
}

/// Perceived lightness, from 0 (black) to 1 (white).
pub(crate) fn lightness(c: Rgb) -> f32 {
    srgb_to_oklab(c)[0]
}

/// `c` made lighter or darker by `amount` of perceived lightness.
pub(crate) fn shade(c: Rgb, amount: f32) -> Rgb {
    let [l, a, b] = srgb_to_oklab(c);
    oklab_to_srgb([(l + amount).clamp(0.0, 1.0), a, b])
}

/// The amount of light in an sRGB channel value, `0.0..=1.0`.
pub(crate) fn to_linear(channel: u8) -> f32 {
    srgb_to_linear_table()[usize::from(channel)]
}

/// The inverse of [`to_linear`] for a whole color.
pub(crate) fn from_linear(v: Vec3) -> Rgb {
    Rgb(v.map(linear_to_srgb))
}

/// Round and clamp a float channel to `0..=255`.
pub(crate) fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

fn srgb_to_linear_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    to_u8(s * 255.0)
}

// Oklab, from https://bottosson.github.io/posts/oklab/
fn srgb_to_oklab(c: Rgb) -> Vec3 {
    let t = srgb_to_linear_table();
    let [r, g, b] = c.0.map(|x| t[x as usize]);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn oklab_to_srgb([lightness, a, b]: Vec3) -> Rgb {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    Rgb([
        linear_to_srgb(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        linear_to_srgb(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        linear_to_srgb(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let c = Rgb::new(255, 8, 171);
        assert_eq!(c.hex(), "#ff08ab");
        assert_eq!(Rgb::from_hex("#ff08ab"), Some(c));
        assert_eq!(Rgb::from_hex("FF08AB"), Some(c));
        assert_eq!(Rgb::from_hex("#ff08a"), None);
        assert_eq!(Rgb::from_hex("#gg0000"), None);
    }

    #[test]
    fn oklab_round_trips_within_one_step() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let c = Rgb::new(r as u8, g as u8, b as u8);
                    let back = ColorSpace::Oklab.from_vec(ColorSpace::Oklab.to_vec(c));
                    for i in 0..3 {
                        assert!(c.0[i].abs_diff(back.0[i]) <= 1, "{c} -> {back}");
                    }
                }
            }
        }
    }

    #[test]
    fn oklab_white_and_black() {
        let white = ColorSpace::Oklab.to_vec(Rgb::new(255, 255, 255));
        let black = ColorSpace::Oklab.to_vec(Rgb::new(0, 0, 0));
        assert!((white[0] - 1.0).abs() < 1e-3 && white[1].abs() < 1e-3 && white[2].abs() < 1e-3);
        assert!(black.iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn nearest_picks_closest() {
        let pts = [[0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [5.0, 0.0, 0.0]];
        assert_eq!(nearest(&pts, [9.0, 9.0, 9.0]), 1);
        assert_eq!(nearest(&pts, [4.0, 0.0, 0.0]), 2);
    }
}
