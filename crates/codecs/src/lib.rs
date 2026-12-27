//! Turns the sound of a station into samples. FLAC and the Ogg container are decoded here, the
//! other decoders are C and C++, see `c` and `cpp`.

#![no_std]

extern crate alloc;

mod comments;
mod flac;
mod frame;
mod framed;
mod ogg;
mod opus;
mod raw;
mod vorbis;
mod wav;

use alloc::{string::String, vec::Vec};

pub use frame::Frame;
pub use wav::Wave;
use yoradio_memory::OutOfMemory;

/// Length of the sound that has to be decoded before the bit rate is known.
const KBPS_MICROS: u64 = 1_000_000;
/// Others are not in use, and preparing the conversion to them could take any amount of memory.
const RATES: [u32; 13] = [
    8_000, 11_025, 12_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400,
    192_000,
];

/// Whether sound with this rate can be played.
pub fn is_rate(rate: u32) -> bool {
    RATES.contains(&rate)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Mp3,
    Aac,
    Flac,
    Opus,
    Vorbis,
    /// Not compressed, see `Wave`.
    Wav,
}

/// How a station sends its sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Mp3,
    Aac,
    Flac,
    /// Contains FLAC, Opus or Vorbis; the first bytes tell which.
    Ogg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    OutOfMemory,
    /// A codec, a sample rate or a number of channels that no decoder is made for.
    Unsupported,
}

impl From<OutOfMemory> for Error {
    fn from(OutOfMemory: OutOfMemory) -> Self {
        Self::OutOfMemory
    }
}

/// A frame or packet that has become samples.
struct Decoded {
    rate: u32,
    /// Of one channel.
    samples: u32,
    /// Of the input.
    bytes: usize,
}

enum Inner {
    Framed(framed::Framed),
    Flac(flac::Reader),
    Ogg(ogg::Reader),
}

pub struct Decoder {
    inner: Inner,
    input: Vec<u8>,
    /// Input that has been used up.
    used: usize,
    bytes: u64,
    /// Length of the decoded sound.
    micros: u64,
}

impl Decoder {
    pub fn new(stream: Stream) -> Result<Self, OutOfMemory> {
        let inner = match stream {
            Stream::Mp3 => Inner::Framed(framed::Framed::new(framed::Format::Mp3)?),
            Stream::Aac => Inner::Framed(framed::Framed::new(framed::Format::Aac)?),
            Stream::Flac => Inner::Flac(flac::Reader::default()),
            Stream::Ogg => Inner::Ogg(ogg::Reader::default()),
        };
        Ok(Self { inner, input: Vec::new(), used: 0, bytes: 0, micros: 0 })
    }

    /// The place to append input to, as far as there is memory.
    pub fn input(&mut self) -> &mut Vec<u8> {
        self.input.drain(..self.used);
        self.used = 0;
        &mut self.input
    }

    /// Appends the stereo samples of the next frame to `pcm` and returns their rate in Hz.
    /// `None` when more input is needed.
    pub fn decode(&mut self, pcm: &mut Vec<i16>) -> Result<Option<u32>, Error> {
        let (input, used) = (&mut self.input, &mut self.used);
        let decoded = match &mut self.inner {
            Inner::Framed(framed) => framed.decode(input, used, pcm)?,
            Inner::Flac(flac) => flac.decode(input, used, pcm)?,
            Inner::Ogg(ogg) => ogg.decode(input, used, pcm)?,
        };
        let Some(Decoded { rate, samples, bytes }) = decoded else { return Ok(None) };
        if !is_rate(rate) {
            return Err(Error::Unsupported);
        }
        self.bytes += bytes as u64;
        self.micros += u64::from(samples) * 1_000_000 / u64::from(rate);
        Ok(Some(rate))
    }

    /// `None` until the first bytes have told it.
    pub fn codec(&self) -> Option<Codec> {
        match &self.inner {
            Inner::Framed(framed) => Some(framed.codec()),
            Inner::Flac(_) => Some(Codec::Flac),
            Inner::Ogg(ogg) => ogg.codec(),
        }
    }

    /// The song, once after it has come with the sound.
    pub fn title(&mut self) -> Option<String> {
        match &mut self.inner {
            Inner::Framed(_) => None,
            Inner::Flac(flac) => flac.title.take(),
            Inner::Ogg(ogg) => ogg.title.take(),
        }
    }

    /// Average bit rate; `None` at the beginning.
    pub fn kbps(&self) -> Option<u16> {
        if self.micros < KBPS_MICROS {
            return None;
        }
        u16::try_from((self.bytes * 8000 + self.micros / 2) / self.micros).ok()
    }
}
