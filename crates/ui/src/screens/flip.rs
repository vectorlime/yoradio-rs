//! The clock with cards that fall over when the time changes.

use alloc::format;

use crate::{
    canvas::Canvas,
    font::{FLIP_39, FLIP_75, Font},
    geometry::Rect,
    painter::{Painter, Panel},
    screens::player::Time,
};

const RADIUS: i32 = 12;
const FRAME_MS: u64 = 40;
/// A card needs 0.4 s to fall.
const FRAMES: i32 = 10;

struct Card {
    rect: Rect,
    font: &'static Font,
    value: fn(Time) -> u8,
}

static CARDS: [Card; 3] = [
    Card { rect: Rect::new(240, 172, 160, 112), font: &FLIP_75, value: |time| time.hour },
    Card { rect: Rect::new(410, 172, 160, 112), font: &FLIP_75, value: |time| time.minute },
    Card { rect: Rect::new(580, 216, 88, 68), font: &FLIP_39, value: |time| time.second },
];

/// The halves of a card, with the axis between them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Half {
    Upper,
    Lower,
}

impl Card {
    const fn half(&self, half: Half) -> Rect {
        let Rect { x, y, w, h } = self.rect;
        match half {
            Half::Upper => Rect::new(x, y, w, h / 2 - 1),
            Half::Lower => Rect::new(x, y + h / 2 + 1, w, h / 2 - 1),
        }
    }

    fn draw_half(&self, canvas: &mut Canvas, half: Half, time: Option<Time>, radius: i32) {
        let palette = canvas.palette;
        let color = if half == Half::Upper { palette.panel } else { palette.disc };
        canvas.clipped(self.half(half), |canvas| {
            canvas.round(self.rect, radius, color, 255);
            let Some(time) = time else { return };
            let text = format!("{:02}", (self.value)(time));
            let x = self.rect.x + (self.rect.w - self.font.width(&text)) / 2;
            let height = self.font.glyph('0').map_or(0, |glyph| glyph.height);
            let baseline = self.rect.y + (self.rect.h + height) / 2;
            canvas.text(self.font, &text, x, baseline, palette.clock);
        });
    }

    /// Half of the card, turned towards the viewer; `frames` of `FRAMES / 2` are visible.
    fn draw_falling(&self, canvas: &mut Canvas, half: Half, time: Time, frames: i32) {
        let area = self.half(half);
        let height = area.h * frames / (FRAMES / 2);
        canvas.squashed(area, height, half == Half::Upper, |canvas| {
            self.draw_half(canvas, half, Some(time), 0);
            // Less light falls on it while it is turned.
            canvas.round(area, 0, 0, (110 - 110 * frames / (FRAMES / 2)) as u8);
        });
    }

    fn draw(&self, canvas: &mut Canvas, time: Option<Time>, fall: Option<(Time, i32)>) {
        let fall = fall.zip(time).filter(|&((old, _), new)| (self.value)(old) != (self.value)(new));
        let Some(((old, frame), new)) = fall else {
            self.draw_half(canvas, Half::Upper, time, RADIUS);
            self.draw_half(canvas, Half::Lower, time, RADIUS);
            return;
        };
        self.draw_half(canvas, Half::Upper, Some(new), RADIUS);
        self.draw_half(canvas, Half::Lower, Some(old), RADIUS);
        let half = FRAMES / 2;
        if frame < half {
            self.draw_falling(canvas, Half::Upper, old, half - frame);
        } else {
            self.draw_falling(canvas, Half::Lower, new, frame - half);
        }
    }
}

struct Fall {
    from: Time,
    started_at: u64,
    /// The one on the display, below `FRAMES`.
    frame: i32,
}

#[derive(Default)]
pub struct Flip {
    fall: Option<Fall>,
}

impl Flip {
    pub const fn new() -> Self {
        Self { fall: None }
    }

    /// The cards lie still at the next `draw`.
    pub fn stop(&mut self) {
        self.fall = None;
    }

    pub fn draw(&self, canvas: &mut Canvas, time: Option<Time>) {
        let fall = self.fall.as_ref().map(|fall| (fall.from, fall.frame));
        for card in &CARDS {
            card.draw(canvas, time, fall);
        }
    }

    /// Shows `time` in place of `shown`, a frame at a time. To be called regularly.
    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        shown: Option<Time>,
        time: Option<Time>,
        now: u64,
    ) -> Result<(), P::Error> {
        if shown != time {
            // Nothing falls when the clock has just been set.
            self.fall = shown.map(|from| Fall { from, started_at: now, frame: 0 });
            // All of them: after a jump of the time a card may still be on its way.
            return self.paint(painter, time, |_| true);
        }
        let (Some(fall), Some(time)) = (&mut self.fall, time) else { return Ok(()) };
        let elapsed = now.saturating_sub(fall.started_at) / FRAME_MS;
        let frame = i32::try_from(elapsed).unwrap_or(FRAMES).min(FRAMES);
        if frame == fall.frame {
            return Ok(());
        }
        fall.frame = frame;
        let from = fall.from;
        if frame == FRAMES {
            self.fall = None;
        }
        self.paint(painter, Some(time), |value| value(from) != value(time))
    }

    /// Redraws the cards that `chosen` picks by their values.
    fn paint<P: Panel>(
        &self,
        painter: &mut Painter<P>,
        time: Option<Time>,
        chosen: impl Fn(fn(Time) -> u8) -> bool,
    ) -> Result<(), P::Error> {
        for card in CARDS.iter().filter(|card| chosen(card.value)) {
            painter.paint(card.rect, |canvas| self.draw(canvas, time))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::{vec, vec::Vec};
    use core::convert::Infallible;

    use super::*;
    use crate::{backdrop::Backdrop, color::Color, skin::Look};

    #[derive(Default)]
    struct Updates(Vec<Rect>);

    impl Panel for &core::cell::RefCell<Updates> {
        type Error = Infallible;

        fn show(&mut self, area: Rect, _: &[Color]) -> Result<(), Infallible> {
            self.borrow_mut().0.push(area);
            Ok(())
        }
    }

    #[test]
    fn only_the_changed_card_falls_and_then_lies_still() {
        let updates = core::cell::RefCell::new(Updates::default());
        let backdrop = Backdrop::new(Look::default());
        let mut painter = Painter::new(&updates, backdrop);
        let old = Some(Time { hour: 9, minute: 59, second: 10 });
        let new = Some(Time { hour: 9, minute: 59, second: 11 });
        let mut flip = Flip::new();
        assert!(flip.render(&mut painter, old, new, 0).is_ok());
        assert_eq!(updates.take().0.len(), CARDS.len());
        for now in (10..1000).step_by(10) {
            assert!(flip.render(&mut painter, new, new, now).is_ok());
        }
        assert_eq!(updates.take().0, vec![CARDS[2].rect; FRAMES as usize]);
    }
}
