//! Ferris the crab, the unofficial mascot of Rust, beside the name of the project. The character
//! is by Karen Rustad Tölva, who has given it to the public domain (<https://rustacean.net>).

use crate::{
    canvas::Canvas,
    color::{Color, Crab},
    font::SANS_19,
    geometry::Rect,
    l10n::PROJECT,
};

/// The name behind the crab, between the title of the settings and the clock.
const NAME_AREA: Rect = Rect::new(470, 8, 130, 46);
/// The middle of the crab.
const CENTER: (f32, f32) = (428.0, 32.0);

pub fn draw(canvas: &mut Canvas) {
    let Crab { shell, limbs, eyes, shine } = canvas.palette.crab;
    let mut stroke = |from: (f32, f32), to: (f32, f32), width: f32, color: Color| {
        let at = |(x, y): (f32, f32)| (CENTER.0 + x, CENTER.1 + y);
        canvas.stroke(at(from), at(to), width, color);
    };
    for side in [-1.0, 1.0] {
        // Legs, the arm and the open claw.
        for (hip, foot) in [((9.0, 12.0), (12.0, 19.0)), ((16.0, 10.0), (23.0, 17.0))] {
            stroke((side * hip.0, hip.1), (side * foot.0, foot.1), 3.5, limbs);
        }
        stroke((side * 20.0, 6.0), (side * 29.0, -3.0), 4.5, limbs);
        stroke((side * 29.0, -4.0), (side * 24.5, -13.0), 5.5, shell);
        stroke((side * 29.0, -4.0), (side * 34.0, -12.0), 6.5, shell);
    }
    // The points of the shell.
    for (x, y) in
        [(-18.0, -5.0), (-11.0, -9.5), (-4.0, -12.0), (4.0, -12.0), (11.0, -9.5), (18.0, -5.0)]
    {
        stroke((x * 0.7, 2.0), (x, y), 4.0, shell);
    }
    stroke((-13.0, 4.0), (13.0, 4.0), 20.0, shell);
    for x in [-5.5, 5.5] {
        stroke((x, 0.0), (x, 1.0), 8.0, eyes);
        stroke((x + 1.0, -1.5), (x + 1.0, -1.5), 3.0, shine);
    }
    stroke((-3.0, 8.0), (0.0, 9.5), 1.5, eyes);
    stroke((0.0, 9.5), (3.0, 8.0), 1.5, eyes);

    canvas.text_left(&SANS_19, PROJECT, NAME_AREA, canvas.palette.pale);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        font::BOLD_27,
        l10n::Language,
        screens::pager::{CLOCK, TITLE},
    };

    #[test]
    fn there_is_room_between_the_title_and_the_clock() {
        for strings in Language::ALL.map(Language::strings) {
            assert!(TITLE.x + BOLD_27.width(strings.settings) < CENTER.0 as i32 - 40);
        }
        assert!(SANS_19.width(PROJECT) <= NAME_AREA.w);
        assert_eq!(NAME_AREA.intersect(CLOCK), None);
    }
}
