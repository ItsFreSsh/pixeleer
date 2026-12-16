# Extending pixeleer

pixeleer is a set of **operations**. An operation is a plain options struct
with defaults that turns one RGBA image into another. It can also return a
report, such as the palette it used. Operations run on their own or in a
`Pipeline`. With the `serde` feature, a pipeline is read from JSON, which is
how `pixeleer-web` drives it.

## Where things live

| Path | Role | Add here when… |
|---|---|---|
| `src/ops/` | User-facing operations and their options | you add a feature a user can pick |
| `src/ops/mod.rs` | `Operation` trait, `Step` and `Report` enums | registering a new operation |
| `src/palette/` | Ways to choose a palette (`PaletteMethod`), presets | you add a palette algorithm or preset |
| `src/remap.rs` | Mapping pixels to a palette (`Dither`) | you add a dithering style |
| `src/color.rs` | `Rgb`, `ColorSpace`, conversions, distances | you add a color space |
| `src/histogram.rs` | Color counting | rarely |
| `src/pipeline.rs` | Running steps in order | rarely |
| `src/io.rs` | Decoding uploads, encoding PNG | you add an output format |

Shared building blocks (palette, remap, color) live outside `ops/`, so several
operations can use them. For example, a future "pixelate" could reuse
`palette` and `remap`.

## Adding an operation

Example: `Pixelate { block_size }`.

1. **Create `src/ops/pixelate.rs`** with the options struct:

   ```rust
   #[derive(Clone, Copy, Debug, PartialEq)]
   #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(default))]
   pub struct Pixelate {
       /// Side of each square block in pixels, `1..=512`.
       pub block_size: u32,
   }

   impl Default for Pixelate { fn default() -> Self { Self { block_size: 8 } } }

   impl Operation for Pixelate {
       fn validate(&self) -> Result<()> { /* range checks -> Error::invalid(..) */ }
       fn apply(&self, image: RgbaImage) -> Result<StepOutput> {
           // ...
           Ok(StepOutput { image, report: None })
       }
   }
   ```

   Rules:
   - Every field has a default (`Default` impl plus `#[serde(default)]`), so
     the JSON only needs the fields a user changed.
   - Check ranges in `validate`, not in `apply`. The pipeline validates every
     step before it runs any of them.
   - Add builder methods (`fn block_size(mut self, n) -> Self`) if the
     operation will also be used from Rust.

2. **Register it** in `src/ops/mod.rs`:
   - `pub mod pixelate;`
   - a variant `Pixelate(pixelate::Pixelate)` on `Step`, plus both match arms
     in `impl Operation for Step`
   - `impl From<Pixelate> for Step`
   - if it returns data, a variant on `Report`

   The serde tag comes from the variant name in snake_case:
   `{ "op": "pixelate", "block_size": 16 }`.

3. **Re-export** the struct from `src/lib.rs`.

4. **Test it**: unit tests in the module, a case in `tests/`, and a JSON case
   in the `serde_format` module of the integration tests.

5. **In pixeleer-web**: the options form posts plain fields to
   `src/http/handlers/photos/renders.rs`, whose `RenderOptions` input validates
   them and converts them into pixeleer options. Add the field there and its
   control in `resources/js/pages/Photos/Show.tsx`. The options are stored on
   each render as JSON (`renders.options`), so old renders keep their settings.

## Adding an option to an existing operation

Add the field with a default that keeps today's behavior. The `Default` impl
and `#[serde(default)]` mean old JSON configs still work unchanged. Check its
range in `validate`.

## Adding a palette method

1. Add `src/palette/<name>.rs` with
   `pub(super) fn run(samples: &[Sample], n: usize, ...) -> Vec<Vec3>`.
   Samples are histogram colors already converted into the working color
   space, each with a weight (pixel count). Return at most `n` centroids in
   that same space.
2. Add a variant on `PaletteMethod`. If the method has options, give the
   variant an options struct, as `KMeans(KMeansOptions)` does. Then add the
   match arm in `palette::extract`.
3. JSON: `{ "method": { "type": "<name>", ... } }`.

Keep results deterministic. If the method needs randomness, take a `seed`
option.

## Adding a dithering style

Add a variant on `Dither` and a branch in `remap::remap`. Fixed patterns go
through `by_threshold`, error diffusion through `diffuse` with a `Kernel`.
Both respect `strength` and count pixels for the palette shares.

## Adding a color space

Add a variant on `ColorSpace` and both conversions in `to_vec` and
`from_vec`. Distances are plain Euclidean in that space.

## Conventions

- Fully transparent pixels are never changed and never counted.
- Options use `snake_case` names and enum values in JSON.
- Colors in JSON are `#rrggbb` strings.
- `cargo fmt`, `cargo clippy --all-features --all-targets -- -D warnings`, and
  `cargo test --all-features` should all pass.
- Try a change on a real photo:
  `cargo run --release --example reduce -- in.jpg output/out.png 16 dither`
  (`output/` is git-ignored).

## Done so far

- `ReduceColors::vividness`: saturated colors get extra weight when the
  palette is chosen (`VIVID_GAIN` / `VIVID_CHROMA` in `palette/mod.rs`).
- `PaletteMethod::Bisect`: interval halving along Oklab lightness
  (`palette/bisect.rs`).
- `PaletteMethod::Fixed`: colors given by the user. Ready-made sets are in
  `palette/presets.rs`; add one there and pixeleer-web lists it by itself.
- `Dither`: Floyd–Steinberg, Atkinson, 8×8 Bayer and blue noise
  (`blue_noise.rs`, made on first use), all scaled by `dither_strength`.
- `Adjust`: brightness, contrast, saturation, warmth.
- `Smooth`: Kuwahara filter. The cost doesn't depend on the radius.
- `Outline`: Canny edges. Detect on the image before reduction and draw on
  the result, or dithering counts as edges.
- `Recolor`: swaps colors by their order from dark to light.
- `Halftone`: chooses its own palette through `reduce`, since each dot needs
  the colors from before reduction.
- `Resize` (`smooth` / `nearest`) and `Mosaic` (bricks, cross-stitch, ASCII).
  In pixeleer-web these are `Resize` down → `ReduceColors` → `Resize` back
  up with `nearest`, or `Mosaic`.

See them all on a photo:
`cargo run --release --example styles -- photo.jpg output/`

## Ideas noted so far

- **Animated palette cycling** as a GIF. Everything assumes one still image
  today, so `StepOutput` and `io` would have to change.
- **Crop**, mostly a pixeleer-web feature.
