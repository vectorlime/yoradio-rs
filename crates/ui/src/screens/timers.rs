//! The sleep timer and the alarm.

use alloc::{format, string::String};

use crate::{
    alarm::Alarm,
    canvas::Canvas,
    font::{BOLD_24, CLOCK_56, SANS_19, SANS_22, choose},
    geometry::{Point, Rect},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::pager::{self, BACK, CLOCK, ICON, Minute, Pager},
};

/// The minutes to choose from; 0 is off.
pub const SLEEP: [u8; 5] = [0, 15, 30, 60, 90];
const MARGIN: i32 = 16;

const SLEEP_CAPTION: Rect = Rect { w: 658, ..pager::cell(0, 0) };
const SWITCH: Rect = pager::cell(1, 2);
const HOUR: Rect = Rect::new(12, 237, 156, 222);
const MINUTE: Rect = Rect::new(180, 237, 156, 222);
const ARROW: i32 = 52;
const DAYS: Rect = pager::cell(1, 3);
const VOLUME: Rect = pager::cell(1, 4);
/// The buttons at both ends of the volume.
const STEP_WIDTH: i32 = 62;
const STATION: Rect = Rect { h: 107, ..pager::cell(1, 5) };
/// The two parts of the screen, each with the glow around its buttons.
const SLEEP_PART: Rect = Rect::new(0, 62, 680, 118);
const ALARM_PART: Rect = Rect::new(0, 176, 680, 288);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    /// One of `SLEEP`.
    Sleep(u8),
    Alarm(Alarm),
}

/// What the screen shows.
#[derive(Clone, PartialEq, Eq)]
pub struct Shown {
    /// The chosen time and what is left of it, in minutes.
    pub sleep: Option<(u8, u8)>,
    pub alarm: Alarm,
    /// The one that will play.
    pub station: String,
    pub minute: Minute,
}

pub struct Timers {
    strings: &'static Strings,
    shown: Option<Shown>,
}

const fn sleep_button(index: usize) -> Rect {
    Rect { x: 12 + index as i32 * 134, w: 122, ..pager::cell(0, 1) }
}

const fn upper(column: Rect) -> Rect {
    Rect { h: ARROW, ..column }
}

const fn lower(column: Rect) -> Rect {
    Rect { y: column.bottom() - ARROW, h: ARROW, ..column }
}

const LESS: Rect = Rect { w: STEP_WIDTH, ..VOLUME };
const MORE: Rect = Rect { x: VOLUME.right() - STEP_WIDTH, w: STEP_WIDTH, ..VOLUME };

impl Timers {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, shown: None }
    }

    /// The display shows something else now.
    pub fn open(&mut self) {
        self.shown = None;
    }

    pub fn tap(p: Point, alarm: Alarm) -> Choice {
        if BACK.contains(p) {
            return Choice::Back;
        }
        if let Some((_, minutes)) =
            SLEEP.into_iter().enumerate().find(|&(index, _)| sleep_button(index).contains(p))
        {
            return Choice::Sleep(minutes);
        }
        let changes = [
            (SWITCH, Alarm { on: !alarm.on, ..alarm }),
            (upper(HOUR), alarm.with_hour(1)),
            (lower(HOUR), alarm.with_hour(-1)),
            (upper(MINUTE), alarm.with_minute(1)),
            (lower(MINUTE), alarm.with_minute(-1)),
            (DAYS, Alarm { days: alarm.days.next(), ..alarm }),
            (LESS, alarm.with_volume(-1)),
            (MORE, alarm.with_volume(1)),
        ];
        let change = changes.into_iter().find(|(rect, _)| rect.contains(p));
        change.map_or(Choice::Nothing, |(_, alarm)| Choice::Alarm(alarm))
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        next: Shown,
    ) -> Result<(), P::Error> {
        if self.shown.as_ref() == Some(&next) {
            return Ok(());
        }
        let last = self.shown.replace(next.clone());
        let draw = |canvas: &mut Canvas| self.draw(canvas, &next);
        let Some(last) = last else { return painter.paint(Rect::SCREEN, draw) };
        if last.minute != next.minute {
            painter.paint(CLOCK, draw)?;
        }
        if last.sleep != next.sleep {
            painter.paint(SLEEP_PART, draw)?;
        }
        if (last.alarm, &last.station) != (next.alarm, &next.station) {
            painter.paint(ALARM_PART, draw)?;
        }
        Ok(())
    }

    fn draw(&self, canvas: &mut Canvas, shown: &Shown) {
        let (strings, palette, alarm) = (self.strings, canvas.palette, shown.alarm);
        canvas.gear(ICON, canvas.palette.text);
        Pager::two_columns().draw(canvas, strings, strings.timers, shown.minute, 0);

        let inside = |rect: Rect| Rect { x: rect.x + MARGIN, w: rect.w - 2 * MARGIN, ..rect };
        let sleep = strings.sleep(shown.sleep.map(|(_, left)| left));
        canvas.text_left(&BOLD_24, &sleep, inside(SLEEP_CAPTION), palette.highlight);
        let chosen = shown.sleep.map_or(0, |(minutes, _)| minutes);
        for (index, minutes) in SLEEP.into_iter().enumerate() {
            let rect = sleep_button(index);
            pager::draw_cell(canvas, rect, minutes == chosen);
            canvas.text_center(&SANS_22, &strings.minutes(minutes), rect, palette.text);
        }

        let caption = inside(pager::cell(0, 2));
        canvas.text_left(&BOLD_24, strings.alarm, caption, palette.highlight);
        pager::draw_cell(canvas, SWITCH, alarm.on);
        let state = if alarm.on { strings.on } else { strings.off };
        canvas.text_center(&SANS_22, state, SWITCH, palette.text);

        for (column, value) in [(HOUR, alarm.hour), (MINUTE, alarm.minute)] {
            for (rect, direction) in [(upper(column), -1), (lower(column), 1)] {
                pager::panel(canvas, rect, 11);
                let c = rect.center();
                let at = |dx, dy| Point { x: c.x + dx, y: c.y + dy * direction };
                canvas.triangle([at(0, 14), at(-24, -12), at(24, -12)], palette.arrow);
            }
            let text = format!("{value:02}");
            let x = column.center().x - CLOCK_56.width(&text) / 2;
            canvas.text(&CLOCK_56, &text, x, column.bottom() - ARROW - 10, palette.clock);
        }

        pager::draw_cell(canvas, DAYS, false);
        canvas.text_center(&SANS_22, strings.days(alarm.days), DAYS, palette.text);
        pager::draw_cell(canvas, VOLUME, false);
        canvas.text_center(&SANS_22, &strings.volume_percent(alarm.volume), VOLUME, palette.text);
        for (rect, plus) in [(LESS, false), (MORE, true)] {
            let c = rect.center();
            canvas.fill(Rect::new(c.x - 11, c.y - 2, 22, 4), palette.accent);
            if plus {
                canvas.fill(Rect::new(c.x - 2, c.y - 11, 4, 22), palette.accent);
            }
        }
        let station = inside(STATION);
        let font = choose(&shown.station, station.w, &SANS_22, &SANS_19);
        let name = font.fit(&shown.station, station.w);
        canvas.text_center(font, &name, station, palette.station);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        alarm::Days,
        l10n::{EN, Language},
        painter::testing,
    };

    #[test]
    fn choices() {
        let alarm = Alarm::default();
        let tap = |rect: Rect| Timers::tap(rect.center(), alarm);
        assert_eq!(tap(BACK), Choice::Back);
        assert_eq!(tap(sleep_button(2)), Choice::Sleep(30));
        assert_eq!(tap(SWITCH), Choice::Alarm(Alarm { on: true, ..alarm }));
        assert_eq!(tap(upper(HOUR)), Choice::Alarm(Alarm { hour: 8, ..alarm }));
        assert_eq!(tap(lower(MINUTE)), Choice::Alarm(Alarm { minute: 55, ..alarm }));
        assert_eq!(tap(DAYS), Choice::Alarm(Alarm { days: Days::Work, ..alarm }));
        assert_eq!(tap(MORE), Choice::Alarm(Alarm { volume: 35, ..alarm }));
        assert_eq!(tap(VOLUME), Choice::Nothing);
    }

    #[test]
    fn parts_look_like_the_whole_screen() {
        let (mut parts, mut whole) = (testing::painter(), testing::painter());
        let mut timers = Timers::new(&EN);
        let off = Shown { sleep: None, alarm: Alarm::default(), station: "A".into(), minute: None };
        let alarm = Alarm { on: true, ..off.alarm };
        let on = Shown { alarm, ..off.clone() };
        let asleep = Shown { sleep: Some((90, 90)), ..on.clone() };
        for shown in [off.clone(), on, asleep, off] {
            assert!(timers.render(&mut parts, shown.clone()).is_ok());
            assert!(Timers::new(&EN).render(&mut whole, shown).is_ok());
            assert!(parts.panel() == whole.panel());
        }
    }

    #[test]
    fn everything_fits() {
        for strings in Language::ALL.map(Language::strings) {
            assert!(BOLD_24.width(&strings.sleep(Some(90))) <= SLEEP_CAPTION.w);
            assert!(BOLD_24.width(strings.alarm) <= SWITCH.w);
            assert!(SANS_22.width(&strings.volume_percent(100)) <= VOLUME.w - 2 * STEP_WIDTH);
            for minutes in SLEEP {
                assert!(SANS_22.width(&strings.minutes(minutes)) <= sleep_button(0).w - 8);
            }
            for days in Days::ALL {
                assert!(SANS_22.width(strings.days(days)) <= DAYS.w - 24);
            }
        }
    }
}
