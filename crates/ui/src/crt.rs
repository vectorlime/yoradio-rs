//! The screen of an old monitor: dark lines, dim sides and round corners.

use crate::{
    canvas::round_inset,
    color::{Color, blend},
    geometry::{HEIGHT, Rect, WIDTH},
    scenery::threshold,
};

/// Every third line is dark.
const LINE_STEP: i32 = 3;
const LINE_DARKNESS: i32 = 64;
const CORNER: i32 = 24;
/// The square of the distance from the middle at which the sides begin to get dark; 1024 is the
/// middle of a side, 2048 a corner.
const BRIGHT: i32 = 620;

/// The squares of the horizontal distances from the middle, 1024 at the sides.
static ACROSS: [u16; WIDTH as usize] = {
    let mut squares = [0; WIDTH as usize];
    let mut x = 0;
    while x < squares.len() {
        squares[x] = square(x as i32, WIDTH) as u16;
        x += 1;
    }
    squares
};

const fn square(at: i32, size: i32) -> i32 {
    let distance = 2 * at + 1 - size;
    distance * distance / (size * size / 1024)
}

/// Changes the pixels of `area`. Depends only on their place on the screen, so that a part that is
/// drawn again fits the rest.
pub fn apply(area: Rect, pixels: &mut [Color]) {
    let across = &ACROSS[area.x as usize..area.right() as usize];
    for (y, line) in (area.y..).zip(pixels.chunks_exact_mut(area.w as usize)) {
        let down = square(y, HEIGHT) - BRIGHT;
        let inset = round_inset(y, HEIGHT, CORNER) as i32;
        let dark_line = y % LINE_STEP == 0;
        for ((x, pixel), &across) in (area.x..).zip(line).zip(across) {
            if x < inset || x >= WIDTH - inset {
                *pixel = 0;
                continue;
            }
            let mut darkness = (down + i32::from(across)).max(0) * 100 / 1024;
            if darkness > 0 {
                // Without it the few steps of `blend` are visible as rings.
                darkness += i32::from(threshold(x, y)) / 2;
            }
            if dark_line {
                darkness += LINE_DARKNESS - darkness * LINE_DARKNESS / 256;
            }
            if darkness > 0 {
                *pixel = blend(*pixel, 0, darkness as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;
    use crate::geometry::PIXELS;

    #[test]
    fn a_part_of_the_screen_gets_the_same_pixels_as_the_whole() {
        let mut whole = vec![0xFFFF; PIXELS];
        apply(Rect::SCREEN, &mut whole);
        let area = Rect::new(3, 5, 400, 331);
        let mut part = vec![0xFFFF; area.area()];
        apply(area, &mut part);
        for (row, line) in part.chunks_exact(area.w as usize).enumerate() {
            let start = (area.y as usize + row) * WIDTH as usize + area.x as usize;
            assert_eq!(line, &whole[start..start + line.len()]);
        }
    }

    #[test]
    fn the_middle_stays_bright_and_the_corners_are_black() {
        let mut pixels = vec![0xFFFF; PIXELS];
        apply(Rect::SCREEN, &mut pixels);
        assert_eq!(pixels[(241 * WIDTH + 400) as usize], 0xFFFF);
        assert_eq!(pixels[0], 0);
        assert_eq!(pixels[PIXELS - 1], 0);
    }
}
