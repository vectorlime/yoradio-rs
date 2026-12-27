//! The clock with gas discharge tubes: in each of them a digit of glowing wire.

use libm::{cosf, sinf, sqrtf};

use crate::{
    canvas::Canvas,
    color::blend,
    geometry::Rect,
    painter::{Painter, Panel},
    screens::player::Time,
};

/// The digits are drawn in a box one unit wide and this high.
const HEIGHT: f32 = 1.8;

/// A piece of wire, in units of the width of a digit; y grows downwards.
#[derive(Clone, Copy, PartialEq)]
enum Wire {
    Line((f32, f32), (f32, f32)),
    /// Center, radius and two angles in degrees; 0 is to the right, 90 is down.
    Arc((f32, f32), f32, (f32, f32)),
}

use Wire::{Arc, Line};

static DIGITS: [&[Wire]; 10] = [
    &[
        Arc((0.5, 0.5), 0.5, (180.0, 360.0)),
        Line((1.0, 0.5), (1.0, 1.3)),
        Arc((0.5, 1.3), 0.5, (0.0, 180.0)),
        Line((0.0, 1.3), (0.0, 0.5)),
    ],
    &[Line((0.2, 0.35), (0.55, 0.0)), Line((0.55, 0.0), (0.55, HEIGHT))],
    &[
        Arc((0.5, 0.5), 0.5, (180.0, 402.0)),
        Line((0.871, 0.835), (0.0, HEIGHT)),
        Line((0.0, HEIGHT), (1.0, HEIGHT)),
    ],
    &[Arc((0.5, 0.42), 0.42, (195.0, 450.0)), Arc((0.5, 1.32), 0.48, (270.0, 525.0))],
    &[
        Line((0.78, HEIGHT), (0.78, 0.0)),
        Line((0.78, 0.0), (0.0, 1.25)),
        Line((0.0, 1.25), (1.0, 1.25)),
    ],
    &[
        Line((0.92, 0.0), (0.16, 0.0)),
        Line((0.16, 0.0), (0.082, 0.946)),
        Arc((0.48, 1.28), 0.52, (220.0, 510.0)),
    ],
    &[Arc((0.5, 1.3), 0.5, (0.0, 360.0)), Line((0.75, 0.0), (0.081, 1.027))],
    &[Line((0.0, 0.0), (1.0, 0.0)), Line((1.0, 0.0), (0.35, HEIGHT))],
    &[Arc((0.5, 0.42), 0.42, (0.0, 360.0)), Arc((0.5, 1.32), 0.48, (0.0, 360.0))],
    &[Arc((0.5, 0.5), 0.5, (0.0, 360.0)), Line((0.25, HEIGHT), (0.919, 0.773))],
];

/// In one digit.
const MOST_WIRES: usize = 4;

/// Two dots.
static COLON: &[Wire] = &[Line((0.5, 0.45), (0.5, 0.45)), Line((0.5, 1.35), (0.5, 1.35))];

/// A wire in its place on the screen, prepared for measuring distances.
#[derive(Clone, Copy)]
enum Placed {
    Line { from: (f32, f32), along: (f32, f32), length_squared: f32 },
    Arc { center: (f32, f32), radius: f32, middle: (f32, f32), reach: f32, ends: [(f32, f32); 2] },
}

fn distance((ax, ay): (f32, f32), (bx, by): (f32, f32)) -> f32 {
    sqrtf((ax - bx) * (ax - bx) + (ay - by) * (ay - by))
}

impl Wire {
    fn place(self, (x, y): (f32, f32), scale: f32) -> Placed {
        let at = |(px, py): (f32, f32)| (x + px * scale, y + py * scale);
        match self {
            Self::Line(from, to) => {
                let (from, to) = (at(from), at(to));
                let along = (to.0 - from.0, to.1 - from.1);
                let length_squared = (along.0 * along.0 + along.1 * along.1).max(f32::EPSILON);
                Placed::Line { from, along, length_squared }
            }
            Self::Arc(center, radius, (start, end)) => {
                let (center, radius) = (at(center), radius * scale);
                let direction = |degrees: f32| {
                    let angle = degrees.to_radians();
                    (cosf(angle), sinf(angle))
                };
                let ends = [start, end].map(|degrees| {
                    let (dx, dy) = direction(degrees);
                    (center.0 + radius * dx, center.1 + radius * dy)
                });
                Placed::Arc {
                    center,
                    radius,
                    middle: direction(f32::midpoint(start, end)),
                    reach: direction((end - start) / 2.0).0,
                    ends,
                }
            }
        }
    }
}

impl Placed {
    fn distance(self, p: (f32, f32)) -> f32 {
        match self {
            Self::Line { from, along, length_squared } => {
                let (dx, dy) = (p.0 - from.0, p.1 - from.1);
                let part = ((dx * along.0 + dy * along.1) / length_squared).clamp(0.0, 1.0);
                distance((dx, dy), (part * along.0, part * along.1))
            }
            Self::Arc { center, radius, middle, reach, ends } => {
                let from_center = distance(p, center);
                let toward = (p.0 - center.0) * middle.0 + (p.1 - center.1) * middle.1;
                // Compares the cosines of the angles from the middle of the arc.
                if toward >= from_center * reach {
                    (from_center - radius).abs()
                } else {
                    distance(p, ends[0]).min(distance(p, ends[1]))
                }
            }
        }
    }
}

struct Tube {
    rect: Rect,
    /// Width of a digit.
    scale: f32,
    /// Half the thickness of the wire.
    wire: f32,
    /// How far the gas around the wire glows.
    glow: f32,
    /// What glows at this time.
    lit: fn(Time) -> &'static [Wire],
}

const fn digit(rect: Rect, lit: fn(Time) -> &'static [Wire]) -> Tube {
    let large = rect.w > 60;
    let (scale, wire, glow) = if large { (40.0, 1.9, 16.0) } else { (22.0, 1.2, 10.0) };
    Tube { rect, scale, wire, glow, lit }
}

fn tens(value: u8) -> &'static [Wire] {
    DIGITS[usize::from(value / 10 % 10)]
}

fn units(value: u8) -> &'static [Wire] {
    DIGITS[usize::from(value % 10)]
}

static TUBES: [Tube; 7] = [
    digit(Rect::new(238, 170, 74, 116), |time| tens(time.hour)),
    digit(Rect::new(316, 170, 74, 116), |time| units(time.hour)),
    Tube {
        rect: Rect::new(394, 192, 18, 94),
        scale: 30.0,
        wire: 2.6,
        glow: 8.0,
        lit: |time| if time.second.is_multiple_of(2) { COLON } else { &[] },
    },
    digit(Rect::new(416, 170, 74, 116), |time| tens(time.minute)),
    digit(Rect::new(494, 170, 74, 116), |time| units(time.minute)),
    digit(Rect::new(578, 212, 43, 74), |time| tens(time.second)),
    digit(Rect::new(625, 212, 43, 74), |time| units(time.second)),
];

/// The socket at the lower end of a tube.
const SOCKET: i32 = 9;
/// Between the wires of the grid in front of the digits.
const GRID: usize = 6;

impl Tube {
    /// The part of the tube that is made of glass.
    const fn glass(&self) -> Rect {
        Rect { h: self.rect.h - SOCKET, ..self.rect }
    }

    /// The tube without the light, painted into the backdrop.
    fn draw_glass(&self, canvas: &mut Canvas) {
        let lamp = canvas.palette.lamp;
        let glass = self.glass();
        let radius = glass.w * 2 / 5;
        // The lower round end is hidden by the socket.
        let bulb = Rect { h: glass.h + radius, ..glass };
        canvas.clipped(glass, |canvas| {
            canvas.round(bulb, radius, lamp.glass, 235);
            let inside = Rect { y: glass.y + radius, h: glass.h - radius, ..glass }.grow(-5);
            for x in (inside.x..inside.right()).step_by(GRID) {
                canvas.round(Rect { x, w: 1, ..inside }, 0, lamp.metal, 50);
            }
            for y in (inside.y..inside.bottom()).step_by(GRID) {
                canvas.round(Rect { y, h: 1, ..inside }, 0, lamp.metal, 50);
            }
            canvas.ring(bulb, radius, 2, lamp.metal, 200);
        });
        let socket = Rect::new(glass.x, glass.bottom(), glass.w, SOCKET);
        canvas.round(socket, 3, lamp.metal, 255);
        canvas.round(Rect { h: 2, ..socket }, 1, lamp.shine, 70);
    }

    fn draw_light(&self, canvas: &mut Canvas, time: Option<Time>) {
        let wires = time.map_or(&[][..], self.lit);
        if wires.is_empty() || !canvas.touches(self.rect) {
            return;
        }
        let lamp = canvas.palette.lamp;
        let glass = self.glass();
        // Pixels are measured at their middle.
        let x = glass.x as f32 + (glass.w as f32 - self.scale) / 2.0;
        let y = glass.y as f32 + (glass.h as f32 - self.scale * HEIGHT) / 2.0 + 2.0;
        let mut placed = [None; MOST_WIRES];
        for (place, wire) in placed.iter_mut().zip(wires) {
            *place = Some(wire.place((x, y), self.scale));
        }
        canvas.shade(glass.grow(-2), |px, py| {
            let p = (px as f32 + 0.5, py as f32 + 0.5);
            let nearest = placed
                .iter()
                .flatten()
                .fold(f32::INFINITY, |nearest, wire| nearest.min(wire.distance(p)));
            let core = (self.wire + 0.5 - nearest).clamp(0.0, 1.0);
            let near = (1.0 - (nearest - self.wire) / self.glow).clamp(0.0, 1.0);
            let alpha = core.max(0.75 * near * near);
            (blend(lamp.glow, lamp.wire, (core * 255.0) as u8), (alpha * 255.0) as u8)
        });
    }
}

pub fn draw_tubes(canvas: &mut Canvas) {
    for tube in &TUBES {
        tube.draw_glass(canvas);
    }
}

pub fn draw_light(canvas: &mut Canvas, time: Option<Time>) {
    for tube in &TUBES {
        tube.draw_light(canvas, time);
    }
}

/// Shows `time` in place of `shown`: only the tubes that change are drawn again.
pub fn render<P: Panel>(
    painter: &mut Painter<P>,
    shown: Option<Time>,
    time: Option<Time>,
) -> Result<(), P::Error> {
    for tube in &TUBES {
        let lit = |time: Option<Time>| time.map(|time| (tube.lit)(time));
        if lit(shown) != lit(time) {
            painter.paint(tube.rect, |canvas| tube.draw_light(canvas, time))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backdrop::Layer, painter::testing};

    #[test]
    fn every_wire_of_a_digit_is_drawn() {
        assert!(DIGITS.iter().all(|wires| wires.len() <= MOST_WIRES));
    }

    #[test]
    fn changed_tubes_look_like_new_ones() {
        let show = |painter: &mut Painter<testing::Display>, time| {
            painter.paint(Rect::SCREEN, |canvas| draw_light(canvas, time))
        };
        let times = [(9, 59, 58), (9, 59, 59), (10, 0, 0), (23, 47, 16)]
            .map(|(hour, minute, second)| Some(Time { hour, minute, second }));
        let (mut kept, mut fresh) = (testing::painter(), testing::painter());
        for painter in [&mut kept, &mut fresh] {
            painter.set_layer(Layer::Player);
        }
        let mut shown = None;
        assert!(show(&mut kept, shown).is_ok());
        for time in times.into_iter().chain([None]) {
            assert!(render(&mut kept, shown, time).is_ok());
            assert!(show(&mut fresh, time).is_ok());
            assert!(kept.panel() == fresh.panel(), "{time:?}");
            shown = time;
        }
    }
}
