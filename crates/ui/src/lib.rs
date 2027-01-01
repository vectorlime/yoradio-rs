//! Drawing, layout and touch logic of the radio, independent of the hardware.
//!
//! The firmware feeds [`app::App`] with touches and state changes and shows what
//! [`painter::Painter`] produces; `tools/preview` does the same with PNG files.

#![no_std]

extern crate alloc;

pub mod alarm;
pub mod app;
pub mod backdrop;
pub mod bluetooth;
pub mod canvas;
pub mod clock;
pub mod color;
mod crt;
pub mod font;
pub mod geometry;
pub mod gt911;
pub mod l10n;
pub mod library;
pub mod marquee;
pub mod painter;
pub mod picture;
pub mod playlist;
mod scenery;
pub mod screens;
pub mod skin;
pub mod sound;
pub mod touch;
pub mod weather;
