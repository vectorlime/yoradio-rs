//! The song in the comments of FLAC, Opus and Vorbis.

use alloc::string::String;

use yoradio_memory::{OutOfMemory, composed, copied, lossy};

/// Bytes of a text that are looked at: more than a display shows. A comment may be as long as a book.
const MAX_TEXT: usize = 1204;

/// `data` begins with the name of the encoder. Reads as far as the data goes.
pub fn song(data: &[u8]) -> Result<Option<String>, OutOfMemory> {
    let list = text(data).and_then(|(_, data)| number(data));
    let Some((count, mut data)) = list else { return Ok(None) };
    let (mut artist, mut title) = (None, None);
    for _ in 0..count {
        let Some((comment, rest)) = text(data) else { break };
        data = rest;
        let Some(split) = comment.iter().position(|&b| b == b'=') else { continue };
        let (name, value) = comment.split_at(split);
        let place = if name.eq_ignore_ascii_case(b"ARTIST") {
            &mut artist
        } else if name.eq_ignore_ascii_case(b"TITLE") {
            &mut title
        } else {
            continue;
        };
        let value = value[1..].trim_ascii();
        let value = lossy(&value[..value.len().min(MAX_TEXT)])?;
        if place.is_none() && !value.trim().is_empty() {
            *place = Some(copied(value.trim())?);
        }
    }
    Ok(match (artist, title) {
        (Some(artist), Some(title)) => Some(composed(format_args!("{artist} - {title}"))?),
        (artist, title) => title.or(artist),
    })
}

/// A text with its length in front, and what follows.
fn text(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, data) = number(data)?;
    data.split_at_checked(usize::try_from(length).ok()?)
}

fn number(data: &[u8]) -> Option<(u32, &[u8])> {
    let (number, data) = data.split_first_chunk()?;
    Some((u32::from_le_bytes(*number), data))
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    fn comments(list: &[&str]) -> Vec<u8> {
        let mut data = b"\x03\0\0\0lib".to_vec();
        data.extend((list.len() as u32).to_le_bytes());
        for comment in list {
            data.extend((comment.len() as u32).to_le_bytes());
            data.extend(comment.as_bytes());
        }
        data
    }

    #[test]
    fn songs() {
        let song = |list: &[&str]| song(&comments(list)).expect("memory");
        assert_eq!(song(&["title=B", "ALBUM=C", "Artist=A"]).as_deref(), Some("A - B"));
        assert_eq!(song(&["TITLE=A - B"]).as_deref(), Some("A - B"));
        assert_eq!(song(&["ARTIST=A", "TITLE= "]).as_deref(), Some("A"));
        assert_eq!(song(&["nothing"]), None);
        assert_eq!(song(&[]), None);
    }

    #[test]
    fn the_end_may_be_missing() {
        let data = comments(&["TITLE=B", "PICTURE=1234"]);
        let song = |data: &[u8]| super::song(data).expect("memory");
        assert_eq!(song(&data[..data.len() - 3]).as_deref(), Some("B"));
        assert_eq!(song(&data[..5]), None);
        assert_eq!(song(&[0xFF; 9]), None);
    }
}
