//! Converts the DejaVu fonts and the default playlist of the C++ project into the files embedded
//! by `yoradio-ui`.
//!
//! usage: import-assets <path to yoRadio-S31-5inch-main> <path to crates/ui/assets>

use std::{env, fs, path::Path};

use anyhow::{Context, Result, bail, ensure};

/// (header file, font name in it, output file)
const FONTS: [(&str, &str, &str); 7] = [
    ("rgb800/DejaVuSans14_HU.h", "DejaVuSans14_HU", "sans14.yof"),
    ("rgb800/DejaVuSans19_HU.h", "DejaVuSans19_HU", "sans19.yof"),
    ("rgb800/DejaVuSans22_HU.h", "DejaVuSans22_HU", "sans22.yof"),
    ("rgb800/DejaVuSansBold14x_HU.h", "DejaVuSansBold14x_HU", "bold14.yof"),
    ("rgb800/DejaVuSansBold20_HU.h", "DejaVuSansBold20_HU", "bold20.yof"),
    ("rgb800/DejaVuSansBold24_HU.h", "DejaVuSansBold24_HU", "bold24.yof"),
    ("rgb800/DejaVuSansBold27_HU.h", "DejaVuSansBold27_HU", "bold27.yof"),
];

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [source, target] = args.as_slice() else {
        bail!("usage: import-assets <C++ project> <assets directory>");
    };
    let (source, target) = (Path::new(source), Path::new(target));
    let fonts = source.join("src/displays/fonts");
    fs::create_dir_all(target)?;

    for (header, name, out) in FONTS {
        let text = read(&fonts.join(header))?;
        let data = convert_font(&text, name).with_context(|| format!("font {name}"))?;
        fs::write(target.join(out), data)?;
    }

    fs::copy(source.join("data/data/playlist.csv"), target.join("playlist.csv"))?;
    Ok(())
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| path.display().to_string())
}

/// The initializer between the braces that follow `declaration`, without comments.
fn block<'a>(text: &'a str, declaration: &str) -> Result<&'a str> {
    let start = text.find(declaration).with_context(|| format!("no {declaration}"))?;
    let rest = &text[start..];
    let open = rest.find('{').context("no opening brace")?;
    let close = rest.find("};").context("no closing brace")?;
    Ok(&rest[open + 1..close])
}

/// Every number of a C initializer, in order.
fn numbers(block: &str) -> Result<Vec<i32>> {
    let mut out = Vec::new();
    for line in block.lines() {
        let code = line.split("//").next().unwrap_or_default();
        for token in code.split(|c: char| c == ',' || c == '{' || c == '}' || c.is_whitespace()) {
            if token.is_empty() || token.starts_with('(') || token.starts_with('*') {
                continue;
            }
            let value = match token.strip_prefix("0x") {
                Some(hex) => i32::from_str_radix(hex, 16),
                None => token.parse(),
            };
            out.push(value.with_context(|| format!("number {token:?}"))?);
        }
    }
    Ok(out)
}

/// Layout: see `yoradio_ui::font`.
fn convert_font(text: &str, name: &str) -> Result<Vec<u8>> {
    let bitmaps = numbers(block(text, &format!("uint8_t {name}Bitmaps[]"))?)?;
    let glyphs = numbers(block(text, &format!("GFXglyph {name}Glyphs[]"))?)?;
    let font = block(text, &format!("GFXfont {name} "))?;
    let tail: Vec<&str> = font.rsplitn(4, ',').collect();
    let [y_advance, last, first, _pointers] = tail.as_slice() else {
        bail!("unexpected GFXfont initializer");
    };
    let header = numbers(&format!("{first},{last},{y_advance}"))?;
    let [first, last, y_advance] = header.as_slice() else {
        bail!("unexpected GFXfont numbers");
    };
    ensure!(glyphs.len() % 6 == 0, "incomplete glyph");
    ensure!(glyphs.len() / 6 == usize::try_from(last - first + 1)?, "glyph count");

    let mut out = b"YOF1".to_vec();
    out.extend(u16::try_from(*first)?.to_le_bytes());
    out.extend(u16::try_from(*last)?.to_le_bytes());
    out.extend(u16::try_from(*y_advance)?.to_le_bytes());
    for [offset, width, height, advance, x, y] in glyphs.as_chunks::<6>().0 {
        let end = usize::try_from(*offset)? + usize::try_from((width * height + 7) / 8)?;
        ensure!(end <= bitmaps.len(), "glyph outside of the bitmap");
        out.extend(u16::try_from(*offset)?.to_le_bytes());
        out.push(u8::try_from(*width)?);
        out.push(u8::try_from(*height)?);
        out.push(u8::try_from(*advance)?);
        out.extend(i8::try_from(*x)?.to_le_bytes());
        out.extend(i8::try_from(*y)?.to_le_bytes());
    }
    for byte in bitmaps {
        out.push(u8::try_from(byte)?);
    }
    Ok(out)
}
