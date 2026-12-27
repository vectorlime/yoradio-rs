//! Album covers and the logos of the stations.

use alloc::{borrow::ToOwned, rc::Rc, string::String, vec::Vec};

use crate::{color::Color, scenery::dither};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    width: i32,
    height: i32,
    pixels: Vec<Color>,
}

impl Picture {
    /// From three bytes per pixel; `None` when their number is wrong.
    pub fn from_rgb(width: usize, rgb: &[u8]) -> Option<Self> {
        let (pixels, rest) = rgb.as_chunks::<3>();
        if width == 0 || pixels.is_empty() || !rest.is_empty() || pixels.len() % width != 0 {
            return None;
        }
        let height = pixels.len() / width;
        let color = |(index, &tone)| dither((index % width) as i32, (index / width) as i32, tone);
        let pixels = pixels.iter().enumerate().map(color).collect();
        Some(Self {
            width: i32::try_from(width).ok()?,
            height: i32::try_from(height).ok()?,
            pixels,
        })
    }

    pub const fn width(&self) -> i32 {
        self.width
    }

    pub const fn height(&self) -> i32 {
        self.height
    }

    /// The pixels of a row, which must exist.
    pub fn row(&self, y: i32) -> &[Color] {
        let start = (y * self.width) as usize;
        &self.pixels[start..start + self.width as usize]
    }
}

/// The same picture in two sizes.
#[derive(Debug)]
pub struct Artwork {
    /// Beside the clock, at most `SMALL` pixels wide and high.
    pub small: Picture,
    /// On the whole display, at most `LARGE`.
    pub large: Picture,
}

impl Artwork {
    pub const SMALL: usize = 120;
    pub const LARGE: usize = 480;
}

/// Equal only to itself, so that nobody has to compare all the pixels.
#[derive(Clone, Debug)]
pub struct Art(Rc<Artwork>);

impl Art {
    pub fn new(artwork: Artwork) -> Self {
        Self(Rc::new(artwork))
    }

    pub fn small(&self) -> &Picture {
        &self.0.small
    }

    pub fn large(&self) -> &Picture {
        &self.0.large
    }
}

impl PartialEq for Art {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Art {}

/// The logos of the station list by their addresses.
#[derive(Default)]
pub struct Logos {
    logos: Vec<Logo>,
    /// Of the last one.
    serial: u32,
}

struct Logo {
    address: String,
    /// `None` when it could not be loaded; it is not tried again.
    picture: Option<Picture>,
    serial: u32,
}

impl Logos {
    /// Pixels at most, wide and high.
    pub const SIZE: usize = 40;
    /// The oldest one makes room for another; all of them need less than a megabyte.
    const MAX: usize = 256;

    pub fn add(&mut self, address: &str, picture: Option<Picture>) {
        if self.logos.len() == Self::MAX {
            self.logos.remove(0);
        }
        self.serial = self.serial.wrapping_add(1);
        self.logos.push(Logo { address: address.to_owned(), picture, serial: self.serial });
    }

    fn find(&self, address: &str) -> Option<&Logo> {
        self.logos.iter().find(|logo| logo.address == address)
    }

    /// Whether it does not have to be loaded.
    pub fn knows(&self, address: &str) -> bool {
        self.find(address).is_some()
    }

    pub fn picture(&self, address: &str) -> Option<&Picture> {
        self.find(address)?.picture.as_ref()
    }

    /// Changes with every new logo.
    pub const fn serial(&self) -> u32 {
        self.serial
    }

    /// Whether the logo was added after `serial` had this value.
    pub fn is_newer(&self, address: &str, serial: u32) -> bool {
        self.find(address).is_some_and(|logo| logo.serial > serial)
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    #[test]
    fn pictures_need_whole_rows() {
        let picture = Picture::from_rgb(2, &[255; 12]);
        assert_eq!(picture.as_ref().map(|p| (p.width(), p.height())), Some((2, 2)));
        assert_eq!(picture.as_ref().map(|p| p.row(1)), Some(&[0xFFFF, 0xFFFF][..]));
        for (width, length) in [(0, 12), (2, 0), (2, 11), (2, 9)] {
            assert_eq!(Picture::from_rgb(width, &[0; 12][..length]), None);
        }
    }

    #[test]
    fn old_logos_make_room() {
        let mut logos = Logos::default();
        logos.add("broken", None);
        assert!(logos.knows("broken") && logos.picture("broken").is_none());
        for number in 0..Logos::MAX {
            logos.add(&format!("{number}"), Picture::from_rgb(1, &[0; 3]));
        }
        assert!(!logos.knows("broken") && logos.picture("0").is_some());
        assert!(logos.is_newer("255", logos.serial() - 1));
        assert!(!logos.is_newer("254", logos.serial() - 1));
    }
}
