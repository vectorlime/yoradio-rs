//! Plays all stations equally loud: measures each one and makes it louder or quieter. Also keeps
//! the peaks of every program within 16 bits, whatever the equalizer has raised.

use core::sync::atomic::{AtomicU32, Ordering};

use libm::{log10f, powf, roundf};

use crate::{Program, RATE, equalizer::Filter};

/// How loud every station gets, in LUFS, the unit of ITU-R BS.1770.
const TARGET: f32 = -16.0;
/// What most stations have: a new one is taken for such until it was measured.
const USUAL: f32 = -12.0;
/// The largest change, in decibels.
const MAX_CHANGE: f32 = 12.0;
/// What is quieter is a pause.
const SILENCE: f32 = -50.0;
/// Frames that are measured together: 400 ms.
const BLOCK: u32 = RATE / 10 * 4;
/// Blocks until the measurement of a new station counts fully: 4 seconds.
const SETTLED: f32 = 10.0;
/// Blocks the average goes back: a minute, so that quiet songs stay quieter than loud ones.
const MEMORY: u16 = 150;
/// The weight of what is known from the last time, in blocks.
const KNOWN: u16 = 50;
/// Blocks after which the measurement is worth keeping: 30 seconds.
const WORTH_KEEPING: u16 = 75;
/// How fast the gain follows, per frame: within half a second.
const FOLLOW: f32 = 2.0 / RATE as f32;
/// How fast the sound gets louder again after a peak, per frame: within a tenth of a second.
const RECOVER: f32 = 10.0 / RATE as f32;
const FULL: f32 = 32_768.0;
/// The loudest sample that fits.
const PEAK: f32 = 32_767.0;

/// The "K" weighting of BS.1770 for 48 kHz: how sensitive the ear is to each frequency.
const WEIGHTING: [Filter; 2] = [
    Filter { b: [1.535_124_9, -2.691_696_2, 1.198_392_8], a: [-1.690_659_3, 0.732_480_8] },
    Filter { b: [1.0, -2.0, 1.0], a: [-1.990_047_5, 0.990_072_25] },
];

/// What is known of a program when it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    /// Files and the alarm keep their loudness.
    #[default]
    Untouched,
    NewStation,
    /// The loudness of the last time, in LUFS.
    KnownStation(i8),
}

impl Start {
    pub fn of(program: &Program, known: Option<i8>) -> Self {
        match program {
            Program::Station(_) => known.map_or(Self::NewStation, Self::KnownStation),
            Program::Track { .. } | Program::Alarm => Self::Untouched,
        }
    }

    /// The number that is handed from one task to the other.
    pub fn code(self) -> u32 {
        match self {
            Self::Untouched => 0,
            Self::NewStation => 1,
            Self::KnownStation(loudness) => 2 + u32::from(loudness.cast_unsigned()),
        }
    }

    pub fn from_code(code: u32) -> Self {
        match code {
            0 => Self::Untouched,
            1 => Self::NewStation,
            code => Self::KnownStation((code - 2).to_le_bytes()[0].cast_signed()),
        }
    }
}

/// The loudness of the current run on its way to another task. 0 stands for none.
#[derive(Default)]
pub struct Measured(AtomicU32);

impl Measured {
    pub fn set(&self, run: u32, loudness: i8) {
        let loudness = u32::from(loudness.min(-1).cast_unsigned());
        self.0.store(run << 8 | loudness, Ordering::Release);
    }

    /// Every measurement is given once; those of other runs never.
    pub fn take(&self, run: u32) -> Option<i8> {
        let value = self.0.swap(0, Ordering::AcqRel);
        let loudness = value.to_le_bytes()[0].cast_signed();
        (loudness != 0 && value >> 8 == run << 8 >> 8).then_some(loudness)
    }
}

/// The mean power of both channels together as LUFS, and back.
fn lufs(power: f32) -> f32 {
    10.0 * log10f(power.max(1e-12)) - 0.691
}

fn power(lufs: f32) -> f32 {
    powf(10.0, (lufs + 0.691) / 10.0)
}

fn factor(decibels: f32) -> f32 {
    powf(10.0, decibels / 20.0)
}

pub struct Leveler {
    start: Start,
    /// What the weighting remembers of both channels.
    states: [[[f32; 2]; WEIGHTING.len()]; 2],
    /// Of the current block.
    sum: f32,
    frames: u32,
    /// The average of so many blocks.
    average: f32,
    blocks: u16,
    /// Blocks of this run.
    fresh: u16,
    /// The factor for the samples, and where it is going.
    gain: f32,
    wanted: f32,
    /// Below 1 after a peak that did not fit.
    limit: f32,
}

impl Default for Leveler {
    fn default() -> Self {
        Self {
            start: Start::Untouched,
            states: Default::default(),
            sum: 0.0,
            frames: 0,
            average: 0.0,
            blocks: 0,
            fresh: 0,
            gain: 1.0,
            wanted: 1.0,
            limit: 1.0,
        }
    }
}

impl Leveler {
    /// Another program begins. `on` is the setting of the user.
    pub fn begin(&mut self, start: Start, on: bool) {
        let (average, blocks) = match start {
            Start::KnownStation(loudness) => (power(f32::from(loudness)), KNOWN),
            Start::Untouched | Start::NewStation => (0.0, 0),
        };
        *self = Self { start, average, blocks, ..Self::default() };
        if on && start != Start::Untouched {
            self.wanted = self.correction();
            self.gain = self.wanted;
        }
    }

    /// Listens to the next stereo samples of the program. Returns the loudness in LUFS now and
    /// then, once it is worth keeping.
    pub fn measure(&mut self, samples: &[i16], on: bool) -> Option<i8> {
        if self.start == Start::Untouched {
            return None;
        }
        if !on {
            self.wanted = 1.0;
            return None;
        }
        self.wanted = self.correction();
        let mut kept = None;
        for frame in samples.as_chunks::<2>().0 {
            for (&sample, states) in frame.iter().zip(&mut self.states) {
                let mut x = f32::from(sample) / FULL;
                for (filter, state) in WEIGHTING.iter().zip(states) {
                    x = filter.run(state, x);
                }
                self.sum += x * x;
            }
            self.frames += 1;
            if self.frames == BLOCK {
                kept = self.end_block().or(kept);
            }
        }
        kept
    }

    fn end_block(&mut self) -> Option<i8> {
        let block = self.sum / BLOCK as f32;
        (self.sum, self.frames) = (0.0, 0);
        if lufs(block) < SILENCE {
            return None;
        }
        self.blocks = (self.blocks + 1).min(MEMORY);
        self.average += (block - self.average) / f32::from(self.blocks);
        self.fresh = (self.fresh + 1).min(WORTH_KEEPING);
        (self.fresh == WORTH_KEEPING).then(|| roundf(lufs(self.average)) as i8)
    }

    /// The factor that brings the station to the target.
    fn correction(&self) -> f32 {
        let trust = (f32::from(self.blocks) / SETTLED).min(1.0);
        let loudness = USUAL + (lufs(self.average) - USUAL) * trust;
        factor((TARGET - loudness).clamp(-MAX_CHANGE, MAX_CHANGE))
    }

    /// Changes the loudness of stereo samples with the scale of 16 bits. Peaks stay below the
    /// largest sample.
    pub fn apply(&mut self, samples: &mut [f32]) {
        for frame in samples.as_chunks_mut::<2>().0 {
            self.gain += (self.wanted - self.gain) * FOLLOW;
            self.limit += (1.0 - self.limit) * RECOVER;
            let peak = frame[0].abs().max(frame[1].abs()) * self.gain;
            if peak * self.limit > PEAK {
                self.limit = PEAK / peak;
            }
            for sample in frame {
                *sample *= self.gain * self.limit;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use libm::sinf;
    use yoradio_ui::sound::{FREQUENCIES, Gains, MAX_GAIN};

    use super::*;
    use crate::{Equalizer, PIECE};

    /// A tone of 1 kHz in both channels; its loudness is that of its level in decibels.
    fn tone(decibels: f32) -> Vec<i16> {
        (0..PIECE / 2)
            .flat_map(|i| {
                let angle = core::f32::consts::TAU * 1000.0 * i as f32 / RATE as f32;
                [(sinf(angle) * PEAK * factor(decibels)) as i16; 2]
            })
            .collect()
    }

    /// Plays so many seconds; returns the last piece and the last loudness worth keeping.
    fn play(
        leveler: &mut Leveler,
        piece: &[i16],
        seconds: usize,
        on: bool,
    ) -> (Vec<f32>, Option<i8>) {
        let (mut last, mut kept) = (Vec::new(), None);
        for _ in 0..seconds * 40 {
            kept = leveler.measure(piece, on).or(kept);
            last = piece.iter().map(|&s| f32::from(s)).collect();
            leveler.apply(&mut last);
            assert!(last.iter().all(|s| s.abs() <= PEAK + 1.0));
        }
        (last, kept)
    }

    fn decibels(samples: &[f32]) -> f32 {
        20.0 * log10f(samples.iter().fold(0.0, |peak, s| s.abs().max(peak)) / PEAK)
    }

    #[test]
    fn all_stations_get_equally_loud() {
        for level in [-27.0, -20.0, -12.0, -6.0] {
            let mut leveler = Leveler::default();
            leveler.begin(Start::NewStation, true);
            let (last, kept) = play(&mut leveler, &tone(level), 40, true);
            assert!((decibels(&last) - TARGET).abs() < 0.3, "{level}: {}", decibels(&last));
            assert_eq!(kept, Some(level as i8));
        }
    }

    #[test]
    fn a_new_station_needs_only_seconds() {
        let mut leveler = Leveler::default();
        leveler.begin(Start::NewStation, true);
        let (last, kept) = play(&mut leveler, &tone(-24.0), 7, true);
        assert!((decibels(&last) - TARGET).abs() < 0.5, "{}", decibels(&last));
        assert_eq!(kept, None);
    }

    #[test]
    fn a_known_station_is_right_at_once() {
        let mut leveler = Leveler::default();
        leveler.begin(Start::KnownStation(-24), true);
        let mut first: Vec<f32> = tone(-24.0).iter().map(|&s| f32::from(s)).collect();
        leveler.apply(&mut first);
        assert!((decibels(&first) - TARGET).abs() < 0.3, "{}", decibels(&first));
    }

    #[test]
    fn a_pause_does_not_make_it_louder() {
        let mut leveler = Leveler::default();
        leveler.begin(Start::NewStation, true);
        play(&mut leveler, &tone(-16.0), 10, true);
        play(&mut leveler, &tone(-70.0), 60, true);
        let (last, _) = play(&mut leveler, &tone(-16.0), 1, true);
        assert!((decibels(&last) - TARGET).abs() < 0.3, "{}", decibels(&last));
    }

    #[test]
    fn peaks_of_a_quiet_station_fit() {
        let mut leveler = Leveler::default();
        leveler.begin(Start::KnownStation(-40), true);
        // `play` checks the peaks.
        play(&mut leveler, &tone(0.0), 1, true);
    }

    #[test]
    fn what_the_equalizer_has_raised_fits() {
        for start in [Start::Untouched, Start::NewStation, Start::KnownStation(-40)] {
            let (mut equalizer, mut leveler) = (Equalizer::default(), Leveler::default());
            equalizer.set(Gains::new([MAX_GAIN; FREQUENCIES.len()]));
            leveler.begin(start, true);
            for _ in 0..40 {
                let mut samples = equalizer.apply(&tone(0.0)).expect("memory");
                assert!(samples.iter().any(|s| s.abs() > PEAK));
                leveler.apply(&mut samples);
                assert!(samples.iter().all(|s| s.abs() <= PEAK + 1.0));
            }
        }
    }

    #[test]
    fn nothing_changes_when_it_is_not_wanted() {
        let piece = tone(-3.0);
        let same: Vec<f32> = piece.iter().map(|&s| f32::from(s)).collect();
        for (start, on) in [(Start::Untouched, true), (Start::KnownStation(-30), false)] {
            let mut leveler = Leveler::default();
            leveler.begin(start, on);
            assert_eq!(play(&mut leveler, &piece, 40, on), (same.clone(), None));
        }
    }

    #[test]
    fn it_can_be_turned_off_while_a_station_plays() {
        let mut leveler = Leveler::default();
        leveler.begin(Start::KnownStation(-24), true);
        let (last, _) = play(&mut leveler, &tone(-24.0), 5, false);
        assert!((decibels(&last) + 24.0).abs() < 0.1, "{}", decibels(&last));
    }

    #[test]
    fn starts_are_handed_over_as_numbers() {
        let known = [i8::MIN, -24, -1, 0, i8::MAX].map(Start::KnownStation);
        for start in [Start::Untouched, Start::NewStation].into_iter().chain(known) {
            assert_eq!(Start::from_code(start.code()), start);
        }
    }

    #[test]
    fn a_measurement_belongs_to_its_run() {
        let measured = Measured::default();
        assert_eq!(measured.take(0), None);
        for run in [1, 255, 256, u32::MAX] {
            measured.set(run, -14);
            assert_eq!(measured.take(run), Some(-14));
            assert_eq!(measured.take(run), None);
            measured.set(run, -14);
            assert_eq!(measured.take(run.wrapping_add(1)), None);
        }
    }
}
