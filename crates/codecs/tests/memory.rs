//! Whether the C and C++ decoders give all their memory back. Rust sees only its own memory, and
//! what `malloc` has given out is told in another way by every system; here macOS is enough.
#![cfg(target_os = "macos")]

use std::{ffi::c_void, ptr};

use yoradio_codecs::{Decoder, Stream};

#[repr(C)]
#[derive(Default)]
struct Statistics {
    blocks: u32,
    used: usize,
    most_used: usize,
    allocated: usize,
}

unsafe extern "C" {
    fn malloc_zone_statistics(zone: *mut c_void, statistics: *mut Statistics);
}

/// Bytes in use by the whole program, so this file must not have a second test.
fn used() -> usize {
    let mut statistics = Statistics::default();
    // SAFETY: null stands for all zones, and the structure is the one of `malloc/malloc.h`.
    unsafe { malloc_zone_statistics(ptr::null_mut(), &mut statistics) };
    statistics.used
}

fn play(stream: Stream, file: &[u8]) {
    let mut decoder = Decoder::new(stream).expect("memory");
    decoder.input().extend_from_slice(file);
    let mut pcm = Vec::new();
    while let Ok(Some(_)) = decoder.decode(&mut pcm) {
        pcm.clear();
    }
}

#[test]
fn nothing_is_left_behind() {
    let lc = include_bytes!("tones/lc.aac").as_slice();
    let he = include_bytes!("tones/hev2.aac").as_slice();
    // A profile that is not supported.
    let main = [0xFF, 0xF1, 0x10, 0x40, 0x01, 0x1F, 0xFC, 0xE0].repeat(3);
    for (name, stream, file) in [
        ("MP3", Stream::Mp3, include_bytes!("tones/low.mp3").as_slice()),
        ("AAC", Stream::Aac, lc),
        ("AAC that changes", Stream::Aac, &[lc, he, lc].concat()),
        ("AAC Main", Stream::Aac, &main),
        ("Opus", Stream::Ogg, include_bytes!("tones/silk.opus")),
        ("Vorbis", Stream::Ogg, include_bytes!("tones/vorbis.ogg")),
    ] {
        play(stream, file);
        let before = used();
        for _ in 0..20 {
            play(stream, file);
        }
        let left = used().saturating_sub(before);
        assert!(left < 20 * 256, "{name}: {left} bytes");
    }
}
