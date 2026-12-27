//! The pictures behind the skins, drawn by code: files for them would take too much flash.
//!
//! This runs on the board when a skin is chosen, so whatever is done for every pixel must be
//! cheap: no roots and no sines there.

use alloc::vec::Vec;

use libm::{cosf, sinf};

use crate::{
    canvas::Canvas,
    color::{Color, rgb},
    geometry::{HEIGHT, Point, Rect, WIDTH},
    skin::Skin,
};

/// The middle of the place between the gear and the clock, which the player screen leaves free.
const FREE: Point = Point { x: 154, y: 258 };

/// The foot of the New Year tree: it stands on the bitrate, where no cover hides it.
const TREE: Point = Point { x: 734, y: 262 };

/// Red, green and blue, 0..=255; more or less is cut off.
type Tone = [i32; 3];

/// 0..=15, a 4x4 pattern: smooth gradients show bands in RGB565 otherwise.
pub const fn threshold(x: i32, y: i32) -> u8 {
    const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    BAYER[((y & 3) * 4 + (x & 3)) as usize]
}

pub const fn dither(x: i32, y: i32, [r, g, b]: [u8; 3]) -> Color {
    let d = threshold(x, y);
    // Half a step of the 5 bit channels, a quarter of the 6 bit one.
    rgb(r.saturating_add(d / 2), g.saturating_add(d / 4), b.saturating_add(d / 2))
}

/// The colour of every pixel of the background.
pub fn shade(skin: Skin, out: &mut [Color]) {
    match skin {
        Skin::Classic => classic(out),
        Skin::Matrix => matrix(out),
        Skin::Synthpop => synthpop(out),
        Skin::Amber => amber(out),
        Skin::Aurora => aurora(out),
        Skin::Blueprint => blueprint(out),
        Skin::Paper => paper(out),
        Skin::Rust => rust(out),
        Skin::NewYear => new_year(out),
    }
}

/// Lines and signs on top of it.
pub fn draw(skin: Skin, canvas: &mut Canvas) {
    match skin {
        Skin::Classic | Skin::Matrix | Skin::Blueprint => {}
        Skin::Synthpop => synthpop_grid(canvas),
        Skin::Amber => amber_waves(canvas),
        Skin::Aurora => aurora_stars(canvas),
        Skin::Paper => paper_margin(canvas),
        Skin::Rust => rust_plates(canvas),
        Skin::NewYear => new_year_tree(canvas),
    }
}

/// Sets every pixel of the screen.
fn fill(out: &mut [Color], tone: impl Fn(i32, i32) -> Tone) {
    for (y, line) in (0..).zip(out.as_chunks_mut::<{ WIDTH as usize }>().0) {
        for (x, pixel) in (0..).zip(line) {
            *pixel = dither(x, y, tone(x, y).map(|channel| channel.clamp(0, 255) as u8));
        }
    }
}

/// From `a` to `b`, `part` is 0..=256.
fn mix(a: Tone, b: Tone, part: i32) -> Tone {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * part / 256)
}

fn add(a: Tone, b: Tone, part: i32) -> Tone {
    [0, 1, 2].map(|i| a[i] + b[i] * part / 256)
}

/// The tone at `at` between stops in ascending order.
fn ramp(stops: &[(i32, Tone)], at: i32) -> Tone {
    let after = stops.iter().position(|&(stop, _)| stop > at);
    match after {
        Some(0) => stops[0].1,
        Some(i) => {
            let ((from, a), (to, b)) = (stops[i - 1], stops[i]);
            mix(a, b, (at - from) * 256 / (to - from))
        }
        None => stops[stops.len() - 1].1,
    }
}

const fn square(p: Point, x: i32, y: i32) -> i32 {
    (x - p.x) * (x - p.x) + (y - p.y) * (y - p.y)
}

/// Always the same numbers, so the pictures stay the same.
struct Random(u32);

impl Random {
    fn below(&mut self, limit: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        ((u64::from(self.0) * limit as u64) >> 32) as i32
    }

    fn between(&mut self, from: i32, to: i32) -> i32 {
        from + self.below(to - from)
    }
}

fn stars(canvas: &mut Canvas, random: &mut Random, count: i32, bottom: i32) {
    for _ in 0..count {
        let (x, y) = (random.below(WIDTH), random.below(bottom));
        let alpha = random.between(50, 200) as u8;
        canvas.round(Rect::new(x, y, 1, 1), 0, rgb(255, 255, 255), alpha);
        if alpha > 170 {
            canvas.round(Rect::new(x - 1, y, 3, 1), 0, rgb(255, 255, 255), 70);
            canvas.round(Rect::new(x, y - 1, 1, 3), 0, rgb(255, 255, 255), 70);
        }
    }
}

/// Bands of light in the dark.
fn classic(out: &mut [Color]) {
    const NIGHT: [(i32, Tone); 3] = [(0, [3, 10, 28]), (190, [7, 20, 48]), (HEIGHT, [1, 4, 14])];
    const BODY: Tone = [20, 66, 170];
    const EDGE: Tone = [120, 190, 255];
    /// How far a band reaches below its edge, and how far the edge shines.
    const DEPTH: i32 = 84;
    const SHINE: i32 = 12;
    /// Parts of a pixel, so that the edges are smooth.
    const FINE: i32 = 16;
    // For every column: the edges of the bands and how bright they are, 0..=256.
    let bands: Vec<[(i32, i32); 3]> = (0..WIDTH)
        .map(|x| {
            let x = x as f32;
            let band = |edge: f32, light: f32| {
                ((edge * FINE as f32) as i32, (light.clamp(0.0, 1.0) * 256.0) as i32)
            };
            [
                band(292.0 - 84.0 * sinf(x * 0.0078 + 0.1), 1.0 - x / 540.0),
                band(330.0 - 96.0 * sinf(x * 0.0071 - 0.3), 0.5 - x / 1100.0),
                band(120.0 + 74.0 * sinf(x * 0.0066 + 1.9), (x - 330.0) / 420.0),
            ]
        })
        .collect();
    fill(out, |x, y| {
        let mut tone = ramp(&NIGHT, y);
        for (edge, light) in bands[x as usize] {
            let below = y * FINE - edge;
            let body = DEPTH - below / FINE;
            if below >= 0 && body > 0 {
                tone = add(tone, BODY, body * body * 200 / (DEPTH * DEPTH) * light / 256);
            }
            let shine = SHINE - below.abs() / FINE;
            if shine > 0 {
                tone = add(tone, BODY, shine * shine * 200 / (SHINE * SHINE) * light / 256);
            }
            let line = 2 * FINE - below.abs();
            if line > 0 {
                tone = add(tone, EDGE, line * 200 / (2 * FINE) * light / 256);
            }
        }
        tone
    });
}

/// The width of a column of the rain.
const COLUMN: i32 = 16;

/// Only the light of the falling signs: signs themselves would mix with the texts.
fn matrix(out: &mut [Color]) {
    let mut random = Random(0x0DE_CADE);
    // For every column: the length of its trails, where they begin and how bright they are.
    let trails: Vec<[i32; 3]> = (0..WIDTH / COLUMN)
        .map(|_| {
            let length = random.between(180, 460);
            [length, random.below(length), random.between(8, 44)]
        })
        .collect();
    fill(out, |x, y| {
        let [length, start, light] = trails[(x / COLUMN) as usize];
        // Brighter towards the lower end and the middle of the column.
        let down = (y + start) % length * 256 / length;
        let across = COLUMN / 2 - (x % COLUMN - COLUMN / 2).abs();
        let part = down * down / 256 * across / (COLUMN / 2);
        add([0, 7, 3], [0, light, light / 3], part)
    });
}

const HORIZON: i32 = 334;

fn synthpop(out: &mut [Color]) {
    const SKY: [(i32, Tone); 4] =
        [(0, [10, 2, 32]), (150, [30, 6, 62]), (270, [92, 18, 104]), (HORIZON, [190, 40, 126])];
    const SUN: [(i32, Tone); 3] =
        [(178, [255, 222, 60]), (256, [255, 120, 70]), (334, [255, 30, 120])];
    const RADIUS: i32 = 78;
    let sun = Point { x: FREE.x, y: 262 };
    fill(out, |x, y| {
        if y >= HORIZON {
            return mix([50, 6, 70], [10, 1, 26], ((y - HORIZON) * 4).min(256));
        }
        let sky = ramp(&SKY, y);
        let distance = square(sun, x, y);
        // The gaps get wider towards the horizon.
        let below = y - sun.y;
        let gap = below > 0 && below % 13 < 2 + below / 12;
        if distance < RADIUS * RADIUS && !gap {
            return ramp(&SUN, y);
        }
        // The glow around it.
        let far = 4 * RADIUS * RADIUS;
        add(sky, [110, 20, 70], (far - distance).max(0) * 200 / far)
    });
}

fn synthpop_grid(canvas: &mut Canvas) {
    let pink = rgb(255, 50, 150);
    stars(canvas, &mut Random(0xCAFE), 90, 170);
    canvas.fill(Rect::new(0, HORIZON, WIDTH, 2), rgb(255, 130, 220));
    for index in 1..12 {
        let y = HORIZON + (HEIGHT - HORIZON) * index * index / 121;
        canvas.round(Rect::new(0, y, WIDTH, 1), 0, pink, 130);
    }
    for y in HORIZON + 2..HEIGHT {
        // The lines meet above the horizon, behind the sun.
        let gap = 16 + (y - HORIZON) * 3 / 4;
        for index in -FREE.x / gap - 1..=(WIDTH - FREE.x) / gap {
            canvas.round(Rect::new(FREE.x + index * gap, y, 1, 1), 0, pink, 130);
        }
    }
}

fn amber(out: &mut [Color]) {
    let middle = Point { x: WIDTH / 2, y: HEIGHT / 2 };
    fill(out, |x, y| {
        let glow = (256 - square(middle, x, y) / 860).max(0);
        let base = mix([8, 4, 0], [40, 23, 3], glow);
        let grid = x % 40 == 0 || y % 40 == 0;
        let point = x % 4 == 0 && y % 4 == 0;
        add(base, [22, 13, 2], if grid { 256 } else { i32::from(point) * 128 })
    });
}

fn amber_waves(canvas: &mut Canvas) {
    let (bright, glow) = (rgb(224, 146, 16), rgb(255, 160, 0));
    let point = |canvas: &mut Canvas, x: i32, y: i32| {
        canvas.round(Rect::new(x - 2, y - 2, 5, 5), 2, glow, 22);
        canvas.fill(Rect::new(x, y, 2, 2), bright);
    };
    // The figure of an oscilloscope.
    for step in 0..900 {
        let angle = (step as f32 * 0.4).to_radians();
        let x = FREE.x + (66.0 * sinf(3.0 * angle)) as i32;
        let y = FREE.y + (66.0 * sinf(2.0 * angle)) as i32;
        point(canvas, x, y);
    }
    for x in 0..WIDTH {
        let at = x as f32;
        let swell = 0.55 + 0.45 * sinf(at * 0.013);
        point(canvas, x, 343 + (13.0 * swell * sinf(at * 0.11)) as i32);
    }
}

fn aurora(out: &mut [Color]) {
    const SKY: [(i32, Tone); 3] = [(0, [3, 6, 22]), (260, [8, 20, 46]), (420, [14, 44, 66])];
    const GREEN: Tone = [30, 200, 130];
    const VIOLET: Tone = [130, 50, 190];
    // For every column: the lower side of the two curtains and how bright their folds are.
    let curtains: Vec<[(i32, i32); 2]> = (0..WIDTH)
        .map(|x| {
            let x = x as f32;
            let first = 292.0 + 44.0 * sinf(x * 0.009 + 0.6) + 14.0 * sinf(x * 0.031);
            let second = 190.0 + 34.0 * sinf(x * 0.007 + 3.4) + 12.0 * sinf(x * 0.023 + 1.0);
            let folds =
                0.62 + 0.24 * sinf(x * 0.09 + 3.0 * sinf(x * 0.017)) + 0.14 * sinf(x * 0.27);
            [(first as i32, (150.0 * folds) as i32), (second as i32, (84.0 * folds) as i32)]
        })
        .collect();
    let mountains: Vec<i32> = (0..WIDTH)
        .map(|x| {
            let x = x as f32;
            let ridge =
                26.0 * sinf(x * 0.011 + 1.0) + 12.0 * sinf(x * 0.037) + 4.0 * sinf(x * 0.13);
            376 - ridge as i32
        })
        .collect();
    fill(out, |x, y| {
        let column = x as usize;
        if y >= mountains[column] {
            return [3, 8, 18];
        }
        let mut tone = ramp(&SKY, y);
        for (bottom, light) in curtains[column] {
            const ABOVE: i32 = 190;
            const BELOW: i32 = 16;
            let up = bottom - y;
            // Fades slowly upwards and quickly downwards.
            let part =
                if up >= 0 { (ABOVE - up) * 256 / ABOVE } else { (BELOW + up) * 256 / BELOW };
            if part > 0 {
                let color = mix(VIOLET, GREEN, part);
                tone = add(tone, color, part * part / 256 * light / 256);
            }
        }
        tone
    });
}

fn aurora_stars(canvas: &mut Canvas) {
    stars(canvas, &mut Random(0xA17A), 130, 300);
}

fn blueprint(out: &mut [Color]) {
    fill(out, |x, y| {
        let line = if x % 100 == 0 || y % 100 == 0 {
            44
        } else if x % 20 == 0 || y % 20 == 0 {
            20
        } else {
            0
        };
        add([9, 42, 80], [170, 200, 220], line)
    });
}

fn paper(out: &mut [Color]) {
    // The ring a cup has left.
    let cup = Point { x: FREE.x + 4, y: 254 };
    const RING: i32 = 62;
    fill(out, |x, y| {
        let mut tone = [246, 241, 228];
        if x % 20 == 10 || y % 20 == 10 {
            tone = add(tone, [-44, -26, -4], 200);
        }
        let distance = square(cup, x, y);
        // Close to the ring this is the distance from it in pixels.
        let off = (distance - RING * RING) / (2 * RING);
        // Uneven around the ring.
        let uneven = 150 + (x - cup.x) + (y - cup.y) / 2;
        let stain = match off {
            -3..=3 => uneven * (4 - off.abs()) / 4,
            ..-3 if off > -14 => uneven * (14 + off) / 70,
            _ if off < 0 => 6,
            _ => 0,
        };
        add(tone, [-60, -96, -130], stain)
    });
}

fn paper_margin(canvas: &mut Canvas) {
    canvas.round(Rect::new(80, 0, 2, HEIGHT), 0, rgb(214, 70, 70), 120);
    // Drops beside the cup.
    for (x, y, radius) in [(222, 206, 3), (230, 218, 2), (92, 330, 2)] {
        let drop = Rect::new(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1);
        canvas.round(drop, radius, rgb(150, 100, 50), 110);
    }
}

/// Random spots without edges: heights 0..=255 at the corners of a grid, smooth in between.
struct Noise {
    heights: Vec<u8>,
    /// The step of the grid is 2 to the power of this.
    shift: u32,
    columns: i32,
}

impl Noise {
    fn new(random: &mut Random, shift: u32) -> Self {
        let columns = (WIDTH >> shift) + 2;
        let rows = (HEIGHT >> shift) + 2;
        let heights = (0..columns * rows).map(|_| random.below(256) as u8).collect();
        Self { heights, shift, columns }
    }

    fn at(&self, x: i32, y: i32) -> i32 {
        let step = 1 << self.shift;
        let index = (y >> self.shift) * self.columns + (x >> self.shift);
        let corner = |offset: i32| i32::from(self.heights[(index + offset) as usize]);
        // Eased, otherwise the grid is visible.
        let ease = |part: i32| {
            let part = part * 256 / step;
            part * part * (768 - 2 * part) / 65536
        };
        let (across, down) = (ease(x & (step - 1)), ease(y & (step - 1)));
        let between = |a: i32, b: i32, part: i32| a + (b - a) * part / 256;
        let top = between(corner(0), corner(1), across);
        let bottom = between(corner(self.columns), corner(self.columns + 1), across);
        between(top, bottom, down)
    }
}

fn rust(out: &mut [Color]) {
    // From bare iron to thick rust.
    const IRON: [(i32, Tone); 6] = [
        (70, [22, 25, 28]),
        (104, [32, 29, 28]),
        (122, [46, 24, 14]),
        (146, [76, 34, 13]),
        (172, [100, 47, 16]),
        (205, [58, 23, 10]),
    ];
    let mut random = Random(0x0F_E203);
    let [large, medium, small, grain] = [7, 5, 3, 1].map(|shift| Noise::new(&mut random, shift));
    fill(out, |x, y| {
        let spots = large.at(x, y) * 6 + medium.at(x, y) * 5 + small.at(x, y) * 3;
        let grain = grain.at(x, y);
        let tone = ramp(&IRON, (spots + grain * 2) / 16);
        add(tone, [18, 14, 12], grain - 128)
    });
}

/// The seams and rivets of the plates, with traces of water below the rivets.
fn rust_plates(canvas: &mut Canvas) {
    let (dark, light) = (rgb(8, 5, 4), rgb(190, 130, 90));
    let mut random = Random(0x01_71DE);
    let seams =
        [Rect::new(0, 346, WIDTH, 2), Rect::new(226, 0, 2, 346), Rect::new(520, 348, 2, 132)];
    for seam in seams {
        canvas.round(seam, 0, dark, 200);
        let edge = if seam.w > seam.h {
            Rect { y: seam.bottom(), h: 1, ..seam }
        } else {
            Rect { x: seam.right(), w: 1, ..seam }
        };
        canvas.round(edge, 0, light, 70);
    }
    let above = (0..17).map(|index| Point { x: 16 + index * 48, y: 334 });
    let beside = (0..7).map(|index| Point { x: 214, y: 22 + index * 48 });
    for rivet in above.chain(beside) {
        let length = random.between(16, 60);
        for row in 0..length {
            let alpha = (90 * (length - row) / length) as u8;
            let trace = Rect::new(rivet.x - 2, rivet.y + 4 + row, 4, 1);
            canvas.round(trace, 0, rgb(170, 74, 20), alpha);
        }
        canvas.disc(Point { x: rivet.x + 1, y: rivet.y + 1 }, 6, dark);
        canvas.disc(rivet, 5, rgb(92, 56, 38));
        canvas.disc(Point { x: rivet.x - 1, y: rivet.y - 1 }, 2, rgb(170, 116, 80));
    }
}

fn new_year(out: &mut [Color]) {
    const SKY: [(i32, Tone); 3] = [(0, [5, 8, 32]), (200, [14, 26, 70]), (360, [44, 62, 118])];
    let drifts: Vec<[i32; 2]> = (0..WIDTH)
        .map(|x| {
            let x = x as f32;
            let far = 336.0 + 9.0 * sinf(x * 0.012 + 2.0) + 4.0 * sinf(x * 0.031);
            let near = 366.0 + 12.0 * sinf(x * 0.008 + 0.4);
            [far as i32, near as i32]
        })
        .collect();
    fill(out, |x, y| {
        let [far, near] = drifts[x as usize];
        if y >= near {
            mix([128, 156, 206], [38, 54, 104], ((y - near) * 4).min(256))
        } else if y >= far {
            mix([92, 118, 172], [50, 68, 122], ((y - far) * 7).min(256))
        } else {
            // The light of the tree.
            let light =
                (80 * 80 - square(Point { y: TREE.y - 40, ..TREE }, x, y)).max(0) * 100 / (80 * 80);
            add(ramp(&SKY, y), [120, 84, 40], light)
        }
    });
}

/// A spruce with lights, and the falling snow.
fn new_year_tree(canvas: &mut Canvas) {
    const LIGHTS: [Color; 4] =
        [rgb(255, 80, 70), rgb(255, 210, 80), rgb(90, 190, 255), rgb(240, 120, 230)];
    let mut random = Random(0x2027);
    let c = TREE.x;
    canvas.fill(Rect::new(c - 4, TREE.y - 9, 8, 9), rgb(78, 46, 26));
    // From below, so that every tier lies on the next one: top and bottom above the foot, half of
    // the width.
    for (top, bottom, half) in [(44, 7, 33), (62, 28, 26), (79, 49, 18)] {
        let (top, bottom) = (TREE.y - top, TREE.y - bottom);
        for y in top..bottom {
            let wide = half * (y - top) / (bottom - top);
            for x in c - wide..=c + wide {
                // Lighter at the left and at the tips of the branches, with needles.
                let light = 26 + (c - x) * 2 / 3 + (y - top) / 2 + random.below(26);
                let color =
                    rgb((light / 3).max(0) as u8, (light + 44) as u8, (light / 2 + 24) as u8);
                canvas.pixel(x, y, color);
            }
        }
        // Snow on the ends of the branches.
        for side in [-1, 1] {
            for step in 0..half / 2 {
                let x = c + side * (half - step);
                let height = 1 + step * (half / 2 - step) * 16 / (half * half);
                let y = bottom - (bottom - top) * step / half;
                canvas.fill(Rect::new(x, y - height, 1, height + 1), rgb(214, 230, 250));
            }
        }
        // The lights hang in an arc across the tier.
        let count = half / 8;
        for index in 0..=count {
            let across = 2 * index - count;
            let x = c + across * half * 3 / (5 * count);
            let y = bottom - 5 - 7 * across * across / (count * count);
            let color = LIGHTS[(index + half) as usize % LIGHTS.len()];
            canvas.round(Rect::new(x - 4, y - 4, 9, 9), 4, color, 70);
            canvas.disc(Point { x, y }, 2, color);
            canvas.pixel(x - 1, y - 1, rgb(255, 255, 255));
        }
    }
    star(canvas, Point { x: c, y: TREE.y - 81 });

    for _ in 0..190 {
        let (x, y) = (random.below(WIDTH), random.below(HEIGHT));
        let size = random.between(1, 5);
        let alpha = random.between(60, 170) as u8;
        canvas.round(Rect::new(x, y, size, size), size / 2, rgb(255, 255, 255), alpha);
    }
}

/// The golden one on the top of the tree.
fn star(canvas: &mut Canvas, c: Point) {
    let gold = rgb(255, 214, 84);
    canvas.round(Rect::new(c.x - 10, c.y - 10, 21, 21), 10, gold, 40);
    // Every second corner of a pentagon makes a line of the star.
    let corner = |index: i32, radius: f32| {
        let angle = (index as f32 * 36.0).to_radians();
        let (dx, dy) = (radius * sinf(angle), -radius * cosf(angle));
        Point { x: c.x + dx as i32, y: c.y + dy as i32 }
    };
    for index in 0..5 {
        let tip = 2 * index;
        canvas.triangle([corner(tip, 9.0), corner(tip + 1, 4.0), corner(tip - 1, 4.0)], gold);
    }
    canvas.disc(c, 3, gold);
}
