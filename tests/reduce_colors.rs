use std::collections::HashSet;

use pixeleer::image::{DynamicImage, Rgba, RgbaImage};
use pixeleer::{ColorSpace, Dither, Error, PaletteMethod, Pipeline, ReduceColors, Rgb};

/// A smooth photo-like image: hue across, brightness down.
fn photo() -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_fn(96, 64, |x, y| {
        let r = (x * 255 / 95) as u8;
        let g = (y * 255 / 63) as u8;
        let b = 255 - r / 2 - g / 2;
        Rgba([r, g, b, 255])
    }))
}

fn distinct(img: &RgbaImage) -> HashSet<[u8; 3]> {
    img.pixels().map(|p| [p[0], p[1], p[2]]).collect()
}

#[test]
fn every_option_combination_stays_within_the_limit() {
    let methods = [
        PaletteMethod::MedianCut,
        PaletteMethod::default(),
        PaletteMethod::Bisect,
    ];
    let spaces = [ColorSpace::Oklab, ColorSpace::Srgb];
    let dithers = [
        Dither::None,
        Dither::FloydSteinberg,
        Dither::Atkinson,
        Dither::Ordered,
        Dither::BlueNoise,
    ];
    for method in methods {
        for space in spaces {
            for dither in dithers {
                for colors in [1, 4, 12] {
                    let opts = ReduceColors::new(colors)
                        .method(method.clone())
                        .color_space(space)
                        .dither(dither);
                    let out = pixeleer::reduce_colors(&photo(), &opts).unwrap();
                    let used = distinct(&out.image);
                    assert!(used.len() <= colors as usize, "{opts:?}: {}", used.len());
                    // The palette reports exactly the colors that are used.
                    let reported: HashSet<[u8; 3]> = out.palette.colors().map(|c| c.0).collect();
                    assert_eq!(reported, used, "{opts:?}");
                    let pixels: u64 = out.palette.entries.iter().map(|e| e.pixels).sum();
                    assert_eq!(pixels, 96 * 64);
                }
            }
        }
    }
}

#[test]
fn image_with_few_colors_is_unchanged() {
    let img = RgbaImage::from_fn(10, 10, |x, _| {
        if x < 5 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let out = pixeleer::reduce_colors(
        &DynamicImage::ImageRgba8(img.clone()),
        &ReduceColors::new(8).histogram_bits(8),
    )
    .unwrap();
    assert_eq!(out.image, img);
    assert_eq!(out.palette.len(), 2);
    assert_eq!(out.palette.entries[0].share, 0.5);
}

#[test]
fn fully_transparent_image_is_unchanged() {
    let img = RgbaImage::new(5, 5);
    let out = pixeleer::reduce_colors(&DynamicImage::ImageRgba8(img.clone()), &ReduceColors::new(4)).unwrap();
    assert_eq!(out.image, img);
    assert!(out.palette.is_empty());
}

#[test]
fn invalid_options_are_rejected() {
    for opts in [
        ReduceColors::new(0),
        ReduceColors::new(257),
        ReduceColors::new(8).histogram_bits(0),
        ReduceColors::new(8).histogram_bits(9),
    ] {
        assert!(
            matches!(opts.validate(), Err(Error::InvalidOption { .. })),
            "{opts:?}"
        );
        assert!(Pipeline::new().then(opts.clone()).run(&photo()).is_err());
    }
}

#[test]
fn pipeline_collects_reports() {
    let out = Pipeline::new()
        .then(ReduceColors::new(16))
        .then(ReduceColors::new(3).method(PaletteMethod::MedianCut))
        .run(&photo())
        .unwrap();
    assert_eq!(out.reports.len(), 2);
    let palette = out.reports[1].palette();
    assert!(palette.len() <= 3);
    assert!(distinct(&out.image).len() <= 3);
}

#[test]
fn hex_colors_in_palette() {
    let img = RgbaImage::from_pixel(2, 2, Rgba([255, 136, 0, 255]));
    let out = pixeleer::reduce_colors(&DynamicImage::ImageRgba8(img), &ReduceColors::new(2)).unwrap();
    assert_eq!(out.palette.entries[0].color, Rgb::new(255, 136, 0));
    assert_eq!(out.palette.entries[0].color.hex(), "#ff8800");
}

#[cfg(feature = "serde")]
mod serde_format {
    use super::*;
    use serde_json::json;

    #[test]
    fn pipeline_from_json_with_defaults() {
        let p: Pipeline = serde_json::from_value(json!({
            "steps": [
                { "op": "reduce_colors", "colors": 8, "dither": "floyd_steinberg" },
                { "op": "reduce_colors", "method": { "type": "median_cut" }, "color_space": "srgb" },
                { "op": "reduce_colors", "method": { "type": "kmeans", "max_iterations": 4 } }
            ]
        }))
        .unwrap();
        assert_eq!(
            p.steps,
            vec![
                ReduceColors::new(8).dither(Dither::FloydSteinberg).into(),
                ReduceColors::default()
                    .method(PaletteMethod::MedianCut)
                    .color_space(ColorSpace::Srgb)
                    .into(),
                ReduceColors::default()
                    .method(PaletteMethod::KMeans(pixeleer::KMeansOptions {
                        max_iterations: 4
                    }))
                    .into(),
            ]
        );
    }

    #[test]
    fn every_operation_reads_from_json_with_defaults() {
        for op in [
            "adjust",
            "halftone",
            "mosaic",
            "outline",
            "recolor",
            "reduce_colors",
            "resize",
            "smooth",
        ] {
            let p: Pipeline = serde_json::from_value(json!({ "steps": [{ "op": op }] })).unwrap();
            assert!(p.run(&photo()).is_ok(), "{op}");
        }
    }

    #[test]
    fn fixed_palettes_and_dither_strength_from_json() {
        let p: Pipeline = serde_json::from_value(json!({
            "steps": [{
                "op": "reduce_colors",
                "method": { "type": "fixed", "colors": ["#000000", "#ffffff"] },
                "dither": "blue_noise",
                "dither_strength": 0.5
            }]
        }))
        .unwrap();
        let out = p.run(&photo()).unwrap();
        assert!(distinct(&out.image).is_subset(&HashSet::from([[0; 3], [255; 3]])));

        let empty: Pipeline = serde_json::from_value(json!({
            "steps": [{ "op": "reduce_colors", "method": { "type": "fixed", "colors": [] } }]
        }))
        .unwrap();
        assert!(empty.validate().is_err());
    }

    #[test]
    fn unknown_op_is_an_error() {
        let r: Result<Pipeline, _> = serde_json::from_value(json!({ "steps": [{ "op": "explode" }] }));
        assert!(r.is_err());
    }

    #[test]
    fn report_serializes_with_hex_colors() {
        let img = RgbaImage::from_pixel(2, 1, Rgba([255, 136, 0, 255]));
        let out = Pipeline::new()
            .then(ReduceColors::new(4))
            .run(&DynamicImage::ImageRgba8(img))
            .unwrap();
        assert_eq!(
            serde_json::to_value(&out.reports).unwrap(),
            json!([{ "op": "reduce_colors", "palette": [{ "color": "#ff8800", "pixels": 2, "share": 1.0 }] }])
        );
    }
}
