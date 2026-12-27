//! The way to the skins and what belongs to every skin: clock, loudness, screensaver and the effect
//! of an old monitor.

use crate::{
    canvas::Canvas,
    font::SANS_22,
    geometry::{Point, Rect},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::{
        pager::{self, BACK, CLOCK, ICON, Minute, Pager},
        skins::{self, SAMPLES_WIDTH},
    },
    skin::{Look, Saver},
};

/// Opens the skins.
pub const SKINS: Rect = pager::wide_cell(0);
pub const CRT: Rect = pager::wide_cell(1);
/// Every tap chooses the next clock, and so on.
pub const CLOCK_FACE: Rect = pager::cell(0, 2);
pub const METER: Rect = pager::cell(1, 2);
pub const SAVER: Rect = pager::cell(0, 3);
/// Only with a screensaver.
const DELAY: Rect = pager::cell(1, 3);

/// Between the name of the skin and its colours.
const GAP: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    Skins,
    Look(Look),
}

pub struct Appearance {
    strings: &'static Strings,
    shown: Option<(Look, Minute)>,
}

impl Appearance {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, shown: None }
    }

    /// The display shows something else now.
    pub fn open(&mut self) {
        self.shown = None;
    }

    pub fn tap(p: Point, current: Look) -> Choice {
        if BACK.contains(p) {
            Choice::Back
        } else if SKINS.contains(p) {
            Choice::Skins
        } else if CLOCK_FACE.contains(p) {
            Choice::Look(Look { clock: current.clock.next(), ..current })
        } else if METER.contains(p) {
            Choice::Look(Look { meter: current.meter.next(), ..current })
        } else if SAVER.contains(p) {
            Choice::Look(Look { saver: current.saver.next(), ..current })
        } else if DELAY.contains(p) && current.saver != Saver::Off {
            Choice::Look(Look { delay: current.delay.next(), ..current })
        } else if CRT.contains(p) {
            Choice::Look(Look { crt: !current.crt, ..current })
        } else {
            Choice::Nothing
        }
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        look: Look,
        minute: Minute,
    ) -> Result<(), P::Error> {
        let last = self.shown.replace((look, minute));
        let draw = |canvas: &mut Canvas| self.draw(canvas, look, minute);
        match last {
            Some(last) if last == (look, minute) => Ok(()),
            Some((last, _)) if last == look => painter.paint(CLOCK, draw),
            _ => painter.paint(Rect::SCREEN, draw),
        }
    }

    fn draw(&self, canvas: &mut Canvas, look: Look, minute: Minute) {
        let strings = self.strings;
        canvas.gear(ICON, canvas.palette.text);
        Pager::two_columns().draw(canvas, strings, strings.appearance, minute, 0);

        pager::draw_cell(canvas, SKINS, false);
        let skin = strings.current_skin(look.skin);
        let width = SANS_22.width(&skin);
        let left = SKINS.center().x - (width + GAP + SAMPLES_WIDTH) / 2;
        canvas.text_left(&SANS_22, &skin, Rect { x: left, ..SKINS }, canvas.palette.text);
        skins::draw_samples(canvas, Rect { x: left + width + GAP, ..SKINS }, look.skin);

        for (rect, text) in [
            (CLOCK_FACE, strings.clock_face(look.clock)),
            (METER, strings.meter(look.meter)),
            (SAVER, strings.saver(look.saver)),
        ] {
            pager::draw_cell(canvas, rect, false);
            canvas.text_center(&SANS_22, text, rect, canvas.palette.text);
        }
        if look.saver != Saver::Off {
            pager::draw_cell(canvas, DELAY, false);
            let delay = strings.delay(look.delay);
            canvas.text_center(&SANS_22, &delay, DELAY, canvas.palette.text);
        }
        pager::draw_cell(canvas, CRT, look.crt);
        canvas.text_center(&SANS_22, strings.crt, CRT, canvas.palette.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        l10n::Language,
        skin::{ClockFace, Delay, MeterStyle, Skin},
    };

    #[test]
    fn choices() {
        let current = Look::default();
        let tap = |rect: Rect, look| Appearance::tap(rect.center(), look);
        assert_eq!(tap(SKINS, current), Choice::Skins);
        let crt = Look { crt: true, ..current };
        assert_eq!(tap(CRT, current), Choice::Look(crt));
        assert_eq!(tap(CRT, crt), Choice::Look(current));
        let analog = Look { clock: ClockFace::Analog, ..current };
        assert_eq!(tap(CLOCK_FACE, current), Choice::Look(analog));
        let levels = Look { meter: MeterStyle::Levels, ..current };
        assert_eq!(tap(METER, current), Choice::Look(levels));
        assert_eq!(tap(DELAY, current), Choice::Nothing);
        let clock = Look { saver: Saver::Clock, ..current };
        assert_eq!(tap(SAVER, current), Choice::Look(clock));
        let later = Look { delay: Delay::Fifteen, ..clock };
        assert_eq!(tap(DELAY, clock), Choice::Look(later));
        assert_eq!(tap(BACK, current), Choice::Back);
        assert_eq!(tap(pager::cell(0, 5), current), Choice::Nothing);
    }

    #[test]
    fn everything_fits() {
        const ROOM: i32 = METER.w - 24;
        for strings in Language::ALL.map(Language::strings) {
            assert!(SANS_22.width(strings.crt) <= CRT.w - 24);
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
                assert!(SANS_22.width(&strings.delay(delay)) <= ROOM);
            }
            for skin in Skin::ALL {
                let width = SANS_22.width(&strings.current_skin(skin));
                assert!(width + GAP + SAMPLES_WIDTH <= SKINS.w - 24);
            }
        }
    }
}
