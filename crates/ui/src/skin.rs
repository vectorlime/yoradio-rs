//! What the user can choose for the look of the radio, and the colours that belong to it.

use crate::color::{Bluetooth, Crab, Lamp, Palette, rgb};

/// The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Skin {
    #[default]
    Classic = 0,
    Matrix = 1,
    Synthpop = 2,
    Amber = 3,
    Aurora = 4,
    Blueprint = 5,
    Paper = 6,
    Rust = 7,
    NewYear = 8,
    Space = 9,
    Sunset = 10,
    NightCity = 11,
    Vinyl = 12,
    Sakura = 13,
}

impl Skin {
    pub const ALL: [Self; 14] = [
        Self::Classic,
        Self::Matrix,
        Self::Synthpop,
        Self::Amber,
        Self::Aurora,
        Self::Blueprint,
        Self::Paper,
        Self::Rust,
        Self::NewYear,
        Self::Space,
        Self::Sunset,
        Self::NightCity,
        Self::Vinyl,
        Self::Sakura,
    ];

    /// The number the skin is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|skin| skin.code() == code)
    }

    pub const fn palette(self) -> &'static Palette {
        match self {
            Self::Classic => &CLASSIC,
            Self::Matrix => &MATRIX,
            Self::Synthpop => &SYNTHPOP,
            Self::Amber => &AMBER,
            Self::Aurora => &AURORA,
            Self::Blueprint => &BLUEPRINT,
            Self::Paper => &PAPER,
            Self::Rust => &RUST,
            Self::NewYear => &NEW_YEAR,
            Self::Space => &SPACE,
            Self::Sunset => &SUNSET,
            Self::NightCity => &NIGHT_CITY,
            Self::Vinyl => &VINYL,
            Self::Sakura => &SAKURA,
        }
    }
}

/// How the player shows the time. The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ClockFace {
    #[default]
    Digital = 0,
    /// With hands.
    Analog = 1,
    /// Cards that fall over.
    Flip = 2,
    /// Gas discharge tubes.
    Nixie = 3,
}

impl ClockFace {
    pub const ALL: [Self; 4] = [Self::Digital, Self::Analog, Self::Flip, Self::Nixie];

    /// The number it is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|face| face.code() == code)
    }

    /// The first one follows the last one.
    pub const fn next(self) -> Self {
        match self {
            Self::Digital => Self::Analog,
            Self::Analog => Self::Flip,
            Self::Flip => Self::Nixie,
            Self::Nixie => Self::Digital,
        }
    }
}

/// How the player shows the loudness. The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum MeterStyle {
    #[default]
    /// Bars for the frequencies.
    Spectrum = 0,
    /// A line for each channel.
    Levels = 1,
    Off = 2,
}

impl MeterStyle {
    pub const ALL: [Self; 3] = [Self::Spectrum, Self::Levels, Self::Off];

    /// The number it is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.code() == code)
    }

    /// The first one follows the last one.
    pub const fn next(self) -> Self {
        match self {
            Self::Spectrum => Self::Levels,
            Self::Levels => Self::Off,
            Self::Off => Self::Spectrum,
        }
    }
}

/// What the display shows when nobody touches it. The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Saver {
    #[default]
    Off = 0,
    Clock = 1,
    Spectrum = 2,
    /// Nothing, without the light behind the display.
    Dark = 3,
}

impl Saver {
    pub const ALL: [Self; 4] = [Self::Off, Self::Clock, Self::Spectrum, Self::Dark];

    /// The number it is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.code() == code)
    }

    /// The first one follows the last one.
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Clock,
            Self::Clock => Self::Spectrum,
            Self::Spectrum => Self::Dark,
            Self::Dark => Self::Off,
        }
    }
}

/// The time without a touch before the saver comes, in minutes. The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Delay {
    One = 1,
    #[default]
    Five = 5,
    Fifteen = 15,
    Thirty = 30,
}

impl Delay {
    pub const ALL: [Self; 4] = [Self::One, Self::Five, Self::Fifteen, Self::Thirty];

    /// The number it is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.code() == code)
    }

    pub const fn milliseconds(self) -> u64 {
        self.code() as u64 * 60_000
    }

    /// The first one follows the last one.
    pub const fn next(self) -> Self {
        match self {
            Self::One => Self::Five,
            Self::Five => Self::Fifteen,
            Self::Fifteen => Self::Thirty,
            Self::Thirty => Self::One,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub skin: Skin,
    /// Imitates the screen of an old monitor.
    pub crt: bool,
    pub clock: ClockFace,
    pub meter: MeterStyle,
    pub saver: Saver,
    pub delay: Delay,
}

/// The same in all skins: this is how everybody knows it.
const BLUETOOTH: Bluetooth = Bluetooth { fill: rgb(0, 112, 240), sign: rgb(255, 255, 255) };

/// The same in all skins, for the same reason.
const CRAB: Crab = Crab {
    shell: rgb(247, 96, 40),
    limbs: rgb(200, 60, 20),
    eyes: rgb(20, 12, 10),
    shine: rgb(255, 255, 255),
};

static CLASSIC: Palette = Palette {
    panel: rgb(26, 40, 66),
    edge: rgb(52, 76, 112),
    accent: rgb(140, 255, 30),
    accent_dark: rgb(40, 110, 10),
    highlight: rgb(60, 190, 255),
    text: rgb(235, 242, 255),
    disc: rgb(8, 14, 28),
    ink: rgb(10, 24, 4),
    arrow: rgb(225, 238, 255),
    arrow_edge: rgb(150, 190, 240),
    station: rgb(0, 170, 255),
    artist: rgb(255, 255, 255),
    title: rgb(131, 255, 6),
    weather: rgb(255, 180, 0),
    clock: rgb(255, 255, 255),
    clock_ghost: rgb(28, 28, 28),
    pale: rgb(255, 238, 255),
    volume: rgb(250, 255, 75),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(8, 14, 28),
        metal: rgb(70, 92, 126),
        shine: rgb(220, 236, 255),
        glow: rgb(0, 110, 255),
        wire: rgb(130, 214, 255),
    },
};

static MATRIX: Palette = Palette {
    panel: rgb(2, 24, 10),
    edge: rgb(16, 92, 42),
    accent: rgb(60, 255, 110),
    accent_dark: rgb(6, 84, 30),
    highlight: rgb(40, 214, 100),
    text: rgb(196, 255, 208),
    disc: rgb(0, 12, 4),
    ink: rgb(0, 20, 6),
    arrow: rgb(150, 255, 176),
    arrow_edge: rgb(30, 150, 70),
    station: rgb(60, 255, 110),
    artist: rgb(226, 255, 232),
    title: rgb(110, 255, 146),
    weather: rgb(200, 240, 90),
    clock: rgb(170, 255, 190),
    clock_ghost: rgb(4, 40, 16),
    pale: rgb(170, 240, 186),
    volume: rgb(210, 255, 120),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(2, 16, 8),
        metal: rgb(30, 100, 54),
        shine: rgb(190, 255, 206),
        glow: rgb(0, 220, 70),
        wire: rgb(176, 255, 190),
    },
};

static SYNTHPOP: Palette = Palette {
    panel: rgb(34, 10, 62),
    edge: rgb(128, 44, 160),
    accent: rgb(255, 60, 150),
    accent_dark: rgb(120, 14, 92),
    highlight: rgb(20, 226, 240),
    text: rgb(248, 232, 255),
    disc: rgb(18, 4, 38),
    ink: rgb(36, 0, 24),
    arrow: rgb(120, 244, 255),
    arrow_edge: rgb(30, 140, 200),
    station: rgb(20, 226, 240),
    artist: rgb(255, 255, 255),
    title: rgb(255, 104, 178),
    weather: rgb(255, 211, 60),
    clock: rgb(120, 244, 255),
    clock_ghost: rgb(48, 18, 78),
    pale: rgb(240, 212, 255),
    volume: rgb(255, 222, 80),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(20, 6, 36),
        metal: rgb(128, 58, 156),
        shine: rgb(255, 214, 244),
        glow: rgb(255, 30, 140),
        wire: rgb(255, 170, 220),
    },
};

static AMBER: Palette = Palette {
    panel: rgb(34, 20, 2),
    edge: rgb(116, 74, 14),
    accent: rgb(255, 176, 0),
    accent_dark: rgb(110, 66, 0),
    highlight: rgb(255, 150, 30),
    text: rgb(255, 214, 140),
    disc: rgb(18, 10, 0),
    ink: rgb(30, 16, 0),
    arrow: rgb(255, 200, 96),
    arrow_edge: rgb(170, 104, 16),
    station: rgb(255, 176, 0),
    artist: rgb(255, 230, 184),
    title: rgb(255, 196, 66),
    weather: rgb(240, 140, 44),
    clock: rgb(255, 188, 40),
    clock_ghost: rgb(50, 30, 4),
    pale: rgb(255, 210, 134),
    volume: rgb(255, 224, 110),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(22, 13, 3),
        metal: rgb(122, 86, 34),
        shine: rgb(255, 234, 190),
        glow: rgb(255, 130, 0),
        wire: rgb(255, 214, 110),
    },
};

static AURORA: Palette = Palette {
    panel: rgb(14, 26, 52),
    edge: rgb(58, 92, 130),
    accent: rgb(92, 240, 168),
    accent_dark: rgb(16, 96, 78),
    highlight: rgb(150, 170, 255),
    text: rgb(230, 238, 255),
    disc: rgb(6, 12, 28),
    ink: rgb(2, 28, 20),
    arrow: rgb(214, 255, 236),
    arrow_edge: rgb(90, 190, 170),
    station: rgb(120, 214, 255),
    artist: rgb(255, 255, 255),
    title: rgb(110, 250, 180),
    weather: rgb(224, 176, 255),
    clock: rgb(226, 255, 242),
    clock_ghost: rgb(18, 34, 58),
    pale: rgb(222, 230, 255),
    volume: rgb(255, 226, 138),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(8, 16, 32),
        metal: rgb(72, 104, 138),
        shine: rgb(222, 250, 244),
        glow: rgb(20, 220, 140),
        wire: rgb(190, 255, 224),
    },
};

static BLUEPRINT: Palette = Palette {
    panel: rgb(16, 58, 104),
    edge: rgb(124, 172, 214),
    accent: rgb(255, 224, 120),
    accent_dark: rgb(92, 96, 70),
    highlight: rgb(160, 226, 255),
    text: rgb(240, 248, 255),
    disc: rgb(8, 36, 70),
    ink: rgb(10, 36, 66),
    arrow: rgb(240, 248, 255),
    arrow_edge: rgb(126, 176, 220),
    station: rgb(160, 226, 255),
    artist: rgb(255, 255, 255),
    title: rgb(255, 224, 120),
    weather: rgb(255, 172, 150),
    clock: rgb(255, 255, 255),
    clock_ghost: rgb(20, 66, 112),
    pale: rgb(222, 240, 255),
    volume: rgb(255, 232, 150),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(6, 28, 56),
        metal: rgb(124, 166, 204),
        shine: rgb(240, 250, 255),
        glow: rgb(60, 170, 255),
        wire: rgb(220, 244, 255),
    },
};

/// The first light one: ink on a page of a notebook.
static PAPER: Palette = Palette {
    panel: rgb(255, 253, 246),
    edge: rgb(176, 164, 140),
    accent: rgb(26, 84, 164),
    accent_dark: rgb(186, 212, 240),
    highlight: rgb(178, 44, 32),
    text: rgb(40, 38, 34),
    disc: rgb(250, 246, 234),
    ink: rgb(255, 255, 255),
    arrow: rgb(70, 66, 60),
    arrow_edge: rgb(150, 140, 122),
    station: rgb(178, 44, 32),
    artist: rgb(34, 32, 30),
    title: rgb(26, 84, 164),
    weather: rgb(156, 84, 0),
    clock: rgb(34, 32, 30),
    clock_ghost: rgb(232, 226, 212),
    pale: rgb(62, 58, 52),
    volume: rgb(24, 110, 66),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(30, 32, 42),
        metal: rgb(150, 138, 116),
        shine: rgb(255, 253, 246),
        glow: rgb(40, 120, 255),
        wire: rgb(176, 214, 255),
    },
};

/// Old iron, with the green of old copper beside it.
static RUST: Palette = Palette {
    panel: rgb(34, 22, 16),
    edge: rgb(142, 82, 46),
    accent: rgb(255, 136, 48),
    accent_dark: rgb(122, 48, 10),
    highlight: rgb(104, 208, 184),
    text: rgb(250, 232, 212),
    disc: rgb(22, 12, 8),
    ink: rgb(34, 12, 0),
    arrow: rgb(250, 222, 192),
    arrow_edge: rgb(192, 108, 56),
    station: rgb(255, 152, 66),
    artist: rgb(255, 244, 230),
    title: rgb(255, 192, 96),
    weather: rgb(122, 222, 198),
    clock: rgb(255, 226, 190),
    clock_ghost: rgb(58, 36, 24),
    pale: rgb(246, 220, 194),
    volume: rgb(255, 214, 110),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(24, 14, 9),
        metal: rgb(136, 84, 52),
        shine: rgb(255, 226, 196),
        glow: rgb(255, 84, 10),
        wire: rgb(255, 184, 110),
    },
};

/// Red, gold and spruce green in a snowy night.
static NEW_YEAR: Palette = Palette {
    panel: rgb(16, 28, 62),
    edge: rgb(104, 136, 186),
    accent: rgb(255, 74, 74),
    accent_dark: rgb(12, 96, 54),
    highlight: rgb(255, 206, 92),
    text: rgb(242, 247, 255),
    disc: rgb(10, 14, 36),
    ink: rgb(255, 255, 255),
    arrow: rgb(242, 247, 255),
    arrow_edge: rgb(138, 178, 228),
    station: rgb(255, 206, 92),
    artist: rgb(255, 255, 255),
    title: rgb(120, 236, 156),
    weather: rgb(156, 214, 255),
    clock: rgb(255, 255, 255),
    clock_ghost: rgb(26, 38, 72),
    pale: rgb(230, 240, 255),
    volume: rgb(255, 222, 128),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(12, 16, 36),
        metal: rgb(176, 140, 70),
        shine: rgb(255, 240, 200),
        glow: rgb(255, 40, 40),
        wire: rgb(255, 176, 150),
    },
};

/// Dust of violet and the sand of a planet.
static SPACE: Palette = Palette {
    panel: rgb(24, 18, 54),
    edge: rgb(110, 92, 160),
    accent: rgb(255, 190, 120),
    accent_dark: rgb(112, 62, 40),
    highlight: rgb(190, 160, 255),
    text: rgb(240, 236, 255),
    disc: rgb(12, 8, 30),
    ink: rgb(40, 18, 4),
    arrow: rgb(236, 228, 255),
    arrow_edge: rgb(150, 130, 214),
    station: rgb(255, 202, 140),
    artist: rgb(255, 255, 255),
    title: rgb(200, 176, 255),
    weather: rgb(140, 220, 255),
    clock: rgb(255, 240, 220),
    clock_ghost: rgb(34, 26, 62),
    pale: rgb(230, 224, 255),
    volume: rgb(255, 222, 140),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(14, 9, 30),
        metal: rgb(108, 92, 154),
        shine: rgb(236, 226, 255),
        glow: rgb(140, 80, 255),
        wire: rgb(222, 200, 255),
    },
};

/// The last light over the sea.
static SUNSET: Palette = Palette {
    panel: rgb(44, 24, 58),
    edge: rgb(190, 108, 112),
    accent: rgb(255, 190, 84),
    accent_dark: rgb(140, 56, 50),
    highlight: rgb(255, 160, 130),
    text: rgb(255, 242, 228),
    disc: rgb(28, 14, 38),
    ink: rgb(52, 18, 4),
    arrow: rgb(255, 236, 214),
    arrow_edge: rgb(236, 150, 120),
    station: rgb(255, 206, 110),
    artist: rgb(255, 255, 255),
    title: rgb(255, 198, 150),
    weather: rgb(255, 226, 170),
    clock: rgb(255, 246, 226),
    clock_ghost: rgb(70, 38, 70),
    pale: rgb(255, 234, 220),
    volume: rgb(255, 224, 130),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(38, 16, 34),
        metal: rgb(176, 104, 104),
        shine: rgb(255, 232, 210),
        glow: rgb(255, 96, 60),
        wire: rgb(255, 208, 140),
    },
};

/// Neon and windows in the rain.
static NIGHT_CITY: Palette = Palette {
    panel: rgb(18, 18, 46),
    edge: rgb(92, 86, 150),
    accent: rgb(255, 104, 164),
    accent_dark: rgb(112, 24, 80),
    highlight: rgb(120, 214, 255),
    text: rgb(236, 238, 255),
    disc: rgb(10, 10, 28),
    ink: rgb(40, 0, 20),
    arrow: rgb(220, 232, 255),
    arrow_edge: rgb(120, 140, 214),
    station: rgb(120, 214, 255),
    artist: rgb(255, 255, 255),
    title: rgb(255, 140, 186),
    weather: rgb(255, 206, 120),
    clock: rgb(255, 232, 190),
    clock_ghost: rgb(32, 28, 62),
    pale: rgb(222, 226, 255),
    volume: rgb(255, 214, 130),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(12, 10, 30),
        metal: rgb(92, 86, 146),
        shine: rgb(226, 226, 255),
        glow: rgb(255, 50, 130),
        wire: rgb(255, 184, 212),
    },
};

/// Black, with the red and the cream of the label.
static VINYL: Palette = Palette {
    panel: rgb(34, 30, 32),
    edge: rgb(112, 98, 94),
    accent: rgb(240, 84, 62),
    accent_dark: rgb(110, 30, 22),
    highlight: rgb(246, 222, 178),
    text: rgb(250, 240, 224),
    disc: rgb(16, 14, 15),
    ink: rgb(255, 255, 255),
    arrow: rgb(250, 236, 212),
    arrow_edge: rgb(180, 156, 130),
    station: rgb(255, 118, 92),
    artist: rgb(255, 255, 255),
    title: rgb(246, 222, 178),
    weather: rgb(170, 214, 206),
    clock: rgb(250, 236, 208),
    clock_ghost: rgb(46, 42, 43),
    pale: rgb(240, 230, 216),
    volume: rgb(255, 214, 130),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(20, 16, 16),
        metal: rgb(116, 100, 92),
        shine: rgb(250, 236, 208),
        glow: rgb(240, 60, 36),
        wire: rgb(255, 190, 140),
    },
};

/// A light one: plum coloured ink under blossoms.
static SAKURA: Palette = Palette {
    panel: rgb(255, 250, 250),
    edge: rgb(206, 150, 168),
    accent: rgb(196, 44, 96),
    accent_dark: rgb(250, 206, 222),
    highlight: rgb(150, 60, 100),
    text: rgb(74, 40, 54),
    disc: rgb(255, 240, 244),
    ink: rgb(255, 255, 255),
    arrow: rgb(120, 66, 86),
    arrow_edge: rgb(206, 140, 162),
    station: rgb(176, 30, 84),
    artist: rgb(66, 34, 48),
    title: rgb(150, 40, 92),
    weather: rgb(56, 104, 76),
    clock: rgb(84, 38, 58),
    clock_ghost: rgb(244, 222, 228),
    pale: rgb(92, 54, 70),
    volume: rgb(146, 64, 20),
    bluetooth: BLUETOOTH,
    crab: CRAB,
    lamp: Lamp {
        glass: rgb(50, 22, 36),
        metal: rgb(196, 138, 156),
        shine: rgb(255, 244, 248),
        glow: rgb(255, 60, 130),
        wire: rgb(255, 200, 220),
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skins_are_stored_as_numbers() {
        for skin in Skin::ALL {
            assert_eq!(Skin::from_code(skin.code()), Some(skin));
        }
        assert_eq!(Skin::from_code(200), None);
        for face in ClockFace::ALL {
            assert_eq!(ClockFace::from_code(face.code()), Some(face));
        }
        assert_eq!(ClockFace::from_code(200), None);
        for style in MeterStyle::ALL {
            assert_eq!(MeterStyle::from_code(style.code()), Some(style));
        }
        for saver in Saver::ALL {
            assert_eq!(Saver::from_code(saver.code()), Some(saver));
        }
        for delay in Delay::ALL {
            assert_eq!(Delay::from_code(delay.code()), Some(delay));
        }
    }
}
