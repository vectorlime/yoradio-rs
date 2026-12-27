//! The language and the ways to the other settings.

use alloc::{format, string::String};

use crate::{
    canvas::Canvas,
    font::SANS_22,
    geometry::{Point, Rect},
    l10n::{Language, Locale, offset},
    painter::{Painter, Panel},
    screens::{
        ferris,
        pager::{self, BACK, CLOCK, ICON, Minute, Pager},
    },
};

const LANGUAGES: [(Language, Rect); Language::ALL.len()] =
    [(Language::English, pager::cell(0, 0)), (Language::Russian, pager::cell(1, 0))];

/// Opens the equalizer.
pub const EQUALIZER: Rect = pager::cell(0, 1);
/// Opens the looks.
pub const APPEARANCE: Rect = pager::cell(1, 1);
/// Opens the sleep timer and the alarm.
pub const TIMERS: Rect = wide(2);
/// Opens the time zones.
pub const ZONES: Rect = wide(3);

/// A cell across both columns.
const fn wide(row: i32) -> Rect {
    let (left, right) = (pager::cell(0, row), pager::cell(1, row));
    Rect::new(left.x, left.y, right.right() - left.x, left.h)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Appearance,
    Equalizer,
    Timers,
    Zones,
    Language(Language),
}

#[derive(Default)]
pub struct Settings {
    shown: Option<(Locale, Minute)>,
}

impl Settings {
    pub fn open(&mut self) {
        self.shown = None;
    }

    pub fn tap(p: Point) -> Choice {
        if let Some((language, _)) = LANGUAGES.into_iter().find(|(_, rect)| rect.contains(p)) {
            return Choice::Language(language);
        }
        [
            (BACK, Choice::Back),
            (APPEARANCE, Choice::Appearance),
            (EQUALIZER, Choice::Equalizer),
            (TIMERS, Choice::Timers),
            (ZONES, Choice::Zones),
        ]
        .into_iter()
        .find(|(rect, _)| rect.contains(p))
        .map_or(Choice::Nothing, |(_, choice)| choice)
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        locale: Locale,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let last = self.shown.replace((locale, minute));
        let draw = |canvas: &mut Canvas| draw(canvas, locale, minute);
        match last {
            Some(last) if last == (locale, minute) => Ok(()),
            Some((last, _)) if last == locale => painter.paint(CLOCK, draw),
            _ => painter.paint(Rect::SCREEN, draw),
        }
    }
}

fn draw(canvas: &mut Canvas, locale: Locale, minute: Minute) {
    let strings = locale.language.strings();
    canvas.gear(ICON, canvas.palette.text);
    ferris::draw(canvas);
    Pager::new(0).draw(canvas, strings, strings.settings, minute, 0);

    for (language, rect) in LANGUAGES {
        pager::draw_cell(canvas, rect, language == locale.language);
        canvas.text_center(&SANS_22, language.strings().language, rect, canvas.palette.text);
    }
    for (rect, text) in [
        (EQUALIZER, strings.equalizer),
        (APPEARANCE, strings.appearance),
        (TIMERS, strings.timers),
        (ZONES, &zone_label(locale)),
    ] {
        pager::draw_cell(canvas, rect, false);
        canvas.text_center(&SANS_22, text, rect, canvas.palette.text);
    }
}

fn zone_label(Locale { language, zone }: Locale) -> String {
    let strings = language.strings();
    format!("{}: {}, {}", strings.time_zone, strings.city(zone), offset(zone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Zone;

    #[test]
    fn choices() {
        let russian = Choice::Language(Language::Russian);
        assert_eq!(Settings::tap(pager::cell(1, 0).center()), russian);
        assert_eq!(Settings::tap(APPEARANCE.center()), Choice::Appearance);
        assert_eq!(Settings::tap(EQUALIZER.center()), Choice::Equalizer);
        assert_eq!(Settings::tap(TIMERS.center()), Choice::Timers);
        assert_eq!(Settings::tap(ZONES.center()), Choice::Zones);
        assert_eq!(Settings::tap(BACK.center()), Choice::Back);
        assert_eq!(Settings::tap(pager::cell(0, 5).center()), Choice::Nothing);
    }

    #[test]
    fn every_zone_fits() {
        for language in Language::ALL {
            for zone in Zone::ALL {
                let label = zone_label(Locale { language, zone });
                assert!(SANS_22.width(&label) <= ZONES.w - 32, "{label}");
            }
        }
    }
}
