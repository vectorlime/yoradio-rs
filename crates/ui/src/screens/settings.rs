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
pub const TIMERS: Rect = pager::wide_cell(2);
/// Opens the time zones.
pub const ZONES: Rect = pager::wide_cell(3);
/// Makes all stations equally loud, or not.
pub const LEVELING: Rect = pager::wide_cell(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Appearance,
    Equalizer,
    Timers,
    Zones,
    Leveling,
    Language(Language),
}

#[derive(Default)]
pub struct Settings {
    shown: Option<(Locale, bool, Minute)>,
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
            (LEVELING, Choice::Leveling),
        ]
        .into_iter()
        .find(|(rect, _)| rect.contains(p))
        .map_or(Choice::Nothing, |(_, choice)| choice)
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        locale: Locale,
        leveling: bool,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let last = self.shown.replace((locale, leveling, minute));
        let draw = |canvas: &mut Canvas| draw(canvas, locale, leveling, minute);
        match last {
            Some(last) if last == (locale, leveling, minute) => Ok(()),
            Some((old, was, _)) if (old, was) == (locale, leveling) => painter.paint(CLOCK, draw),
            _ => painter.paint(Rect::SCREEN, draw),
        }
    }
}

fn draw(canvas: &mut Canvas, locale: Locale, leveling: bool, minute: Minute) {
    let strings = locale.language.strings();
    canvas.gear(ICON, canvas.palette.text);
    ferris::draw(canvas);
    Pager::two_columns().draw(canvas, strings, strings.settings, minute, 0);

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
    pager::draw_cell(canvas, LEVELING, leveling);
    canvas.text_center(&SANS_22, strings.leveling, LEVELING, canvas.palette.text);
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
        assert_eq!(Settings::tap(LEVELING.center()), Choice::Leveling);
        assert_eq!(Settings::tap(BACK.center()), Choice::Back);
        assert_eq!(Settings::tap(pager::cell(0, 5).center()), Choice::Nothing);
    }

    #[test]
    fn everything_fits() {
        for language in Language::ALL {
            assert!(SANS_22.width(language.strings().leveling) <= LEVELING.w - 32);
            for zone in Zone::ALL {
                let label = zone_label(Locale { language, zone });
                assert!(SANS_22.width(&label) <= ZONES.w - 32, "{label}");
            }
        }
    }
}
