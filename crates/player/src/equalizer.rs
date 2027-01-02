//! Makes some frequencies louder or quieter.

use alloc::vec::Vec;

use libm::{cosf, powf, sinf};
use yoradio_memory::{OutOfMemory, room};
use yoradio_ui::sound::{FREQUENCIES, Gains};

use crate::RATE;

/// The bands are two octaves apart; with this width they meet in the middle.
const Q: f32 = 0.7;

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
}

/// The filter of a band that is not 0 dB, and what it remembers of both channels.
type Band = Option<(Filter, [[f32; 2]; 2])>;

#[derive(Default)]
pub struct Equalizer {
    gains: Gains,
    bands: [Band; FREQUENCIES.len()],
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
    }

    /// Stereo samples; the result has the same scale. What gets too loud is left to the leveler:
    /// making room here would make all other frequencies quieter when one is raised.
    pub fn apply(&mut self, samples: &[i16]) -> Result<Vec<f32>, OutOfMemory> {
        let mut output = room(samples.len())?;
        for frame in samples.as_chunks::<2>().0 {
            for (channel, &sample) in frame.iter().enumerate() {
                let mut x = f32::from(sample);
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
    use libm::log10f;
    use yoradio_ui::sound::MAX_GAIN;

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
            for gain in [-MAX_GAIN, MAX_GAIN] {
                let change = decibels(Gains::default().with(band, gain), f32::from(frequency));
                assert!((change - f32::from(gain)).abs() < 0.5, "{frequency} Hz: {change}");
            }
        }
    }

    #[test]
    fn other_frequencies_stay() {
        for gain in [-MAX_GAIN, MAX_GAIN] {
            for (band, far) in [(0, 4000.0), (4, 1000.0)] {
                let change = decibels(Gains::default().with(band, gain), far);
                assert!(change.abs() < 0.2, "band {band} at {far} Hz: {change}");
            }
        }
    }

    #[test]
    fn a_slider_that_goes_down_makes_nothing_louder() {
        for frequency in [60.0, 1000.0, 3000.0, 5000.0, 7000.0, 14_000.0] {
            let mut before = f32::MAX;
            for gain in [MAX_GAIN, 6, 0, -6, -MAX_GAIN] {
                let now = decibels(Gains::default().with(4, gain), frequency);
                assert!(now < before + 0.01, "{gain} dB at {frequency} Hz: {before} to {now}");
                before = now;
            }
        }
    }
}
