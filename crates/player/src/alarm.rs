//! The sound that wakes when no station can be heard.

use core::f32::consts::TAU;

use libm::sinf;
use yoradio_memory::room;

use crate::{PIECE, RATE, Radio, Stopped};

const HZ: f32 = 880.0;
const LOUDNESS: f32 = 16_000.0;
/// Until there may be enough memory again.
const WAIT_MS: u32 = 100;
/// Four short tones, then a pause.
const TONES: usize = 4;
const TONE: usize = RATE as usize / 8;
const PERIOD: usize = RATE as usize * 3 / 2;
/// How long a tone rises and falls, so that it does not click.
const EDGE: usize = RATE as usize / 200;

fn sample(position: usize) -> i16 {
    // Each tone is followed by silence of the same length.
    let (index, at) = (position / (2 * TONE), position % (2 * TONE));
    if index >= TONES || at >= TONE {
        return 0;
    }
    let edge = at.min(TONE - at).min(EDGE) as f32 / EDGE as f32;
    (sinf(TAU * HZ * at as f32 / RATE as f32) * edge * LOUDNESS) as i16
}

/// Until nobody wants to hear it any more.
pub fn ring<R: Radio>(radio: &mut R) -> Stopped {
    let mut position = 0;
    loop {
        let Ok(mut samples) = room(PIECE) else {
            if radio.pause(WAIT_MS).is_err() {
                return Stopped;
            }
            continue;
        };
        for _ in 0..PIECE / 2 {
            samples.extend([sample(position); 2]);
            position = (position + 1) % PERIOD;
        }
        if radio.sound(samples).is_err() {
            return Stopped;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_and_pauses() {
        let loudest = |from: usize| (from..from + TONE).map(|i| sample(i).abs()).max();
        assert!(loudest(0) > Some(15_000));
        assert_eq!(loudest(TONE), Some(0));
        assert!(loudest(2 * TONE) > Some(15_000));
        assert_eq!(loudest(2 * TONES * TONE), Some(0));
        // Without jumps.
        let step = (0..PERIOD).map(|i| (sample(i + 1) - sample(i)).abs()).max();
        assert!(step < Some(2000), "{step:?}");
    }
}
