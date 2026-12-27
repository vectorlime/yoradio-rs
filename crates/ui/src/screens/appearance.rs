//! The choice of the skin and of what belongs to it: clock, loudness, screensaver and the effect of
//! an old monitor.

use crate::{
    canvas::Canvas,
    font::{SANS_14, SANS_22},
    geometry::{Point, Rect},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::pager::{self, CLOCK, ICON, Minute, Pager, Tap},
    skin::{Look, Saver, Skin},
};

/// The cells below.
pub const ROWS_ABOVE: usize = 2;
const MARGIN: i32 = 16;
const CRT: Rect = pager::cell(1, 0);
/// Every tap chooses the next clock, and so on.
const CLOCK_FACE: Rect = pager::cell(1, 1);
const METER: Rect = pager::cell(0, 0);
const SAVER: Rect = pager::cell(0, 1);
/// Below the buttons for the pages; only with a screensaver.
const DELAY: Rect = Rect::new(pager::BACK.x, 408, pager::BACK.w, 50);

const SAMPLE_RADIUS: i32 = 8;
const SAMPLE_STEP: i32 = 22;
/// The three samples of the colours of a skin.
const SAMPLES_WIDTH: i32 = 3 * SAMPLE_STEP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Look(Look),
}

pub struct Appearance {
    strings: &'static Strings,
    pager: Pager,
    /// The look, the page and the time.
    shown: Option<(Look, usize, Minute)>,
}

impl Appearance {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, pager: Pager::new(ROWS_ABOVE), shown: None }
    }

    /// Shows the page with this skin; the display shows something else now.
    pub fn open(&mut self, skin: Skin) {
        self.pager.open(Skin::ALL.into_iter().position(|other| other == skin));
        self.shown = None;
    }

    pub fn tap(&mut self, p: Point, current: Look) -> Choice {
        if CRT.contains(p) {
            return Choice::Look(Look { crt: !current.crt, ..current });
        }
        if CLOCK_FACE.contains(p) {
            return Choice::Look(Look { clock: current.clock.next(), ..current });
        }
        if METER.contains(p) {
            return Choice::Look(Look { meter: current.meter.next(), ..current });
        }
        if SAVER.contains(p) {
            return Choice::Look(Look { saver: current.saver.next(), ..current });
        }
        if DELAY.contains(p) && current.saver != Saver::Off {
            return Choice::Look(Look { delay: current.delay.next(), ..current });
        }
        match self.pager.tap(p, Skin::ALL.len()) {
            Tap::Nothing => Choice::Nothing,
            Tap::Back => Choice::Back,
            Tap::Item(index) => Choice::Look(Look { skin: Skin::ALL[index], ..current }),
        }
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        look: Look,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let next = (look, self.pager.page(), minute);
        let last = self.shown.replace(next);
        if last == Some(next) {
            return Ok(());
        }
        let same = last.is_some_and(|(look, page, _)| (look, page) == (next.0, next.1));
        let area = if same { CLOCK } else { Rect::SCREEN };
        painter.paint(area, |canvas| self.draw(canvas, look, minute))
    }

    fn draw(&self, canvas: &mut Canvas, look: Look, minute: Minute) {
        let strings = self.strings;
        canvas.gear(ICON, canvas.palette.text);
        self.pager.draw(canvas, strings, strings.appearance, minute, Skin::ALL.len());

        pager::draw_cell(canvas, CRT, look.crt);
        canvas.text_center(&SANS_22, strings.crt, CRT, canvas.palette.text);
        for (rect, text) in [
            (METER, strings.meter(look.meter)),
            (SAVER, strings.saver(look.saver)),
            (CLOCK_FACE, strings.clock_face(look.clock)),
        ] {
            pager::draw_cell(canvas, rect, false);
            canvas.text_center(&SANS_22, text, rect, canvas.palette.text);
        }
        if look.saver != Saver::Off {
            pager::panel(canvas, DELAY, 14);
            let (name, minutes) = strings.delay(look.delay);
            let upper = Rect { y: DELAY.y + 4, h: 21, ..DELAY };
            canvas.text_center(&SANS_14, name, upper, canvas.palette.text);
            let lower = Rect { y: upper.bottom(), ..upper };
            canvas.text_center(&SANS_14, &minutes, lower, canvas.palette.text);
        }

        for (index, skin) in self.pager.shown(&Skin::ALL).iter().copied().enumerate() {
            let rect = self.pager.place(index);
            pager::draw_cell(canvas, rect, skin == look.skin);
            let left = Rect { x: rect.x + MARGIN, ..rect };
            canvas.text_left(&SANS_22, strings.skin_name(skin), left, canvas.palette.text);
            let colors = skin.palette();
            let first = rect.right() - MARGIN - SAMPLES_WIDTH + SAMPLE_STEP / 2;
            for (x, color) in (first..).step_by(SAMPLE_STEP as usize).zip([
                colors.panel,
                colors.station,
                colors.accent,
            ]) {
                let center = Point { x, y: rect.center().y };
                canvas.disc(center, SAMPLE_RADIUS + 1, canvas.palette.edge);
                canvas.disc(center, SAMPLE_RADIUS, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        l10n::{EN, Language},
        skin::{ClockFace, Delay, MeterStyle},
    };

    #[test]
    fn choices() {
        let mut appearance = Appearance::new(&EN);
        let current = Look::default();
        let crt = Look { crt: true, ..current };
        assert_eq!(appearance.tap(CRT.center(), current), Choice::Look(crt));
        assert_eq!(appearance.tap(CRT.center(), crt), Choice::Look(current));
        let matrix = Look { skin: Skin::Matrix, ..crt };
        assert_eq!(appearance.tap(pager::cell(0, 3).center(), crt), Choice::Look(matrix));
        let analog = Look { clock: ClockFace::Analog, ..current };
        assert_eq!(appearance.tap(CLOCK_FACE.center(), current), Choice::Look(analog));
        let levels = Look { meter: MeterStyle::Levels, ..current };
        assert_eq!(appearance.tap(METER.center(), current), Choice::Look(levels));
        assert_eq!(appearance.tap(DELAY.center(), current), Choice::Nothing);
        let clock = Look { saver: Saver::Clock, ..current };
        assert_eq!(appearance.tap(SAVER.center(), current), Choice::Look(clock));
        let later = Look { delay: Delay::Fifteen, ..clock };
        assert_eq!(appearance.tap(DELAY.center(), clock), Choice::Look(later));
        assert_eq!(appearance.tap(pager::BACK.center(), current), Choice::Back);
    }

    #[test]
    fn the_page_with_the_skin_opens() {
        let mut appearance = Appearance::new(&EN);
        let current = Look { skin: Skin::Sakura, ..Look::default() };
        appearance.open(current.skin);
        let sunset = Look { skin: Skin::Sunset, ..current };
        assert_eq!(appearance.tap(pager::cell(0, 2).center(), current), Choice::Look(sunset));
        assert_eq!(appearance.tap(pager::DOWN.center(), current), Choice::Nothing);
        let classic = Look { skin: Skin::Classic, ..current };
        assert_eq!(appearance.tap(pager::cell(0, 2).center(), current), Choice::Look(classic));
    }

    #[test]
    fn everything_fits() {
        const ROOM: i32 = CRT.w - 24;
        const DELAY_ROOM: i32 = DELAY.w - 8;
        for strings in Language::ALL.map(Language::strings) {
            assert!(SANS_22.width(strings.crt) <= ROOM);
            for face in ClockFace::ALL {
                assert!(SANS_22.width(strings.clock_face(face)) <= ROOM);
            }
            for style in MeterStyle::ALL {
                assert!(SANS_22.width(strings.meter(style)) <= ROOM);
            }
            for saver in Saver::ALL {
                assert!(SANS_22.width(strings.saver(saver)) <= ROOM);
            }
            for delay in Delay::ALL {
                let (name, minutes) = strings.delay(delay);
                assert!(SANS_14.width(name) <= DELAY_ROOM);
                assert!(SANS_14.width(&minutes) <= DELAY_ROOM);
            }
            for skin in Skin::ALL {
                assert!(SANS_22.width(strings.skin_name(skin)) <= ROOM - MARGIN - SAMPLES_WIDTH);
            }
        }
    }
}
