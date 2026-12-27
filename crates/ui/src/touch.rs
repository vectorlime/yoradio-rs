//! Turns finger positions into gestures.

use crate::geometry::{Point, WIDTH};

/// A finger that moved less than this is still a tap.
const SLOP: i32 = 20;
/// Movement for one volume step: a swipe over the whole width makes 20 of them.
const VOLUME_STEP: i32 = WIDTH / 20;
const PAGE_SWIPE: i32 = 60;
/// Shorter touches are bounces, longer ones are not taps.
const TAP_MS: core::ops::Range<u64> = 50..1000;

/// What swipes do on the current screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swipe {
    /// Sideways: the volume.
    Volume,
    /// Up and down: one page per swipe. Slow and slightly moving fingers still tap.
    Pages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Tap(Point),
    /// A sideways swipe started.
    VolumeOpen,
    VolumeUp,
    VolumeDown,
    NextPage,
    PreviousPage,
}

struct Press {
    start: Point,
    since: u64,
    swipe: Swipe,
    /// Where the last volume step was made.
    volume_x: i32,
    /// Cannot become a tap any more.
    moved: bool,
}

#[derive(Default)]
pub struct Tracker {
    press: Option<Press>,
}

impl Tracker {
    /// Whether the finger is there.
    pub const fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// Forgets the finger: what it does means something else.
    pub fn reset(&mut self) {
        self.press = None;
    }

    /// Takes the position of the finger, `None` when there is none. To be called regularly.
    pub fn update(&mut self, finger: Option<Point>, swipe: Swipe, now: u64) -> Option<Gesture> {
        let Some(point) = finger else {
            return self.press.take().and_then(|press| release(&press, now));
        };
        let Some(press) = &mut self.press else {
            let volume_x = point.x;
            self.press = Some(Press { start: point, since: now, swipe, volume_x, moved: false });
            return None;
        };
        let (dx, dy) = (point.x - press.start.x, point.y - press.start.y);
        // The meaning of a swipe is fixed when it starts: the screen may change under the finger.
        match press.swipe {
            Swipe::Volume => {
                if !press.moved && dx.abs().max(dy.abs()) > SLOP {
                    press.moved = true;
                    if dx.abs() > dy.abs() {
                        return Some(Gesture::VolumeOpen);
                    }
                }
                let delta = point.x - press.volume_x;
                if !press.moved || dx.abs() <= dy.abs() || delta.abs() < VOLUME_STEP {
                    return None;
                }
                press.volume_x = point.x;
                Some(if delta > 0 { Gesture::VolumeUp } else { Gesture::VolumeDown })
            }
            Swipe::Pages => {
                if press.moved || dx.abs().max(dy.abs()) <= PAGE_SWIPE {
                    return None;
                }
                press.moved = true;
                if dx.abs() >= dy.abs() {
                    return None;
                }
                Some(if dy < 0 { Gesture::NextPage } else { Gesture::PreviousPage })
            }
        }
    }
}

fn release(press: &Press, now: u64) -> Option<Gesture> {
    let held = now.saturating_sub(press.since);
    let tap = !press.moved && (press.swipe == Swipe::Pages || TAP_MS.contains(&held));
    tap.then_some(Gesture::Tap(press.start))
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    /// Feeds (time, position) samples and collects the gestures.
    fn run(swipe: Swipe, samples: &[(u64, Option<(i32, i32)>)]) -> Vec<Gesture> {
        let mut tracker = Tracker::default();
        samples
            .iter()
            .filter_map(|&(now, p)| tracker.update(p.map(|(x, y)| Point { x, y }), swipe, now))
            .collect()
    }

    #[test]
    fn taps() {
        let tap = Gesture::Tap(Point { x: 10, y: 20 });
        let at = Some((10, 20));
        assert_eq!(run(Swipe::Volume, &[(0, at), (60, Some((15, 25))), (100, None)]), [tap]);
        assert_eq!(run(Swipe::Volume, &[(0, at), (20, None)]), []);
        assert_eq!(run(Swipe::Volume, &[(0, at), (2000, None)]), []);
        assert_eq!(run(Swipe::Pages, &[(0, at), (2000, Some((40, 50))), (2020, None)]), [tap]);
    }

    #[test]
    fn volume_follows_the_finger() {
        let samples = [
            (0, Some((100, 100))),
            (20, Some((125, 102))),
            (40, Some((141, 102))),
            (60, Some((190, 103))),
            (80, Some((145, 103))),
            (100, None),
        ];
        assert_eq!(
            run(Swipe::Volume, &samples),
            [Gesture::VolumeOpen, Gesture::VolumeUp, Gesture::VolumeUp, Gesture::VolumeDown]
        );
    }

    #[test]
    fn a_swipe_turns_one_page() {
        let up =
            [(0, Some((100, 300))), (20, Some((100, 230))), (40, Some((100, 100))), (60, None)];
        assert_eq!(run(Swipe::Pages, &up), [Gesture::NextPage]);
        let down = [(0, Some((100, 100))), (20, Some((110, 170))), (40, None)];
        assert_eq!(run(Swipe::Pages, &down), [Gesture::PreviousPage]);
        let sideways = [(0, Some((100, 100))), (20, Some((200, 110))), (40, None)];
        assert_eq!(run(Swipe::Pages, &sideways), []);
    }
}
