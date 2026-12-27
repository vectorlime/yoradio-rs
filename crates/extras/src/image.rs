//! Decodes JPEG and PNG files and makes them as small as they are shown.

use alloc::{boxed::Box, vec, vec::Vec};

use libm::{ceilf, floorf, roundf};
use yoradio_ui::picture::Picture;
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};
use zune_png::PngDecoder;

/// Bytes of memory that are needed for a pixel, at the worst moment.
pub const BYTES_PER_PIXEL: usize = 16;

/// Length of the mark at the beginning of a PNG file.
const PNG_START: usize = 8;

/// Three bytes per pixel.
pub struct Image {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl Image {
    /// `None` when the file is damaged, of another format or has more than `max_pixels`.
    pub fn decode(file: &[u8], max_pixels: usize) -> Option<Self> {
        if file.starts_with(&[0xFF, 0xD8]) { jpeg(file, max_pixels) } else { png(file, max_pixels) }
    }

    /// Fills a square of `size` in one direction.
    pub fn scaled(&self, size: usize) -> Option<Picture> {
        let longest = self.width.max(self.height);
        let fit = |length: usize| ((length * size + longest / 2) / longest).max(1);
        let (columns, rows) =
            (weights(self.width, fit(self.width)), weights(self.height, fit(self.height)));
        // First the rows get shorter, then there are less of them.
        let mut narrow = Vec::with_capacity(columns.len() * self.height * 3);
        for row in self.rgb.chunks_exact(self.width * 3) {
            for (first, weights) in &columns {
                for channel in 0..3 {
                    let values = row[first * 3 + channel..].iter().step_by(3);
                    narrow.push(sum(values, weights));
                }
            }
        }
        let stride = columns.len() * 3;
        let mut rgb = Vec::with_capacity(stride * rows.len());
        for (first, weights) in &rows {
            for at in 0..stride {
                rgb.push(sum(narrow[first * stride + at..].iter().step_by(stride), weights));
            }
        }
        Picture::from_rgb(columns.len(), &rgb)
    }
}

fn sum<'a>(values: impl Iterator<Item = &'a u8>, weights: &[f32]) -> u8 {
    roundf(values.zip(weights).map(|(&value, weight)| f32::from(value) * weight).sum()) as u8
}

/// For every new pixel the first old one it consists of and the parts of that and the next ones.
fn weights(old: usize, new: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = old as f32 / new as f32;
    // Between two pixels in a larger picture, the average of several ones in a smaller one.
    let reach = scale.max(1.0);
    let weights = |index: usize| {
        let center = (index as f32 + 0.5) * scale - 0.5;
        let first = ceilf(center - reach).max(0.0) as usize;
        let last = (floorf(center + reach) as usize).min(old - 1);
        let part = |at: usize| (1.0 - (at as f32 - center).abs() / reach).max(0.0);
        let total: f32 = (first..=last).map(part).sum();
        (first, (first..=last).map(|at| part(at) / total).collect())
    };
    (0..new).map(weights).collect()
}

/// A decoder is made on the stack before it moves to the heap. In a function of its own that place is
/// free again when the decoding begins, which needs a lot of the stack itself.
#[inline(never)]
fn jpeg_decoder(file: &[u8]) -> Box<JpegDecoder<ZCursor<&[u8]>>> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    Box::new(JpegDecoder::new_with_options(ZCursor::new(file), options))
}

/// See `jpeg_decoder`.
#[inline(never)]
fn png_decoder(file: &[u8]) -> Box<PngDecoder<ZCursor<&[u8]>>> {
    let options = DecoderOptions::default()
        .png_set_strip_to_8bit(true)
        .png_set_add_alpha_channel(true)
        .png_set_decode_animated(false);
    Box::new(PngDecoder::new_with_options(ZCursor::new(file), options))
}

#[inline(never)]
fn jpeg(file: &[u8], max_pixels: usize) -> Option<Image> {
    let mut decoder = jpeg_decoder(file);
    decoder.decode_headers().ok()?;
    let (width, height) = decoder.dimensions()?;
    if !fits(width, height, max_pixels) {
        return None;
    }
    let rgb = decoder.decode().ok()?;
    (rgb.len() == width * height * 3).then_some(Image { width, height, rgb })
}

/// The parts of a PNG file that are needed for its pixels. The decoder unpacks texts and colour
/// profiles too, and a few bytes of those may become more than there is memory.
fn essential(file: &[u8]) -> Vec<u8> {
    let (start, mut rest) = file.split_at(file.len().min(PNG_START));
    let mut out = Vec::with_capacity(file.len());
    out.extend_from_slice(start);
    while let Some(&[a, b, c, d, ref name @ ..]) = rest.first_chunk::<8>() {
        let length = usize::try_from(u32::from_be_bytes([a, b, c, d])).unwrap_or(usize::MAX);
        // The length, the name and the checksum are not counted. The last part may be cut off.
        let (part, next) = rest.split_at(length.saturating_add(12).min(rest.len()));
        // An upper case letter marks what no decoder may leave out; `tRNS` makes pixels transparent.
        if name[0].is_ascii_uppercase() || name == b"tRNS" {
            out.extend_from_slice(part);
        }
        rest = next;
    }
    out
}

#[inline(never)]
fn png(file: &[u8], max_pixels: usize) -> Option<Image> {
    let file = essential(file);
    let mut decoder = png_decoder(&file);
    decoder.decode_headers().ok()?;
    let (width, height) = decoder.dimensions()?;
    if !fits(width, height, max_pixels) {
        return None;
    }
    let pixels = decoder.decode_raw().ok()?;
    let rgba = match decoder.colorspace()? {
        ColorSpace::RGBA => pixels,
        ColorSpace::LumaA => {
            pixels.as_chunks::<2>().0.iter().flat_map(|&[l, a]| [l, l, l, a]).collect()
        }
        _ => return None,
    };
    (rgba.len() == width * height * 4).then(|| Image { width, height, rgb: opaque(&rgba) })
}

const fn fits(width: usize, height: usize, max_pixels: usize) -> bool {
    width > 0 && height > 0 && width.saturating_mul(height) <= max_pixels
}

/// Puts a dark tile behind a light picture and a light one behind a dark picture.
fn opaque(rgba: &[u8]) -> Vec<u8> {
    let pixels = rgba.as_chunks::<4>().0;
    let (mut light, mut seen) = (0u64, 0u64);
    for &[r, g, b, a] in pixels {
        light += (u64::from(r) * 2 + u64::from(g) * 5 + u64::from(b)) / 8 * u64::from(a);
        seen += u64::from(a);
    }
    let tile = if light > seen * 170 { 0x20 } else { 0xFF_u32 };
    let mut rgb = vec![0; pixels.len() * 3];
    for (out, &[r, g, b, a]) in rgb.as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
        let a = u32::from(a);
        *out = [r, g, b].map(|c| ((u32::from(c) * a + tile * (255 - a) + 127) / 255) as u8);
    }
    rgb
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = include_bytes!("../tests/photo.jpg");
    const PNG: &[u8] = include_bytes!("../../../tools/preview/reference/saver-clock.png");
    const PIXELS: usize = 800 * 480;

    #[test]
    fn pictures_keep_their_shape() {
        for file in [JPEG, PNG] {
            let image = Image::decode(file, PIXELS);
            let size = |size| {
                let picture = image.as_ref()?.scaled(size)?;
                Some((picture.width(), picture.height()))
            };
            assert_eq!(size(120), Some((120, 72)));
            assert_eq!(size(1000), Some((1000, 600)));
            assert!(Image::decode(file, PIXELS - 1).is_none());
        }
        assert!(Image::decode(b"<svg>", PIXELS).is_none());
    }

    #[test]
    fn an_even_colour_stays_the_same() {
        let image = Image { width: 6, height: 6, rgb: [200, 100, 50].repeat(36) };
        for size in [1, 4, 6, 30] {
            let expected = Picture::from_rgb(size, &[200, 100, 50].repeat(size * size));
            assert_eq!(image.scaled(size), expected);
        }
    }

    #[test]
    fn logos_stand_out_from_their_tile() {
        assert_eq!(opaque(&[255, 255, 255, 255, 0, 0, 0, 0]), [255, 255, 255, 0x20, 0x20, 0x20]);
        assert_eq!(opaque(&[10, 0, 0, 255, 0, 0, 0, 0]), [10, 0, 0, 255, 255, 255]);
    }

    /// A part of a PNG file. Its checksum is not looked at.
    fn part(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut part = (data.len() as u32).to_be_bytes().to_vec();
        part.extend(name);
        part.extend(data);
        part.extend([0; 4]);
        part
    }

    #[test]
    fn only_the_parts_with_the_pixels_are_decoded() {
        let (start, rest) = PNG.split_at(PNG_START);
        let extras = ["iCCP", "zTXt", "iTXt", "tEXt"].map(|name| {
            let name = name.as_bytes().first_chunk().expect("four letters");
            part(name, b"a\0\0x\x9c\x03\0\0\0\0\x01")
        });
        // Behind the header, which has 13 bytes.
        let (header, rest) = rest.split_at(13 + 12);
        let transparent = part(b"tRNS", &[0; 6]);
        let file = [start, header, &extras.concat(), &transparent, rest].concat();
        assert_eq!(essential(&file), [start, header, &transparent, rest].concat());
        assert_eq!(essential(PNG), PNG);
        let whole = Image::decode(PNG, PIXELS).map(|image| image.rgb);
        let file = [start, header, &extras.concat(), rest].concat();
        assert!(whole.is_some() && Image::decode(&file, PIXELS).map(|image| image.rgb) == whole);
        for end in 0..file.len().min(200) {
            assert!(essential(&file[..end]).len() <= end);
        }
        // A part that claims to be longer than the file.
        assert_eq!(essential(&[start, &[0xFF; 9]].concat()), start);
    }

    /// A panic would restart the radio, again and again.
    #[test]
    fn damaged_files_are_refused_quietly() {
        let mut seed = 1u32;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % below
        };
        for file in [JPEG, PNG] {
            for _ in 0..60 {
                let mut damaged = file.to_vec();
                for _ in 0..=random(20) {
                    // The headers are the interesting part.
                    let within = if random(2) == 0 { 700 } else { file.len() };
                    damaged[random(within)] = random(256) as u8;
                }
                damaged.truncate(if random(3) == 0 { random(file.len()) } else { file.len() });
                if let Some(image) = Image::decode(&damaged, PIXELS) {
                    assert!(image.scaled(120).is_some());
                }
            }
        }
    }
}
