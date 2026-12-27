//! Time and task control.

use alloc::boxed::Box;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

use crate::error::Error;

/// The interface and Wi-Fi run on the first one.
pub const SECOND_CORE: i32 = 1;

type Work = Box<dyn FnOnce() -> ! + Send>;

pub struct Task {
    pub name: &'static CStr,
    /// In bytes, from internal memory.
    pub stack: u32,
    /// The interface has 1, higher ones go first.
    pub priority: u32,
    pub core: i32,
}

impl Task {
    pub fn start(&self, work: impl FnOnce() -> ! + Send + 'static) -> Result<(), Error> {
        let work: Work = Box::new(work);
        // A pointer to a closure is too wide for C, one to its box is not.
        let work = Box::into_raw(Box::new(work));
        // SAFETY: the name is constant, `run` takes over the closure.
        let created = unsafe {
            idf_sys::x_task_create_pinned_to_core(
                Some(run),
                self.name.as_ptr(),
                self.stack,
                work.cast(),
                self.priority,
                ptr::null_mut(),
                self.core,
            )
        };
        if created == 1 {
            return Ok(());
        }
        // SAFETY: the pointer comes from the box above, no task has taken it over.
        drop(unsafe { Box::from_raw(work) });
        Err(Error::OutOfMemory)
    }
}

unsafe extern "C" fn run(work: *mut c_void) {
    // SAFETY: `start` passes a pointer from this kind of box, once.
    let work = unsafe { Box::from_raw(work.cast::<Work>()) };
    work()
}

/// Milliseconds since the start of the chip.
pub fn now_ms() -> u64 {
    // SAFETY: only reads the clock.
    let us = unsafe { idf_sys::esp_timer_get_time() };
    us.unsigned_abs() / 1000
}

pub fn sleep_ms(ms: u32) {
    // SAFETY: only called from tasks, never from interrupts.
    unsafe { idf_sys::v_task_delay(ticks(ms)) }
}

/// The time in the unit of FreeRTOS, where the largest value means forever.
pub const fn ticks(ms: u32) -> u32 {
    const PER_SECOND: u64 = idf_sys::CONFIGTICK_RATE_HZ as u64;
    if ms == u32::MAX { ms } else { (ms as u64 * PER_SECOND / 1000) as u32 }
}

/// Prints a backtrace and restarts the chip.
pub fn abort() -> ! {
    // SAFETY: has no preconditions.
    unsafe { idf_sys::abort() }
}
