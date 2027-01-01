//! The SBC encoder in the one form the radio offers: 48 kHz, joint stereo, 16 blocks of 8 subbands, bits
//! given out by loudness. Follows appendix B of the A2DP specification.

use alloc::{boxed::Box, vec::Vec};

use yoradio_memory::{OutOfMemory, boxed, room};

/// The most the radio asks for: 279 kbit/s. More takes time on the air that the station needs too.
pub const BITPOOL: u8 = 40;

const SUBBANDS: usize = 8;
const BLOCKS: usize = 16;
/// Stereo samples of a frame.
const FRAME: usize = SUBBANDS * BLOCKS;
/// A packet counts its frames with four bits.
const MAX_FRAMES: u16 = 15;
/// Samples the filter looks at.
const WINDOW: usize = 80;
const SYNC: u8 = 0x9C;
/// 48 kHz, 16 blocks, joint stereo, loudness, 8 subbands.
const FORMAT: u8 = 0b1111_1101;
const MAX_BITS: i32 = 16;

/// The filter of the specification for 8 subbands. The second half mirrors the first one.
const PROTOTYPE: [f32; WINDOW / 2 + 1] = [
    0.0,
    1.565_754e-4,
    3.432_564_3e-4,
    5.546_202e-4,
    8.239_195e-4,
    1.139_925_1e-3,
    1.476_401_7e-3,
    1.783_717_3e-3,
    2.011_825_4e-3,
    2.103_719_9e-3,
    1.994_545_5e-3,
    1.616_562_8e-3,
    9.021_545e-4,
    -1.788_053_6e-4,
    -1.649_731e-3,
    -3.497_174_5e-3,
    5.659_494_7e-3,
    8.029_412e-3,
    1.045_844_4e-2,
    1.274_723_4e-2,
    1.465_252_6e-2,
    1.590_456e-2,
    1.622_084_7e-2,
    1.531_841_1e-2,
    1.293_718_1e-2,
    8.857_575e-3,
    2.924_084_4e-3,
    -4.915_780_2e-3,
    -1.464_040_8e-2,
    -2.610_987_5e-2,
    -3.907_514e-2,
    -5.318_73e-2,
    6.799_894e-2,
    8.298_476e-2,
    9.757_539e-2,
    0.111_196_69,
    0.123_264_55,
    0.133_264_42,
    0.140_753_5,
    0.145_389_85,
    0.146_955_07,
];

/// The cosine of multiples of an eighth of a right angle.
const COSINES: [f32; 9] = [
    1.0,
    0.980_785_25,
    0.923_879_5,
    0.831_469_6,
    0.707_106_77,
    0.555_570_24,
    0.382_683_43,
    0.195_090_32,
    0.0,
];

/// How much louder a subband has to be to get the same number of bits.
const OFFSETS: [i32; SUBBANDS] = [-4, 0, 0, 0, 0, 0, 1, 2];

/// For each block and both sides the samples of the subbands.
type Spectrum = [[[f32; SUBBANDS]; 2]; BLOCKS];

/// The mirrored half; only the coefficients at which a new group of 16 begins change their sign.
const fn prototype(index: usize) -> f32 {
    if index <= WINDOW / 2 {
        PROTOTYPE[index]
    } else if (WINDOW - index) % 16 == 0 {
        -PROTOTYPE[WINDOW - index]
    } else {
        PROTOTYPE[WINDOW - index]
    }
}

const FILTER: [f32; WINDOW] = {
    let mut all = [0.0; WINDOW];
    let mut index = 0;
    while index < WINDOW {
        all[index] = prototype(index);
        index += 1;
    }
    all
};

/// The cosine of `step` times a sixteenth of half a turn.
const fn cosine(step: usize) -> f32 {
    match step % 32 {
        step @ 0..=8 => COSINES[step],
        step @ 9..=16 => -COSINES[16 - step],
        step @ 17..=24 => -COSINES[step - 16],
        step => COSINES[32 - step],
    }
}

const MATRIX: [[f32; 2 * SUBBANDS]; SUBBANDS] = {
    let mut all = [[0.0; 2 * SUBBANDS]; SUBBANDS];
    let mut band = 0;
    while band < SUBBANDS {
        let mut k = 0;
        while k < 2 * SUBBANDS {
            // (2 * band + 1) * (k - 4), moved by whole turns so that it is never negative.
            all[band][k] = cosine((2 * band + 1) * (k + 28));
            k += 1;
        }
        band += 1;
    }
    all
};

struct Encoder {
    /// Gathers the next frame.
    samples: [[f32; FRAME]; 2],
    /// The last samples of both sides, the newest first.
    windows: [[f32; WINDOW]; 2],
    spectrum: Spectrum,
}

impl Encoder {
    const fn new() -> Self {
        Self {
            samples: [[0.0; FRAME]; 2],
            windows: [[0.0; WINDOW]; 2],
            spectrum: [[[0.0; SUBBANDS]; 2]; BLOCKS],
        }
    }

    /// Appends one frame.
    fn encode(&mut self, bitpool: u8, out: &mut Vec<u8>) {
        for (side, (samples, window)) in self.samples.iter().zip(&mut self.windows).enumerate() {
            for (samples, block) in samples.as_chunks().0.iter().zip(&mut self.spectrum) {
                analyze(samples, window, &mut block[side]);
            }
        }
        let (joined, scales) = join(&mut self.spectrum);
        let bits = give_out(&scales, i32::from(bitpool));

        let start = out.len();
        out.extend([SYNC, FORMAT, bitpool, 0]);
        let mut writer = Writer { out, rest: 0, count: 0 };
        writer.write(u32::from(joined), 8);
        for &scale in scales.as_flattened() {
            writer.write(scale, 4);
        }
        for block in &self.spectrum {
            let samples = block.as_flattened().iter();
            let shape = scales.as_flattened().iter().zip(bits.as_flattened());
            for (&sample, (&scale, &bits)) in samples.zip(shape) {
                if bits > 0 {
                    writer.write(quantize(sample, scale, bits), bits);
                }
            }
        }
        writer.finish();
        // Format, bitpool, and the nine bytes with the joined subbands and the scales.
        let checked = out[start + 1..start + 3].iter().chain(&out[start + 4..start + 13]);
        out[start + 3] = checksum(checked);
    }
}

/// Splits 8 samples into 8 subbands.
fn analyze(samples: &[f32; SUBBANDS], window: &mut [f32; WINDOW], block: &mut [f32; SUBBANDS]) {
    window.copy_within(..WINDOW - SUBBANDS, SUBBANDS);
    for (place, &sample) in window.iter_mut().zip(samples.iter().rev()) {
        *place = sample;
    }
    let mut sums = [0.0; 2 * SUBBANDS];
    for (samples, filter) in window.as_chunks().0.iter().zip(FILTER.as_chunks().0) {
        let (samples, filter): (&[f32; 2 * SUBBANDS], &[f32; 2 * SUBBANDS]) = (samples, filter);
        for ((sum, sample), factor) in sums.iter_mut().zip(samples).zip(filter) {
            *sum += sample * factor;
        }
    }
    for (value, row) in block.iter_mut().zip(&MATRIX) {
        *value = sums.iter().zip(row).map(|(sum, factor)| sum * factor).sum();
    }
}

/// The smallest scale for these values: they are below two to the power of the scale and one.
fn scale(values: impl Iterator<Item = f32>) -> u32 {
    let loudest = values.fold(0.0, |loudest: f32, value| loudest.max(value.abs()));
    // The cast rounds down and cuts off; 15 is the largest scale there is.
    (loudest as u32).checked_ilog2().unwrap_or(0).min(15)
}

/// Replaces the sides of a subband by their middle and their difference where that takes fewer
/// bits. Returns the mask of these subbands, the first one in the highest bit, and the scales.
fn join(spectrum: &mut Spectrum) -> (u8, [[u32; SUBBANDS]; 2]) {
    let (mut joined, mut scales) = (0, [[0; SUBBANDS]; 2]);
    for band in 0..SUBBANDS {
        let pairs = || spectrum.iter().map(|[l, r]| (l[band], r[band]));
        let apart = [scale(pairs().map(|(l, _)| l)), scale(pairs().map(|(_, r)| r))];
        let together = [
            scale(pairs().map(|(l, r)| f32::midpoint(l, r))),
            scale(pairs().map(|(l, r)| (l - r) / 2.0)),
        ];
        // The last subband is never joined.
        let is_better = together.iter().sum::<u32>() < apart.iter().sum();
        let chosen = if band < SUBBANDS - 1 && is_better {
            joined |= 0x80 >> band;
            for [l, r] in spectrum.iter_mut() {
                let (middle, side) = (f32::midpoint(l[band], r[band]), (l[band] - r[band]) / 2.0);
                (l[band], r[band]) = (middle, side);
            }
            together
        } else {
            apart
        };
        for (scales, chosen) in scales.iter_mut().zip(chosen) {
            scales[band] = chosen;
        }
    }
    (joined, scales)
}

/// How many bits each subband gets. The speaker calculates the same from the scales.
fn give_out(scales: &[[u32; SUBBANDS]; 2], bitpool: i32) -> [[u32; SUBBANDS]; 2] {
    let need = scales.map(|scales| {
        let mut need = [0; SUBBANDS];
        for ((need, scale), offset) in need.iter_mut().zip(scales).zip(OFFSETS) {
            let loudness = scale as i32 - offset;
            *need = match scale {
                0 => -5,
                _ if loudness > 0 => loudness / 2,
                _ => loudness,
            };
        }
        need
    });
    // Lowers the water level until the bits above it are used up.
    let mut level = need.as_flattened().iter().fold(0, |most, &need| most.max(need)) + 1;
    let (mut count, mut slice) = (0, 0);
    loop {
        level -= 1;
        count += slice;
        slice = need.as_flattened().iter().fold(0, |sum, &need| {
            sum + match need - level {
                1 => 2,
                2..MAX_BITS => 1,
                _ => 0,
            }
        });
        if count + slice >= bitpool {
            break;
        }
    }
    if count + slice == bitpool {
        count += slice;
        level -= 1;
    }
    let mut bits = need.map(|need| {
        need.map(|need| if need < level + 2 { 0 } else { (need - level).min(MAX_BITS) })
    });
    // What is left goes to the low subbands first, the left side before the right one.
    let places = || (0..SUBBANDS).flat_map(|band| [(0, band), (1, band)]);
    for (side, band) in places() {
        let bits = &mut bits[side][band];
        if count < bitpool && (2..MAX_BITS).contains(bits) {
            *bits += 1;
            count += 1;
        } else if need[side][band] == level + 1 && bitpool > count + 1 {
            *bits = 2;
            count += 2;
        }
    }
    for (side, band) in places() {
        let bits = &mut bits[side][band];
        if count < bitpool && *bits < MAX_BITS {
            *bits += 1;
            count += 1;
        }
    }
    bits.map(|bits| bits.map(i32::cast_unsigned))
}

fn quantize(sample: f32, scale: u32, bits: u32) -> u32 {
    let steps = ((1u32 << bits) - 1) as f32;
    let range = (2u32 << scale) as f32;
    // The cast cuts off what is louder than the largest scale.
    (((sample / range + 1.0) * steps / 2.0) as u32).min((1 << bits) - 1)
}

fn checksum<'a>(bytes: impl Iterator<Item = &'a u8>) -> u8 {
    bytes.fold(0x0F, |crc, &byte| {
        (0..8).fold(crc ^ byte, |crc, _| if crc & 0x80 == 0 { crc << 1 } else { (crc << 1) ^ 0x1D })
    })
}

/// Packs numbers of a few bits, the highest bit first.
struct Writer<'a> {
    out: &'a mut Vec<u8>,
    rest: u32,
    count: u32,
}

impl Writer<'_> {
    fn write(&mut self, value: u32, bits: u32) {
        self.rest = self.rest << bits | value;
        self.count += bits;
        while self.count >= 8 {
            self.count -= 8;
            self.out.push((self.rest >> self.count) as u8);
        }
    }

    fn finish(self) {
        if self.count > 0 {
            self.out.push((self.rest << (8 - self.count)) as u8);
        }
    }
}

/// Turns the sound into packets for the speaker.
pub struct Packer {
    encoder: Box<[Encoder; 1]>,
    bitpool: u8,
    /// Stereo samples that the encoder has gathered.
    filled: usize,
    packet: Vec<u8>,
    frames: u16,
    max_frames: u16,
}

impl Packer {
    /// Stereo samples of a frame.
    pub const FRAME: u32 = FRAME as u32;

    /// The bytes of a frame: header, scales and joined subbands, samples.
    fn length(bitpool: u8) -> usize {
        4 + 8 + (SUBBANDS + BLOCKS * usize::from(bitpool)).div_ceil(8)
    }

    /// Packets have at most `bytes`.
    pub fn new(bitpool: u8, bytes: u16) -> Result<Self, OutOfMemory> {
        let length = Self::length(bitpool);
        let fitting = u16::try_from(usize::from(bytes) / length).unwrap_or(MAX_FRAMES);
        let max_frames = fitting.clamp(1, MAX_FRAMES);
        Ok(Self {
            encoder: boxed(Encoder::new())?,
            bitpool,
            filled: 0,
            packet: room(length * usize::from(max_frames))?,
            frames: 0,
            max_frames,
        })
    }

    /// Takes stereo samples of 32 bits from the front of `samples`. Returns a packet and the number
    /// of its frames when one is full; to be called until there is none.
    pub fn next(&mut self, samples: &mut &[i32]) -> Option<(&[u8], u16)> {
        if self.frames == self.max_frames {
            self.packet.clear();
            self.frames = 0;
        }
        let [encoder] = &mut *self.encoder;
        while let Some((&[left, right], rest)) = samples.split_first_chunk() {
            *samples = rest;
            for (side, sample) in encoder.samples.iter_mut().zip([left, right]) {
                // The encoder has the scale of 16 bits.
                side[self.filled] = sample as f32 / 65_536.0;
            }
            self.filled += 1;
            if self.filled < FRAME {
                continue;
            }
            self.filled = 0;
            encoder.encode(self.bitpool, &mut self.packet);
            self.frames += 1;
            if self.frames == self.max_frames {
                return Some((&self.packet, self.frames));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes triangles, a different one on each side, in pieces as the player makes them.
    fn packets(bitpool: u8, bytes: u16, frames: i32) -> Vec<Vec<u8>> {
        let triangle = |at: i32, length: i32| ((at % length) * 2 - length).abs() * 2 - length;
        let samples: Vec<i32> = (0..frames * FRAME as i32)
            .flat_map(|at| [triangle(at, 100) << 21, triangle(at, 37) << 20])
            .collect();
        let (mut packer, mut all) = (Packer::new(bitpool, bytes), Vec::new());
        for mut piece in samples.chunks(2400) {
            while let Some((packet, count)) =
                packer.as_mut().ok().and_then(|packer| packer.next(&mut piece))
            {
                assert_eq!(packet.len(), usize::from(count) * Packer::length(bitpool));
                all.push(packet.to_vec());
            }
        }
        all
    }

    #[test]
    fn packets_are_as_large_as_they_may_be() {
        assert_eq!(Packer::length(BITPOOL), 93);
        let all = packets(BITPOOL, 672, 15);
        assert_eq!(all.iter().map(Vec::len).collect::<Vec<_>>(), [7 * 93, 7 * 93]);
        // The number of frames has four bits.
        assert_eq!(packets(2, u16::MAX, 15)[0].len(), 15 * 17);
    }

    #[test]
    fn every_bit_is_given_out() {
        for bitpool in 2..=BITPOOL {
            for scales in [[[0; SUBBANDS]; 2], [[15; SUBBANDS]; 2], [[9, 3, 7, 0, 1, 2, 5, 4]; 2]] {
                let bits = give_out(&scales, i32::from(bitpool));
                let sum: u32 = bits.as_flattened().iter().sum();
                // A single bit that is left cannot be used: the smallest number has two.
                assert!((u32::from(bitpool) - 1..=u32::from(bitpool)).contains(&sum), "{sum}");
            }
        }
    }

    /// This very stream was decoded with ffmpeg and compared with the samples.
    #[test]
    fn the_stream_stays_the_same() {
        let all = packets(BITPOOL, 900, 180).concat();
        assert_eq!(all[..4], [SYNC, FORMAT, BITPOOL, all[3]]);
        let sum = all.iter().fold(0u32, |sum, &byte| sum.rotate_left(5) ^ u32::from(byte));
        assert_eq!((all.len(), sum), (180 * 93, 1_691_075_799));
    }
}
