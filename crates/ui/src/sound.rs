//! What the interface knows about the sound: the settings of the equalizer and the levels.

/// The middles of the bands of the equalizer, in Hz.
pub const FREQUENCIES: [u16; 5] = [60, 250, 1000, 4000, 14_000];
/// The largest change of a band, in decibels.
pub const MAX_GAIN: i8 = 12;

/// How much louder the equalizer makes each band, in decibels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gains([i8; FREQUENCIES.len()]);

impl Gains {
    /// The bits each band has in the code.
    const BITS: u32 = 5;

    pub const fn new(bands: [i8; FREQUENCIES.len()]) -> Self {
        Self(bands)
    }

    pub const fn bands(&self) -> [i8; FREQUENCIES.len()] {
        self.0
    }

    /// Changes one band; values that are too large become the largest one.
    #[must_use]
    pub fn with(mut self, band: usize, gain: i8) -> Self {
        if let Some(old) = self.0.get_mut(band) {
            *old = gain.clamp(-MAX_GAIN, MAX_GAIN);
        }
        self
    }

    /// The number the gains are stored as.
    pub fn code(self) -> u32 {
        self.0
            .iter()
            .rev()
            .fold(0, |code, &gain| code << Self::BITS | u32::from((gain + MAX_GAIN).unsigned_abs()))
    }

    /// `None` when that is not a code of gains.
    pub fn from_code(code: u32) -> Option<Self> {
        let mut gains = Self::default();
        for (band, gain) in gains.0.iter_mut().enumerate() {
            let bits = code >> (Self::BITS * band as u32) & ((1 << Self::BITS) - 1);
            *gain = i8::try_from(bits).ok()? - MAX_GAIN;
        }
        let valid = gains.0.iter().all(|gain| gain.unsigned_abs() <= MAX_GAIN.unsigned_abs());
        (valid && gains.code() == code).then_some(gains)
    }
}

/// Ready settings; the names are in `l10n`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Flat,
    Rock,
    Pop,
    Jazz,
    Classical,
    Bass,
    Voice,
}

impl Preset {
    pub const ALL: [Self; 7] =
        [Self::Flat, Self::Rock, Self::Pop, Self::Jazz, Self::Classical, Self::Bass, Self::Voice];

    pub const fn gains(self) -> Gains {
        Gains(match self {
            Self::Flat => [0, 0, 0, 0, 0],
            Self::Rock => [5, 2, -2, 2, 5],
            Self::Pop => [-1, 2, 4, 2, -1],
            Self::Jazz => [3, 1, -1, 1, 4],
            Self::Classical => [3, 1, 0, 2, 3],
            Self::Bass => [8, 4, 0, 0, 0],
            Self::Voice => [-6, -1, 4, 3, -2],
        })
    }
}

/// The bars of the spectrum.
pub const BARS: usize = 24;

/// How loud the sound is right now; 255 is the loudest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Levels {
    /// From the lowest frequency to the highest.
    pub spectrum: [u8; BARS],
    pub left: u8,
    pub right: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gains_are_stored_as_numbers() {
        for gains in Preset::ALL.map(Preset::gains) {
            assert_eq!(Gains::from_code(gains.code()), Some(gains));
        }
        let extreme = Gains::default().with(0, 100).with(4, -100);
        assert_eq!(extreme.bands(), [MAX_GAIN, 0, 0, 0, -MAX_GAIN]);
        assert_eq!(Gains::from_code(extreme.code()), Some(extreme));
        assert_eq!(Gains::from_code(u32::MAX), None);
        assert_eq!(Gains::from_code(31), None);
    }
}
