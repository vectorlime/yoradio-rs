//! The cover or the logo on the whole display.

use crate::{
    geometry::Rect,
    painter::{Painter, Panel},
    picture::Art,
};

pub fn render<P: Panel>(painter: &mut Painter<P>, art: &Art) -> Result<(), P::Error> {
    painter.paint(Rect::SCREEN, |canvas| canvas.picture(Rect::SCREEN, art.large(), 0))
}
