//! Try every style on a file:
//!
//! ```sh
//! cargo run --release --example styles -- photo.jpg output/
//! ```

use std::error::Error;
use std::path::Path;
use std::time::Instant;

use pixeleer::palette::presets::PRESETS;
use pixeleer::{
    Adjust, Dither, Halftone, Mosaic, Outline, PaletteMethod, Pipeline, Recolor, ReduceColors, Resize,
    Smooth, Tile,
};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, folder] = args.as_slice() else {
        return Err("usage: styles <input> <output folder>".into());
    };
    let image = pixeleer::io::decode(&std::fs::read(input)?)?;
    let (width, height) = (image.width(), image.height());
    let preset = |id: &str| {
        let preset = PRESETS.iter().find(|p| p.id == id).expect("a known preset");
        preset.colors.iter().copied()
    };
    let grid = |tile: Tile, columns: u32| {
        Pipeline::new()
            .then(Resize::new(columns).height(tile.rows(columns, width, height)))
            .then(ReduceColors::new(16))
            .then(Mosaic::new(tile, width, height))
    };
    let smooth = Smooth::new((width / 200).clamp(1, 64));

    let mut styles = vec![
        (
            "adjust".to_owned(),
            Pipeline::new().then(Adjust {
                brightness: 0.2,
                contrast: 0.3,
                saturation: 0.4,
                warmth: 0.4,
            }),
        ),
        (
            "smooth".to_owned(),
            Pipeline::new().then(smooth).then(ReduceColors::new(10)),
        ),
        (
            "cartoon".to_owned(),
            Pipeline::new()
                .then(smooth)
                .then(ReduceColors::new(10))
                .then(Outline {
                    thickness: (width / 400).clamp(1, 64),
                    ..Outline::default()
                }),
        ),
        (
            "recolor".to_owned(),
            Pipeline::new()
                .then(smooth)
                .then(ReduceColors::new(10))
                .then(Recolor::new(preset("pico_8"))),
        ),
        (
            "halftone".to_owned(),
            Pipeline::new().then(Halftone {
                cell: width as f32 / 120.0,
                reduce: ReduceColors::new(6),
                ..Halftone::default()
            }),
        ),
        ("brick".to_owned(), grid(Tile::Brick, 64)),
        ("cross_stitch".to_owned(), grid(Tile::CrossStitch, 80)),
        ("ascii".to_owned(), grid(Tile::Ascii, 120)),
    ];
    for p in PRESETS {
        let reduce = ReduceColors::default()
            .method(PaletteMethod::fixed(p.colors.iter().copied()))
            .dither(Dither::Ordered);
        styles.push((format!("preset_{}", p.id), Pipeline::new().then(reduce)));
    }
    for (name, dither) in [("atkinson", Dither::Atkinson), ("blue_noise", Dither::BlueNoise)] {
        styles.push((
            name.to_owned(),
            Pipeline::new().then(ReduceColors::new(6).dither(dither)),
        ));
    }

    std::fs::create_dir_all(folder)?;
    for (name, pipeline) in styles {
        let start = Instant::now();
        let out = pipeline.run(&image)?;
        println!("{name}: {:.0?}", start.elapsed());
        std::fs::write(
            Path::new(folder).join(format!("{name}.png")),
            pixeleer::io::encode_png(&out.image)?,
        )?;
    }
    Ok(())
}
