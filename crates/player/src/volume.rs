//! The volume, applied in software: the codec of the board stays at full level.

use alloc::vec::Vec;

use yoradio_memory::{OutOfMemory, reserve};

use crate::RATE;

/// Leaves room for what the codec adds.
const FULL: f32 = 0.9;
/// Change of the level per frame: from silence to full in 50 ms.
const STEP: f32 = 20.0 / RATE as f32;

/// The factor for the samples at a volume of 0..=100. The correction of a station makes it
/// louder (positive) or quieter.
pub fn level(volume: u8, correction: i8) -> f32 {
    let range = 100.0 - f32::from(correction).min(99.0);
    let volume = (f32::from(volume) / range).min(1.0);
    // The curve of the C++ firmware, without its jump in the middle: fine steps when quiet.
    let level = if volume < 0.5 { volume * volume * 1.2 } else { 0.3 + (volume - 0.5) / 0.5 * 0.7 };
    level * FULL
}

/// Changes the volume without clicks.
#[derive(Default)]
pub struct Fader {
    level: f32,
}

impl Fader {
    /// The next sound begins softly.
    pub const fn silence(&mut self) {
        self.level = 0.0;
    }

    /// Replaces `output` with the stereo samples at the wanted level, moved to 32 bits. The
    /// samples have the scale of 16 bits; what is louder is cut off.
    pub fn apply(
        &mut self,
        wanted: f32,
        samples: &[f32],
        output: &mut Vec<i32>,
    ) -> Result<(), OutOfMemory> {
        output.clear();
        reserve(output, samples.len())?;
        for frame in samples.as_chunks::<2>().0 {
            self.level += (wanted - self.level).clamp(-STEP, STEP);
            let factor = self.level * 65_536.0;
            output.extend(frame.iter().map(|&sample| (sample * factor) as i32));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn the_level_grows_with_the_volume() {
        for volume in 1..=100 {
            assert!(level(volume, 0) > level(volume - 1, 0), "{volume}");
        }
        assert_eq!(level(0, 0), 0.0);
        assert_eq!(level(100, 0), FULL);
    }

    #[test]
    fn stations_can_be_corrected() {
        assert!(level(50, 10) > level(50, 0));
        assert!(level(50, -10) < level(50, 0));
        assert_eq!(level(100, i8::MAX), FULL);
        assert_eq!(level(0, i8::MAX), 0.0);
    }

    #[test]
    fn the_volume_moves_slowly_and_arrives() {
        let (mut fader, mut output) = (Fader::default(), Vec::new());
        let samples = vec![f32::from(i16::MAX); 2 * RATE as usize / 10];
        assert_eq!(fader.apply(0.5, &samples, &mut output), Ok(()));
        assert!(output[0] < i32::MAX / 1000);
        assert!(output.is_sorted());
        assert_eq!(output.last().map(|s| s >> 16), Some(i32::from(i16::MAX / 2)));
    }

    #[test]
    fn full_scale_fits() {
        let (mut fader, mut output) = (Fader { level: 1.0 }, Vec::new());
        assert_eq!(fader.apply(1.0, &[-32_768.0, 32_767.0], &mut output), Ok(()));
        assert_eq!(output, [i32::MIN, 0x7FFF_0000]);
    }
}
