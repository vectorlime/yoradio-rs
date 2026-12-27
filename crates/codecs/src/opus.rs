//! The packets of an Opus stream, decoded by libopus, `c/opus.c`.

use alloc::vec::Vec;
use core::{ffi::c_void, ptr::NonNull};

use yoradio_memory::{OutOfMemory, append, zeros};

use crate::Error;

pub const RATE: u32 = 48_000;
/// Samples of one channel in the longest packet, 120 ms.
const MAX_SAMPLES: usize = 5760;

unsafe extern "C" {
    fn yoradio_opus_new(gain: i32) -> *mut c_void;
    fn yoradio_opus_free(decoder: *mut c_void);
    fn yoradio_opus_decode(
        decoder: *mut c_void,
        data: *const u8,
        length: i32,
        out: *mut i16,
        capacity: i32,
    ) -> i32;
}

pub struct Opus {
    decoder: NonNull<c_void>,
    out: Vec<i16>,
    /// Samples at the beginning that belong to the encoder, not to the sound.
    skip: usize,
}

impl Opus {
    /// `head` is the first packet.
    pub fn new(head: &[u8]) -> Result<Self, Error> {
        let head: &[u8; 19] = head.first_chunk().ok_or(Error::Unsupported)?;
        let (channels, mapping) = (head[9], head[18]);
        // Mapping 0 is one stream of one or two channels; the others are for more.
        if mapping != 0 || !(1..=2).contains(&channels) {
            return Err(Error::Unsupported);
        }
        let skip = usize::from(u16::from_le_bytes([head[10], head[11]]));
        let gain = i16::from_le_bytes([head[16], head[17]]);
        let out = zeros(2 * MAX_SAMPLES)?;
        // SAFETY: has no preconditions.
        let decoder = NonNull::new(unsafe { yoradio_opus_new(gain.into()) }).ok_or(OutOfMemory)?;
        Ok(Self { decoder, out, skip })
    }

    /// Returns the samples of one channel; `None` when the packet is damaged.
    pub fn decode(&mut self, packet: &[u8], pcm: &mut Vec<i16>) -> Result<Option<u32>, Error> {
        let Ok(length) = i32::try_from(packet.len()) else { return Ok(None) };
        // SAFETY: the decoder is alive, the buffers have the given sizes.
        let samples = unsafe {
            yoradio_opus_decode(
                self.decoder.as_ptr(),
                packet.as_ptr(),
                length,
                self.out.as_mut_ptr(),
                MAX_SAMPLES as i32,
            )
        };
        let Ok(samples) = usize::try_from(samples) else { return Ok(None) };
        let skip = self.skip.min(samples);
        self.skip -= skip;
        let sound = &self.out[2 * skip..2 * samples];
        append(pcm, sound)?;
        Ok(u32::try_from(samples - skip).ok())
    }
}

impl Drop for Opus {
    fn drop(&mut self) {
        // SAFETY: the decoder comes from `yoradio_opus_new` and is not used any more.
        unsafe { yoradio_opus_free(self.decoder.as_ptr()) }
    }
}
