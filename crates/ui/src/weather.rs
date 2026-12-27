//! The weather as the player shows it.

use alloc::string::String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weather {
    pub place: String,
    pub celsius: i16,
    /// The number of the World Meteorological Organization; the names are in `l10n`.
    pub code: u8,
    /// In metres per second.
    pub wind: u16,
}
