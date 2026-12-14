//! Try color reduction on a file:
//!
//! ```sh
//! cargo run --release --example reduce -- photo.jpg out.png 8 [median_cut|kmeans|bisect] [dither] [vivid=0.5]
//! ```

use std::process::ExitCode;
use std::time::Instant;

use pixeleer::{Dither, PaletteMethod, ReduceColors};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, rest @ ..] = args.as_slice() else {
        eprintln!(
            "usage: reduce <input> <output.png> [colors] [median_cut|kmeans|bisect] [dither] [vivid=0.5]"
        );
        return ExitCode::FAILURE;
    };

    let mut options = ReduceColors::default();
    for arg in rest {
        match arg.as_str() {
            "median_cut" => options.method = PaletteMethod::MedianCut,
            "bisect" => options.method = PaletteMethod::Bisect,
            "kmeans" => options.method = PaletteMethod::default(),
            "dither" => options.dither = Dither::FloydSteinberg,
            v if v.starts_with("vivid=") => match v["vivid=".len()..].parse() {
                Ok(v) => options.vividness = v,
                Err(_) => {
                    eprintln!("vivid= takes a number from 0 to 1");
                    return ExitCode::FAILURE;
                }
            },
            n => match n.parse() {
                Ok(n) => options.colors = n,
                Err(_) => {
                    eprintln!("unknown argument `{n}`");
                    return ExitCode::FAILURE;
                }
            },
        }
    }

    let run = || -> pixeleer::Result<()> {
        let image = pixeleer::io::decode(&std::fs::read(input).map_err(image_io)?)?;
        let start = Instant::now();
        let reduced = pixeleer::reduce_colors(&image, &options)?;
        println!("{}x{} in {:.0?}", image.width(), image.height(), start.elapsed());
        for e in &reduced.palette.entries {
            println!("  {}  {:5.1}%", e.color, e.share * 100.0);
        }
        std::fs::write(output, pixeleer::io::encode_png(&reduced.image)?).map_err(image_io)?;
        Ok(())
    };

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn image_io(e: std::io::Error) -> pixeleer::Error {
    pixeleer::image::ImageError::IoError(e).into()
}
