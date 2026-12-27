//! How much of a program was heard, counted by the task that feeds the loudspeaker.

use core::sync::atomic::{AtomicU32, Ordering};

/// The rest counts the pieces: days of them.
const RUN_BITS: u32 = 8;
const PIECE_BITS: u32 = u32::BITS - RUN_BITS;
const MAX_PIECES: u32 = (1 << PIECE_BITS) - 1;

/// The pieces of the current run, and the end of its number. In one value, because a piece of the
/// last run may still be on its way to the loudspeaker when the next one begins.
#[derive(Default)]
pub struct Heard(AtomicU32);

const fn mark(run: u32) -> u32 {
    run << PIECE_BITS
}

const fn belongs(value: u32, run: u32) -> bool {
    value & !MAX_PIECES == mark(run)
}

impl Heard {
    /// Nothing of this run was heard yet.
    pub fn begin(&self, run: u32) {
        self.0.store(mark(run), Ordering::Release);
    }

    /// A piece was played. Does not count when its run is over.
    pub fn count(&self, run: u32) {
        let mut value = self.0.load(Ordering::Acquire);
        while belongs(value, run) && value & MAX_PIECES < MAX_PIECES {
            match self.0.compare_exchange_weak(
                value,
                value + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(other) => value = other,
            }
        }
    }

    /// Pieces of this run that were played.
    pub fn pieces(&self, run: u32) -> u32 {
        let value = self.0.load(Ordering::Acquire);
        if belongs(value, run) { value & MAX_PIECES } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_piece_of_the_last_run_does_not_count() {
        let heard = Heard::default();
        for run in [1, 2, 255, 256, u32::MAX] {
            heard.begin(run);
            heard.count(run.wrapping_sub(1));
            assert_eq!(heard.pieces(run), 0, "{run}");
            heard.count(run);
            heard.count(run);
            assert_eq!((heard.pieces(run), heard.pieces(run.wrapping_add(1))), (2, 0), "{run}");
        }
    }

    #[test]
    fn an_endless_station_does_not_become_another_run() {
        let heard = Heard(AtomicU32::new(mark(3) | (MAX_PIECES - 1)));
        heard.count(3);
        heard.count(3);
        assert_eq!((heard.pieces(3), heard.pieces(4)), (MAX_PIECES, 0));
    }
}
