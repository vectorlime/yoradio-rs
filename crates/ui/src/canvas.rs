//! Drawing into a part of the screen.

use alloc::vec;
use core::f32::consts::FRAC_1_SQRT_2;

use libm::{cosf, roundf, sinf, sqrtf};

use crate::{
    color::{Color, Palette, blend},
    font::Font,
    geometry::{PIXELS, Point, Rect, WIDTH},
    picture::Picture,
};

/// Pixels of `area`, addressed with screen coordinates. Everything outside is clipped.
pub struct Canvas<'a> {
    pixels: &'a mut [Color],
    area: Rect,
    /// The part of `area` that can be changed.
    clip: Rect,
    /// The whole-screen picture that glass panels let through.
    backdrop: &'a [Color],
    /// The colours of the skin.
    pub palette: &'static Palette,
}

impl<'a> Canvas<'a> {
    /// # Panics
    /// When the buffers do not match the area and the screen.
    pub fn new(
        pixels: &'a mut [Color],
        area: Rect,
        backdrop: &'a [Color],
        palette: &'static Palette,
    ) -> Self {
        assert_eq!(pixels.len(), area.area());
        assert_eq!(backdrop.len(), PIXELS);
        assert_eq!(area.intersect(Rect::SCREEN), Some(area));
        Self { pixels, area, clip: area, backdrop, palette }
    }

    /// Whether drawing into `rect` can change anything.
    pub fn touches(&self, rect: Rect) -> bool {
        self.area.intersect(rect).is_some()
    }

    /// Draws only what is inside of `clip`.
    pub fn clipped(&mut self, clip: Rect, draw: impl FnOnce(&mut Self)) {
        let whole = self.clip;
        let Some(part) = whole.intersect(clip) else { return };
        self.clip = part;
        draw(self);
        self.clip = whole;
    }

    /// Draws `area` with its height reduced to `height`, moved to its lower or its upper side.
    pub fn squashed(
        &mut self,
        area: Rect,
        height: i32,
        to_bottom: bool,
        draw: impl FnOnce(&mut Canvas),
    ) {
        let mut pixels = vec![0; area.area()];
        draw(&mut Canvas::new(&mut pixels, area, self.backdrop, self.palette));
        let top = if to_bottom { area.bottom() - height } else { area.y };
        for row in 0..height {
            let start = (row * area.h / height * area.w) as usize;
            for (x, &color) in (area.x..).zip(&pixels[start..start + area.w as usize]) {
                self.pixel(x, top + row, color);
            }
        }
    }

    /// Fills the canvas with the backdrop.
    pub fn restore(&mut self) {
        let width = self.area.w as usize;
        for (row, line) in self.pixels.chunks_exact_mut(width).enumerate() {
            let start = (self.area.y as usize + row) * WIDTH as usize + self.area.x as usize;
            line.copy_from_slice(&self.backdrop[start..start + width]);
        }
    }

    fn at(&mut self, x: i32, y: i32) -> Option<&mut Color> {
        if !self.clip.contains(Point { x, y }) {
            return None;
        }
        let index = (y - self.area.y) * self.area.w + x - self.area.x;
        self.pixels.get_mut(index as usize)
    }

    pub fn pixel(&mut self, x: i32, y: i32, color: Color) {
        if let Some(p) = self.at(x, y) {
            *p = color;
        }
    }

    fn mix(&mut self, x: i32, y: i32, color: Color, alpha: u8) {
        if let Some(p) = self.at(x, y) {
            *p = blend(*p, color, alpha);
        }
    }

    /// Replaces the pixel with the colour laid over the backdrop.
    fn glass_pixel(&mut self, x: i32, y: i32, color: Color, alpha: u8) {
        let backdrop = self.backdrop;
        if let Some(p) = self.at(x, y) {
            *p = blend(backdrop[(y * WIDTH + x) as usize], color, alpha);
        }
    }

    pub fn fill(&mut self, rect: Rect, color: Color) {
        let Some(part) = rect.intersect(self.clip) else { return };
        for y in part.y..part.bottom() {
            let start = ((y - self.area.y) * self.area.w + part.x - self.area.x) as usize;
            self.pixels[start..start + part.w as usize].fill(color);
        }
    }

    /// A glass panel: what was drawn before is replaced by the backdrop with the colour over it.
    pub fn glass(&mut self, rect: Rect, radius: i32, color: Color, alpha: u8) {
        self.round_rect(rect, radius, alpha, |canvas, x, y, a| canvas.glass_pixel(x, y, color, a));
    }

    /// A rounded rectangle over what was drawn before.
    pub fn round(&mut self, rect: Rect, radius: i32, color: Color, alpha: u8) {
        self.round_rect(rect, radius, alpha, |canvas, x, y, a| canvas.mix(x, y, color, a));
    }

    fn round_rect(
        &mut self,
        rect: Rect,
        radius: i32,
        alpha: u8,
        mut put: impl FnMut(&mut Self, i32, i32, u8),
    ) {
        if !self.touches(rect) {
            return;
        }
        let radius = radius.clamp(0, rect.w.min(rect.h) / 2);
        for row in 0..rect.h {
            let inset = round_inset(row, rect.h, radius);
            let whole = inset as i32;
            let edge_alpha = (f32::from(alpha) * (1.0 - (inset - whole as f32))) as u8;
            let (from, to) = (rect.x + whole, rect.right() - whole);
            for x in from.max(self.area.x)..to.min(self.area.right()) {
                let edge = inset > 0.0 && (x == from || x == to - 1);
                put(self, x, rect.y + row, if edge { edge_alpha } else { alpha });
            }
        }
    }

    /// The border of a rounded rectangle, `thickness` pixels wide, over what was drawn before.
    pub fn ring(&mut self, rect: Rect, radius: i32, thickness: i32, color: Color, alpha: u8) {
        for row in 0..rect.h {
            let outer = round_inset(row, rect.h, radius);
            let inner_row = row - thickness;
            let inner_height = rect.h - 2 * thickness;
            // Where the hole starts on this row; none on the first and last ones.
            let hole = (0..inner_height).contains(&inner_row).then(|| {
                round_inset(inner_row, inner_height, radius - thickness) + thickness as f32
            });
            for i in outer as i32..rect.w - outer as i32 {
                let from_side = (i as f32 + 0.5).min((rect.w - i) as f32 - 0.5);
                let mut cover = (from_side - outer + 0.5).min(1.0);
                if let Some(hole) = hole {
                    cover = cover.min(hole - from_side + 0.5);
                }
                if cover > 0.0 {
                    self.mix(rect.x + i, rect.y + row, color, (f32::from(alpha) * cover) as u8);
                }
            }
        }
    }

    /// Lays a colour with its alpha, both chosen for every pixel, over what was drawn before.
    pub fn shade(&mut self, rect: Rect, color: impl Fn(i32, i32) -> (Color, u8)) {
        let Some(part) = rect.intersect(self.clip) else { return };
        for y in part.y..part.bottom() {
            for x in part.x..part.right() {
                let (color, alpha) = color(x, y);
                self.mix(x, y, color, alpha);
            }
        }
    }

    pub fn line(&mut self, from: Point, to: Point, color: Color) {
        let (dx, dy) = ((to.x - from.x).abs(), -(to.y - from.y).abs());
        let (step_x, step_y) = ((to.x - from.x).signum(), (to.y - from.y).signum());
        let (mut x, mut y, mut error) = (from.x, from.y, dx + dy);
        loop {
            self.pixel(x, y, color);
            if x == to.x && y == to.y {
                return;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += step_x;
            }
            if twice <= dx {
                error += dx;
                y += step_y;
            }
        }
    }

    /// A smooth line with round ends.
    pub fn stroke(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
        let reach = width / 2.0 + 0.5;
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).max(f32::EPSILON);
        let side = |a: f32, b: f32| (a.min(b) - reach) as i32..=(a.max(b) + reach) as i32 + 1;
        for y in side(from.1, to.1) {
            for x in side(from.0, to.0) {
                let (px, py) = (x as f32 - from.0, y as f32 - from.1);
                let along = ((px * dx + py * dy) / length).clamp(0.0, 1.0);
                let (ox, oy) = (px - along * dx, py - along * dy);
                let distance = ox * ox + oy * oy;
                if distance < reach * reach {
                    let cover = (reach - sqrtf(distance)).min(1.0);
                    self.mix(x, y, color, (255.0 * cover) as u8);
                }
            }
        }
    }

    pub fn disc(&mut self, center: Point, radius: i32, color: Color) {
        for dy in -radius..=radius {
            let half = sqrtf((radius * radius + radius - dy * dy) as f32) as i32;
            self.fill(Rect::new(center.x - half, center.y + dy, 2 * half + 1, 1), color);
        }
    }

    /// Points of an ellipse between two angles in degrees, `step` degrees apart.
    pub fn arc(
        &mut self,
        center: Point,
        (rx, ry): (f32, f32),
        (from, to): (i32, i32),
        step: usize,
        color: Color,
    ) {
        for angle in (from..=to).step_by(step) {
            let radians = (angle as f32).to_radians();
            let dx = roundf(rx * cosf(radians)) as i32;
            let dy = roundf(ry * sinf(radians)) as i32;
            self.pixel(center.x + dx, center.y + dy, color);
        }
    }

    pub fn triangle(&mut self, corners: [Point; 3], color: Color) {
        let mut p = corners;
        p.sort_by_key(|p| p.y);
        let [top, middle, bottom] = p;
        // x on the side a-b at the row y
        let side = |a: Point, b: Point, y: i32| {
            if a.y == b.y { b.x } else { a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y) }
        };
        for y in top.y..=bottom.y {
            let long = side(top, bottom, y);
            let short = if y < middle.y { side(top, middle, y) } else { side(middle, bottom, y) };
            let mut span = (long.min(short), long.max(short));
            if y == middle.y {
                span = (span.0.min(middle.x), span.1.max(middle.x));
            }
            self.fill(Rect::new(span.0, y, span.1 - span.0 + 1, 1), color);
        }
    }

    /// A star with five points; `radius` is that of the points.
    pub fn star(&mut self, center: Point, radius: i32, color: Color) {
        let corner = |index: i32| {
            let length = radius as f32 * if index % 2 == 0 { 1.0 } else { 0.45 };
            let angle = ((index * 36 - 90) as f32).to_radians();
            let dx = roundf(length * cosf(angle)) as i32;
            let dy = roundf(length * sinf(angle)) as i32;
            Point { x: center.x + dx, y: center.y + dy }
        };
        for index in 0..10 {
            self.triangle([center, corner(index), corner(index + 1)], color);
        }
    }

    /// A smooth gear with eight teeth and a hole.
    /// The sign of Bluetooth, 30 pixels high.
    pub fn bluetooth(&mut self, center: Point, color: Color) {
        let at = |(x, y)| (center.x as f32 + x, center.y as f32 + y);
        let corners =
            [(-8.5, -7.5), (8.0, 7.0), (0.0, 14.0), (0.0, -14.0), (8.0, -7.0), (-8.5, 7.5)];
        for line in corners.windows(2) {
            self.stroke(at(line[0]), at(line[1]), 2.8, color);
        }
    }

    pub fn gear(&mut self, center: Point, color: Color) {
        const RADIUS: i32 = 18;
        const BODY: f32 = 12.5;
        const HOLE: f32 = 6.0;
        for dy in -RADIUS..=RADIUS {
            for dx in -RADIUS..=RADIUS {
                // All teeth look like the one to the right and the one 45 degrees from it.
                let (x, y) = (dx.abs().max(dy.abs()) as f32, dx.abs().min(dy.abs()) as f32);
                let diagonal = ((x + y) * FRAC_1_SQRT_2, (x - y) * FRAC_1_SQRT_2);
                let (along, across) = if diagonal.0 > x { diagonal } else { (x, y) };
                let half_width = 3.8 - (along - BODY) * 0.2;
                let tooth = (RADIUS as f32 - 0.5 - along).min(half_width - across);
                let distance = sqrtf(x * x + y * y);
                let depth = (BODY - distance).max(tooth).min(distance - HOLE);
                let alpha = ((depth + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                self.mix(center.x + dx, center.y + dy, color, alpha);
            }
        }
    }

    /// A picture in the middle of `rect`, which is not smaller, with round corners.
    pub fn picture(&mut self, rect: Rect, picture: &Picture, radius: i32) {
        let (width, height) = (picture.width(), picture.height());
        let (x, y) = (rect.x + (rect.w - width) / 2, rect.y + (rect.h - height) / 2);
        let Some(part) = self.clip.intersect(Rect::new(x, y, width, height)) else { return };
        for row in part.y..part.bottom() {
            let inset = roundf(round_inset(row - y, height, radius)) as i32;
            let pixels = picture.row(row - y);
            for column in part.x.max(x + inset)..part.right().min(x + width - inset) {
                self.pixel(column, row, pixels[(column - x) as usize]);
            }
        }
    }

    /// Text with its baseline at `y`. Characters missing in the font are skipped.
    pub fn text(&mut self, font: &Font, text: &str, x: i32, y: i32, color: Color) {
        let mut x = x;
        for glyph in font.glyphs(text) {
            let ink = Rect::new(x + glyph.x, y + glyph.y, glyph.width, glyph.height);
            if let Some(part) = ink.intersect(self.clip) {
                for py in part.y..part.bottom() {
                    for px in part.x..part.right() {
                        if glyph.pixel(px - ink.x, py - ink.y) {
                            self.pixel(px, py, color);
                        }
                    }
                }
            }
            x += glyph.advance;
        }
    }

    /// Text at the left side of `rect`, vertically centred.
    pub fn text_left(&mut self, font: &Font, text: &str, rect: Rect, color: Color) {
        let top = rect.y + (rect.h - font.height()) / 2;
        self.text(font, text, rect.x, top + font.baseline(), color);
    }

    /// Text in the middle of `rect`.
    pub fn text_center(&mut self, font: &Font, text: &str, rect: Rect, color: Color) {
        let x = rect.x + (rect.w - font.width(text)) / 2;
        self.text_left(font, text, Rect { x, ..rect }, color);
    }
}

/// Pixels a rounded rectangle leaves out at each end of a row.
pub fn round_inset(row: i32, height: i32, radius: i32) -> f32 {
    let dy = if row < radius {
        (radius - row) as f32 - 0.5
    } else if row >= height - radius {
        (row - height + radius) as f32 + 0.5
    } else {
        return 0.0;
    };
    let radius = radius as f32;
    radius - sqrtf((radius * radius - dy * dy).max(0.0))
}

#[cfg(test)]
mod tests {
    use alloc::{vec, vec::Vec};

    use super::*;
    use crate::{font::BOLD_27, skin::Skin};

    #[test]
    fn a_part_of_the_screen_gets_the_same_pixels_as_the_whole() {
        let backdrop: Vec<Color> = (0..PIXELS).map(|i| (i * 31) as u16).collect();
        let draw = |canvas: &mut Canvas| {
            canvas.restore();
            canvas.glass(Rect::new(20, 10, 100, 60), 14, 0x1234, 150);
            canvas.round(Rect::new(30, 15, 50, 40), 9, 0xF00F, 90);
            canvas.ring(Rect::new(20, 10, 100, 60), 14, 2, 0xFFFF, 230);
            canvas.disc(Point { x: 60, y: 40 }, 18, 0x0F0F);
            let corners = [(30, 60), (90, 50), (55, 12)].map(|(x, y)| Point { x, y });
            canvas.triangle(corners, 0xAAAA);
            canvas.line(Point { x: 5, y: 5 }, Point { x: 130, y: 77 }, 0x5555);
            canvas.text(&BOLD_27, "Radio é", 25, 50, 0xFFFF);
        };
        let palette = Skin::Classic.palette();
        let mut whole = vec![0; PIXELS];
        draw(&mut Canvas::new(&mut whole, Rect::SCREEN, &backdrop, palette));
        let area = Rect::new(37, 21, 50, 33);
        let mut part = vec![0; area.area()];
        draw(&mut Canvas::new(&mut part, area, &backdrop, palette));
        for y in 0..area.h {
            for x in 0..area.w {
                let expected = whole[((area.y + y) * WIDTH + area.x + x) as usize];
                assert_eq!(part[(y * area.w + x) as usize], expected, "at {x},{y}");
            }
        }
    }
}
