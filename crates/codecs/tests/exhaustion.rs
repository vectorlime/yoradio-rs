//! Whether the decoders and the player survive running out of memory at any moment. The C and C++ code takes its
//! memory from the `malloc` defined here, which is possible in this way on macOS only.
#![cfg(target_os = "macos")]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    ffi::c_void,
};

use yoradio_codecs::{Decoder, Error, Stream};
use yoradio_memory::OutOfMemory;
use yoradio_net::{Url, station};
use yoradio_player::{
    self as player, Deck, Equalizer, Event, Fader, File, PIECE, Program, Radio, Stopped,
};

/// Sounds decoded in every attempt.
const SOUNDS: usize = 8;
/// Bytes of sound between two titles, and one with letters of Windows-1251.
const TITLE_EVERY: usize = 1000;
const TITLE: &[u8] = b"\x02StreamTitle='\xCA\xE8\xED\xEE - \xCA\xE8\xED\xEE';\0\0\0\0\0\0";
/// They share the attempts with one file.
const THREADS: usize = 8;

thread_local! {
    /// Requests of this thread since the last reset.
    static REQUESTS: Cell<usize> = const { Cell::new(0) };
    /// The request that fails.
    static FAILING: Cell<Option<usize>> = const { Cell::new(None) };
    /// Rust is asking, whose requests have been counted already.
    static RUST: Cell<bool> = const { Cell::new(false) };
}

fn fails() -> bool {
    let number = REQUESTS.replace(REQUESTS.get() + 1);
    FAILING.get() == Some(number)
}

unsafe extern "C" {
    fn malloc_default_zone() -> *mut c_void;
    fn malloc_zone_malloc(zone: *mut c_void, size: usize) -> *mut c_void;
    fn malloc_zone_calloc(zone: *mut c_void, count: usize, size: usize) -> *mut c_void;
    fn malloc_zone_realloc(zone: *mut c_void, block: *mut c_void, size: usize) -> *mut c_void;
}

// SAFETY: does what the function of the system does, or fails.
#[unsafe(no_mangle)]
unsafe extern "C" fn malloc(size: usize) -> *mut c_void {
    if !RUST.get() && fails() {
        return std::ptr::null_mut();
    }
    // SAFETY: the default zone always exists.
    unsafe { malloc_zone_malloc(malloc_default_zone(), size) }
}

// SAFETY: as above.
#[unsafe(no_mangle)]
unsafe extern "C" fn calloc(count: usize, size: usize) -> *mut c_void {
    if !RUST.get() && fails() {
        return std::ptr::null_mut();
    }
    // SAFETY: as above.
    unsafe { malloc_zone_calloc(malloc_default_zone(), count, size) }
}

// SAFETY: as above; the caller passes a block of `malloc` or null.
#[unsafe(no_mangle)]
unsafe extern "C" fn realloc(block: *mut c_void, size: usize) -> *mut c_void {
    if !RUST.get() && fails() {
        return std::ptr::null_mut();
    }
    // SAFETY: as above, and the block is the one of the caller.
    unsafe { malloc_zone_realloc(malloc_default_zone(), block, size) }
}

struct Memory;

impl Memory {
    fn ask(request: impl FnOnce() -> *mut u8) -> *mut u8 {
        if fails() {
            return std::ptr::null_mut();
        }
        let outer = RUST.replace(true);
        let block = request();
        RUST.set(outer);
        block
    }
}

// SAFETY: passes everything to the allocator of the system; null means that there is no memory.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller keeps the rules of the same function.
        Self::ask(|| unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as above.
        Self::ask(|| unsafe { System.alloc_zeroed(layout) })
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: as above.
        Self::ask(|| unsafe { System.realloc(block, layout, size) })
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: as above.
        unsafe { System.dealloc(block, layout) }
    }
}

#[global_allocator]
static MEMORY: Memory = Memory;

/// Runs `action` with the given request failing. Returns the number of requests too.
fn with_failing<T>(request: Option<usize>, action: impl FnOnce() -> T) -> (T, usize) {
    REQUESTS.set(0);
    FAILING.set(request);
    let result = action();
    FAILING.set(None);
    (result, REQUESTS.get())
}

/// What `action` needs is there and does not count.
fn aside<T>(action: impl FnOnce() -> T) -> T {
    let (failing, asked) = (FAILING.take(), REQUESTS.get());
    let result = action();
    REQUESTS.set(asked);
    FAILING.set(failing);
    result
}

/// Decodes the beginning of `decoder`'s input.
fn play(decoder: &mut Decoder) -> Result<Vec<i16>, Error> {
    let mut pcm = Vec::new();
    for _ in 0..SOUNDS {
        if decoder.decode(&mut pcm)?.is_none() {
            break;
        }
    }
    Ok(pcm)
}

/// Fails every request in turn. Returns how many of the decoders went on with the same input.
fn exhaust(name: &str, stream: Stream, file: &[u8]) -> usize {
    let whole = || {
        let mut decoder = Decoder::new(stream)?;
        // The input is not the matter of the decoder.
        aside(|| decoder.input().extend_from_slice(file));
        let sound = play(&mut decoder);
        FAILING.set(None);
        Ok::<_, Error>((sound, decoder))
    };
    let (good, requests) = with_failing(None, || whole().and_then(|(sound, _)| sound));
    let good = good.expect("sound");
    assert!(good.iter().any(|&sample| sample != 0), "{name}: silence");
    let mut went_on = 0;
    for request in 0..requests {
        let (result, _) = with_failing(Some(request), whole);
        let decoder = match result {
            Ok((sound, decoder)) => {
                assert_eq!(sound, Err(Error::OutOfMemory), "{name}: request {request}");
                Some(decoder)
            }
            Err(error) => {
                assert_eq!(error, Error::OutOfMemory, "{name}: request {request}");
                None
            }
        };
        if let Some(mut decoder) = decoder
            && play(&mut decoder).is_ok_and(|sound| !sound.is_empty())
        {
            went_on += 1;
        }
    }
    let (again, _) = with_failing(None, || whole().and_then(|(sound, _)| sound));
    assert_eq!(again, Ok(good), "{name}: another sound afterwards");
    went_on
}

#[test]
fn every_failure_is_reported() {
    let lc = include_bytes!("tones/lc.aac").as_slice();
    let he = include_bytes!("tones/he.aac").as_slice();
    let he_v2 = include_bytes!("tones/hev2.aac").as_slice();
    for (name, stream, file) in [
        ("MP3", Stream::Mp3, include_bytes!("tones/stereo.mp3").as_slice()),
        ("FLAC", Stream::Flac, include_bytes!("tones/stereo.flac")),
        ("FLAC in Ogg", Stream::Ogg, include_bytes!("tones/flac.ogg")),
        ("Opus", Stream::Ogg, include_bytes!("tones/silk.opus")),
        ("Vorbis", Stream::Ogg, include_bytes!("tones/vorbis.ogg")),
    ] {
        exhaust(name, stream, file);
    }
    // The frames of AAC do not depend on what the lost one has left behind.
    for (name, file) in [("AAC", lc), ("HE-AAC", he), ("HE-AAC v2", he_v2)] {
        // Fewer would mean that FAAD takes its memory from somewhere else than from `malloc` above.
        assert!(exhaust(name, Stream::Aac, file) > 100, "{name}: silence after a failure");
    }
}

/// A file on the card, or the answer of a server.
struct Wire {
    data: &'static [u8],
    head: &'static [u8],
    place: usize,
}

impl Wire {
    fn next(&mut self, buffer: &mut [u8]) -> usize {
        let head = self.head.len();
        let rest = if self.place < head {
            &self.head[self.place..]
        } else {
            self.data.get(self.place - head..).unwrap_or_default()
        };
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        self.place += count;
        count
    }
}

impl File for Wire {
    fn read(&mut self, buffer: &mut [u8]) -> Option<usize> {
        Some(self.next(buffer))
    }

    fn seek(&mut self, to: u64) -> bool {
        self.place = usize::try_from(to).unwrap_or(usize::MAX);
        true
    }

    fn length(&self) -> u64 {
        self.data.len() as u64
    }
}

impl station::Connection for Wire {
    type Error = ();

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
        Ok(self.next(buffer))
    }

    fn write_all(&mut self, _: &[u8]) -> Result<(), ()> {
        Ok(())
    }

    fn protected(&self) -> bool {
        true
    }
}

struct Listener {
    file: &'static [u8],
    head: &'static [u8],
    failures: Vec<player::Error<()>>,
    /// Samples that are not silent.
    loud: usize,
    ended: bool,
    /// Stops after so many pieces of sound.
    patience: usize,
}

impl Listener {
    fn new(head: &'static [u8], file: &'static [u8]) -> Self {
        Self { file, head, failures: Vec::new(), loud: 0, ended: false, patience: usize::MAX }
    }

    fn wire(&self, head: &'static [u8]) -> Wire {
        Wire { data: self.file, head, place: 0 }
    }
}

impl Radio for Listener {
    type Connection = Wire;
    type File = Wire;

    fn connect(&mut self, url: &Url) -> Result<Wire, ()> {
        if url.host == "moved" {
            let head = b"HTTP/1.1 302 Found\r\nLocation: ../radio?a=b c\r\n\r\n";
            let there = b"HTTP/1.1 302 Found\r\nLocation: //host:81/\r\n\r\n";
            return Ok(self.wire(if url.path == "/a/b" { head } else { there }));
        }
        Ok(self.wire(self.head))
    }

    fn open(&mut self, _: &str) -> Result<Option<Wire>, OutOfMemory> {
        Ok(Some(self.wire(b"")))
    }

    fn report(&mut self, event: Event<()>) -> Result<(), Stopped> {
        match event {
            // A station that has sent everything.
            Event::Failed(player::Error::Station(station::Error::Closed)) => return Err(Stopped),
            Event::Failed(error) => aside(|| self.failures.push(error)),
            Event::Ended => self.ended = true,
            Event::Playing { .. } | Event::Title(_) | Event::Started { .. } => {}
        }
        Ok(())
    }

    fn sound(&mut self, samples: Vec<i16>) -> Result<(), Stopped> {
        self.loud += samples.iter().filter(|sample| sample.unsigned_abs() > 100).count();
        self.patience -= 1;
        if self.patience == 0 { Err(Stopped) } else { Ok(()) }
    }

    fn finish(&mut self) -> Result<(), Stopped> {
        Ok(())
    }

    fn pause(&mut self, _: u32) -> Result<(), Stopped> {
        Ok(())
    }

    fn wanted(&self) -> bool {
        true
    }
}

/// Fails every request of the player in turn: it has to say so once and to play again.
fn exhaust_player(name: &str, program: &Program, head: &'static [u8], file: &'static [u8]) {
    let play = |request| {
        let mut listener = Listener::new(head, file);
        let (result, requests) =
            with_failing(request, || Deck::default().play(program, &mut listener));
        let is_track = matches!(program, Program::Track { .. });
        assert_eq!((result.is_ok(), listener.ended), (is_track, is_track), "{name}: {request:?}");
        assert!(listener.loud > 0, "{name}: silence with {request:?}");
        (listener.failures, requests)
    };
    let (failures, requests) = play(None);
    assert_eq!(failures, [], "{name}");
    assert!(requests > 10, "{name}: only {requests} requests");
    // Every thread has requests of its own.
    std::thread::scope(|scope| {
        for first in 0..THREADS {
            scope.spawn(move || {
                for request in (first..requests).step_by(THREADS) {
                    let (failures, _) = play(Some(request));
                    assert_eq!(failures, [player::Error::OutOfMemory], "{name}: {request}");
                }
            });
        }
    });
}

#[test]
fn playing_goes_on_after_every_failure() {
    // The last second: the requests repeat themselves while the sound goes on.
    let track = |address: &str| Program::Track { address: address.to_owned(), at: 3000 };
    let from_card = track("card:/file");
    let files: [(&str, &[u8]); 9] = [
        ("constant.mp3", include_bytes!("../../player/tests/tracks/constant.mp3")),
        ("variable.mp3", include_bytes!("../../player/tests/tracks/variable.mp3")),
        ("bare.mp3", include_bytes!("../../player/tests/tracks/bare.mp3")),
        ("start.m4a", include_bytes!("../../player/tests/tracks/start.m4a")),
        ("frames.aac", include_bytes!("../../player/tests/tracks/frames.aac")),
        ("pcm.wav", include_bytes!("../../player/tests/tracks/pcm.wav")),
        ("pcm.flac", include_bytes!("../../player/tests/tracks/pcm.flac")),
        ("voice.opus", include_bytes!("../../player/tests/tracks/voice.opus")),
        ("music.ogg", include_bytes!("../../player/tests/tracks/music.ogg")),
    ];
    for (name, file) in files {
        exhaust_player(name, &from_card, b"", file);
    }
    let head = b"HTTP/1.1 200 OK\r\n\r\n";
    exhaust_player("download", &track("https://host/file"), head, files[0].1);
    let head = b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 100000000\r\n\r\n";
    let tone = include_bytes!("tones/stereo.mp3");
    let station = |address: &str| Program::Station(address.to_owned());
    exhaust_player("station", &station("https://host/"), head, tone);
    let titled = include_bytes!("tones/stereo.mp3").chunks(TITLE_EVERY).enumerate();
    let titled: Vec<u8> = titled
        .flat_map(|(number, sound)| {
            let title: &[u8] = if number == 1 { TITLE } else { b"\0" };
            [if number == 0 { b"" } else { title }, sound].concat()
        })
        .collect();
    let head = b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 1000\r\n\r\n";
    exhaust_player("moved", &station("http://moved:8000/a/b"), head, titled.leak());
}

#[test]
fn the_alarm_rings_after_every_failure() {
    for request in 0..4 {
        let mut listener = Listener { patience: 4, ..Listener::new(b"", b"") };
        let (result, _) =
            with_failing(Some(request), || Deck::default().play(&Program::Alarm, &mut listener));
        assert_eq!((result, listener.patience), (Err(Stopped), 0));
        assert!(listener.loud > 0);
    }
}

#[test]
fn the_loudspeaker_loses_one_piece_only() {
    let (mut equalizer, mut fader) = (Equalizer::default(), Fader::default());
    let mut output = Vec::new();
    let mut play = |request| {
        with_failing(request, || {
            let samples = equalizer.apply(&[1000; PIECE])?;
            fader.apply(1.0, &samples, &mut output)?;
            Ok::<_, OutOfMemory>(output.len())
        })
        .0
    };
    for (request, expected) in
        [(Some(0), Err(OutOfMemory)), (Some(1), Err(OutOfMemory)), (None, Ok(PIECE))]
    {
        assert_eq!(play(request), expected, "{request:?}");
    }
}
