//! What the display shows when nobody has touched it for a while.

use alloc::{format, string::String};

use crate::{
    canvas::Canvas,
    font::{BOLD_24, CLOCK_56, SANS_22},
    geometry::{HEIGHT, Rect, WIDTH},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::{
        meter::Meter,
        pager::Minute,
        player::{Date, View},
    },
    skin::{MeterStyle, Saver},
};

/// The clock with the lines below it.
const BLOCK: Rect = Rect::new(0, 0, 560, 250);
const CLOCK_HEIGHT: i32 = 110;
/// The clock is somewhere else every minute, so that nothing burns in. The steps have no common
/// divisor with the number of places.
const COLUMNS: i32 = 7;
const ROWS: i32 = 5;
const BARS: Rect = Rect::new(12, 150, 776, 318);

/// Everything but the bars.
#[derive(Clone, PartialEq, Eq)]
struct Shown {
    saver: Saver,
    minute: Minute,
    date: Option<Date>,
    station: String,
    song: String,
}

#[derive(Default)]
pub struct Screensaver {
    shown: Option<Shown>,
}

const fn place(minute: Minute) -> Rect {
    let count = match minute {
        Some((hour, minute)) => hour as i32 * 60 + minute as i32,
        None => 0,
    };
    let (column, row) = (count * 3 % COLUMNS, count * 2 % ROWS);
    let x = 12 + column * (WIDTH - 24 - BLOCK.w) / (COLUMNS - 1);
    let y = 12 + row * (HEIGHT - 24 - BLOCK.h) / (ROWS - 1);
    Rect { x, y, ..BLOCK }
}

impl Screensaver {
    pub fn open(&mut self) {
        self.shown = None;
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        (saver, view, strings): (Saver, &View, &Strings),
        meter: &mut Meter,
        now: u64,
    ) -> Result<(), P::Error> {
        let next = Shown {
            saver,
            minute: view.time.map(|time| (time.hour, time.minute)),
            date: view.date,
            station: view.station_name.clone(),
            song: match (view.artist.as_str(), view.title.as_str()) {
                (artist, "") => artist.into(),
                ("", title) => title.into(),
                (artist, title) => format!("{artist} - {title}"),
            },
        };
        let moved = saver == Saver::Spectrum && meter.advance(now);
        if self.shown.as_ref() != Some(&next) {
            let shown = self.shown.insert(next);
            return painter.paint(Rect::SCREEN, |canvas| match saver {
                Saver::Off | Saver::Dark => canvas.fill(Rect::SCREEN, 0),
                Saver::Clock => {
                    canvas.fill(Rect::SCREEN, canvas.palette.disc);
                    shown.draw_clock(canvas, strings);
                }
                Saver::Spectrum => {
                    shown.draw_header(canvas);
                    meter.draw(canvas, BARS, MeterStyle::Spectrum);
                }
            });
        }
        if moved {
            painter.paint(BARS, |canvas| meter.draw(canvas, BARS, MeterStyle::Spectrum))?;
        }
        Ok(())
    }
}

impl Shown {
    fn time(&self) -> Option<String> {
        self.minute.map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
    }

    fn draw_clock(&self, canvas: &mut Canvas, strings: &Strings) {
        let palette = canvas.palette;
        let block = place(self.minute);
        if let Some(time) = self.time() {
            let x = block.x + (block.w - CLOCK_56.width(&time)) / 2;
            canvas.text(&CLOCK_56, &time, x, block.y + CLOCK_HEIGHT, palette.clock);
        }
        let line =
            |index: i32| Rect { y: block.y + CLOCK_HEIGHT + 14 + index * 42, h: 36, ..block };
        if let Some(date) = self.date.and_then(|date| strings.date(date)) {
            canvas.text_center(&SANS_22, &date, line(0), palette.pale);
        }
        canvas.text_center(
            &BOLD_24,
            &BOLD_24.fit(&self.station, block.w),
            line(1),
            palette.station,
        );
        canvas.text_center(&SANS_22, &SANS_22.fit(&self.song, block.w), line(2), palette.title);
    }

    fn draw_header(&self, canvas: &mut Canvas) {
        let palette = canvas.palette;
        let mut x = 24;
        if let Some(time) = self.time() {
            canvas.text(&CLOCK_56, &time, x, 126, palette.clock);
            x += CLOCK_56.width(&time) + 24;
        }
        let line = |y: i32| Rect { x, y, w: WIDTH - 24 - x, h: 36 };
        let width = WIDTH - 24 - x;
        canvas.text_left(&BOLD_24, &BOLD_24.fit(&self.station, width), line(32), palette.station);
        canvas.text_left(&SANS_22, &SANS_22.fit(&self.song, width), line(80), palette.title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_moves_but_stays_on_the_display() {
        for hour in 0..24 {
            for minute in 0..59 {
                let here = place(Some((hour, minute)));
                assert_eq!(here.intersect(Rect::SCREEN), Some(here));
                assert_ne!(here, place(Some((hour, minute + 1))));
            }
        }
    }
}
