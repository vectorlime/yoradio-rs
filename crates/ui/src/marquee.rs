//! One line of text that scrolls when it is too long for its place.

use alloc::{borrow::ToOwned, string::String};

use crate::{
    canvas::Canvas,
    color::{Color, Palette},
    font::Font,
    geometry::Rect,
};

const SEPARATOR: &str = " * ";
/// How long the start of the text stands still.
const PAUSE_MS: u64 = 5000;
const STEP_MS: u64 = 40;
const STEP_PIXELS: i32 = 11;

pub struct Marquee {
    font: &'static Font,
    area: Rect,
    color: fn(&Palette) -> Color,
    text: String,
    /// How far the text has moved to the left.
    offset: i32,
    moved_at: u64,
}

impl Marquee {
    /// `area` gets the height of the font and one more row, which signs such as `|` reach.
    pub const fn new(
        font: &'static Font,
        x: i32,
        y: i32,
        width: i32,
        color: fn(&Palette) -> Color,
    ) -> Self {
        let area = Rect::new(x, y, width, font.height() + 1);
        Self { font, area, color, text: String::new(), offset: 0, moved_at: 0 }
    }

    pub const fn area(&self) -> Rect {
        self.area
    }

    /// Returns whether the text is a new one.
    pub fn set_text(&mut self, text: &str, now: u64) -> bool {
        if self.text == text {
            return false;
        }
        text.clone_into(&mut self.text);
        self.rewind(now);
        true
    }

    /// Starts from the beginning of the text.
    pub fn rewind(&mut self, now: u64) {
        self.offset = 0;
        self.moved_at = now;
    }

    /// Returns whether the text moved and has to be drawn again.
    pub fn advance(&mut self, now: u64) -> bool {
        let width = self.font.width(&self.text);
        let wait = if self.offset == 0 { PAUSE_MS } else { STEP_MS };
        if width <= self.area.w || now.saturating_sub(self.moved_at) <= wait {
            return false;
        }
        self.moved_at = now;
        self.offset += STEP_PIXELS;
        if self.offset > width + self.font.width(SEPARATOR) {
            self.offset = 0;
        }
        true
    }

    /// Whether it is in the middle of a run: only one line at a time moves.
    pub const fn is_moving(&self) -> bool {
        self.offset != 0
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        if !canvas.touches(self.area) {
            return;
        }
        let color = (self.color)(canvas.palette);
        let width = self.font.width(&self.text);
        if width <= self.area.w {
            canvas.text_center(self.font, &self.text, self.area, color);
            return;
        }
        let y = self.area.y + self.font.baseline();
        let mut x = self.area.x - self.offset;
        canvas.clipped(self.area, |canvas| {
            for part in [&self.text, SEPARATOR, &self.text] {
                canvas.text(self.font, part, x, y, color);
                x += self.font.width(part);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;
    use crate::{
        font::SANS_22,
        geometry::{PIXELS, Point, WIDTH},
        skin::Skin,
    };

    #[test]
    fn short_text_stands_still() {
        let mut line = Marquee::new(&SANS_22, 0, 0, 400, |palette| palette.text);
        assert!(line.set_text("short", 0));
        assert!(!line.set_text("short", 0));
        assert!(!line.advance(60_000));
    }

    #[test]
    fn long_text_waits_runs_and_returns() {
        let mut line = Marquee::new(&SANS_22, 0, 0, 100, |palette| palette.text);
        line.set_text("a text that is much longer than its place", 0);
        assert!(!line.advance(PAUSE_MS));
        let mut now = PAUSE_MS + 1;
        assert!(line.advance(now));
        let mut steps = 1;
        while line.is_moving() {
            now += STEP_MS + 1;
            assert!(line.advance(now));
            steps += 1;
        }
        let run = SANS_22.width("a text that is much longer than its place") + SANS_22.width(" * ");
        assert_eq!(steps, run / STEP_PIXELS + 1);
        assert!(!line.advance(now + PAUSE_MS));
    }

    #[test]
    fn long_text_stays_in_its_place() {
        let mut line = Marquee::new(&SANS_22, 100, 50, 80, |palette| palette.text);
        line.set_text("a text that is much longer than its place", 0);
        assert!(line.advance(PAUSE_MS + 1));
        let backdrop = vec![0; PIXELS];
        let mut pixels = vec![0; PIXELS];
        let palette = Skin::Classic.palette();
        line.draw(&mut Canvas::new(&mut pixels, Rect::SCREEN, &backdrop, palette));
        let drawn = (0..).zip(&pixels).filter(|&(_, &pixel)| pixel != 0);
        let mut points = drawn.map(|(i, _)| Point { x: i % WIDTH, y: i / WIDTH }).peekable();
        assert!(points.peek().is_some());
        assert!(points.all(|point| line.area().contains(point)));
    }
}
