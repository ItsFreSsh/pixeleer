//! Decoding uploads and encoding results.

use std::collections::HashMap;
use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};

use crate::error::Result;

/// Decode an image file (PNG, JPEG, WebP, GIF, BMP or TIFF), guessing the
/// format from its contents. EXIF orientation (set by phone cameras) is
/// applied, so the result is the right way up.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Encode as PNG. PNG is lossless, so the reduced palette survives exactly.
///
/// Images with at most 256 distinct RGBA values (anything color-reduced) are
/// written as indexed PNGs with 1, 2, 4 or 8 bits per pixel, which is several
/// times smaller than RGBA. Other images are written as RGBA.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>> {
    if let Some(bytes) = encode_indexed_png(image)? {
        return Ok(bytes);
    }
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Scale down so neither side exceeds `max_side`, keeping the aspect ratio.
/// Images that already fit are returned as they are, never enlarged.
pub fn shrink_to_fit(image: &DynamicImage, max_side: u32) -> DynamicImage {
    if image.width() <= max_side && image.height() <= max_side {
        return image.clone();
    }
    image.thumbnail(max_side, max_side)
}

/// Encode as JPEG, dropping alpha. `quality` is `1..=100`. Meant for
/// thumbnails and previews, where small files matter more than exact colors.
pub fn encode_jpeg(image: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    let rgb = DynamicImage::ImageRgba8(image.clone()).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100)).encode_image(&rgb)?;
    Ok(out)
}

/// `None` if the image has more than 256 distinct colors.
fn encode_indexed_png(image: &RgbaImage) -> Result<Option<Vec<u8>>> {
    let mut lookup: HashMap<[u8; 4], u8> = HashMap::new();
    let mut colors: Vec<[u8; 4]> = Vec::new();
    let mut indices = Vec::with_capacity(image.len() / 4);
    for p in image.pixels() {
        let i = match lookup.get(&p.0) {
            Some(&i) => i,
            None => {
                if colors.len() == 256 {
                    return Ok(None);
                }
                let i = colors.len() as u8;
                lookup.insert(p.0, i);
                colors.push(p.0);
                i
            }
        };
        indices.push(i);
    }

    let bits: u8 = match colors.len() {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    };
    let (width, height) = image.dimensions();
    let per_byte = (8 / bits) as usize;
    let row_bytes = (width as usize).div_ceil(per_byte);
    let mut data = vec![0u8; row_bytes * height as usize];
    for (y, row) in indices.chunks(width as usize).enumerate() {
        let out = &mut data[y * row_bytes..(y + 1) * row_bytes];
        for (x, &i) in row.iter().enumerate() {
            // Pixels are packed from the most significant bits down.
            let shift = 8 - bits as usize * (x % per_byte + 1);
            out[x / per_byte] |= i << shift;
        }
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(match bits {
            1 => png::BitDepth::One,
            2 => png::BitDepth::Two,
            4 => png::BitDepth::Four,
            _ => png::BitDepth::Eight,
        });
        encoder.set_palette(
            colors
                .iter()
                .flat_map(|c| [c[0], c[1], c[2]])
                .collect::<Vec<u8>>(),
        );
        if colors.iter().any(|c| c[3] != 255) {
            encoder.set_trns(colors.iter().map(|c| c[3]).collect::<Vec<u8>>());
        }
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&data)?;
        writer.finish()?;
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgba};

    #[test]
    fn png_round_trip() {
        let img = RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 80, y as u8 * 90, 7, 200]));
        let decoded = decode(&encode_png(&img).unwrap()).unwrap();
        assert_eq!(decoded.to_rgba8(), img);
    }

    #[test]
    fn indexed_round_trip_at_every_bit_depth() {
        for n in [1u32, 2, 3, 4, 5, 16, 17, 256] {
            // Odd width so rows don't fill whole bytes.
            let img = RgbaImage::from_fn(13, 5, |x, y| {
                let i = (x + y * 13) % n;
                Rgba([i as u8, 255 - i as u8, 7, if i == 0 { 0 } else { 255 }])
            });
            let png = encode_png(&img).unwrap();
            assert_eq!(decode(&png).unwrap().to_rgba8(), img, "{n} colors");
        }
    }

    #[test]
    fn many_colors_fall_back_to_rgba() {
        let img = RgbaImage::from_fn(32, 32, |x, y| Rgba([x as u8 * 8, y as u8 * 8, 0, 255]));
        assert_eq!(decode(&encode_png(&img).unwrap()).unwrap().to_rgba8(), img);
    }

    #[test]
    fn jpeg_encodes() {
        let img = RgbaImage::from_pixel(16, 8, Rgba([200, 100, 50, 255]));
        let decoded = decode(&encode_jpeg(&img, 85).unwrap()).unwrap();
        assert_eq!(decoded.dimensions(), (16, 8));
    }

    #[test]
    fn shrink_to_fit_never_enlarges() {
        let small = DynamicImage::ImageRgba8(RgbaImage::new(64, 48));
        assert_eq!(shrink_to_fit(&small, 1280).dimensions(), (64, 48));
        let big = DynamicImage::ImageRgba8(RgbaImage::new(4000, 3000));
        assert_eq!(shrink_to_fit(&big, 400).dimensions(), (400, 300));
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode(b"not an image").is_err());
    }
}
