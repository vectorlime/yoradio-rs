//! The time from the internet. ESP-IDF asks the server again every hour.

use core::{ffi::CStr, ptr};

const SERVER: &CStr = c"pool.ntp.org";
/// 2025-01-01. The clock starts at 1970, anything before this means that it is not set yet.
const PLAUSIBLE: u32 = 1_735_689_600;

#[derive(Default)]
pub struct Clock {
    started: bool,
}

impl Clock {
    /// To be called when there is a network. Without one the first request would fail and the next
    /// would come late.
    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        // SAFETY: the network stack runs, and the name is a constant that is never freed.
        unsafe { idf_sys::esp_sntp_setservername(0, SERVER.as_ptr()) };
        // SAFETY: as above.
        unsafe { idf_sys::esp_sntp_init() };
    }
}

/// Seconds since 1970; `None` until the clock is set.
pub fn now() -> Option<u32> {
    // SAFETY: only reads the clock; without a place to write to it just returns the time.
    let time = unsafe { idf_sys::time(ptr::null_mut()) };
    u32::try_from(time).ok().filter(|&time| time >= PLAUSIBLE)
}
