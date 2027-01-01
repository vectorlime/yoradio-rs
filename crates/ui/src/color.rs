//! RGB565 colours.

/// An RGB565 pixel.
pub type Color = u16;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

/// Mixes `top` over `back`; `alpha` 0 keeps `back`, 255 is (almost exactly) `top`.
pub const fn blend(back: Color, top: Color, alpha: u8) -> Color {
    if alpha == 255 {
        return top;
    }
    const RB: u32 = 0xF81F;
    const G: u32 = 0x07E0;
    let (back, top) = (back as u32, top as u32);
    let (rb, g) = (back & RB, back & G);
    // Wrapping: a channel that gets darker is a negative difference, the masks remove the borrow.
    let rb_part = (top & RB).wrapping_sub(rb).wrapping_mul(alpha as u32 >> 3) >> 5;
    let g_part = (top & G).wrapping_sub(g).wrapping_mul(alpha as u32 >> 2) >> 6;
    ((rb.wrapping_add(rb_part) & RB) | (g.wrapping_add(g_part) & G)) as u16
}

/// The colours of a skin.
#[derive(Debug)]
pub struct Palette {
    /// Fill of the glass panels.
    pub panel: Color,
    /// Border of the glass panels.
    pub edge: Color,
    /// Badges, the playing station.
    pub accent: Color,
    /// Fill of the cell with the playing station.
    pub accent_dark: Color,
    /// Captions and small decorations.
    pub highlight: Color,
    /// Texts and icons on the panels.
    pub text: Color,
    /// Behind `accent`: number discs, inactive badges.
    pub disc: Color,
    /// Text on `accent`.
    pub ink: Color,
    pub arrow: Color,
    pub arrow_edge: Color,
    pub station: Color,
    pub artist: Color,
    pub title: Color,
    /// Also the warning about an unprotected connection.
    pub weather: Color,
    pub clock: Color,
    /// Unlit segments of the clock digits.
    pub clock_ghost: Color,
    /// Seconds, date, IP address, signal level and the large volume number.
    pub pale: Color,
    pub volume: Color,
    pub bluetooth: Bluetooth,
    pub crab: Crab,
    pub lamp: Lamp,
}

/// The gas discharge tubes of the clock.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub glass: Color,
    /// The grid in front of the digits and the socket.
    pub metal: Color,
    /// The light on the upper edge of the socket.
    pub shine: Color,
    /// The gas around a digit.
    pub glow: Color,
    /// The digit itself.
    pub wire: Color,
}

/// The badge of a connected Bluetooth speaker.
#[derive(Clone, Copy, Debug)]
pub struct Bluetooth {
    pub fill: Color,
    pub sign: Color,
}

/// Ferris, the mascot beside the name of the project.
#[derive(Clone, Copy, Debug)]
pub struct Crab {
    pub shell: Color,
    pub limbs: Color,
    pub eyes: Color,
    /// In the eyes.
    pub shine: Color,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_ends_and_middle() {
        assert_eq!(blend(0x1234, 0xFEDC, 0), 0x1234);
        assert_eq!(blend(0x1234, 0xFEDC, 255), 0xFEDC);
        assert_eq!(blend(0, 0xFFFF, 128), rgb(127, 127, 127));
        // Getting darker must not leak into the neighbouring channel.
        assert_eq!(blend(rgb(0, 255, 0), 0, 128) & 0xF81F, 0);
    }
}
