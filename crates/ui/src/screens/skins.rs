//! The choice of the skin.

use crate::{
    canvas::Canvas,
    font::SANS_22,
    geometry::{Point, Rect},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::pager::{self, CLOCK, ICON, Minute, Pager, Tap},
    skin::Skin,
};

const MARGIN: i32 = 16;
const SAMPLE_RADIUS: i32 = 8;
const SAMPLE_STEP: i32 = 22;
/// The three samples of the colours of a skin.
pub const SAMPLES_WIDTH: i32 = 3 * SAMPLE_STEP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Skin(Skin),
}

pub struct Skins {
    strings: &'static Strings,
    pager: Pager,
    /// The skin, the page and the time.
    shown: Option<(Skin, usize, Minute)>,
}

impl Skins {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, pager: Pager::two_columns(), shown: None }
    }

    /// Shows the page with this skin; the display shows something else now.
    pub fn open(&mut self, current: Skin) {
        self.pager.open(Skin::ALL.into_iter().position(|skin| skin == current));
        self.shown = None;
    }

    pub fn next_page(&mut self) {
        self.pager.next(Skin::ALL.len());
    }

    pub fn previous_page(&mut self) {
        self.pager.previous(Skin::ALL.len());
    }

    pub fn tap(&mut self, p: Point) -> Choice {
        match self.pager.tap(p, Skin::ALL.len()) {
            Tap::Nothing => Choice::Nothing,
            Tap::Back => Choice::Back,
            Tap::Item(index) => Choice::Skin(Skin::ALL[index]),
        }
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        current: Skin,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let next = (current, self.pager.page(), minute);
        let last = self.shown.replace(next);
        if last == Some(next) {
            return Ok(());
        }
        let same = last.is_some_and(|(skin, page, _)| (skin, page) == (next.0, next.1));
        let area = if same { CLOCK } else { Rect::SCREEN };
        painter.paint(area, |canvas| self.draw(canvas, current, minute))
    }

    fn draw(&self, canvas: &mut Canvas, current: Skin, minute: Minute) {
        let strings = self.strings;
        canvas.gear(ICON, canvas.palette.text);
        self.pager.draw(canvas, strings, strings.skins, minute, Skin::ALL.len());

        for (index, skin) in self.pager.shown(&Skin::ALL).iter().copied().enumerate() {
            let rect = self.pager.place(index);
            pager::draw_cell(canvas, rect, skin == current);
            let left = Rect { x: rect.x + MARGIN, ..rect };
            canvas.text_left(&SANS_22, strings.skin_name(skin), left, canvas.palette.text);
            let samples = Rect { x: rect.right() - MARGIN - SAMPLES_WIDTH, ..rect };
            draw_samples(canvas, samples, skin);
        }
    }
}

/// The colours of a skin, from the left side of the place.
pub fn draw_samples(canvas: &mut Canvas, place: Rect, skin: Skin) {
    let colors = skin.palette();
    let first = place.x + SAMPLE_STEP / 2;
    for (x, color) in
        (first..).step_by(SAMPLE_STEP as usize).zip([colors.panel, colors.station, colors.accent])
    {
        let center = Point { x, y: place.center().y };
        canvas.disc(center, SAMPLE_RADIUS + 1, canvas.palette.edge);
        canvas.disc(center, SAMPLE_RADIUS, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n::{EN, Language};

    #[test]
    fn choices() {
        let mut skins = Skins::new(&EN);
        skins.open(Skin::Sakura);
        assert_eq!(skins.tap(pager::cell(0, 0).center()), Choice::Skin(Skin::Classic));
        assert_eq!(skins.tap(pager::cell(0, 1).center()), Choice::Skin(Skin::Matrix));
        assert_eq!(skins.tap(pager::cell(1, 6).center()), Choice::Skin(Skin::Sakura));
        assert_eq!(skins.tap(pager::BACK.center()), Choice::Back);
    }

    #[test]
    fn every_name_fits() {
        let room = pager::cell(0, 0).w - 2 * MARGIN - SAMPLES_WIDTH - 8;
        for strings in Language::ALL.map(Language::strings) {
            for skin in Skin::ALL {
                assert!(SANS_22.width(strings.skin_name(skin)) <= room, "{skin:?}");
            }
        }
    }
}
