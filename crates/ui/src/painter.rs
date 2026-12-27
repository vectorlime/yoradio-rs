//! Brings widgets to the display without flicker: every update is composed off screen first.

use alloc::{vec, vec::Vec};

use crate::{
    backdrop::{Backdrop, Layer},
    canvas::Canvas,
    color::Color,
    crt,
    geometry::{PIXELS, Rect},
    skin::Look,
};

/// The display.
pub trait Panel {
    type Error;

    /// Shows `pixels` (row by row) in `area`, which is inside the screen.
    fn show(&mut self, area: Rect, pixels: &[Color]) -> Result<(), Self::Error>;
}

pub struct Painter<P> {
    panel: P,
    backdrop: Backdrop,
    layer: Layer,
    crt: bool,
    scratch: Vec<Color>,
}

impl<P: Panel> Painter<P> {
    pub fn new(panel: P, backdrop: Backdrop) -> Self {
        Self { panel, backdrop, layer: Layer::Plain, crt: false, scratch: vec![0; PIXELS] }
    }

    pub fn panel(&self) -> &P {
        &self.panel
    }

    /// Changes the look of the following updates; what is on the display stays as it is.
    pub fn set_look(&mut self, look: Look) {
        self.crt = look.crt;
        self.backdrop.set_look(look);
    }

    /// Selects the picture behind the following updates.
    pub fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
    }

    /// Redraws `area`: the backdrop with whatever `draw` puts on it.
    pub fn paint(&mut self, area: Rect, draw: impl FnOnce(&mut Canvas)) -> Result<(), P::Error> {
        let Some(area) = area.intersect(Rect::SCREEN) else { return Ok(()) };
        let pixels = &mut self.scratch[..area.area()];
        let palette = self.backdrop.skin().palette();
        let mut canvas = Canvas::new(pixels, area, self.backdrop.layer(self.layer), palette);
        canvas.restore();
        draw(&mut canvas);
        if self.crt {
            crt::apply(area, pixels);
        }
        self.panel.show(area, pixels)
    }
}

/// A display in memory, to compare a part that was drawn again with the whole screen.
#[cfg(test)]
pub mod testing {
    use super::*;
    use crate::geometry::WIDTH;

    #[derive(Debug, PartialEq, Eq)]
    pub struct Display(Vec<Color>);

    impl Panel for Display {
        type Error = core::convert::Infallible;

        fn show(&mut self, area: Rect, pixels: &[Color]) -> Result<(), Self::Error> {
            for (row, line) in pixels.chunks_exact(area.w as usize).enumerate() {
                let start = (area.y as usize + row) * WIDTH as usize + area.x as usize;
                self.0[start..start + line.len()].copy_from_slice(line);
            }
            Ok(())
        }
    }

    pub fn painter() -> Painter<Display> {
        let backdrop = Backdrop::new(Look::default());
        Painter::new(Display(vec![0; PIXELS]), backdrop)
    }
}
