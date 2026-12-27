//! Samples without compression, as WAV files hold them.

use alloc::vec::Vec;

use yoradio_memory::{OutOfMemory, reserve};

use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wave {
    pub rate: u32,
    channels: usize,
    /// Of one sample.
    bytes: usize,
    float: bool,
}

const PCM: u16 = 1;
const FLOAT: u16 = 3;
/// The real format comes later.
const EXTENSIBLE: u16 = 0xFFFE;

impl Wave {
    /// Reads the block `fmt ` of the file.
    pub fn new(block: &[u8]) -> Result<Self, Error> {
        let u16_at = |at: usize| -> Result<u16, Error> {
            let bytes = block.get(at..at + 2).ok_or(Error::Unsupported)?;
            Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
        };
        let format = match u16_at(0)? {
            EXTENSIBLE => u16_at(24)?,
            format => format,
        };
        let rate = u32::from(u16_at(4)?) | u32::from(u16_at(6)?) << 16;
        let (channels, bits) = (usize::from(u16_at(2)?), u16_at(14)?);
        let known = matches!((format, bits), (PCM, 8 | 16 | 24 | 32) | (FLOAT, 32));
        if !known || !crate::is_rate(rate) || !(1..=8).contains(&channels) {
            return Err(Error::Unsupported);
        }
        Ok(Self { rate, channels, bytes: usize::from(bits / 8), float: format == FLOAT })
    }

    /// Bytes of the samples that belong together.
    pub const fn frame(&self) -> usize {
        self.channels * self.bytes
    }

    pub const fn bytes_per_second(&self) -> u64 {
        self.rate as u64 * self.frame() as u64
    }

    /// Appends whole frames as stereo samples to `pcm`; mono becomes both sides, and of more
    /// channels the first two are the front.
    pub fn decode(&self, data: &[u8], pcm: &mut Vec<i16>) -> Result<(), OutOfMemory> {
        reserve(pcm, 2 * (data.len() / self.frame()))?;
        for frame in data.chunks_exact(self.frame()) {
            let left = self.sample(frame);
            let right = if self.channels > 1 { self.sample(&frame[self.bytes..]) } else { left };
            pcm.extend([left, right]);
        }
        Ok(())
    }

    fn sample(&self, data: &[u8]) -> i16 {
        match (self.bytes, self.float) {
            (1, _) => (i16::from(data[0]) - 128) << 8,
            (_, true) => {
                (f32::from_le_bytes([data[0], data[1], data[2], data[3]]) * 32767.0) as i16
            }
            // The upper two bytes.
            (bytes, _) => i16::from_le_bytes([data[bytes - 2], data[bytes - 1]]),
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    fn wave(format: u16, channels: u16, bits: u16) -> Result<Wave, Error> {
        let mut block = Vec::new();
        block.extend(format.to_le_bytes());
        block.extend(channels.to_le_bytes());
        block.extend(44_100u32.to_le_bytes());
        block.extend([0; 6]);
        block.extend(bits.to_le_bytes());
        Wave::new(&block)
    }

    fn decoded(wave: Result<Wave, Error>, data: &[u8]) -> Vec<i16> {
        let mut pcm = Vec::new();
        wave.expect("known").decode(data, &mut pcm).expect("memory");
        pcm
    }

    #[test]
    fn samples_of_every_size() {
        assert_eq!(decoded(wave(PCM, 1, 8), &[0, 128]), [-32768, -32768, 0, 0]);
        assert_eq!(decoded(wave(PCM, 2, 16), &[1, 0, 0xFF, 0xFF, 9]), [1, -1]);
        assert_eq!(decoded(wave(PCM, 2, 24), &[9, 1, 0, 9, 2, 0]), [1, 2]);
        let mut float = 0.5f32.to_le_bytes().to_vec();
        float.extend((-2.0f32).to_le_bytes());
        assert_eq!(decoded(wave(FLOAT, 2, 32), &float), [16383, -32768]);
        assert_eq!(wave(PCM, 2, 12), Err(Error::Unsupported));
        assert_eq!(wave(2, 2, 16), Err(Error::Unsupported));
        assert_eq!(Wave::new(&[1; 9]), Err(Error::Unsupported));
    }
}
