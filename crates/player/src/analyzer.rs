//! Measures how loud the sound is, as a whole and by frequency.

use alloc::vec::Vec;
use core::{array, f32::consts::TAU};

use libm::{cosf, log10f, powf, sinf};
use yoradio_ui::sound::{BARS, Levels};

use crate::RATE;

/// Frames that are looked at together: 43 ms.
const SIZE: usize = 2048;
const FULL: f32 = 32_768.0;
/// The bars cover the frequencies between these, in equal steps for the ear.
const LOWEST: f32 = 45.0;
const HIGHEST: f32 = 16_000.0;
/// What the bars show, in decibels below the loudest possible sound.
const SPECTRUM_RANGE: (f32, f32) = (-54.0, -8.0);
const LEVEL_RANGE: (f32, f32) = (-42.0, 0.0);

type Complex = (f32, f32);

pub struct Analyzer {
    /// The left channel is the real part, the right one the imaginary part.
    frames: Vec<Complex>,
    /// Lets the frames begin and end softly.
    window: Vec<f32>,
    /// The turns of the Fourier transform.
    turns: Vec<Complex>,
    /// The borders between the bars.
    borders: [f32; BARS + 1],
}

impl Default for Analyzer {
    fn default() -> Self {
        let turn = |i: usize| TAU * i as f32 / SIZE as f32;
        let step = |i: usize| powf(HIGHEST / LOWEST, i as f32 / BARS as f32);
        Self {
            frames: Vec::with_capacity(SIZE),
            window: (0..SIZE).map(|i| 0.5 - 0.5 * cosf(turn(i))).collect(),
            turns: (0..SIZE / 2).map(|i| (cosf(turn(i)), -sinf(turn(i)))).collect(),
            borders: array::from_fn(|i| LOWEST * step(i) * SIZE as f32 / RATE as f32),
        }
    }
}

/// 0 at the lower end of the range and below, 255 at the upper one; `power` 1.0 is 0 dB.
fn scale(power: f32, (low, high): (f32, f32)) -> u8 {
    let decibels = 10.0 * log10f(power.max(1e-12));
    // The conversion limits it to 0..=255.
    ((decibels - low) / (high - low) * 255.0) as u8
}

impl Analyzer {
    /// Takes the next stereo samples; returns the levels whenever there are enough of them.
    pub fn push(&mut self, samples: &[f32]) -> Option<Levels> {
        let mut levels = None;
        for &[left, right] in samples.as_chunks::<2>().0 {
            self.frames.push((left / FULL, right / FULL));
            if self.frames.len() == SIZE {
                levels = Some(self.measure());
                self.frames.clear();
            }
        }
        levels
    }

    fn measure(&mut self) -> Levels {
        let peak = |channel: fn(&Complex) -> f32| {
            let peak = self.frames.iter().map(|frame| channel(frame).abs()).fold(0.0, f32::max);
            scale(peak * peak, LEVEL_RANGE)
        };
        let (left, right) = (peak(|frame| frame.0), peak(|frame| frame.1));
        for (frame, factor) in self.frames.iter_mut().zip(&self.window) {
            *frame = (frame.0 * factor, frame.1 * factor);
        }
        transform(&mut self.frames, &self.turns);
        let spectrum = array::from_fn(|bar| {
            scale(self.power(self.borders[bar], self.borders[bar + 1]), SPECTRUM_RANGE)
        });
        Levels { spectrum, left, right }
    }

    /// The power between two places of the spectrum. The lowest bars are narrower than the
    /// distance of two frequencies there and get their share of them.
    fn power(&self, from: f32, to: f32) -> f32 {
        let (first, last) = ((from + 0.5) as usize, (to + 0.5) as usize);
        let sum: f32 = (first..=last)
            .map(|k| {
                let middle = k as f32;
                let share = to.min(middle + 0.5) - from.max(middle - 0.5);
                // The sum of both channels: they cannot cancel each other out.
                let square = |(re, im): Complex| re * re + im * im;
                let both = square(self.frames[k]) + square(self.frames[SIZE - k]);
                both / 2.0 * share.max(0.0)
            })
            .sum();
        // A tone of full scale in both channels gives 1.0: the window lets half of the
        // amplitude through and spreads it over its neighbours.
        sum * 16.0 / 3.0 / (SIZE * SIZE) as f32
    }
}

/// The Fourier transform (Cooley and Tukey, in place).
fn transform(values: &mut [Complex], turns: &[Complex]) {
    let bits = values.len().trailing_zeros();
    for i in 0..values.len() {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            values.swap(i, j);
        }
    }
    let mut half = 1;
    while half < values.len() {
        let step = turns.len() / half;
        for block in values.chunks_exact_mut(2 * half) {
            let (low, high) = block.split_at_mut(half);
            for ((a, b), &(re, im)) in low.iter_mut().zip(high).zip(turns.iter().step_by(step)) {
                let turned = (b.0 * re - b.1 * im, b.0 * im + b.1 * re);
                let sum = (a.0 + turned.0, a.1 + turned.1);
                *b = (a.0 - turned.0, a.1 - turned.1);
                *a = sum;
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f32, (left, right): (f32, f32)) -> Levels {
        let samples: Vec<f32> = (0..SIZE)
            .flat_map(|i| {
                let value = sinf(TAU * frequency * i as f32 / RATE as f32) * FULL;
                [value * left, value * right]
            })
            .collect();
        let mut analyzer = Analyzer::default();
        assert_eq!(analyzer.push(&samples[..100]), None);
        analyzer.push(&samples[100..]).unwrap_or_default()
    }

    fn loudest(levels: &Levels) -> Option<usize> {
        (0..BARS).max_by_key(|&bar| levels.spectrum[bar])
    }

    #[test]
    fn a_tone_is_in_its_bar() {
        for bar in [6, 12, 18, 23] {
            let frequency = LOWEST * powf(HIGHEST / LOWEST, (bar as f32 + 0.5) / BARS as f32);
            let levels = tone(frequency, (0.5, 0.5));
            assert_eq!(loudest(&levels), Some(bar), "{levels:?}");
            // -6 dB is above the range of the bars.
            assert_eq!(levels.spectrum[bar], 255);
        }
    }

    #[test]
    fn channels_do_not_cancel_each_other_out() {
        let opposite = tone(1000.0, (0.1, -0.1));
        assert_eq!(opposite.spectrum, tone(1000.0, (0.1, 0.1)).spectrum);
        let left = tone(1000.0, (0.1, 0.0));
        assert!(left.left > 100 && left.right == 0, "{left:?}");
    }

    #[test]
    fn the_scale_is_in_decibels() {
        assert_eq!(scale(0.0, LEVEL_RANGE), 0);
        assert_eq!(scale(1.0, LEVEL_RANGE), 255);
        // Half of -42 dB.
        assert_eq!(scale(powf(10.0, -2.1), LEVEL_RANGE), 127);
        assert_eq!(tone(1000.0, (0.0, 0.0)), Levels::default());
    }
}
