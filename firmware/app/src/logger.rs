//! Sends `log` messages and panics to the console.

use alloc::format;
use core::{ffi::c_int, panic::PanicInfo};

use log::{LevelFilter, Log, Metadata, Record};

struct Console;

impl Log for Console {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        let (level, target) = (record.level(), record.target());
        print(&format!("{} {level:5} {target}: {}", crate::task::now_ms(), record.args()));
    }

    fn flush(&self) {}
}

fn print(line: &str) {
    let Ok(length) = c_int::try_from(line.len()) else { return };
    // SAFETY: "%.*s" takes exactly this length and pointer and reads no further.
    unsafe { idf_sys::printf(c"%.*s\n".as_ptr(), length, line.as_ptr()) };
}

pub fn init() {
    // Fails only when there is a logger already, which would do as well.
    if log::set_logger(&Console).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    print(&format!("{info}"));
    crate::task::abort()
}
