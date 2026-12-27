//! MP3 and AAC: a stream of frames that name their own length.

use alloc::vec::Vec;

use yoradio_memory::OutOfMemory;

use crate::{Codec, Decoded, Error, frame, raw};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Mp3,
    Aac,
}

pub struct Framed {
    format: Format,
    raw: raw::Decoder,
    /// The kind of the frame that ended where the input continues.
    last: Option<u16>,
}

impl Framed {
    pub fn new(format: Format) -> Result<Self, OutOfMemory> {
        Ok(Self { format, raw: raw::Decoder::new(format)?, last: None })
    }

    pub const fn codec(&self) -> Codec {
        match self.format {
            Format::Mp3 => Codec::Mp3,
            Format::Aac => Codec::Aac,
        }
    }

    /// Decodes the next frame of `input` and counts the bytes that are used up in `used`.
    pub fn decode(
        &mut self,
        input: &mut [u8],
        used: &mut usize,
        pcm: &mut Vec<i16>,
    ) -> Result<Option<Decoded>, Error> {
        loop {
            let input = &mut input[*used..];
            let Some(length) = frame::length(self.format, input) else { return Ok(None) };
            let Some(length) = length else {
                // Between frames: a tag, or the station was joined in the middle of a frame.
                *used += 1;
                self.last = None;
                continue;
            };
            let kind = frame::kind(self.format, input);
            // A frame that continues the stream needs no other proof, so the last one of a file is
            // played too. Elsewhere sound may look like a header, unless a second one follows.
            if self.last != kind {
                let Some(next) = input.get(length..length + frame::HEADER) else {
                    return Ok(None);
                };
                if frame::kind(self.format, next) != kind {
                    *used += 1;
                    self.last = None;
                    continue;
                }
            }
            let Some(frame) = input.get_mut(..length) else { return Ok(None) };
            *used += length;
            self.last = kind;
            if let Some((rate, samples)) = self.raw.decode(frame, pcm)? {
                return Ok(Some(Decoded { rate, samples, bytes: length }));
            }
        }
    }
}
