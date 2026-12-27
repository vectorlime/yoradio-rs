//! The cities to choose the time zone by.

use crate::{
    canvas::Canvas,
    clock::Zone,
    font::{SANS_19, SANS_22, choose},
    geometry::{Point, Rect},
    l10n::{Locale, Strings, offset},
    painter::{Painter, Panel},
    screens::pager::{self, CELLS, CLOCK, ICON, Minute, PAGE, Pager, Tap},
};

const MARGIN: i32 = 16;
/// Between the city and its offset.
const GAP: i32 = 8;

pub struct Zones {
    pager: Pager,
    shown: Option<Shown>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Shown {
    page: usize,
    locale: Locale,
    minute: Minute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Zone(Zone),
}

impl Default for Zones {
    fn default() -> Self {
        Self { pager: Pager::two_columns(), shown: None }
    }
}

impl Zones {
    /// Opens the page with the current time zone.
    pub fn open(&mut self, current: Zone) {
        self.pager.open(Zone::ALL.into_iter().position(|zone| zone == current));
        self.shown = None;
    }

    pub fn next_page(&mut self) {
        self.pager.next(Zone::ALL.len());
    }

    pub fn previous_page(&mut self) {
        self.pager.previous(Zone::ALL.len());
    }

    pub fn tap(&mut self, p: Point) -> Choice {
        match self.pager.tap(p, Zone::ALL.len()) {
            Tap::Nothing => Choice::Nothing,
            Tap::Back => Choice::Back,
            Tap::Item(index) => Choice::Zone(Zone::ALL[index]),
        }
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        locale: Locale,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let next = Shown { page: self.pager.page(), locale, minute };
        let last = self.shown.replace(next);
        let draw = |canvas: &mut Canvas| self.draw(canvas, &next);
        let Some(last) = last else {
            return painter.paint(Rect::SCREEN, draw);
        };
        if last.minute != next.minute {
            painter.paint(CLOCK, draw)?;
        }
        if (last.page, last.locale) != (next.page, next.locale) {
            painter.paint(CELLS, draw)?;
            painter.paint(PAGE, draw)?;
        }
        Ok(())
    }

    fn draw(&self, canvas: &mut Canvas, shown: &Shown) {
        let strings = shown.locale.language.strings();
        canvas.gear(ICON, canvas.palette.text);
        self.pager.draw(canvas, strings, strings.time_zone, shown.minute, Zone::ALL.len());

        let per_page = self.pager.per_page();
        let zones = Zone::ALL.into_iter().skip(shown.page * per_page).take(per_page);
        for (index, zone) in zones.enumerate() {
            draw_zone(canvas, self.pager.place(index), strings, zone, zone == shown.locale.zone);
        }
    }
}

fn draw_zone(canvas: &mut Canvas, rect: Rect, strings: &Strings, zone: Zone, current: bool) {
    pager::draw_cell(canvas, rect, current);
    let offset = offset(zone);
    let width = SANS_19.width(&offset);
    let right = Rect { x: rect.right() - MARGIN - width, w: width, ..rect };
    canvas.text_left(&SANS_19, &offset, right, canvas.palette.pale);
    let left = Rect { x: rect.x + MARGIN, w: right.x - rect.x - MARGIN - GAP, ..rect };
    let city = strings.city(zone);
    canvas.text_left(choose(city, left.w, &SANS_22, &SANS_19), city, left, canvas.palette.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n::Language;

    #[test]
    fn choices() {
        let mut zones = Zones::default();
        zones.open(Zone::Moscow);
        // Moscow is the 13th zone, a page has 14.
        assert_eq!(Zone::ALL.iter().position(|&zone| zone == Zone::Moscow), Some(12));
        assert_eq!(zones.tap(pager::cell(1, 5).center()), Choice::Zone(Zone::Moscow));
        assert_eq!(zones.tap(pager::BACK.center()), Choice::Back);
        zones.previous_page();
        assert_eq!(zones.tap(pager::cell(1, 6).center()), Choice::Nothing, "behind the last one");
        zones.next_page();
        assert_eq!(zones.tap(pager::cell(0, 0).center()), Choice::Zone(Zone::ALL[0]));
    }

    #[test]
    fn every_name_fits() {
        for language in Language::ALL {
            for zone in Zone::ALL {
                let width = SANS_19.width(language.strings().city(zone));
                let room = pager::cell(0, 0).w - 2 * MARGIN - GAP - SANS_19.width(&offset(zone));
                assert!(width <= room, "{zone:?}");
            }
        }
    }
}
