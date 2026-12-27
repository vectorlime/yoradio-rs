//! FLAC (RFC 9639), up to 24 bits.

use alloc::{string::String, vec::Vec};

use yoradio_memory::{OutOfMemory, reserve, zeros};

use crate::{Decoded, Error, comments};

/// Type of the header with the song.
pub const COMMENTS: u8 = 4;
const MAGIC: [u8; 4] = *b"fLaC";
const STREAM_INFO: u8 = 0;
/// More than any frame of a station: two channels of 16384 samples with 24 bits.
const MAX_FRAME: usize = 256 * 1024;
/// Longer comments contain pictures.
const MAX_COMMENTS: usize = 64 * 1024;
/// Frames without an end before the whole data is given up. Every one costs a search of `MAX_FRAME`
/// bytes, and data can look like a header every few bytes.
const MAX_ENDLESS: u8 = 8;
/// The checksum at the end of a frame.
const SUM: usize = 2;

/// What the frames may leave out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    rate: u32,
    bits: u32,
}

impl Info {
    /// `block` is the header block without its type and length.
    pub fn new(block: &[u8]) -> Option<Self> {
        let block: &[u8; 14] = block.first_chunk()?;
        let packed = u32::from_be_bytes([block[10], block[11], block[12], block[13]]);
        Some(Self { rate: packed >> 12, bits: (packed >> 4 & 0x1F) + 1 })
    }
}

/// Takes a stream without a container apart.
#[derive(Default)]
pub struct Reader {
    info: Option<Info>,
    pub title: Option<String>,
    /// Bytes of a header block still to be passed over.
    skip: usize,
    /// The headers have begun.
    started: bool,
    /// They are over.
    playing: bool,
    /// How far the current frame has been searched for its end.
    searched: usize,
    sum: u16,
    /// Headers since the last sound that no frame belonged to.
    endless: u8,
}

impl Reader {
    /// Decodes up to the next sound and counts the bytes that are used up in `used`.
    pub fn decode(
        &mut self,
        all: &[u8],
        used: &mut usize,
        pcm: &mut Vec<i16>,
    ) -> Result<Option<Decoded>, Error> {
        loop {
            while !self.playing || self.skip > 0 {
                if !self.header(all, used)? {
                    return Ok(None);
                }
            }
            let input = &all[*used..];
            // Garbage in front of a frame, unless the frame is already being searched.
            if self.searched == 0 {
                let start = (0..input.len())
                    .find(|&at| may_start(&input[at..]) || input[at..].starts_with(&MAGIC));
                let start = start.unwrap_or(input.len());
                if start > 0 {
                    *used += start;
                    continue;
                }
                // The next song may come with its own headers.
                if input.starts_with(&MAGIC) {
                    self.started = false;
                    self.playing = false;
                    continue;
                }
            }
            match self.end(input) {
                Some(end) => {
                    self.searched = 0;
                    self.sum = 0;
                    *used += end;
                    // Without the information of the header the frames usually say it all.
                    let info = self.info.unwrap_or(Info { rate: 0, bits: 0 });
                    if let Some((rate, samples)) = decode(&input[..end], &info, pcm)? {
                        self.endless = 0;
                        return Ok(Some(Decoded { rate, samples, bytes: end }));
                    }
                }
                None if self.searched > MAX_FRAME => {
                    self.endless += 1;
                    *used += if self.endless < MAX_ENDLESS { 1 } else { self.searched };
                    self.endless %= MAX_ENDLESS;
                    self.searched = 0;
                    self.sum = 0;
                }
                None => return Ok(None),
            }
        }
    }

    /// Reads one header block; false when more input is needed.
    fn header(&mut self, input: &[u8], used: &mut usize) -> Result<bool, OutOfMemory> {
        let input = &input[*used..];
        if self.skip > 0 {
            let skipped = self.skip.min(input.len());
            *used += skipped;
            self.skip -= skipped;
            return Ok(self.skip == 0);
        }
        let Some(&[kind, a, b, c]) = input.first_chunk::<4>() else { return Ok(false) };
        if !self.started {
            // A station that was joined in the middle has no headers.
            self.started = [kind, a, b, c] == MAGIC;
            self.playing = !self.started;
            *used += if self.started { 4 } else { 0 };
            return Ok(true);
        }
        let length = usize::from(a) << 16 | usize::from(b) << 8 | usize::from(c);
        let known = matches!(kind & 0x7F, STREAM_INFO | COMMENTS) && length <= MAX_COMMENTS;
        if known {
            let Some(block) = input[4..].get(..length) else { return Ok(false) };
            if kind & 0x7F == STREAM_INFO {
                self.info = Info::new(block);
            } else {
                self.title = comments::song(block)?;
            }
        }
        *used += 4;
        self.skip = length;
        self.playing = kind & 0x80 != 0;
        Ok(true)
    }

    /// The end of the frame at the start of `input`: where its checksum is right and another
    /// frame begins.
    fn end(&mut self, input: &[u8]) -> Option<usize> {
        while self.searched + HEADER_MAX < input.len() {
            self.sum = checksum16(self.sum, input[self.searched]);
            self.searched += 1;
            // A frame together with its checksum has the checksum 0.
            let next = &input[self.searched..];
            if self.sum == 0 && self.searched > SUM && (may_start(next) || next.starts_with(&MAGIC))
            {
                return Some(self.searched);
            }
        }
        None
    }
}

/// Length of the longest frame header.
const HEADER_MAX: usize = 16;

/// Whether a frame header begins here, as far as the data tells.
fn may_start(data: &[u8]) -> bool {
    match data {
        [] => false,
        [first] => *first == 0xFF,
        [first, second, ..] if *first != 0xFF || second & 0xFE != 0xF8 => false,
        _ if data.len() < HEADER_MAX => true,
        _ => Header::read(&mut Bits::new(data)).is_some(),
    }
}

#[derive(Clone, Copy)]
enum Channels {
    Independent(u32),
    LeftSide,
    SideRight,
    MidSide,
}

struct Header {
    samples: usize,
    /// 0 is the one of the stream; the same for the bits.
    rate: u32,
    channels: Channels,
    bits: u32,
}

impl Header {
    fn read(bits: &mut Bits) -> Option<Self> {
        // Synchronisation and a bit that is always 0; the next one tells how frames are counted.
        if bits.take(15)? != 0x7FFC {
            return None;
        }
        bits.take(1)?;
        let (samples, rate) = (bits.take(4)?, bits.take(4)?);
        let channels = match bits.take(4)? {
            count @ 0..=7 => Channels::Independent(count + 1),
            8 => Channels::LeftSide,
            9 => Channels::SideRight,
            10 => Channels::MidSide,
            _ => return None,
        };
        let depth = *[0, 8, 12, u32::MAX, 16, 20, 24, 32].get(bits.take(3)? as usize)?;
        if depth == u32::MAX || bits.take(1)? != 0 {
            return None;
        }
        // The number of the frame or sample, as in UTF-8.
        let more = match (!bits.take(8)? << 24).leading_zeros() {
            0 => 0,
            ones @ 2..=7 => ones - 1,
            _ => return None,
        };
        for _ in 0..more {
            if bits.take(8)? >> 6 != 0b10 {
                return None;
            }
        }
        let samples = match samples {
            1 => 192,
            2..=5 => 144 << samples,
            6 => bits.take(8)? + 1,
            7 => bits.take(16)? + 1,
            8..=15 => 1 << samples,
            _ => return None,
        };
        let rate = match rate {
            0 => 0,
            code @ 1..=11 => [
                88_200, 176_400, 192_000, 8_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000,
                96_000,
            ][code as usize - 1],
            12 => bits.take(8)? * 1000,
            13 => bits.take(16)?,
            14 => bits.take(16)? * 10,
            _ => return None,
        };
        let length = bits.position / 8;
        let sum = bits.data[..length].iter().fold(0, |sum, &b| checksum8(sum, b));
        if bits.take(8)? != u32::from(sum) {
            return None;
        }
        Some(Self { samples: samples as usize, rate, channels, bits: depth })
    }
}

/// Decodes a whole frame. Returns the rate and the samples of one channel; `None` when the frame
/// is damaged.
pub fn decode(frame: &[u8], info: &Info, pcm: &mut Vec<i16>) -> Result<Option<(u32, u32)>, Error> {
    if frame.iter().fold(0, |sum, &b| checksum16(sum, b)) != 0 {
        return Ok(None);
    }
    let mut bits = Bits::new(frame);
    let Some(header) = Header::read(&mut bits) else { return Ok(None) };
    let rate = if header.rate == 0 { info.rate } else { header.rate };
    let depth = if header.bits == 0 { info.bits } else { header.bits };
    if !(4..=24).contains(&depth) {
        return Err(Error::Unsupported);
    }
    // Mono becomes both channels.
    let mono = matches!(header.channels, Channels::Independent(1));
    let mut first = zeros(header.samples)?;
    let mut second = zeros(if mono { 0 } else { header.samples })?;
    if channels(&mut bits, &header, depth, &mut first, &mut second).is_none() {
        return Ok(None);
    }
    let right = if mono { &first } else { &second };
    let to_16 = |sample: i32| {
        if depth > 16 { (sample >> (depth - 16)) as i16 } else { (sample << (16 - depth)) as i16 }
    };
    reserve(pcm, 2 * header.samples)?;
    pcm.extend(first.iter().zip(right).flat_map(|(&l, &r)| [to_16(l), to_16(r)]));
    Ok(Some((rate, header.samples as u32)))
}

/// Left and right; mono has only `a`, and of more channels the first two are the front.
fn channels(
    bits: &mut Bits,
    header: &Header,
    depth: u32,
    a: &mut [i32],
    b: &mut [i32],
) -> Option<()> {
    let (first, second) = match header.channels {
        Channels::Independent(1) => return channel(bits, a, depth),
        Channels::Independent(_) => (depth, depth),
        Channels::LeftSide | Channels::MidSide => (depth, depth + 1),
        Channels::SideRight => (depth + 1, depth),
    };
    channel(bits, a, first)?;
    channel(bits, b, second)?;
    for (a, b) in a.iter_mut().zip(b) {
        match header.channels {
            Channels::Independent(_) => break,
            Channels::LeftSide => *b = a.wrapping_sub(*b),
            Channels::SideRight => *a = a.wrapping_add(*b),
            Channels::MidSide => {
                // The lowest bit of the sum is that of the difference.
                let sum = a.wrapping_mul(2) | *b & 1;
                (*a, *b) = (sum.wrapping_add(*b) >> 1, sum.wrapping_sub(*b) >> 1);
            }
        }
    }
    Some(())
}

/// `out` holds zeros.
fn channel(bits: &mut Bits, out: &mut [i32], depth: u32) -> Option<()> {
    const FIXED: [&[i32]; 5] = [&[], &[1], &[2, -1], &[3, -3, 1], &[4, -6, 4, -1]];
    if bits.take(1)? != 0 {
        return None;
    }
    let kind = bits.take(6)?;
    let wasted = if bits.take(1)? != 0 { bits.zeros()? + 1 } else { 0 };
    let depth = depth.checked_sub(wasted).filter(|&depth| depth > 0)?;
    match kind {
        0 => out.fill(bits.signed(depth)?),
        1 => {
            for sample in out.iter_mut() {
                *sample = bits.signed(depth)?;
            }
        }
        8..=12 => {
            let factors = FIXED[kind as usize - 8];
            warm_up(bits, out, factors.len(), depth)?;
            residual(bits, out, factors.len())?;
            predict(out, factors, 0);
        }
        32..=63 => {
            let order = kind as usize - 31;
            warm_up(bits, out, order, depth)?;
            let precision = bits.take(4)? + 1;
            let shift = bits.signed(5)?;
            if precision == 16 || shift < 0 {
                return None;
            }
            let mut factors = [0; 32];
            for factor in &mut factors[..order] {
                *factor = bits.signed(precision)?;
            }
            residual(bits, out, order)?;
            predict(out, &factors[..order], shift as u32);
        }
        _ => return None,
    }
    if wasted > 0 {
        out.iter_mut().for_each(|sample| *sample <<= wasted);
    }
    Some(())
}

fn warm_up(bits: &mut Bits, out: &mut [i32], order: usize, depth: u32) -> Option<()> {
    for sample in out.get_mut(..order)? {
        *sample = bits.signed(depth)?;
    }
    Some(())
}

/// The differences from the prediction, behind the first `order` samples.
fn residual(bits: &mut Bits, out: &mut [i32], order: usize) -> Option<()> {
    let parameter_bits = match bits.take(2)? {
        0 => 4,
        1 => 5,
        _ => return None,
    };
    let partitions = 1 << bits.take(4)?;
    let length = out.len() / partitions;
    if !out.len().is_multiple_of(partitions) || length < order {
        return None;
    }
    let mut start = order;
    for end in (1..=partitions).map(|partition| partition * length) {
        let part = out.get_mut(start..end)?;
        start = end;
        let parameter = bits.take(parameter_bits)?;
        if parameter == (1 << parameter_bits) - 1 {
            let width = bits.take(5)?;
            for value in part {
                *value = if width == 0 { 0 } else { bits.signed(width)? };
            }
            continue;
        }
        for value in part {
            let high = bits.zeros()?;
            let folded = high.wrapping_shl(parameter) | bits.take(parameter)?;
            // 0, -1, 1, -2, 2 ...
            *value = (folded >> 1) as i32 ^ -((folded & 1) as i32);
        }
    }
    Some(())
}

fn predict(out: &mut [i32], factors: &[i32], shift: u32) {
    for at in factors.len()..out.len() {
        let (past, rest) = out.split_at_mut(at);
        let sum: i64 = past
            .iter()
            .rev()
            .zip(factors)
            .map(|(&sample, &factor)| i64::from(sample) * i64::from(factor))
            .sum();
        rest[0] = rest[0].wrapping_add((sum >> shift) as i32);
    }
}

struct Bits<'a> {
    data: &'a [u8],
    /// In bits.
    position: usize,
}

impl<'a> Bits<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// The next 32 bits at least, at the top; zeros behind the end.
    fn look(&self) -> u64 {
        let rest = self.data.get(self.position / 8..).unwrap_or_default();
        let bytes = rest.first_chunk::<8>().copied().unwrap_or_else(|| {
            let mut bytes = [0; 8];
            bytes.iter_mut().zip(rest).for_each(|(to, &from)| *to = from);
            bytes
        });
        u64::from_be_bytes(bytes) << (self.position % 8)
    }

    /// Up to 32 bits.
    fn take(&mut self, count: u32) -> Option<u32> {
        if count == 0 {
            return Some(0);
        }
        let value = (self.look() >> (64 - count)) as u32;
        self.position += count as usize;
        (self.position <= 8 * self.data.len()).then_some(value)
    }

    fn signed(&mut self, count: u32) -> Option<i32> {
        let value = self.take(count)?;
        Some((value << (32 - count)) as i32 >> (32 - count))
    }

    /// Counts the zeros in front of the next one and passes over it.
    fn zeros(&mut self) -> Option<u32> {
        let mut count = 0;
        loop {
            let zeros = self.look().leading_zeros().min(32);
            count += zeros;
            self.position += zeros as usize;
            if self.position >= 8 * self.data.len() {
                return None;
            }
            if zeros < 32 {
                self.position += 1;
                return Some(count);
            }
        }
    }
}

fn checksum8(sum: u8, byte: u8) -> u8 {
    const TABLE: [u8; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut sum, mut bit) = (i as u8, 0);
            while bit < 8 {
                sum = sum << 1 ^ if sum >> 7 != 0 { 0x07 } else { 0 };
                bit += 1;
            }
            table[i] = sum;
            i += 1;
        }
        table
    };
    TABLE[usize::from(sum ^ byte)]
}

fn checksum16(sum: u16, byte: u8) -> u16 {
    const TABLE: [u16; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut sum, mut bit) = ((i as u16) << 8, 0);
            while bit < 8 {
                sum = sum << 1 ^ if sum >> 15 != 0 { 0x8005 } else { 0 };
                bit += 1;
            }
            table[i] = sum;
            i += 1;
        }
        table
    };
    sum << 8 ^ TABLE[usize::from((sum >> 8) as u8 ^ byte)]
}

#[cfg(test)]
mod tests {
    use super::*;

    const TONE: &[u8] = include_bytes!("../tests/tones/stereo.flac");

    /// The first frame of the file.
    fn frame() -> Vec<u8> {
        let start = (0..TONE.len())
            .find(|&at| TONE.len() - at >= HEADER_MAX && may_start(&TONE[at..]))
            .expect("frame");
        let end = Reader::default().end(&TONE[start..]).expect("end");
        TONE[start..start + end].to_vec()
    }

    #[test]
    fn a_frame_says_everything() {
        let info = Info { rate: 0, bits: 0 };
        let mut pcm = Vec::new();
        let (rate, samples) = decode(&frame(), &info, &mut pcm).expect("supported").expect("good");
        assert_eq!((rate, 2 * samples as usize), (44_100, pcm.len()));
        let mut damaged = frame();
        damaged[20] ^= 1;
        assert_eq!(decode(&damaged, &info, &mut pcm), Ok(None));
    }

    /// Behind a checksum that is right, anything may follow.
    #[test]
    fn nonsense_with_a_right_checksum_is_survived() {
        let info = Info { rate: 44_100, bits: 16 };
        let good = frame();
        let mut state = 1u32;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize
        };
        let mut decoded = 0;
        for _ in 0..3_000 {
            let mut frame = good.clone();
            for _ in 0..=random() % 4 {
                // The first bytes choose the prediction and are the most interesting.
                let range = if random() % 2 == 0 { 40 } else { good.len() - SUM - 6 };
                frame[6 + random() % range] = random() as u8;
            }
            frame.truncate(good.len() - SUM);
            let sum = frame.iter().fold(0, |sum, &b| checksum16(sum, b));
            frame.extend(sum.to_be_bytes());
            let mut pcm = Vec::new();
            decoded += usize::from(matches!(decode(&frame, &info, &mut pcm), Ok(Some(_))));
        }
        assert!(decoded > 100, "{decoded}");
    }
}
