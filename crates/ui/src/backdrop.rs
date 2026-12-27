//! The background of the skin and the fixed decorations of the player screen painted into it.

use alloc::{vec, vec::Vec};

use crate::{
    canvas::Canvas,
    color::Color,
    geometry::{PIXELS, Point, Rect},
    scenery,
    screens::{
        analog, nixie,
        player::{BUTTONS, Button, CLOCK_FRAME, SETTINGS, STATUS_BAR},
    },
    skin::{ClockFace, Look, Skin},
};

/// Which picture is behind the widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The picture alone.
    Plain,
    /// With the frames and icons of the player screen.
    Player,
}

pub struct Backdrop {
    skin: Skin,
    clock: ClockFace,
    plain: Vec<Color>,
    player: Vec<Color>,
}

impl Backdrop {
    pub fn new(look: Look) -> Self {
        let Look { skin, clock, .. } = look;
        let mut backdrop = Self { skin, clock, plain: vec![0; PIXELS], player: vec![0; PIXELS] };
        backdrop.draw();
        backdrop
    }

    pub const fn skin(&self) -> Skin {
        self.skin
    }

    pub fn set_look(&mut self, look: Look) {
        let (skin, clock) = (self.skin, self.clock);
        self.skin = look.skin;
        self.clock = look.clock;
        if look.skin != skin {
            self.draw();
        } else if look.clock != clock {
            self.draw_player();
        }
    }

    pub fn layer(&self, layer: Layer) -> &[Color] {
        match layer {
            Layer::Plain => &self.plain,
            Layer::Player => &self.player,
        }
    }

    fn draw(&mut self) {
        let Self { skin, plain, player, .. } = self;
        let skin = *skin;
        scenery::shade(skin, plain);
        let palette = skin.palette();
        // No glass here, so the picture behind it does not matter.
        scenery::draw(skin, &mut Canvas::new(plain, Rect::SCREEN, player, palette));
        self.draw_player();
    }

    fn draw_player(&mut self) {
        let Self { skin, clock, plain, player } = self;
        player.copy_from_slice(plain);
        decorate(&mut Canvas::new(player, Rect::SCREEN, plain, skin.palette()), *clock);
    }
}

fn decorate(canvas: &mut Canvas, clock: ClockFace) {
    // The line under the station name, with a soft glow.
    for d in 1..=4u8 {
        let y = i32::from(d);
        canvas.round(Rect::new(8, 57 - y, 784, 1), 0, canvas.palette.accent, 70 / d);
        canvas.round(Rect::new(8, 59 + y, 784, 1), 0, canvas.palette.accent, 70 / d);
    }
    canvas.round(Rect::new(8, 57, 784, 3), 1, canvas.palette.accent, 255);

    match clock {
        ClockFace::Digital => panel(canvas, CLOCK_FRAME, 18, 140),
        ClockFace::Analog => {
            panel(canvas, analog::FRAME, 18, 140);
            analog::draw_dial(canvas);
        }
        // The cards need no frame.
        ClockFace::Flip => {}
        ClockFace::Nixie => nixie::draw_tubes(canvas),
    }
    if clock != ClockFace::Analog {
        // Lines on both sides of the date.
        for i in 0..230 {
            let alpha = (110 * i / 230) as u8;
            canvas.round(Rect::new(36 + i, 303, 1, 2), 0, canvas.palette.highlight, alpha);
            canvas.round(Rect::new(764 - i, 303, 1, 2), 0, canvas.palette.highlight, alpha);
        }
    }

    panel(canvas, SETTINGS, 16, 170);
    canvas.gear(SETTINGS.center(), canvas.palette.text);

    panel(canvas, STATUS_BAR, 20, 130);
    globe(canvas, Point { x: 34, y: 382 });
    speaker(canvas, Point { x: 326, y: 382 });
    wifi(canvas, Point { x: 632, y: 392 });

    for (button, rect) in BUTTONS {
        panel(canvas, rect, 16, 170);
        let center = rect.center();
        match button {
            Button::List => list_icon(canvas, center),
            Button::Previous => skip_icon(canvas, center, -1),
            Button::Next => skip_icon(canvas, center, 1),
            // Changes with the player, so it is a widget.
            Button::Play => {}
        }
    }
}

/// The frame of a widget or a button.
pub fn panel(canvas: &mut Canvas, rect: Rect, radius: i32, alpha: u8) {
    canvas.round(rect, radius, canvas.palette.panel, alpha);
    canvas.ring(rect, radius, 2, canvas.palette.edge, 230);
}

fn globe(canvas: &mut Canvas, c: Point) {
    for radius in [10.0, 10.5, 11.0] {
        canvas.arc(c, (radius, radius), (0, 359), 2, canvas.palette.text);
    }
    canvas.fill(Rect::new(c.x - 10, c.y, 21, 1), canvas.palette.text);
    canvas.fill(Rect::new(c.x - 8, c.y - 6, 17, 1), canvas.palette.text);
    canvas.fill(Rect::new(c.x - 8, c.y + 6, 17, 1), canvas.palette.text);
    canvas.fill(Rect::new(c.x, c.y - 10, 1, 21), canvas.palette.text);
    canvas.arc(c, (5.5, 10.5), (0, 359), 4, canvas.palette.text);
}

fn speaker(canvas: &mut Canvas, c: Point) {
    let at = |dx, dy| Point { x: c.x + dx, y: c.y + dy };
    canvas.fill(Rect::new(c.x - 12, c.y - 5, 7, 10), canvas.palette.text);
    canvas.triangle([at(-6, -5), at(2, -12), at(2, 12)], canvas.palette.text);
    canvas.triangle([at(-6, -5), at(-6, 5), at(2, 12)], canvas.palette.text);
    for radius in [7.0, 8.0, 13.0, 14.0] {
        canvas.arc(at(2, 0), (radius, radius), (-45, 45), 3, canvas.palette.text);
    }
}

/// `c` is the dot at the bottom.
fn wifi(canvas: &mut Canvas, c: Point) {
    canvas.disc(c, 2, canvas.palette.text);
    for radius in [6.0, 7.0, 13.0, 14.0, 20.0, 21.0] {
        canvas.arc(c, (radius, radius), (-135, -45), 2, canvas.palette.text);
    }
}

fn list_icon(canvas: &mut Canvas, c: Point) {
    for dy in [-11, 0, 11] {
        canvas.round(Rect::new(c.x - 20, c.y + dy - 3, 40, 6), 3, canvas.palette.text, 255);
    }
}

/// Two triangles and a bar; `direction` -1 points to the left, 1 to the right.
fn skip_icon(canvas: &mut Canvas, c: Point, direction: i32) {
    let at = |dx, dy| Point { x: c.x + dx * direction, y: c.y + dy };
    let bar = if direction < 0 { c.x - 20 } else { c.x + 15 };
    canvas.fill(Rect::new(bar, c.y - 13, 5, 27), canvas.palette.text);
    canvas.triangle([at(15, 0), at(0, -13), at(0, 13)], canvas.palette.text);
    canvas.triangle([at(0, 0), at(-15, -13), at(-15, 13)], canvas.palette.text);
}
