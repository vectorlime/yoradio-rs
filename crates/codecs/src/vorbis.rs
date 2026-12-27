//! The packets of a Vorbis stream, decoded by Tremor, `c/vorbis.c`.

use alloc::vec::Vec;
use core::{ffi::c_void, ptr::NonNull};

use yoradio_memory::{OutOfMemory, append, zeros};

use crate::Error;

/// Samples of one channel in the longest packet.
const MAX_SAMPLES: usize = 4096;
/// What the functions return when there is not enough memory; other negative values are damage.
const NO_MEMORY: i32 = -2;
/// The second header without any comment, in place of the real one, which may be long.
const NO_COMMENTS: [u8; 16] = *b"\x03vorbis\0\0\0\0\0\0\0\0\x01";

unsafe extern "C" {
    fn yoradio_vorbis_new() -> *mut c_void;
    fn yoradio_vorbis_free(decoder: *mut c_void);
    fn yoradio_vorbis_header(decoder: *mut c_void, data: *mut u8, length: u32, first: i32) -> i32;
    fn yoradio_vorbis_start(decoder: *mut c_void, rate: *mut u32) -> i32;
    fn yoradio_vorbis_decode(
        decoder: *mut c_void,
        data: *mut u8,
        length: u32,
        out: *mut i16,
        capacity: u32,
    ) -> i32;
}

pub struct Vorbis {
    decoder: NonNull<c_void>,
    out: Vec<i16>,
    /// `None` until the third header.
    rate: Option<u32>,
}

impl Vorbis {
    /// `head` is the first packet.
    pub fn new(head: &mut [u8]) -> Result<Self, Error> {
        let out = zeros(2 * MAX_SAMPLES)?;
        // SAFETY: has no preconditions.
        let decoder = NonNull::new(unsafe { yoradio_vorbis_new() }).ok_or(OutOfMemory)?;
        let mut vorbis = Self { decoder, out, rate: None };
        vorbis.header(head, true)?;
        vorbis.header(&mut NO_COMMENTS.clone(), false)?;
        Ok(vorbis)
    }

    pub const fn rate(&self) -> Option<u32> {
        self.rate
    }

    /// The third header, without which nothing can be decoded.
    pub fn start(&mut self, packet: &mut [u8]) -> Result<(), Error> {
        self.header(packet, false)?;
        let mut rate = 0;
        // SAFETY: the decoder has got its three headers.
        let channels = unsafe { yoradio_vorbis_start(self.decoder.as_ptr(), &mut rate) };
        match channels {
            1..=2 => {}
            NO_MEMORY => return Err(Error::OutOfMemory),
            _ => return Err(Error::Unsupported),
        }
        self.rate = Some(rate);
        Ok(())
    }

    fn header(&mut self, packet: &mut [u8], first: bool) -> Result<(), Error> {
        let length = u32::try_from(packet.len()).map_err(|_| Error::Unsupported)?;
        // SAFETY: the decoder is alive, the packet has the given length.
        let result = unsafe {
            yoradio_vorbis_header(self.decoder.as_ptr(), packet.as_mut_ptr(), length, first.into())
        };
        match result {
            0 => Ok(()),
            NO_MEMORY => Err(Error::OutOfMemory),
            _ => Err(Error::Unsupported),
        }
    }

    /// Returns the samples of one channel; the first packet and damaged ones have none.
    pub fn decode(&mut self, packet: &mut [u8], pcm: &mut Vec<i16>) -> Result<Option<u32>, Error> {
        if self.rate.is_none() {
            return Ok(None);
        }
        let Ok(length) = u32::try_from(packet.len()) else { return Ok(None) };
        // SAFETY: the decoder has been started, the buffers have the given sizes.
        let samples = unsafe {
            yoradio_vorbis_decode(
                self.decoder.as_ptr(),
                packet.as_mut_ptr(),
                length,
                self.out.as_mut_ptr(),
                MAX_SAMPLES as u32,
            )
        };
        if samples == NO_MEMORY {
            return Err(Error::OutOfMemory);
        }
        let Ok(samples @ 1..) = u32::try_from(samples) else { return Ok(None) };
        let sound = &self.out[..2 * samples as usize];
        append(pcm, sound)?;
        Ok(Some(samples))
    }
}

impl Drop for Vorbis {
    fn drop(&mut self) {
        // SAFETY: the decoder comes from `yoradio_vorbis_new` and is not used any more.
        unsafe { yoradio_vorbis_free(self.decoder.as_ptr()) }
    }
}
