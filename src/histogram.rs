//! Counting the colors in an image.

use std::collections::HashMap;

use image::RgbaImage;

use crate::color::Rgb;

/// One group of similar colors and how many pixels it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistogramEntry {
    /// The average color of the pixels in this group.
    pub color: Rgb,
    pub count: u64,
}

/// The colors of an image, grouped into buckets.
///
/// Photos contain hundreds of thousands of slightly different shades, so
/// colors are grouped by their top `bits` bits per channel. Each bucket keeps
/// the exact average of its pixels, so little precision is lost. With 8 bits
/// every distinct color is its own bucket.
///
/// Fully transparent pixels are ignored.
#[derive(Clone, Debug, Default)]
pub struct Histogram {
    entries: Vec<HistogramEntry>,
    total: u64,
}

impl Histogram {
    /// Build a histogram. `bits` must be in `1..=8`.
    pub fn from_image(image: &RgbaImage, bits: u8) -> Self {
        assert!((1..=8).contains(&bits), "histogram bits must be 1..=8");
        let shift = 8 - bits;
        // Per bucket: sum of r, g, b and the pixel count.
        let mut buckets: HashMap<u32, [u64; 4]> = HashMap::new();
        for p in image.pixels() {
            let [r, g, b, a] = p.0;
            if a == 0 {
                continue;
            }
            let key = (u32::from(r >> shift) << 16) | (u32::from(g >> shift) << 8) | u32::from(b >> shift);
            let sum = buckets.entry(key).or_insert([0; 4]);
            sum[0] += u64::from(r);
            sum[1] += u64::from(g);
            sum[2] += u64::from(b);
            sum[3] += 1;
        }

        let mut total = 0;
        let mut entries: Vec<HistogramEntry> = buckets
            .into_values()
            .map(|[r, g, b, n]| {
                total += n;
                let avg = |s: u64| ((s + n / 2) / n) as u8;
                HistogramEntry {
                    color: Rgb([avg(r), avg(g), avg(b)]),
                    count: n,
                }
            })
            .collect();
        // Buckets don't overlap, so colors are unique; sorting makes the
        // result independent of HashMap order.
        entries.sort_unstable_by_key(|e| e.color);
        Self { entries, total }
    }

    pub fn entries(&self) -> &[HistogramEntry] {
        &self.entries
    }

    /// Number of pixels counted.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Number of buckets.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn counts_exact_colors_at_eight_bits() {
        let mut img = RgbaImage::from_pixel(4, 1, Rgba([10, 20, 30, 255]));
        img.put_pixel(3, 0, Rgba([200, 0, 0, 255]));
        let h = Histogram::from_image(&img, 8);
        assert_eq!(h.total(), 4);
        assert_eq!(
            h.entries(),
            &[
                HistogramEntry {
                    color: Rgb::new(10, 20, 30),
                    count: 3
                },
                HistogramEntry {
                    color: Rgb::new(200, 0, 0),
                    count: 1
                },
            ]
        );
    }

    #[test]
    fn buckets_keep_the_average() {
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, Rgba([100, 100, 100, 255]));
        img.put_pixel(1, 0, Rgba([102, 102, 102, 255]));
        let h = Histogram::from_image(&img, 5);
        assert_eq!(
            h.entries(),
            &[HistogramEntry {
                color: Rgb::new(101, 101, 101),
                count: 2
            }]
        );
    }

    #[test]
    fn skips_transparent_pixels() {
        let mut img = RgbaImage::from_pixel(3, 1, Rgba([0, 0, 0, 0]));
        img.put_pixel(0, 0, Rgba([1, 2, 3, 128]));
        let h = Histogram::from_image(&img, 8);
        assert_eq!(h.total(), 1);
        assert_eq!(h.len(), 1);
    }
}
