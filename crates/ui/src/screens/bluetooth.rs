//! The Bluetooth speakers nearby: the chosen one and those that can be chosen.

use crate::{
    bluetooth::{Bluetooth, Status},
    canvas::Canvas,
    font::{SANS_19, SANS_22, choose},
    geometry::{Point, Rect},
    l10n::{BLUETOOTH, Strings},
    painter::{Painter, Panel},
    screens::pager::{self, CLOCK, ICON, Minute, Pager, Tap},
};

const MARGIN: i32 = 20;
/// Between the name and what is said about the speaker.
const GAP: i32 = 16;
/// The place of the cross.
const CROSS: i32 = 44;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Nothing,
    Back,
    /// One of `Bluetooth::found`.
    Speaker(usize),
    /// Disconnect from the chosen one.
    Forget,
}

pub struct Speakers {
    strings: &'static Strings,
    pager: Pager,
    shown: Option<(Bluetooth, usize, Minute)>,
}

/// The chosen speaker is the first one.
fn count(bluetooth: &Bluetooth) -> usize {
    usize::from(bluetooth.speaker.is_some()) + bluetooth.found.len()
}

impl Speakers {
    pub const fn new(strings: &'static Strings) -> Self {
        Self { strings, pager: Pager::wide(), shown: None }
    }

    pub fn open(&mut self) {
        self.pager.open(None);
        self.shown = None;
    }

    pub fn next_page(&mut self, bluetooth: &Bluetooth) {
        self.pager.next(count(bluetooth));
    }

    pub fn previous_page(&mut self, bluetooth: &Bluetooth) {
        self.pager.previous(count(bluetooth));
    }

    pub fn tap(&mut self, p: Point, bluetooth: &Bluetooth) -> Choice {
        match (self.pager.tap(p, count(bluetooth)), &bluetooth.speaker) {
            (Tap::Nothing, _) => Choice::Nothing,
            (Tap::Back, _) => Choice::Back,
            (Tap::Item(0), Some(_)) => Choice::Forget,
            (Tap::Item(index), Some(_)) => Choice::Speaker(index - 1),
            (Tap::Item(index), None) => Choice::Speaker(index),
        }
    }

    pub fn render<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        bluetooth: &Bluetooth,
        minute: Minute,
    ) -> Result<(), P::Error> {
        self.pager.limit(count(bluetooth));
        let page = self.pager.page();
        let area = match &self.shown {
            Some((last, last_page, last_minute)) if (last, *last_page) == (bluetooth, page) => {
                if *last_minute == minute {
                    return Ok(());
                }
                CLOCK
            }
            _ => Rect::SCREEN,
        };
        painter.paint(area, |canvas| self.draw(canvas, bluetooth, minute))?;
        self.shown = Some((bluetooth.clone(), page, minute));
        Ok(())
    }

    fn draw(&self, canvas: &mut Canvas, bluetooth: &Bluetooth, minute: Minute) {
        let strings = self.strings;
        let title = match bluetooth.status {
            Status::Failed => strings.no_answer,
            Status::Searching if !bluetooth.connected => strings.searching,
            _ => BLUETOOTH,
        };
        canvas.bluetooth(ICON, canvas.palette.text);
        self.pager.draw(canvas, strings, title, minute, count(bluetooth));
        if count(bluetooth) == 0 {
            let available = bluetooth.status != Status::Unavailable;
            let text = if available { strings.pairing } else { strings.no_bluetooth };
            canvas.text_left(&SANS_22, text, self.pager.place(0), canvas.palette.text);
        }

        let chosen = bluetooth.speaker.iter().map(|name| (name, true));
        let all = chosen.chain(bluetooth.found.iter().map(|name| (name, false)));
        let per_page = self.pager.per_page();
        let shown = all.skip(self.pager.page() * per_page).take(per_page);
        for (index, (name, chosen)) in shown.enumerate() {
            let rect = self.pager.place(index);
            pager::draw_cell(canvas, rect, chosen && bluetooth.connected);
            let mut place = Rect { x: rect.x + MARGIN, w: rect.w - 2 * MARGIN, ..rect };
            if chosen {
                let state =
                    if bluetooth.connected { strings.connected } else { strings.connecting };
                let width = SANS_19.width(state);
                let right = Rect { x: rect.right() - CROSS - width, w: width, ..rect };
                canvas.text_left(&SANS_19, state, right, canvas.palette.highlight);
                draw_cross(canvas, Point { x: rect.right() - CROSS / 2, y: rect.center().y });
                place.w = right.x - place.x - GAP;
            }
            let font = choose(name, place.w, &SANS_22, &SANS_19);
            canvas.text_left(font, &font.fit(name, place.w), place, canvas.palette.text);
        }
    }
}

fn draw_cross(canvas: &mut Canvas, c: Point) {
    let (x, y) = (c.x as f32, c.y as f32);
    canvas.stroke((x - 7.0, y - 7.0), (x + 7.0, y + 7.0), 2.5, canvas.palette.text);
    canvas.stroke((x - 7.0, y + 7.0), (x + 7.0, y - 7.0), 2.5, canvas.palette.text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{font::BOLD_27, l10n::Language, screens::pager::TITLE};

    #[test]
    fn the_texts_fit() {
        for language in Language::ALL {
            let strings = language.strings();
            for title in [strings.searching, strings.no_answer, BLUETOOTH] {
                assert!(BOLD_27.width(title) <= TITLE.w, "{title}");
            }
            for text in [strings.pairing, strings.no_bluetooth] {
                assert!(SANS_22.width(text) <= pager::wide_cell(0).w, "{text}");
            }
        }
    }
}
