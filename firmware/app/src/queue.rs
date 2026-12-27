//! Hands values from one task to another.

use core::{
    ffi::c_void,
    marker::PhantomData,
    mem::{ManuallyDrop, MaybeUninit},
    ptr,
};

use idf_sys::QueueHandle;

use crate::{error::Error, task};

/// `queueQUEUE_TYPE_BASE` and `queueSEND_TO_BACK`, which ESP-IDF hides in casts.
const PLAIN_QUEUE: u8 = 0;
const TO_BACK: i32 = 0;

pub const FOREVER: u32 = u32::MAX;

/// Lives as long as the firmware: nothing ever deletes it. Holds the values themselves, so sending needs
/// no memory.
pub struct Queue<T> {
    handle: QueueHandle,
    values: PhantomData<T>,
}

// SAFETY: the queues of FreeRTOS may be used by all tasks; a value has one owner at a time.
unsafe impl<T: Send> Send for Queue<T> {}
// SAFETY: as above.
unsafe impl<T: Send> Sync for Queue<T> {}

impl<T: Send> Queue<T> {
    pub fn new(length: u32) -> Result<Self, Error> {
        // SAFETY: has no preconditions.
        let handle =
            unsafe { idf_sys::x_queue_generic_create(length, size_of::<T>() as u32, PLAIN_QUEUE) };
        if handle.is_null() {
            return Err(Error::OutOfMemory);
        }
        Ok(Self { handle, values: PhantomData })
    }

    /// Gives the value back when the queue stays full for so long.
    pub fn send(&self, value: T, timeout_ms: u32) -> Result<(), T> {
        // Whoever receives the copy owns the value.
        let value = ManuallyDrop::new(value);
        // SAFETY: the queue exists and copies the bytes of the value during the call.
        let sent = unsafe {
            idf_sys::x_queue_generic_send(
                self.handle,
                ptr::from_ref(&value).cast::<c_void>(),
                task::ticks(timeout_ms),
                TO_BACK,
            )
        };
        if sent != 0 { Ok(()) } else { Err(ManuallyDrop::into_inner(value)) }
    }

    pub fn receive(&self, timeout_ms: u32) -> Option<T> {
        let mut value = MaybeUninit::<T>::uninit();
        // SAFETY: the queue exists and writes the bytes of one value.
        let received = unsafe {
            idf_sys::x_queue_receive(
                self.handle,
                value.as_mut_ptr().cast::<c_void>(),
                task::ticks(timeout_ms),
            )
        };
        // SAFETY: `send` has given the value away, and the queue hands it out once.
        (received != 0).then(|| unsafe { value.assume_init() })
    }

    pub fn len(&self) -> u32 {
        // SAFETY: the queue exists.
        unsafe { idf_sys::ux_queue_messages_waiting(self.handle) }
    }
}
