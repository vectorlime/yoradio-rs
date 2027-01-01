//! Makes some frequencies louder or quieter.

use alloc::vec::Vec;

use libm::{cosf, log10f, powf, sinf};
use yoradio_memory::{OutOfMemory, room};
use yoradio_ui::sound::{FREQUENCIES, Gains};

use crate::RATE;

/// The bands are two octaves apart; with this width they meet in the middle.
const Q: f32 = 0.7;
/// How fast the overall level follows a change, per frame: within some 10 ms.
const FOLLOW: f32 = 0.002;
/// Where the loudest frequency is looked for: from 40 Hz in steps of a third of an octave.
const PROBES: i32 = 27;

/// A filter of the second order.
#[derive(Clone, Copy, Default)]
pub struct Filter {
    pub b: [f32; 3],
    pub a: [f32; 2],
}

fn angle(frequency: f32) -> f32 {
    core::f32::consts::TAU * frequency / RATE as f32
}

impl Filter {
    /// For one band: the peaking filter of the "Audio EQ Cookbook".
    fn new(frequency: u16, gain: i8) -> Self {
        let w = angle(f32::from(frequency));
        let amplitude = powf(10.0, f32::from(gain) / 40.0);
        let alpha = sinf(w) / (2.0 * Q);
        let whole = 1.0 + alpha / amplitude;
        let middle = -2.0 * cosf(w) / whole;
        Self {
            b: [(1.0 + alpha * amplitude) / whole, middle, (1.0 - alpha * amplitude) / whole],
            a: [middle, (1.0 - alpha / amplitude) / whole],
        }
    }

    pub fn run(&self, state: &mut [f32; 2], x: f32) -> f32 {
        let y = self.b[0] * x + state[0];
        state[0] = self.b[1] * x - self.a[0] * y + state[1];
        state[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    /// How much louder it makes a frequency, as power.
    fn power(&self, frequency: f32) -> f32 {
        let w = angle(frequency);
        let square = |[c0, c1, c2]: [f32; 3]| {
            let re = c0 + c1 * cosf(w) + c2 * cosf(2.0 * w);
            let im = c1 * sinf(w) + c2 * sinf(2.0 * w);
            re * re + im * im
        };
        square(self.b) / square([1.0, self.a[0], self.a[1]])
    }
}

/// The filter of a band that is not 0 dB, and what it remembers of both channels.
type Band = Option<(Filter, [[f32; 2]; 2])>;

pub struct Equalizer {
    gains: Gains,
    bands: [Band; FREQUENCIES.len()],
    /// Makes everything quieter, so that the loudest frequency still fits.
    room: f32,
    /// `room` on its way to a new value.
    level: f32,
}

impl Default for Equalizer {
    fn default() -> Self {
        Self { gains: Gains::default(), bands: [None; FREQUENCIES.len()], room: 1.0, level: 1.0 }
    }
}

impl Equalizer {
    /// Cheap when the gains are the same as before.
    pub fn set(&mut self, gains: Gains) {
        if gains == self.gains {
            return;
        }
        self.gains = gains;
        for ((band, gain), frequency) in self.bands.iter_mut().zip(gains.bands()).zip(FREQUENCIES) {
            let state = band.map(|(_, state)| state).unwrap_or_default();
            *band = (gain != 0).then(|| (Filter::new(frequency, gain), state));
        }
        let loudest = (0..PROBES)
            .map(|step| {
                let frequency = 40.0 * powf(2.0, step as f32 / 3.0);
                self.bands.iter().flatten().map(|(filter, _)| filter.power(frequency)).product()
            })
            .fold(1.0, f32::max);
        self.room = powf(10.0, -log10f(loudest) / 2.0);
    }

    /// Stereo samples; the result has the same scale.
    pub fn apply(&mut self, samples: &[i16]) -> Result<Vec<f32>, OutOfMemory> {
        let mut output = room(samples.len())?;
        for frame in samples.as_chunks::<2>().0 {
            self.level += (self.room - self.level) * FOLLOW;
            for (channel, &sample) in frame.iter().enumerate() {
                let mut x = f32::from(sample) * self.level;
                for (filter, states) in self.bands.iter_mut().flatten() {
                    x = filter.run(&mut states[channel], x);
                }
                output.push(x);
            }
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use yoradio_ui::sound::{MAX_GAIN, Preset};

    use super::*;

    /// The loudness of a tone that has passed the equalizer, compared with the tone.
    fn decibels(gains: Gains, frequency: f32) -> f32 {
        let mut equalizer = Equalizer::default();
        equalizer.set(gains);
        let tone: Vec<i16> = (0..RATE)
            .flat_map(|i| [(sinf(angle(frequency) * i as f32) * 32_000.0) as i16; 2])
            .collect();
        let output = equalizer.apply(&tone).expect("memory");
        // The second half: the filters have settled.
        let power = |samples: &mut dyn Iterator<Item = f32>| samples.map(|s| s * s).sum::<f32>();
        let half = tone.len() / 2;
        let before = power(&mut tone[half..].iter().map(|&s| f32::from(s)));
        let after = power(&mut output[half..].iter().copied());
        assert!(output[half..].iter().all(|s| s.abs() < 32_768.0 * 1.02));
        10.0 * log10f(after / before)
    }

    #[test]
    fn without_gains_nothing_changes() {
        let samples = [1, -2, i16::MAX, i16::MIN];
        let output = Equalizer::default().apply(&samples);
        assert_eq!(output, Ok(samples.map(f32::from).to_vec()));
    }

    #[test]
    fn each_band_changes_its_frequencies() {
        for (band, frequency) in FREQUENCIES.into_iter().enumerate() {
            let quieter = decibels(Gains::default().with(band, -MAX_GAIN), f32::from(frequency));
            assert!((quieter + f32::from(MAX_GAIN)).abs() < 0.5, "{frequency} Hz: {quieter}");
        }
        let far = decibels(Gains::default().with(0, -MAX_GAIN), 4000.0);
        assert!(far.abs() < 0.2, "{far}");
    }

    #[test]
    fn nothing_gets_too_loud() {
        let all = Gains::new([MAX_GAIN; FREQUENCIES.len()]);
        for gains in Preset::ALL.map(Preset::gains).into_iter().chain([all]) {
            for frequency in [40.0, 60.0, 120.0, 250.0, 1000.0, 2500.0, 4000.0, 14_000.0] {
                let louder = decibels(gains, frequency);
                assert!(louder < 0.2, "{gains:?} at {frequency} Hz: {louder}");
            }
        }
    }
}
