//! Ready-made palettes, for [`PaletteMethod::Fixed`](super::PaletteMethod::Fixed).

use crate::color::Rgb;

/// A named set of colors.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub colors: &'static [Rgb],
}

const fn c(hex: u32) -> Rgb {
    Rgb::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "one_bit",
        name: "1-bit",
        colors: &[c(0x000000), c(0xffffff)],
    },
    Preset {
        id: "greys",
        name: "Four greys",
        colors: &[c(0x000000), c(0x555555), c(0xaaaaaa), c(0xffffff)],
    },
    Preset {
        id: "game_boy",
        name: "Game Boy",
        colors: &[c(0x0f380f), c(0x306230), c(0x8bac0f), c(0x9bbc0f)],
    },
    Preset {
        id: "cga",
        name: "CGA",
        colors: &[c(0x000000), c(0x55ffff), c(0xff55ff), c(0xffffff)],
    },
    Preset {
        id: "zx_spectrum",
        name: "ZX Spectrum",
        colors: &[
            c(0x000000),
            c(0x0000d7),
            c(0xd70000),
            c(0xd700d7),
            c(0x00d700),
            c(0x00d7d7),
            c(0xd7d700),
            c(0xd7d7d7),
            c(0x0000ff),
            c(0xff0000),
            c(0xff00ff),
            c(0x00ff00),
            c(0x00ffff),
            c(0xffff00),
            c(0xffffff),
        ],
    },
    Preset {
        id: "c64",
        name: "Commodore 64",
        colors: &[
            c(0x000000),
            c(0xffffff),
            c(0x813338),
            c(0x75cec8),
            c(0x8e3c97),
            c(0x56ac4d),
            c(0x2e2c9b),
            c(0xedf171),
            c(0x8e5029),
            c(0x553800),
            c(0xc46c71),
            c(0x4a4a4a),
            c(0x7b7b7b),
            c(0xa9ff9f),
            c(0x706deb),
            c(0xb2b2b2),
        ],
    },
    Preset {
        id: "pico_8",
        name: "PICO-8",
        colors: &[
            c(0x000000),
            c(0x1d2b53),
            c(0x7e2553),
            c(0x008751),
            c(0xab5236),
            c(0x5f574f),
            c(0xc2c3c7),
            c(0xfff1e8),
            c(0xff004d),
            c(0xffa300),
            c(0xffec27),
            c(0x00e436),
            c(0x29adff),
            c(0x83769c),
            c(0xff77a8),
            c(0xffccaa),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn presets_have_unique_ids_and_colors() {
        let ids: HashSet<_> = PRESETS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PRESETS.len());
        for preset in PRESETS {
            let colors: HashSet<_> = preset.colors.iter().collect();
            assert_eq!(colors.len(), preset.colors.len(), "{}", preset.name);
        }
    }
}
