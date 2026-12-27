//! Protocol of the GT911 touch controller; the bus itself belongs to the firmware.

use crate::geometry::{HEIGHT, Point, WIDTH};

/// 7 bit bus addresses, the chip picks one at power up.
pub const ADDRESSES: [u8; 2] = [0x5D, 0x14];
pub const REG_PRODUCT_ID: u16 = 0x8140;
pub const PRODUCT_ID: &[u8] = b"911";
/// X and Y resolution, 2 x `u16` little endian.
pub const REG_RESOLUTION: u16 = 0x8048;
/// Buffer status; write 0 after reading the points.
pub const REG_STATUS: u16 = 0x814E;
/// The first point: x and y, 2 x `u16` little endian.
pub const REG_POINT: u16 = 0x8150;

const MAX_POINTS: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing new since the last read.
    NotReady,
    /// The value makes no sense: ignore it, but release the buffer.
    Garbage,
    Released,
    Touched,
}

pub const fn status(value: u8) -> Status {
    let points = value & 0x0F;
    if value & 0x80 == 0 {
        Status::NotReady
    } else if points > MAX_POINTS {
        Status::Garbage
    } else if points == 0 {
        Status::Released
    } else {
        Status::Touched
    }
}

/// Converts the controller's coordinates to the screen's.
#[derive(Clone, Copy, Debug)]
pub struct Mapping {
    width: i32,
    height: i32,
}

impl Mapping {
    /// From the contents of [`REG_RESOLUTION`]; `None` when the chip reports no resolution.
    pub fn new(resolution: [u8; 4]) -> Option<Self> {
        let [x0, x1, y0, y1] = resolution;
        let width = i32::from(u16::from_le_bytes([x0, x1]));
        let height = i32::from(u16::from_le_bytes([y0, y1]));
        (width > 0 && height > 0).then_some(Self { width, height })
    }

    /// From the contents of [`REG_POINT`]. The panel is mounted upside down.
    pub fn point(&self, data: [u8; 4]) -> Point {
        let [x0, x1, y0, y1] = data;
        let x = i32::from(u16::from_le_bytes([x0, x1])) * WIDTH / self.width;
        let y = i32::from(u16::from_le_bytes([y0, y1])) * HEIGHT / self.height;
        Point { x: (WIDTH - 1 - x).clamp(0, WIDTH - 1), y: (HEIGHT - 1 - y).clamp(0, HEIGHT - 1) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_values() {
        assert_eq!(status(0x00), Status::NotReady);
        assert_eq!(status(0x01), Status::NotReady);
        assert_eq!(status(0x80), Status::Released);
        assert_eq!(status(0x81), Status::Touched);
        // What a failed bus read looks like.
        assert_eq!(status(0xFF), Status::Garbage);
    }

    #[test]
    fn points_are_scaled_and_turned() {
        let map = |w: u16, h: u16, x: u16, y: u16| {
            let ([w0, w1], [h0, h1]) = (w.to_le_bytes(), h.to_le_bytes());
            let ([x0, x1], [y0, y1]) = (x.to_le_bytes(), y.to_le_bytes());
            Mapping::new([w0, w1, h0, h1]).map(|m| m.point([x0, x1, y0, y1]))
        };
        assert_eq!(map(800, 480, 0, 0), Some(Point { x: 799, y: 479 }));
        assert_eq!(map(400, 240, 200, 120), Some(Point { x: 399, y: 239 }));
        assert_eq!(map(800, 480, 900, 500), Some(Point { x: 0, y: 0 }));
        assert_eq!(map(0, 480, 0, 0), None);
    }
}
