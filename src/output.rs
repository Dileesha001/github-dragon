//! Image and animation encoding; callers own destinations and publication.
//!
//! Every export is [`STATIC_EXPORT_SCALE`] times the native canvas on each side, so the
//! pixel art stays crisp: [`encode_png`] for the still, [`encode_svg`] for a vector
//! document of the same pixels, [`encode_gif`] for a behavior's loop, and
//! [`encode_preview_html`] for a page that shows the GIF and PNG beside it on GitHub's
//! light and dark page colors. Each export is the size of its frame's sky; the
//! `_scaled` encoders take another [`ExportScale`], such as one for a large sky whose
//! GIF would otherwise be too heavy for phones to play.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

use crate::motion::FRAMES_PER_SECOND;
use crate::render::{DragonFrame, FRAME_HEIGHT_PIXELS, FRAME_WIDTH_PIXELS};
use crate::sky::{SkySize, parse_whole_number};

/// Each native pixel becomes this many export pixels on each side.
pub const STATIC_EXPORT_SCALE: u32 = 2;
/// Width of every exported image of the default sky.
pub const STATIC_WIDTH_PIXELS: u32 = FRAME_WIDTH_PIXELS * STATIC_EXPORT_SCALE;
/// Height of every exported image of the default sky.
pub const STATIC_HEIGHT_PIXELS: u32 = FRAME_HEIGHT_PIXELS * STATIC_EXPORT_SCALE;

/// How many export pixels each native pixel becomes on each side, from
/// [`ExportScale::MIN`] through [`ExportScale::MAX`]. The default is
/// [`STATIC_EXPORT_SCALE`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExportScale(u32);

impl ExportScale {
    /// The smallest scale: one export pixel per native pixel.
    pub const MIN: u32 = 1;
    /// The largest scale. Frames are scaled one at a time as they are encoded, so the
    /// scale adds little memory.
    pub const MAX: u32 = 4;

    /// A scale of this many export pixels per native pixel on each side, from
    /// [`Self::MIN`] through [`Self::MAX`].
    pub fn new(pixels_per_native_pixel: u32) -> Result<Self, ExportScaleError> {
        if Self::is_within_range(pixels_per_native_pixel) {
            Ok(Self(pixels_per_native_pixel))
        } else {
            Err(ExportScaleError::OutOfRange(pixels_per_native_pixel))
        }
    }

    /// Export pixels per native pixel on each side.
    pub fn pixels_per_native_pixel(self) -> u32 {
        self.0
    }

    /// Whether a scale of this many export pixels per native pixel is from
    /// [`Self::MIN`] through [`Self::MAX`].
    const fn is_within_range(pixels_per_native_pixel: u32) -> bool {
        Self::MIN <= pixels_per_native_pixel && pixels_per_native_pixel <= Self::MAX
    }
}

// The default must be a scale `ExportScale::new` accepts.
const _: () = assert!(ExportScale::is_within_range(STATIC_EXPORT_SCALE));
// A GIF stores each side in 16 bits, so the largest sky at the largest scale must fit.
const _: () = assert!(SkySize::MAX_SIDE_PIXELS * ExportScale::MAX <= u16::MAX as u32);

impl Default for ExportScale {
    fn default() -> Self {
        Self(STATIC_EXPORT_SCALE)
    }
}

/// Read as a whole number, such as `1`.
impl FromStr for ExportScale {
    type Err = ExportScaleError;

    fn from_str(scale_text: &str) -> Result<Self, Self::Err> {
        let pixels_per_native_pixel = parse_whole_number(scale_text)
            .ok_or_else(|| ExportScaleError::Malformed(scale_text.to_owned()))?;
        Self::new(pixels_per_native_pixel)
    }
}

/// Why an export scale was refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExportScaleError {
    /// The text is not a whole number; carries the text.
    Malformed(String),
    /// The scale is below [`ExportScale::MIN`] or above [`ExportScale::MAX`]; carries it.
    OutOfRange(u32),
}

impl fmt::Display for ExportScaleError {
    fn fmt(&self, output_formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(scale_text) => write!(
                output_formatter,
                "export scale {scale_text:?} is not a whole number written in digits, such as {}",
                ExportScale::default().pixels_per_native_pixel()
            ),
            Self::OutOfRange(pixels_per_native_pixel) => write!(
                output_formatter,
                "export scale {pixels_per_native_pixel} is not from {} through {}",
                ExportScale::MIN,
                ExportScale::MAX
            ),
        }
    }
}

impl Error for ExportScaleError {}

/// Encode a static PNG by repeating each native pixel in both dimensions.
/// Preserve its color and alpha without interpolation, timestamps, I/O, or mutation.
/// Encoding errors propagate before the caller publishes any resulting bytes.
pub fn encode_png(dragon_frame: &DragonFrame) -> Result<Vec<u8>, png::EncodingError> {
    encode_png_scaled(dragon_frame, ExportScale::default())
}

/// Encode a static PNG as `encode_png` does, at the given export scale.
pub fn encode_png_scaled(
    dragon_frame: &DragonFrame,
    export_scale: ExportScale,
) -> Result<Vec<u8>, png::EncodingError> {
    let pixels_per_native_pixel = export_scale.pixels_per_native_pixel();
    let sky_size = dragon_frame.sky_size();
    let [export_width, export_height] = [sky_size.width_pixels(), sky_size.height_pixels()]
        .map(|side_pixels| side_pixels * pixels_per_native_pixel);
    let native_pixels = dragon_frame.as_rgba_bytes().as_chunks::<4>().0;
    let mut export_pixels = vec![[0; 4]; (export_width * export_height) as usize];
    for (pixel_index, pixel_channels) in export_pixels.iter_mut().enumerate() {
        let native_x = pixel_index as u32 % export_width / pixels_per_native_pixel;
        let native_y = pixel_index as u32 / export_width / pixels_per_native_pixel;
        *pixel_channels = native_pixels[(native_y * sky_size.width_pixels() + native_x) as usize];
    }
    let mut png_bytes = Vec::new();
    let mut png_encoder = png::Encoder::new(&mut png_bytes, export_width, export_height);
    png_encoder.set_color(png::ColorType::Rgba);
    png_encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = png_encoder.write_header()?;
    png_writer.write_image_data(export_pixels.as_flattened())?;
    png_writer.finish()?;
    Ok(png_bytes)
}

/// Encode a self-contained SVG at the static export size with native pixel coordinates.
/// Equal neighboring pixels share a rectangle within their row. Transparent pixels
/// are omitted; visible pixels retain their color and alpha. Identical frames produce
/// identical documents without I/O, timestamps, external assets, or input mutation.
pub fn encode_svg(dragon_frame: &DragonFrame) -> String {
    let sky_size = dragon_frame.sky_size();
    let [native_width, native_height] = [sky_size.width_pixels(), sky_size.height_pixels()];
    let [export_width, export_height] =
        [native_width, native_height].map(|side| side * STATIC_EXPORT_SCALE);
    let mut svg_document = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{export_width}\" height=\"{export_height}\" viewBox=\"0 0 {native_width} {native_height}\" shape-rendering=\"crispEdges\">\n"
    );
    let native_pixels = dragon_frame.as_rgba_bytes().as_chunks::<4>().0;
    let mut pixel_index = 0;
    while pixel_index < native_pixels.len() {
        let pixel_channels = native_pixels[pixel_index];
        let pixel_x = pixel_index % native_width as usize;
        let pixel_y = pixel_index / native_width as usize;
        let row_end_index = (pixel_y + 1) * native_width as usize;
        let run_length_pixels = native_pixels[pixel_index..row_end_index]
            .iter()
            .take_while(|next_pixel| **next_pixel == pixel_channels)
            .count();
        if pixel_channels[3] != 0 {
            let [red_channel, green_channel, blue_channel, alpha_channel] = pixel_channels;
            let fill_opacity = f64::from(alpha_channel) / 255.0;
            svg_document.push_str(&format!(
                "  <rect x=\"{pixel_x}\" y=\"{pixel_y}\" width=\"{run_length_pixels}\" height=\"1\" fill=\"#{red_channel:02x}{green_channel:02x}{blue_channel:02x}\" fill-opacity=\"{fill_opacity}\"/>\n"
            ));
        }
        pixel_index += run_length_pixels;
    }
    svg_document.push_str("</svg>\n");
    svg_document
}

/// The preview page up to its caption; GitHub's light and dark page colors follow.
const PREVIEW_HEAD: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>github-dragon preview</title>
<style>
  body { margin: 0; font: 14px/1.5 -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif; }
  h1, h2 { margin: 0; font-size: 14px; font-weight: 600; }
  header, section { display: grid; gap: 12px; padding: 16px; }
  .light { background: #ffffff; color: #1f2328; }
  .dark { background: #0d1117; color: #f0f6fc; }
  .images { display: flex; flex-wrap: wrap; gap: 16px; }
  figure { margin: 0; }
  img { display: block; max-width: 100%; height: auto; image-rendering: pixelated; }
</style>
</head>
<body>
<header class="light"><h1>"#;
const PREVIEW_PANELS: &str = r#"</h1></header>
<section class="light">
<h2>GitHub light</h2>
<div class="images">
{FIGURES}
</div>
</section>
<section class="dark">
<h2>GitHub dark</h2>
<div class="images">
{FIGURES}
</div>
</section>
</body>
</html>
"#;
/// The GIF and PNG figures each panel shows, at their export size.
const PREVIEW_FIGURES: &str = r#"<figure><img src="dragon.gif" width="{WIDTH}" height="{HEIGHT}" alt="The dragon in flight"><figcaption>dragon.gif</figcaption></figure>
<figure><img src="dragon.png" width="{WIDTH}" height="{HEIGHT}" alt="The dragon, still"><figcaption>dragon.png</figcaption></figure>"#;

/// Build a page that previews `dragon.gif` and `dragon.png`, read from beside it, on GitHub's
/// light and dark page colors under the given caption. It draws nothing itself and loads
/// no scripts or outside files, so it shows exactly what was generated.
pub fn encode_preview_html(caption: &str) -> String {
    encode_sized_preview_html(caption, STATIC_WIDTH_PIXELS, STATIC_HEIGHT_PIXELS)
}

/// Build the preview page as `encode_preview_html` does, for images of the given export
/// size; narrow windows shrink them to fit.
pub fn encode_sized_preview_html(caption: &str, export_width: u32, export_height: u32) -> String {
    let escaped_caption = caption
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let figures = PREVIEW_FIGURES
        .replace("{WIDTH}", &export_width.to_string())
        .replace("{HEIGHT}", &export_height.to_string());
    format!(
        "{PREVIEW_HEAD}{escaped_caption}{}",
        PREVIEW_PANELS.replace("{FIGURES}", &figures)
    )
}

/// One GIF palette holds 256 entries, and one of them marks transparent pixels.
const GIF_COLOR_LIMIT: usize = 255;
const GIF_TRANSPARENT_INDEX: u8 = 0;

/// Encode a seamless loop as an animated GIF at the static export size of its frames'
/// sky, repeating each native pixel in both dimensions. The GIF repeats forever at `FRAMES_PER_SECOND`; each
/// delay, in hundredths of a second, is the step in a rounded running total, so a loop
/// lasts exactly its frame count divided by the frame rate. Each frame stores only the
/// box around its drawn pixels, with an exact palette of its colors, and that box clears
/// before the next frame. Colors are never approximated: a frame with more than 255
/// colors or a partly transparent pixel fails instead. Identical frames produce
/// identical bytes without I/O, timestamps, or input mutation.
///
/// # Panics
///
/// If the frames were drawn in skys of different sizes.
pub fn encode_gif(dragon_frames: &[DragonFrame]) -> Result<Vec<u8>, GifEncodingError> {
    encode_gif_scaled(dragon_frames, ExportScale::default())
}

/// Encode a seamless loop as `encode_gif` does, at the given export scale. A GIF's
/// weight grows with its area and its frame count, and phones may not play a heavy one,
/// so a scale of one suits large skys.
///
/// # Panics
///
/// If the frames were drawn in skys of different sizes.
pub fn encode_gif_scaled(
    dragon_frames: &[DragonFrame],
    export_scale: ExportScale,
) -> Result<Vec<u8>, GifEncodingError> {
    let pixels_per_native_pixel = export_scale.pixels_per_native_pixel();
    let Some(first_frame) = dragon_frames.first() else {
        return Err(GifEncodingError::NoFrames);
    };
    let sky_size = first_frame.sky_size();
    assert!(
        dragon_frames
            .iter()
            .all(|dragon_frame| dragon_frame.sky_size() == sky_size),
        "every frame of a loop shares one sky"
    );
    let native_width = sky_size.width_pixels();
    let mut gif_encoder = gif::Encoder::new(
        Vec::new(),
        (native_width * pixels_per_native_pixel) as u16,
        (sky_size.height_pixels() * pixels_per_native_pixel) as u16,
        &[],
    )?;
    gif_encoder.set_repeat(gif::Repeat::Infinite)?;
    for (frame_index, dragon_frame) in dragon_frames.iter().enumerate() {
        let native_pixels = dragon_frame.as_rgba_bytes().as_chunks::<4>().0;
        let [box_left, box_top, box_width, box_height] =
            find_drawn_box(native_pixels, native_width);
        let mut palette_indices: BTreeMap<[u8; 3], u8> = BTreeMap::new();
        let mut palette_channels = vec![0; 3];
        let mut native_indices = Vec::with_capacity((box_width * box_height) as usize);
        for native_y in box_top..box_top + box_height {
            for native_x in box_left..box_left + box_width {
                let [red, green, blue, alpha] =
                    native_pixels[(native_y * native_width + native_x) as usize];
                let palette_index = match alpha {
                    0 => GIF_TRANSPARENT_INDEX,
                    255 => match palette_indices.get(&[red, green, blue]) {
                        Some(&palette_index) => palette_index,
                        None if palette_indices.len() == GIF_COLOR_LIMIT => {
                            return Err(GifEncodingError::TooManyColors { frame_index });
                        }
                        None => {
                            let palette_index = palette_indices.len() as u8 + 1;
                            palette_indices.insert([red, green, blue], palette_index);
                            palette_channels.extend([red, green, blue]);
                            palette_index
                        }
                    },
                    _ => return Err(GifEncodingError::PartialTransparency { frame_index }),
                };
                native_indices.push(palette_index);
            }
        }
        let mut export_indices = Vec::with_capacity(
            native_indices.len() * (pixels_per_native_pixel * pixels_per_native_pixel) as usize,
        );
        for native_row in native_indices.chunks(box_width as usize) {
            let export_row: Vec<u8> = native_row
                .iter()
                .flat_map(|&palette_index| {
                    std::iter::repeat_n(palette_index, pixels_per_native_pixel as usize)
                })
                .collect();
            for _ in 0..pixels_per_native_pixel {
                export_indices.extend_from_slice(&export_row);
            }
        }
        gif_encoder.write_frame(&gif::Frame {
            delay: calculate_elapsed_hundredths(frame_index + 1)
                - calculate_elapsed_hundredths(frame_index),
            dispose: gif::DisposalMethod::Background,
            transparent: Some(GIF_TRANSPARENT_INDEX),
            left: (box_left * pixels_per_native_pixel) as u16,
            top: (box_top * pixels_per_native_pixel) as u16,
            width: (box_width * pixels_per_native_pixel) as u16,
            height: (box_height * pixels_per_native_pixel) as u16,
            palette: Some(palette_channels),
            buffer: Cow::Owned(export_indices),
            ..gif::Frame::default()
        })?;
    }
    Ok(gif_encoder.into_inner()?)
}

/// The native box `[left, top, width, height]` around a frame's drawn pixels; a frame
/// with none keeps one transparent pixel, since a GIF frame cannot be empty.
fn find_drawn_box(native_pixels: &[[u8; 4]], native_width: u32) -> [u32; 4] {
    let mut drawn_edges: Option<[u32; 4]> = None;
    for (pixel_index, pixel_channels) in native_pixels.iter().enumerate() {
        if pixel_channels[3] == 0 {
            continue;
        }
        let pixel_x = pixel_index as u32 % native_width;
        let pixel_y = pixel_index as u32 / native_width;
        let [left, top, right, bottom] =
            drawn_edges.get_or_insert([pixel_x, pixel_y, pixel_x, pixel_y]);
        *left = (*left).min(pixel_x);
        *top = (*top).min(pixel_y);
        *right = (*right).max(pixel_x);
        *bottom = (*bottom).max(pixel_y);
    }
    drawn_edges.map_or([0, 0, 1, 1], |[left, top, right, bottom]| {
        [left, top, right + 1 - left, bottom + 1 - top]
    })
}

/// Hundredths of a second from the start of the loop to the given frame, rounded.
fn calculate_elapsed_hundredths(frame_index: usize) -> u16 {
    let frames_per_second = FRAMES_PER_SECOND as usize;
    u16::try_from((frame_index * 200 + frames_per_second) / (2 * frames_per_second))
        .expect("loops last under ten minutes")
}

/// Why a GIF was not produced.
#[derive(Debug)]
pub enum GifEncodingError {
    /// No frames were given.
    NoFrames,
    /// A frame has more opaque colors than one GIF palette holds.
    TooManyColors {
        /// The frame, counted from zero.
        frame_index: usize,
    },
    /// A frame has a pixel that is neither opaque nor fully transparent.
    PartialTransparency {
        /// The frame, counted from zero.
        frame_index: usize,
    },
    /// The GIF encoder failed; carries its own error.
    Encoder(gif::EncodingError),
}

impl fmt::Display for GifEncodingError {
    fn fmt(&self, output_formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFrames => write!(output_formatter, "a GIF needs at least one frame"),
            Self::TooManyColors { frame_index } => write!(
                output_formatter,
                "frame {frame_index} has more than {GIF_COLOR_LIMIT} colors, more than one GIF palette holds"
            ),
            Self::PartialTransparency { frame_index } => write!(
                output_formatter,
                "frame {frame_index} has partly transparent pixels, which a GIF cannot show"
            ),
            Self::Encoder(encoding_error) => {
                write!(output_formatter, "GIF encoding failed: {encoding_error}")
            }
        }
    }
}

impl Error for GifEncodingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Encoder(encoding_error) => Some(encoding_error),
            _ => None,
        }
    }
}

impl From<gif::EncodingError> for GifEncodingError {
    fn from(encoding_error: gif::EncodingError) -> Self {
        Self::Encoder(encoding_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_PIXEL_COUNT: usize = (FRAME_WIDTH_PIXELS * FRAME_HEIGHT_PIXELS) as usize;

    /// A frame with one opaque pixel of each given color, in reading order.
    fn frame_with_colors(colors: impl IntoIterator<Item = [u8; 4]>) -> DragonFrame {
        let mut rgba_pixels = vec![[0; 4]; FRAME_PIXEL_COUNT];
        for (pixel_channels, color) in rgba_pixels.iter_mut().zip(colors) {
            *pixel_channels = color;
        }
        DragonFrame::from_rgba_pixels(rgba_pixels)
    }

    fn distinct_colors(color_count: u32) -> impl Iterator<Item = [u8; 4]> {
        (0..color_count).map(|color_index| [color_index as u8, (color_index >> 8) as u8, 7, 255])
    }

    fn total_hundredths(gif_bytes: &[u8]) -> u32 {
        let mut gif_decoder = gif::DecodeOptions::new().read_info(gif_bytes).unwrap();
        let mut total = 0;
        while let Some(gif_frame) = gif_decoder.read_next_frame().unwrap() {
            total += u32::from(gif_frame.delay);
        }
        total
    }

    #[test]
    fn whole_loops_last_exactly_their_frames_at_fifteen_per_second() {
        for (loop_frame_count, loop_hundredths) in [(120, 800), (90, 600)] {
            let dragon_frames: Vec<DragonFrame> = (0..loop_frame_count)
                .map(|_| frame_with_colors(distinct_colors(1)))
                .collect();
            assert_eq!(
                total_hundredths(&encode_gif(&dragon_frames).unwrap()),
                loop_hundredths
            );
        }
    }

    #[test]
    fn a_frame_may_use_every_palette_color_but_no_more() {
        assert!(encode_gif(&[frame_with_colors(distinct_colors(255))]).is_ok());
        let crowded_frames = [
            frame_with_colors(distinct_colors(1)),
            frame_with_colors(distinct_colors(256)),
        ];
        assert!(matches!(
            encode_gif(&crowded_frames),
            Err(GifEncodingError::TooManyColors { frame_index: 1 })
        ));
    }

    #[test]
    fn partly_transparent_pixels_fail_instead_of_rounding() {
        assert!(matches!(
            encode_gif(&[frame_with_colors([[200, 100, 50, 128]])]),
            Err(GifEncodingError::PartialTransparency { frame_index: 0 })
        ));
    }

    #[test]
    fn an_empty_frame_keeps_one_transparent_pixel() {
        let gif_bytes = encode_gif(&[frame_with_colors([])]).unwrap();
        let mut gif_decoder = gif::DecodeOptions::new()
            .read_info(gif_bytes.as_slice())
            .unwrap();
        let gif_frame = gif_decoder.read_next_frame().unwrap().unwrap();
        assert_eq!((gif_frame.width, gif_frame.height), (2, 2));
        assert!(
            gif_frame
                .buffer
                .chunks(4)
                .all(|pixel_channels| pixel_channels[3] == 0)
        );
    }
}
