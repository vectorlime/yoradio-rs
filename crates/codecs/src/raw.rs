//! The decoders of MP3, `c/mp3.c`, and AAC, `cpp/decoders.cpp`.

use alloc::{boxed::Box, vec::Vec};
use core::{ffi::c_void, ptr::NonNull};

use yoradio_memory::{OutOfMemory, append, zeros};

use crate::{Error, framed::Format};

/// Stereo samples in the largest frame, HE-AAC.
const MAX_SAMPLES: usize = 2 * 2048;

#[repr(C)]
struct Frame {
    /// Of one channel.
    samples: u32,
    rate: u32,
    result: u32,
}

/// Values of `Frame::result`; any other one is a damaged frame.
const GOOD: u32 = 0;
const UNSUPPORTED: u32 = 2;
const NO_MEMORY: u32 = 3;

unsafe extern "C" {
    fn yoradio_mp3_new() -> *mut c_void;
    fn yoradio_mp3_free(decoder: *mut c_void);
    fn yoradio_mp3_decode(
        decoder: *mut c_void,
        data: *const u8,
        length: u32,
        out: *mut i16,
        rate: *mut u32,
    ) -> u32;
    fn yoradio_aac_new() -> *mut c_void;
    fn yoradio_aac_free(decoder: *mut c_void);
    fn yoradio_aac_decode(decoder: *mut c_void, data: *mut u8, length: u32, out: *mut i16)
    -> Frame;
}

pub struct Decoder {
    format: Format,
    state: NonNull<c_void>,
    /// Room for the largest frame.
    out: Box<[i16]>,
}

impl Decoder {
    pub fn new(format: Format) -> Result<Self, OutOfMemory> {
        let out = zeros(MAX_SAMPLES)?.into_boxed_slice();
        let state = match format {
            // SAFETY: has no preconditions.
            Format::Mp3 => unsafe { yoradio_mp3_new() },
            // SAFETY: has no preconditions.
            Format::Aac => unsafe { yoradio_aac_new() },
        };
        Ok(Self { format, state: NonNull::new(state).ok_or(OutOfMemory)?, out })
    }

    /// Decodes a frame with a header that `frame::length` accepts. Returns the rate and the samples
    /// of one channel; `None` when the frame is damaged.
    pub fn decode(
        &mut self,
        data: &mut [u8],
        pcm: &mut Vec<i16>,
    ) -> Result<Option<(u32, u32)>, Error> {
        let Ok(length) = u32::try_from(data.len()) else { return Ok(None) };
        let (state, out) = (self.state.as_ptr(), self.out.as_mut_ptr());
        let frame = match self.format {
            Format::Mp3 => {
                let mut rate = 0;
                // SAFETY: the decoder is alive, `data` has the given length and `out` is larger
                // than any MP3 frame.
                let samples =
                    unsafe { yoradio_mp3_decode(state, data.as_ptr(), length, out, &mut rate) };
                Frame { samples, rate, result: GOOD }
            }
            // SAFETY: the decoder is alive, `data` has the given length and `out` the size that
            // the function expects.
            Format::Aac => unsafe { yoradio_aac_decode(state, data.as_mut_ptr(), length, out) },
        };
        match frame.result {
            GOOD if frame.samples > 0 && frame.rate > 0 => {}
            UNSUPPORTED => return Err(Error::Unsupported),
            NO_MEMORY => return Err(Error::OutOfMemory),
            _ => return Ok(None),
        }
        let count = 2 * frame.samples as usize;
        append(pcm, &self.out[..count])?;
        Ok(Some((frame.rate, frame.samples)))
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let state = self.state.as_ptr();
        match self.format {
            // SAFETY: the decoder comes from the matching function and is not used any more.
            Format::Mp3 => unsafe { yoradio_mp3_free(state) },
            // SAFETY: as above.
            Format::Aac => unsafe { yoradio_aac_free(state) },
        }
    }
}
