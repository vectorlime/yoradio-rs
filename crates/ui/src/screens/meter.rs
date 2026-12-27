//! Shows the loudness: bars for the frequencies or a line for each channel.

use crate::{
    canvas::Canvas,
    color::blend,
    geometry::Rect,
    skin::MeterStyle,
    sound::{BARS, Levels},
};

/// Between the clock and the status bar of the player.
pub const STRIP: Rect = Rect::new(12, 329, 776, 30);
/// Pictures more often than this look the same and cost time.
const STEP_MS: u64 = 40;
/// How long a bar takes from the top to the bottom, and the mark above it.
const FALL_MS: f32 = 700.0;
const MARK_FALL_MS: f32 = 2500.0;
const TOP: f32 = 255.0;

/// A value that rises at once and falls slowly, with a mark where it was.
#[derive(Clone, Copy, Default)]
struct Bar {
    value: f32,
    mark: f32,
}

impl Bar {
    fn rise(&mut self, value: u8) {
        self.value = self.value.max(f32::from(value));
        self.mark = self.mark.max(self.value);
    }

    fn fall(&mut self, ms: f32) {
        self.value = (self.value - ms * TOP / FALL_MS).max(0.0);
        self.mark = (self.mark - ms * TOP / MARK_FALL_MS).max(self.value);
    }
}

#[derive(Default)]
pub struct Meter {
    spectrum: [Bar; BARS],
    channels: [Bar; 2],
    /// When the bars have last fallen.
    moved_at: u64,
    /// Something is visible.
    active: bool,
}

impl Meter {
    pub fn set(&mut self, levels: &Levels) {
        for (bar, &value) in self.spectrum.iter_mut().zip(&levels.spectrum) {
            bar.rise(value);
        }
        for (bar, value) in self.channels.iter_mut().zip([levels.left, levels.right]) {
            bar.rise(value);
        }
    }

    /// Lets the bars fall; returns whether the picture is different now.
    pub fn advance(&mut self, now: u64) -> bool {
        let passed = now.saturating_sub(self.moved_at);
        if passed < STEP_MS {
            return false;
        }
        self.moved_at = now;
        let mut active = false;
        for bar in self.spectrum.iter_mut().chain(&mut self.channels) {
            bar.fall(passed as f32);
            active |= bar.mark > 0.0;
        }
        // Once more after the last bar has gone.
        core::mem::replace(&mut self.active, active) || active
    }

    pub fn draw(&self, canvas: &mut Canvas, area: Rect, style: MeterStyle) {
        match style {
            MeterStyle::Off => {}
            MeterStyle::Spectrum => self.draw_spectrum(canvas, area),
            MeterStyle::Levels => self.draw_channels(canvas, area),
        }
    }

    fn draw_spectrum(&self, canvas: &mut Canvas, area: Rect) {
        let step = area.w / BARS as i32;
        let (gap, mark) = (step / 6, (area.h / 60).max(2));
        let left = area.x + (area.w - step * BARS as i32 + gap) / 2;
        let height = |value: f32| (value / TOP * (area.h - mark) as f32) as i32;
        for (x, bar) in (left..).step_by(step as usize).zip(&self.spectrum) {
            if bar.mark <= 0.0 {
                continue;
            }
            let width = step - gap;
            let (value, top) = (height(bar.value), height(bar.mark));
            for row in 0..value {
                // Brighter to the top.
                let alpha = (row * 255 / area.h) as u8;
                let color = blend(canvas.palette.accent, canvas.palette.highlight, alpha);
                canvas.fill(Rect::new(x, area.bottom() - 1 - row, width, 1), color);
            }
            let y = area.bottom() - top - mark;
            canvas.fill(Rect::new(x, y, width, mark), canvas.palette.text);
        }
    }

    fn draw_channels(&self, canvas: &mut Canvas, area: Rect) {
        const SEGMENT: i32 = 8;
        const GAP: i32 = 2;
        let height = (area.h - 4) / 2;
        let count = area.w / SEGMENT;
        for (y, bar) in (area.y..).step_by(height as usize + 4).zip(&self.channels) {
            let segments = |value: f32| (value / TOP * count as f32) as i32;
            let (value, mark) = (segments(bar.value), segments(bar.mark));
            for index in (0..value).chain((mark > value).then_some(mark - 1)) {
                // The last part warns.
                let loud = index >= count * 7 / 8;
                let palette = canvas.palette;
                let color = if loud { palette.weather } else { palette.accent };
                let x = area.x + index * SEGMENT;
                canvas.fill(Rect::new(x, y, SEGMENT - GAP, height), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_fall_and_disappear() {
        let mut meter = Meter::default();
        assert!(!meter.advance(100), "silence");
        meter.set(&Levels { spectrum: [255; BARS], left: 255, right: 100 });
        assert!(meter.advance(140));
        assert!(!meter.advance(150), "too early");
        assert!(meter.advance(940));
        assert_eq!(meter.spectrum[0].value, 0.0);
        assert!(meter.spectrum[0].mark > 100.0);
        assert!(meter.advance(5000), "removes the last bars");
        assert!(!meter.advance(5100));
    }
}
