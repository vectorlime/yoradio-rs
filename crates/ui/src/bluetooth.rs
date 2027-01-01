//! What the interface shows about the Bluetooth speaker.

use alloc::{string::String, vec::Vec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// There is no Bluetooth.
    #[default]
    Unavailable,
    Searching,
    /// The chosen speaker did not answer.
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bluetooth {
    /// The name of the chosen one.
    pub speaker: Option<String>,
    /// It has the sound.
    pub connected: bool,
    /// The names of the other ones nearby.
    pub found: Vec<String>,
    pub status: Status,
}
