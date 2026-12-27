//! The song in the tag at the beginning of an MP3 file (ID3v2.3 and 2.4).

use alloc::string::String;

use yoradio_memory::{OutOfMemory, collected, composed, copied};

use crate::{MAX_TITLE, shortened};

/// Of the header of the tag and of each frame in it.
pub const HEADER: usize = 10;

/// Bytes of a text that are looked at, enough for `MAX_TITLE` and what may stand in front of it.
const MAX_TEXT: usize = 4 * (MAX_TITLE + 1);

/// Length of the whole tag that begins here.
pub fn length(data: &[u8]) -> Option<usize> {
    let header: &[u8; HEADER] = data.first_chunk()?;
    let footer = if header[5] & 0x10 != 0 { HEADER } else { 0 };
    header.starts_with(b"ID3").then(|| HEADER + synchsafe(&header[6..]) + footer)
}

/// `tag` may be cut off after the interesting part.
pub fn song(tag: &[u8]) -> Result<Option<String>, OutOfMemory> {
    let Some((header, mut data)) = tag.split_first_chunk::<HEADER>() else { return Ok(None) };
    let version = header[3];
    // The extended header is as rare as version 2.2, where everything is different.
    if !matches!(version, 3 | 4) || header[5] & 0x40 != 0 {
        return Ok(None);
    }
    let (mut artist, mut title) = (None, None);
    while let Some((frame, rest)) = data.split_first_chunk::<HEADER>() {
        let length = if version == 4 {
            synchsafe(&frame[4..8])
        } else {
            u32::from_be_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize
        };
        let Some((text, rest)) = rest.split_at_checked(length) else { break };
        match &frame[..4] {
            b"TPE1" => artist = read(text)?,
            b"TIT2" => title = read(text)?,
            [0, ..] => break,
            _ => {}
        }
        data = rest;
    }
    Ok(match (artist, title) {
        (Some(artist), Some(title)) => Some(composed(format_args!("{artist} - {title}"))?),
        (_, title) => title,
    })
}

/// Four times seven bits.
fn synchsafe(bytes: &[u8]) -> usize {
    bytes.iter().take(4).fold(0, |sum, &byte| sum << 7 | usize::from(byte & 0x7F))
}

/// The first byte tells the encoding.
fn read(text: &[u8]) -> Result<Option<String>, OutOfMemory> {
    let Some((&encoding, text)) = text.split_first() else { return Ok(None) };
    let start = &text[..text.len().min(MAX_TEXT)];
    match encoding {
        1 | 2 => {
            let little = encoding == 1 && !text.starts_with(&[0xFE, 0xFF]);
            let unit = |pair: &[u8; 2]| {
                if little { u16::from_le_bytes(*pair) } else { u16::from_be_bytes(*pair) }
            };
            let units = start.as_chunks::<2>().0.iter().map(unit);
            let characters = char::decode_utf16(units);
            first(&collected(characters.map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)))?)
        }
        // Said to be Latin-1, but many Russian files have Windows-1251.
        _ => match core::str::from_utf8(text) {
            Ok(text) => first(text),
            Err(_) => first(&yoradio_net::text(start)?),
        },
    }
}

/// Several values are separated by zeros.
fn first(text: &str) -> Result<Option<String>, OutOfMemory> {
    let text = text.trim_start_matches('\u{FEFF}').split('\0').next().unwrap_or_default().trim();
    (!text.is_empty()).then(|| copied(shortened(text))).transpose()
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    fn frame(name: &str, text: &[u8]) -> Vec<u8> {
        let mut frame = name.as_bytes().to_vec();
        frame.extend((text.len() as u32).to_be_bytes());
        frame.extend([0, 0]);
        frame.extend(text);
        frame
    }

    fn tag(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut tag = b"ID3\x03\0\0".to_vec();
        let length = frames.concat().len() + 20;
        tag.extend([0, 0, (length >> 7) as u8, (length & 0x7F) as u8]);
        tag.extend(frames.concat());
        tag.extend([0; 20]);
        tag
    }

    #[test]
    fn songs_in_several_encodings() {
        let title = frame("TIT2", b"\x01\xFF\xFE\x1a\x04\x38\x04\x3d\x04\x3e\x04");
        let tag = tag(&[frame("TALB", b"\0Album"), frame("TPE1", b"\0\xCA\xE8\xED\xEE"), title]);
        assert_eq!(length(&tag), Some(tag.len()));
        assert_eq!(song(&tag), Ok(Some("Кино - Кино".into())));
        assert_eq!(song(&tag[..30]), Ok(None), "cut off");
        assert_eq!(length(b"\xFF\xFB\x90\0\0\0\0\0\0\0"), None);
    }
}
