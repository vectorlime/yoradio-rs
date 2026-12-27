//! The volume, shown while it is being changed.

use alloc::string::ToString;

use crate::{
    canvas::Canvas,
    font::{BOLD_27, CLOCK_56},
    geometry::{Rect, WIDTH},
    l10n::Strings,
    painter::{Painter, Panel},
    screens::player::{View, draw_footer},
};

const HEADER: Rect = Rect::new(0, 3, WIDTH, BOLD_27.height());
const NUMBER: Rect = Rect::new(200, 180, 400, 130);
const NUMBER_BASELINE: i32 = 300;

pub fn render<P: Panel>(
    painter: &mut Painter<P>,
    view: &View,
    strings: &Strings,
    first: bool,
) -> Result<(), P::Error> {
    let draw = |canvas: &mut Canvas| {
        canvas.text_center(&BOLD_27, strings.volume, HEADER, canvas.palette.station);
        let number = view.volume.to_string();
        let x = (WIDTH - CLOCK_56.width(&number)) / 2;
        canvas.text(&CLOCK_56, &number, x, NUMBER_BASELINE, canvas.palette.pale);
        draw_footer(canvas, view, strings);
    };
    if first {
        return painter.paint(Rect::SCREEN, draw);
    }
    painter.paint(NUMBER, draw)?;
    painter.paint(Rect::new(0, 362, WIDTH, 40), draw)
}
