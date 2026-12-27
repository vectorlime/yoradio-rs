//! Brings sound of any rate to `RATE` with a windowed sinc filter.

use alloc::vec::Vec;
use core::f32::consts::PI;

use yoradio_memory::{OutOfMemory, append, reserve, room};

use crate::RATE;

/// Input frames that make up one output frame; more for rates above `RATE`, so that the filter
/// stays as steep.
const TAPS: usize = 24;

#[derive(Default)]
pub struct Resampler {
    /// Of the input; 0 before the first sound.
    rate: u32,
    /// `RATE` / `rate` as a fraction in its lowest terms: `phases` / `step`.
    phases: usize,
    step: usize,
    taps: usize,
    /// `taps` factors for every phase.
    filter: Vec<f32>,
    /// Stereo input the next output still needs.
    input: Vec<i16>,
    phase: usize,
}

impl Resampler {
    /// Replaces `output` with the converted `input`; both are stereo.
    pub fn convert(
        &mut self,
        rate: u32,
        input: &[i16],
        output: &mut Vec<i16>,
    ) -> Result<(), OutOfMemory> {
        if rate != self.rate {
            self.start(rate)?;
        }
        output.clear();
        let most = (input.len() / self.step + 2) * self.phases;
        reserve(output, most)?;
        append(&mut self.input, input)?;
        let mut position = 0;
        while let Some(frames) = self.input.get(2 * position..2 * (position + self.taps)) {
            let factors = &self.filter[self.phase * self.taps..][..self.taps];
            let (mut left, mut right) = (0.0, 0.0);
            for (frame, factor) in frames.as_chunks::<2>().0.iter().zip(factors) {
                left += f32::from(frame[0]) * factor;
                right += f32::from(frame[1]) * factor;
            }
            // The conversion limits what the filter overshoots.
            output.extend([libm::roundf(left) as i16, libm::roundf(right) as i16]);
            self.phase += self.step;
            position += self.phase / self.phases;
            self.phase %= self.phases;
        }
        self.input.drain(..2 * position);
        Ok(())
    }

    fn start(&mut self, rate: u32) -> Result<(), OutOfMemory> {
        // Until everything is there.
        self.rate = 0;
        let divisor = common_divisor(rate, RATE);
        self.phases = (RATE / divisor) as usize;
        self.step = (rate / divisor) as usize;
        self.phase = 0;
        self.taps = TAPS * rate.div_ceil(RATE) as usize;
        let middle = self.taps / 2 - 1;
        // The first output frame lies on the first input frame.
        self.input.clear();
        reserve(&mut self.input, 2 * middle)?;
        self.input.resize(2 * middle, 0);
        // Nothing above half of the lower rate may remain.
        let cutoff = (RATE as f32 / rate as f32).min(1.0);
        self.filter = room(self.phases * self.taps)?;
        for phase in 0..self.phases {
            let offset = middle as f32 + phase as f32 / self.phases as f32;
            let half = (self.taps / 2) as f32;
            let factor = |tap| windowed_sinc(tap as f32 - offset, half, cutoff);
            let sum: f32 = (0..self.taps).map(factor).sum();
            self.filter.extend((0..self.taps).map(|tap| factor(tap) / sum));
        }
        self.rate = rate;
        Ok(())
    }
}

fn windowed_sinc(distance: f32, half: f32, cutoff: f32) -> f32 {
    // Hann
    let window = 0.5 + 0.5 * libm::cosf(PI * (distance / half).clamp(-1.0, 1.0));
    let x = PI * distance * cutoff;
    if x == 0.0 { window } else { window * libm::sinf(x) / x }
}

const fn common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { common_divisor(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: f32 = 20_000.0;

    /// One second of a tone on the left; the right channel is its opposite.
    fn tone(rate: u32, hz: u32) -> Vec<i16> {
        (0..rate)
            .flat_map(|i| {
                let sample = (LOUD * libm::sinf(turn(i, hz, rate))) as i16;
                [sample, -sample]
            })
            .collect()
    }

    fn turn(i: u32, hz: u32, rate: u32) -> f32 {
        2.0 * PI * (u64::from(i) * u64::from(hz) % u64::from(rate)) as f32 / rate as f32
    }

    /// Converts in pieces, as the sound arrives.
    fn convert(rate: u32, input: &[i16]) -> Vec<i16> {
        let (mut resampler, mut all, mut output) = (Resampler::default(), Vec::new(), Vec::new());
        for piece in input.chunks(2 * 1152) {
            assert_eq!(resampler.convert(rate, piece, &mut output), Ok(()));
            all.append(&mut output);
        }
        all
    }

    #[test]
    fn a_tone_stays_the_same() {
        for rate in
            [8_000, 11_025, 16_000, 22_050, 24_000, 32_000, 44_100, 96_000, 176_400, 192_000]
        {
            let output = convert(rate, &tone(rate, 1_000));
            let frames = output.len() / 2;
            // Half of the filter is still waiting for input.
            assert!(frames.abs_diff(RATE as usize) < 100, "{rate}: {frames} frames");
            for (i, frame) in output.as_chunks::<2>().0.iter().enumerate().skip(200) {
                let expected = LOUD * libm::sinf(turn(i as u32, 1_000, RATE));
                let difference = (f32::from(frame[0]) - expected).abs();
                assert!(difference < LOUD / 100.0, "{rate}: frame {i} differs by {difference}");
                assert!((frame[0] + frame[1]).abs() <= 1);
            }
        }
    }

    #[test]
    fn what_the_lower_rate_cannot_carry_disappears() {
        let output = convert(96_000, &tone(96_000, 35_000));
        let peak = output.iter().skip(400).map(|s| s.unsigned_abs()).max();
        assert!(peak.is_some_and(|peak| f32::from(peak) < LOUD / 200.0), "{peak:?}");
    }

    #[test]
    fn full_scale_does_not_wrap() {
        let square: Vec<i16> =
            (0..4_000).map(|i| if i / 1_000 % 2 == 0 { i16::MAX } else { i16::MIN }).collect();
        let output = convert(44_100, &square);
        // A wrapped sample would have the wrong sign in the middle of a half wave.
        let middle = output.iter().skip(2 * 800).take(2 * 20);
        assert!(middle.clone().all(|&s| s.unsigned_abs() > 30_000));
        assert!(middle.clone().all(|&s| s > 0) || middle.clone().all(|&s| s < 0));
    }
}
