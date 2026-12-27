//! Finds the frames in a stream.

use crate::framed::Format;

/// Bytes `length` looks at.
pub const HEADER: usize = 7;

/// Length of the frame that starts here; `Some(None)` when none does, `None` when there are not
/// enough bytes to tell.
pub fn length(format: Format, data: &[u8]) -> Option<Option<usize>> {
    let header: [u8; HEADER] = *data.first_chunk()?;
    Some(match format {
        Format::Mp3 => mp3(header),
        Format::Aac => adts(header),
    })
}

/// What the headers of all frames of a stream have in common: version, sample rate and, for AAC,
/// profile and channels. `None` when no frame starts here.
pub fn kind(format: Format, data: &[u8]) -> Option<u16> {
    length(format, data)??;
    Some(match format {
        // The channels may change, because joint stereo is chosen frame by frame.
        Format::Mp3 => u16::from_be_bytes([data[1] & 0xFE, data[2] & 0x0C]),
        Format::Aac => u16::from_be_bytes([data[2] & 0xFD, data[3] & 0xC0]),
    })
}

/// A frame of MP3 or AAC, as its header describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub length: usize,
    /// Hz.
    pub rate: u32,
    /// Of one channel.
    pub samples: u32,
}

impl Frame {
    /// The MP3 frame at the beginning of `data`.
    pub fn mp3(data: &[u8]) -> Option<Self> {
        let header: [u8; HEADER] = *data.first_chunk()?;
        let length = mp3(header)?;
        let (version, rates) = (header[1] >> 3 & 3, usize::from(header[2] >> 2 & 3));
        let divider = match version {
            3 => 1,
            2 => 2,
            _ => 4,
        };
        let rate = [44_100, 48_000, 32_000].get(rates)? / divider;
        Some(Self { length, rate, samples: if version == 3 { 1152 } else { 576 } })
    }

    /// The AAC frame at the beginning of `data`.
    pub fn aac(data: &[u8]) -> Option<Self> {
        let header: [u8; HEADER] = *data.first_chunk()?;
        let length = adts(header)?;
        let rate = *AAC_RATES.get(usize::from(header[2] >> 2 & 0xF))?;
        Some(Self { length, rate, samples: 1024 })
    }
}

/// By the numbers AAC has for them.
const AAC_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

fn mp3([sync, version, rates, ..]: [u8; HEADER]) -> Option<usize> {
    const MPEG1_KBPS: [usize; 14] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const MPEG2_KBPS: [usize; 14] = [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    // Eleven bits of synchronisation, then layer III.
    if sync != 0xFF || version & 0xE6 != 0xE2 {
        return None;
    }
    // (kbit/s, Hz divider, samples / 8)
    let (kbps, divider, eighth) = match version >> 3 & 3 {
        3 => (&MPEG1_KBPS, 1, 144),
        2 => (&MPEG2_KBPS, 2, 72),
        0 => (&MPEG2_KBPS, 4, 72),
        _ => return None,
    };
    let kbps = kbps.get(usize::from(rates >> 4).checked_sub(1)?)?;
    let rate = [44100, 48000, 32000].get(usize::from(rates >> 2 & 3))? / divider;
    Some(eighth * kbps * 1000 / rate + usize::from(rates >> 1 & 1))
}

fn adts(h: [u8; HEADER]) -> Option<usize> {
    // Twelve bits of synchronisation, layer 0, one of 13 sample rates.
    if h[0] != 0xFF || h[1] & 0xF6 != 0xF0 || h[2] >> 2 & 0xF > 12 {
        return None;
    }
    let length = usize::from(h[3] & 3) << 11 | usize::from(h[4]) << 3 | usize::from(h[5] >> 5);
    (length > HEADER).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mp3_frames() {
        let length = |a, b| length(Format::Mp3, &[0xFF, a, b, 0, 0, 0, 0]);
        assert_eq!(length(0xFB, 0x90), Some(Some(417)), "128 kbit/s, 44100 Hz");
        assert_eq!(length(0xFB, 0x92), Some(Some(418)), "the same, padded");
        assert_eq!(length(0xF3, 0x80), Some(Some(208)), "64 kbit/s, 22050 Hz");
        assert_eq!(length(0xFB, 0x00), Some(None));
        assert_eq!(length(0xFB, 0xF0), Some(None));
        assert_eq!(length(0xFB, 0x9C), Some(None));
        assert_eq!(length(0xFD, 0x90), Some(None), "layer II");
    }

    #[test]
    fn frames_know_their_time() {
        let mp3 = Frame::mp3(&[0xFF, 0xF3, 0x80, 0, 0, 0, 0]);
        assert_eq!(mp3, Some(Frame { length: 208, rate: 22_050, samples: 576 }));
        let aac = Frame::aac(&[0xFF, 0xF1, 0x50, 0x80, 0x2E, 0x7F, 0xFC]);
        assert_eq!(aac, Some(Frame { length: 371, rate: 44_100, samples: 1024 }));
        assert_eq!(Frame::aac(&[0xFF, 0xFB, 0x90, 0, 0, 0, 0]), None);
    }

    #[test]
    fn aac_frames() {
        assert_eq!(
            length(Format::Aac, &[0xFF, 0xF1, 0x50, 0x80, 0x2E, 0x7F, 0xFC]),
            Some(Some(371))
        );
        assert_eq!(length(Format::Aac, &[0xFF, 0xFB, 0x90, 0, 0, 0, 0]), Some(None));
        assert_eq!(length(Format::Aac, &[0xFF, 0xF1]), None);
    }
}
