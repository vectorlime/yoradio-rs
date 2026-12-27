//! The equalizer: a slider for each band and ready settings.

use alloc::format;

use crate::{
    canvas::Canvas,
    font::{BOLD_20, SANS_14, SANS_22},
    geometry::{Point, Rect},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::pager::{self, BACK, CLOCK, ICON, Minute, Pager},
    sound::{FREQUENCIES, Gains, MAX_GAIN, Preset},
};

/// The sliders with their labels.
const SLIDERS: Rect = Rect::new(12, 66, 450, 392);
const WIDTH: i32 = SLIDERS.w / FREQUENCIES.len() as i32;
/// Where the middle of a knob can be.
const TOP: i32 = 128;
const BOTTOM: i32 = 398;
const KNOB: i32 = 14;
const PRESET_X: i32 = 474;
const PRESET_WIDTH: i32 = 196;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Gains(Gains),
}

pub struct Equalizer {
    strings: &'static Strings,
    shown: Option<(Gains, Minute)>,
}

const fn column(band: usize) -> Rect {
    Rect::new(SLIDERS.x + band as i32 * WIDTH, SLIDERS.y, WIDTH, SLIDERS.h)
}

const fn preset(index: usize) -> Rect {
    Rect { x: PRESET_X, w: PRESET_WIDTH, ..pager::cell(0, index as i32) }
}

const fn knob_y(gain: i8) -> i32 {
    TOP + (MAX_GAIN - gain) as i32 * (BOTTOM - TOP) / (2 * MAX_GAIN as i32)
}

impl Equalizer {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, shown: None }
    }

    /// The display shows something else now.
    pub fn open(&mut self) {
        self.shown = None;
    }

    /// Moves the slider under the finger. `None` when there is none.
    pub fn drag(finger: Point, current: Gains) -> Option<Gains> {
        let band = (0..FREQUENCIES.len()).find(|&band| column(band).contains(finger))?;
        let steps = 2 * i32::from(MAX_GAIN);
        let y = finger.y.clamp(TOP, BOTTOM) - TOP;
        let down = (y * steps + (BOTTOM - TOP) / 2) / (BOTTOM - TOP);
        Some(current.with(band, MAX_GAIN - down as i8))
    }

    pub fn tap(p: Point) -> Choice {
        if BACK.contains(p) {
            return Choice::Back;
        }
        let chosen = Preset::ALL.into_iter().enumerate().find(|&(i, _)| preset(i).contains(p));
        chosen.map_or(Choice::Nothing, |(_, preset)| Choice::Gains(preset.gains()))
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        gains: Gains,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let next = (gains, minute);
        let last = self.shown.replace(next);
        if last == Some(next) {
            return Ok(());
        }
        let draw = |canvas: &mut Canvas| self.draw(canvas, gains, minute);
        let Some((old, old_minute)) = last else { return painter.paint(Rect::SCREEN, draw) };
        if old_minute != minute {
            painter.paint(CLOCK, draw)?;
        }
        for band in 0..FREQUENCIES.len() {
            if old.bands()[band] != gains.bands()[band] {
                painter.paint(column(band), draw)?;
            }
        }
        for (index, preset) in Preset::ALL.into_iter().enumerate() {
            if (old == preset.gains()) != (gains == preset.gains()) {
                // With the glow around it.
                painter.paint(self::preset(index).grow(4), draw)?;
            }
        }
        Ok(())
    }

    fn draw(&self, canvas: &mut Canvas, gains: Gains, minute: Minute) {
        let strings = self.strings;
        canvas.gear(ICON, canvas.palette.text);
        Pager::two_columns().draw(canvas, strings, strings.equalizer, minute, 0);
        for (index, preset) in Preset::ALL.into_iter().enumerate() {
            let rect = self::preset(index);
            pager::draw_cell(canvas, rect, gains == preset.gains());
            canvas.text_center(&SANS_22, strings.preset(preset), rect, canvas.palette.text);
        }
        for (band, (gain, frequency)) in gains.bands().into_iter().zip(FREQUENCIES).enumerate() {
            draw_slider(canvas, column(band), gain, &strings.frequency(frequency));
        }
    }
}

fn draw_slider(canvas: &mut Canvas, column: Rect, gain: i8, frequency: &str) {
    let palette = canvas.palette;
    let panel = Rect { x: column.x + 3, w: column.w - 6, ..column };
    pager::panel(canvas, panel, 14);
    let text = if gain == 0 { "0".into() } else { format!("{gain:+}") };
    let value = Rect { y: column.y + 8, h: 32, ..column };
    canvas.text_center(&BOLD_20, &text, value, palette.accent);
    let label = Rect { y: column.bottom() - 38, h: 30, ..column };
    canvas.text_center(&SANS_14, frequency, label, palette.pale);

    let (x, zero, y) = (column.center().x, knob_y(0), knob_y(gain));
    canvas.round(Rect::new(x - 3, TOP, 6, BOTTOM - TOP), 3, palette.edge, 255);
    canvas.fill(Rect::new(x - 12, zero - 1, 24, 2), palette.edge);
    canvas.fill(Rect::new(x - 3, zero.min(y), 6, (zero - y).abs()), palette.accent);
    canvas.disc(Point { x, y }, KNOB, palette.accent);
    canvas.disc(Point { x, y }, KNOB - 5, palette.ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        l10n::{EN, Language},
        painter::testing,
    };

    #[test]
    fn sliders_follow_the_finger() {
        for gain in -MAX_GAIN..=MAX_GAIN {
            let finger = Point { x: column(2).center().x, y: knob_y(gain) };
            let expected = Gains::default().with(2, gain);
            assert_eq!(Equalizer::drag(finger, Gains::default()), Some(expected));
        }
        let above = Point { x: column(0).center().x, y: SLIDERS.y };
        let highest = Gains::default().with(0, MAX_GAIN);
        assert_eq!(Equalizer::drag(above, Gains::default()), Some(highest));
        assert_eq!(Equalizer::drag(preset(0).center(), Gains::default()), None);
    }

    #[test]
    fn taps() {
        let rock = Preset::Rock.gains();
        assert_eq!(Equalizer::tap(preset(1).center()), Choice::Gains(rock));
        assert_eq!(Equalizer::tap(BACK.center()), Choice::Back);
        assert_eq!(Equalizer::tap(column(0).center()), Choice::Nothing);
    }

    #[test]
    fn the_clock_goes_on_while_a_slider_moves() {
        let (mut parts, mut whole) = (testing::painter(), testing::painter());
        let mut equalizer = Equalizer::new(&EN);
        let rock = Preset::Rock.gains();
        assert!(equalizer.render(&mut parts, Gains::default(), Some((6, 59))).is_ok());
        assert!(equalizer.render(&mut parts, rock, Some((7, 0))).is_ok());
        assert!(Equalizer::new(&EN).render(&mut whole, rock, Some((7, 0))).is_ok());
        assert!(parts.panel() == whole.panel());
    }

    #[test]
    fn everything_fits() {
        for strings in Language::ALL.map(Language::strings) {
            for preset in Preset::ALL {
                assert!(SANS_22.width(strings.preset(preset)) <= PRESET_WIDTH - 20);
            }
            for frequency in FREQUENCIES {
                assert!(SANS_14.width(&strings.frequency(frequency)) <= WIDTH - 12);
            }
        }
    }
}
