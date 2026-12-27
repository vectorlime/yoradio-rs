//! Takes the transfer encoding and the song titles out of a response body.

use alloc::{string::String, vec::Vec};

use yoradio_memory::{OutOfMemory, copied, reserve};

use crate::http;

/// The `chunked` transfer encoding.
#[derive(Default)]
pub struct Chunks {
    state: Chunk,
}

#[derive(Default)]
enum Chunk {
    /// In the line with the size; `None` until the first digit.
    #[default]
    Start,
    Size(usize),
    /// Behind the digits, up to the end of the line.
    Extension(usize),
    Data(usize),
    /// The line break behind the data.
    Gap,
    End,
}

/// The body is not what its headers say.
#[derive(Debug, PartialEq, Eq)]
pub struct Malformed;

impl Chunks {
    /// Whether the last chunk has arrived.
    pub const fn finished(&self) -> bool {
        matches!(self.state, Chunk::End)
    }

    /// Appends the contents to `out`, never more than `data` has.
    pub fn decode(&mut self, mut data: &[u8], out: &mut Vec<u8>) -> Result<(), Malformed> {
        while let Some((&byte, rest)) = data.split_first() {
            let (state, next) = match self.state {
                Chunk::Start => (Chunk::Size(digit(byte).ok_or(Malformed)?), rest),
                Chunk::Size(size) => match digit(byte) {
                    Some(digit) => {
                        let size = size.checked_mul(16).ok_or(Malformed)?;
                        (Chunk::Size(size + digit), rest)
                    }
                    None => (Chunk::Extension(size), data),
                },
                Chunk::Extension(0) if byte == b'\n' => (Chunk::End, rest),
                Chunk::Extension(size) if byte == b'\n' => (Chunk::Data(size), rest),
                Chunk::Extension(size) => (Chunk::Extension(size), rest),
                Chunk::Data(size) => {
                    let (chunk, rest) = data.split_at(size.min(data.len()));
                    out.extend_from_slice(chunk);
                    let left = size - chunk.len();
                    (if left == 0 { Chunk::Gap } else { Chunk::Data(left) }, rest)
                }
                Chunk::Gap if byte == b'\n' => (Chunk::Start, rest),
                Chunk::Gap if byte == b'\r' => (Chunk::Gap, rest),
                Chunk::Gap => return Err(Malformed),
                Chunk::End => return Ok(()),
            };
            self.state = state;
            data = next;
        }
        Ok(())
    }
}

fn digit(byte: u8) -> Option<usize> {
    char::from(byte).to_digit(16).map(|d| d as usize)
}

/// Song titles in between the sound: after every `interval` bytes there is a length byte and a
/// text of 16 times that length.
pub struct Titles {
    interval: usize,
    /// Sound bytes until the next length byte.
    sound: usize,
    /// Missing bytes of the text that is being received.
    missing: usize,
    text: Vec<u8>,
}

impl Titles {
    pub const fn new(interval: usize) -> Self {
        Self { interval, sound: interval, missing: 0, text: Vec::new() }
    }

    /// Appends the sound in `data` to `sound`; returns the last title in it.
    pub fn split(
        &mut self,
        mut data: &[u8],
        sound: &mut Vec<u8>,
    ) -> Result<Option<String>, OutOfMemory> {
        let mut title = None;
        reserve(sound, data.len())?;
        while !data.is_empty() {
            if self.missing > 0 {
                let (text, rest) = data.split_at(self.missing.min(data.len()));
                self.text.extend_from_slice(text);
                self.missing -= text.len();
                data = rest;
                if self.missing == 0 {
                    title = stream_title(&self.text)?.or(title);
                    self.text.clear();
                }
            } else if self.sound > 0 {
                let (part, rest) = data.split_at(self.sound.min(data.len()));
                sound.extend_from_slice(part);
                self.sound -= part.len();
                data = rest;
            } else {
                self.missing = usize::from(data[0]) * 16;
                reserve(&mut self.text, self.missing)?;
                self.sound = self.interval;
                data = &data[1..];
            }
        }
        Ok(title)
    }
}

fn stream_title(data: &[u8]) -> Result<Option<String>, OutOfMemory> {
    let text = http::text(data)?;
    let Some((_, rest)) = text.split_once("StreamTitle='") else { return Ok(None) };
    // The title itself may contain apostrophes.
    let end = rest.find("';").or_else(|| rest.rfind('\''));
    end.map(|end| copied(rest[..end].trim())).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way to cut the data in two gives the same result.
    fn cuts(data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
        (0..=data.len()).map(|at| data.split_at(at))
    }

    #[test]
    fn chunks() {
        for (a, b) in cuts(b"4\r\nWiki\r\n0A;x=y\r\n0123456789\r\n0\r\n\r\n") {
            let (mut chunks, mut out) = (Chunks::default(), Vec::new());
            assert_eq!(chunks.decode(a, &mut out), Ok(()));
            assert_eq!(chunks.decode(b, &mut out), Ok(()));
            assert_eq!(out, b"Wiki0123456789");
        }
        let mut out = Vec::new();
        assert_eq!(Chunks::default().decode(b"xyz", &mut out), Err(Malformed));
        assert_eq!(Chunks::default().decode(b"1\r\nabc", &mut out), Err(Malformed));
        assert_eq!(Chunks::default().decode(&[b'F'; 40], &mut out), Err(Malformed));
    }

    #[test]
    fn titles() {
        let mut data = b"abcd\x02StreamTitle='It's - So';".to_vec();
        data.resize(4 + 1 + 32, 0);
        data.extend_from_slice(b"efgh\0ij");
        for (a, b) in cuts(&data) {
            let (mut titles, mut sound) = (Titles::new(4), Vec::new());
            let title = titles.split(a, &mut sound).expect("memory");
            let title = titles.split(b, &mut sound).expect("memory").or(title);
            assert_eq!(title.as_deref(), Some("It's - So"));
            assert_eq!(sound, b"abcdefghij");
        }
    }
}
