//! The mouse as a finger.

use yoradio_ui::geometry::Point;

/// A click on a touchpad is shorter than any touch, and the radio takes it for a bounce.
const SHORTEST_MS: u64 = 60;

#[derive(Default)]
pub struct Finger {
    /// Where and since when the display is touched.
    touch: Option<(Point, u64)>,
}

impl Finger {
    /// Takes the place where the button is held down and returns where the finger is.
    pub fn update(&mut self, pressed: Option<Point>, now: u64) -> Option<Point> {
        self.touch = match (pressed, self.touch) {
            (Some(point), Some((_, since))) => Some((point, since)),
            (Some(point), None) => Some((point, now)),
            (None, Some(touch)) if now < touch.1 + SHORTEST_MS => Some(touch),
            (None, _) => None,
        };
        self.touch.map(|(point, _)| point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_clicks_last_longer() {
        let (a, b) = (Point { x: 1, y: 2 }, Point { x: 3, y: 4 });
        let mut finger = Finger::default();
        assert_eq!(finger.update(None, 0), None);
        assert_eq!(finger.update(Some(a), 100), Some(a));
        assert_eq!(finger.update(None, 110), Some(a));
        assert_eq!(finger.update(None, 160), None);
        assert_eq!(finger.update(Some(a), 200), Some(a));
        assert_eq!(finger.update(Some(b), 300), Some(b));
        assert_eq!(finger.update(None, 310), None);
    }
}
