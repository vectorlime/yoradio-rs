//! The clock with hands, and the calendar beside it.

use alloc::string::ToString;

use libm::{cosf, sinf};

use crate::{
    canvas::Canvas,
    font::{BOLD_14, BOLD_27, FLIP_39, SANS_22},
    geometry::{Point, Rect},
    l10n::Strings,
    screens::player::{Date, Time},
};

/// Painted into the backdrop together with the dial.
pub const FRAME: Rect = Rect::new(236, 168, 436, 158);
const RADIUS: i32 = 74;
const CENTER: Point = Point { x: 318, y: 247 };
/// Everything the hands can reach.
pub const DIAL: Rect = Rect::new(CENTER.x, CENTER.y, 1, 1).grow(RADIUS);
pub const CALENDAR: Rect = Rect::new(400, 176, 264, 142);
const DAY: Rect = Rect::new(CALENDAR.x, 190, CALENDAR.w, 62);
const MONTH: Rect = Rect::new(CALENDAR.x, 260, CALENDAR.w, 36);

/// The point at this distance from the middle; `turn` 0.0 is up, 0.25 is to the right.
fn at(turn: f32, distance: f32) -> (f32, f32) {
    let angle = (turn * 360.0).to_radians();
    (CENTER.x as f32 + distance * sinf(angle), CENTER.y as f32 - distance * cosf(angle))
}

pub fn draw_dial(canvas: &mut Canvas) {
    canvas.round(DIAL, RADIUS, canvas.palette.disc, 210);
    canvas.ring(DIAL, RADIUS, 3, canvas.palette.edge, 255);
    for tick in 0..60u8 {
        let turn = f32::from(tick) / 60.0;
        let (inner, width) = if tick.is_multiple_of(5) { (59.0, 3.0) } else { (64.0, 1.0) };
        canvas.stroke(at(turn, inner), at(turn, 66.0), width, canvas.palette.pale);
    }
    for (index, number) in (0u8..).zip(["12", "3", "6", "9"]) {
        let (x, y) = at(f32::from(index) / 4.0, 47.0);
        let place = Rect::new(x as i32 - 12, y as i32 - 10, 25, 21);
        canvas.text_center(&BOLD_14, number, place, canvas.palette.pale);
    }
}

pub fn draw_hands(canvas: &mut Canvas, time: Option<Time>) {
    let Some(time) = time else { return };
    let second = f32::from(time.second) / 60.0;
    let minute = (f32::from(time.minute) + second) / 60.0;
    let hour = (f32::from(time.hour % 12) + minute) / 12.0;
    canvas.stroke(at(hour, -8.0), at(hour, 36.0), 7.0, canvas.palette.clock);
    canvas.stroke(at(minute, -8.0), at(minute, 56.0), 4.5, canvas.palette.clock);
    canvas.stroke(at(second, -16.0), at(second, 62.0), 2.0, canvas.palette.accent);
    canvas.stroke(at(0.0, 0.0), at(0.0, 0.0), 11.0, canvas.palette.accent);
}

pub fn draw_calendar(canvas: &mut Canvas, date: Date, strings: &Strings) {
    let Some(month) = strings.month(date) else { return };
    canvas.text_center(&FLIP_39, &date.day.to_string(), DAY, canvas.palette.clock);
    canvas.text_center(&SANS_22, &month, MONTH, canvas.palette.pale);
}

/// The time of a track and its length in place of the date.
pub fn draw_timeline(canvas: &mut Canvas, at: &str, length: Option<&str>) {
    canvas.text_center(&BOLD_27, at, DAY, canvas.palette.clock);
    if let Some(length) = length {
        canvas.text_center(&SANS_22, length, MONTH, canvas.palette.pale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l10n::Language;

    #[test]
    fn every_month_fits() {
        for strings in Language::ALL.map(Language::strings) {
            for month in 1..=12 {
                let text = strings.month(Date { year: 2026, month, day: 1 });
                assert!(text.is_some_and(|text| SANS_22.width(&text) <= MONTH.w), "{month}");
            }
        }
    }
}
