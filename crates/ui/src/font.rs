//! Bitmap fonts.
//!
//! File layout (little endian), written by the tools in `tools/import-assets`: `"YOF1"`, first and last code
//! point (`u16`), line height (`u16`), then per glyph: bitmap offset (`u16`), width, height and
//! advance (`u8`), x and y offset from the baseline (`i8`), then the 1 bit per pixel bitmaps.

use alloc::{borrow::ToOwned, string::String};

const HEADER: usize = 10;
const GLYPH: usize = 7;
/// Not in any font.
const NONE: char = '\0';

/// The glyphs of one file.
#[derive(Clone, Copy, Debug)]
struct Range {
    data: &'static [u8],
    first: u32,
    last: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Font {
    main: Range,
    cyrillic: Option<Range>,
    height: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub width: i32,
    pub height: i32,
    pub advance: i32,
    pub x: i32,
    pub y: i32,
    bits: &'static [u8],
}

impl Glyph {
    /// Whether the pixel is set; the bits run on across the rows.
    pub fn pixel(&self, x: i32, y: i32) -> bool {
        let bit = (y * self.width + x) as usize;
        self.bits[bit / 8] & (0x80 >> (bit % 8)) != 0
    }
}

const fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

impl Range {
    const fn new(data: &'static [u8]) -> Self {
        assert!(data[0] == b'Y' && data[1] == b'O' && data[2] == b'F' && data[3] == b'1');
        let (first, last) = (u16_at(data, 4) as u32, u16_at(data, 6) as u32);
        assert!(last >= first);
        assert!(data.len() >= HEADER + (last - first + 1) as usize * GLYPH);
        Self { data, first, last }
    }

    fn glyph(&self, c: char) -> Option<Glyph> {
        let code = u32::from(c);
        if code < self.first || code > self.last {
            return None;
        }
        let g = &self.data[HEADER + (code - self.first) as usize * GLYPH..][..GLYPH];
        let bitmaps = HEADER + (self.last - self.first + 1) as usize * GLYPH;
        let (width, height) = (i32::from(g[2]), i32::from(g[3]));
        let start = bitmaps + usize::from(u16_at(g, 0));
        Some(Glyph {
            width,
            height,
            advance: i32::from(g[4]),
            x: i32::from(i8::from_le_bytes([g[5]])),
            y: i32::from(i8::from_le_bytes([g[6]])),
            bits: &self.data[start..start + ((width * height + 7) / 8) as usize],
        })
    }
}

impl Font {
    /// Evaluated at compile time for the embedded fonts: a damaged file fails the build.
    pub const fn new(data: &'static [u8]) -> Self {
        Self { main: Range::new(data), cyrillic: None, height: u16_at(data, 8) as i32 }
    }

    /// Both files must be of the same size and style.
    pub const fn with_cyrillic(data: &'static [u8], cyrillic: &'static [u8]) -> Self {
        assert!(u16_at(data, 8) == u16_at(cyrillic, 8));
        Self { cyrillic: Some(Range::new(cyrillic)), ..Self::new(data) }
    }

    /// Height of a line of text.
    pub const fn height(&self) -> i32 {
        self.height
    }

    /// Distance from the top of a line to its baseline.
    pub const fn baseline(&self) -> i32 {
        self.height - self.height / 5
    }

    /// `None` for characters the font does not have.
    pub fn glyph(&self, c: char) -> Option<Glyph> {
        // Common in song titles, but not in the fonts.
        let c = match c {
            '\u{2010}'..='\u{2015}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}'..='\u{201E}' => '"',
            '•' => '·',
            // Romanian, with a comma in place of the cedilla.
            'Ș' => 'Ş',
            'ș' => 'ş',
            'Ț' => 'Ţ',
            'ț' => 'ţ',
            _ => c,
        };
        self.main.glyph(c).or_else(|| self.cyrillic?.glyph(c))
    }

    /// What is drawn for a character: some that the fonts lack are written with others.
    fn glyphs_of(&self, c: char) -> impl Iterator<Item = Glyph> {
        let written = match c {
            '…' => ['.', '.', '.'],
            '№' => ['N', 'º', NONE],
            '€' => ['E', 'U', 'R'],
            '™' => ['T', 'M', NONE],
            _ => [c, NONE, NONE],
        };
        written.into_iter().filter_map(|c| self.glyph(c))
    }

    /// The glyphs of the text; characters that are missing in the font are skipped.
    pub fn glyphs(&self, text: &str) -> impl Iterator<Item = Glyph> {
        text.chars().flat_map(|c| self.glyphs_of(c))
    }

    /// Width of the text in pixels.
    pub fn width(&self, text: &str) -> i32 {
        self.glyphs(text).map(|glyph| glyph.advance).sum()
    }

    /// The text, shortened with "..." when it is wider than `width`.
    pub fn fit(&self, text: &str, width: i32) -> String {
        if self.width(text) <= width {
            return text.to_owned();
        }
        let mut room = width - self.width("...");
        let mut out = String::new();
        for c in text.chars() {
            room -= self.glyphs_of(c).map(|glyph| glyph.advance).sum::<i32>();
            if room < 0 {
                break;
            }
            out.push(c);
        }
        out.push_str("...");
        out
    }
}

pub static SANS_14: Font = Font::with_cyrillic(
    include_bytes!("../assets/sans14.yof"),
    include_bytes!("../assets/sans14-cyrillic.yof"),
);
pub static SANS_19: Font = Font::with_cyrillic(
    include_bytes!("../assets/sans19.yof"),
    include_bytes!("../assets/sans19-cyrillic.yof"),
);
pub static SANS_22: Font = Font::with_cyrillic(
    include_bytes!("../assets/sans22.yof"),
    include_bytes!("../assets/sans22-cyrillic.yof"),
);
pub static BOLD_14: Font = Font::with_cyrillic(
    include_bytes!("../assets/bold14.yof"),
    include_bytes!("../assets/bold14-cyrillic.yof"),
);
pub static BOLD_20: Font = Font::with_cyrillic(
    include_bytes!("../assets/bold20.yof"),
    include_bytes!("../assets/bold20-cyrillic.yof"),
);
pub static BOLD_24: Font = Font::with_cyrillic(
    include_bytes!("../assets/bold24.yof"),
    include_bytes!("../assets/bold24-cyrillic.yof"),
);
pub static BOLD_27: Font = Font::with_cyrillic(
    include_bytes!("../assets/bold27.yof"),
    include_bytes!("../assets/bold27-cyrillic.yof"),
);
/// The large font when the text fits into `width` with it, otherwise the small one.
pub fn choose(text: &str, width: i32, large: &'static Font, small: &'static Font) -> &'static Font {
    if large.width(text) > width { small } else { large }
}

/// Clock digits: only `0`-`9`, `:` and the space.
pub static CLOCK_56: Font = Font::new(include_bytes!("../assets/clock56.yof"));
pub static CLOCK_28: Font = Font::new(include_bytes!("../assets/clock28.yof"));
/// Only `0`-`9`.
pub static FLIP_75: Font = Font::new(include_bytes!("../assets/flip75.yof"));
pub static FLIP_39: Font = Font::new(include_bytes!("../assets/flip39.yof"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_inside_its_file() {
        let fonts = [
            &SANS_14, &SANS_19, &SANS_22, &BOLD_14, &BOLD_20, &BOLD_24, &BOLD_27, &CLOCK_56,
            &CLOCK_28, &FLIP_75, &FLIP_39,
        ];
        for font in fonts {
            for range in [Some(font.main), font.cyrillic].into_iter().flatten() {
                for c in (range.first..=range.last).filter_map(char::from_u32) {
                    assert!(range.glyph(c).is_some());
                }
            }
        }
    }

    #[test]
    fn fit_shortens_only_long_text() {
        assert_eq!(SANS_22.fit("Radio 1", 400), "Radio 1");
        let short = SANS_22.fit("A very long station name, é included", 120);
        assert!(short.ends_with("..."));
        assert!(SANS_22.width(&short) <= 120);
    }

    #[test]
    fn titles_have_cyrillic_letters_and_punctuation() {
        for c in "АБВЯабвяЁёЇїҐґ".chars() {
            assert!(BOLD_27.glyph(c).is_some_and(|glyph| glyph.width > 0), "{c}");
        }
        assert_eq!(SANS_22.width("„А“ – Б"), SANS_22.width("\"А\" - Б"));
    }

    #[test]
    fn missing_signs_are_written_with_others() {
        for (sign, written) in [
            ("…", "..."),
            ("№5", "Nº5"),
            ("5 €", "5 EUR"),
            ("™", "TM"),
            ("a • b", "a · b"),
            ("Știință", "Ştiinţă"),
        ] {
            for font in [&SANS_14, &SANS_19, &SANS_22, &BOLD_14, &BOLD_20, &BOLD_24, &BOLD_27] {
                assert_eq!(font.width(sign), font.width(written), "{sign}");
                assert!(written.chars().all(|c| font.glyph(c).is_some()), "{written}");
            }
        }
    }

    #[test]
    fn unknown_characters_take_no_room() {
        assert_eq!(SANS_22.width("a\u{4E00}b"), SANS_22.width("ab"));
    }
}
