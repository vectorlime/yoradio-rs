use core::{ffi::CStr, fmt};

#[derive(Debug)]
pub enum Error {
    /// An ESP-IDF call failed.
    Idf {
        call: &'static str,
        code: i32,
    },
    /// No GT911 answers on the bus.
    TouchNotFound,
    /// The touch controller reports an impossible resolution.
    TouchResolution,
    /// No ES8389 answers on the bus.
    CodecNotFound,
    OutOfMemory,
    /// A file could not be written.
    NotSaved,
    /// A file on it is open.
    CardInUse,
    /// The settings partition could not be opened.
    NoSettings,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Idf { call, code } => {
                // SAFETY: takes any code and returns a constant string.
                let name = unsafe { CStr::from_ptr(idf_sys::esp_err_to_name(*code)) };
                write!(f, "{call}: {}", name.to_str().unwrap_or("unknown error"))
            }
            Self::TouchNotFound => f.write_str("GT911 not found"),
            Self::TouchResolution => f.write_str("GT911 reports no resolution"),
            Self::CodecNotFound => f.write_str("ES8389 not found"),
            Self::OutOfMemory => f.write_str("out of memory"),
            Self::NotSaved => f.write_str("the file cannot be written"),
            Self::CardInUse => f.write_str("a file on it is open"),
            Self::NoSettings => f.write_str("the settings are not available"),
        }
    }
}

/// Turns the return value of an ESP-IDF call into a `Result`.
pub fn check(call: &'static str, code: i32) -> Result<(), Error> {
    if code == idf_sys::ESP_OK { Ok(()) } else { Err(Error::Idf { call, code }) }
}
