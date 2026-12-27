//! What the radio says to the network, without the network itself: the firmware and the
//! simulator bring their own connections.

#![no_std]

extern crate alloc;

mod body;
mod download;
mod fetch;
mod http;
pub mod station;
mod url;
pub mod wifi;

pub use download::Download;
pub use fetch::fetch;
pub use http::text;
pub use url::{BadUrl, Url};
