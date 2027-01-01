//! What the radio needs for a Bluetooth speaker and what does not depend on the chip: finding it, staying
//! connected, and SBC, the encoding of the sound that every speaker understands.

#![no_std]

extern crate alloc;

mod link;
mod sbc;

pub use crate::{
    link::{Address, Event, Link, MAX_TEXT, Output, Speaker, Step, Stream},
    sbc::{BITPOOL, Packer},
};
