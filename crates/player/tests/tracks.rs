//! Plays real files: four seconds, two of them quiet and two with a loud tone.

use std::{cell::Cell, collections::HashMap, thread};

use yoradio_memory::OutOfMemory;
use yoradio_net::{Url, station::Connection};
use yoradio_player::{Deck, Error, Event, File, PIECE, Program, RATE, Radio, Stopped};

const FILES: [(&str, &[u8]); 10] = [
    ("constant.mp3", include_bytes!("tracks/constant.mp3")),
    ("variable.mp3", include_bytes!("tracks/variable.mp3")),
    ("bare.mp3", include_bytes!("tracks/bare.mp3")),
    ("end.m4a", include_bytes!("tracks/end.m4a")),
    ("start.m4a", include_bytes!("tracks/start.m4a")),
    ("frames.aac", include_bytes!("tracks/frames.aac")),
    ("pcm.wav", include_bytes!("tracks/pcm.wav")),
    ("pcm.flac", include_bytes!("tracks/pcm.flac")),
    ("voice.opus", include_bytes!("tracks/voice.opus")),
    ("music.ogg", include_bytes!("tracks/music.ogg")),
];
/// So much is listened to: damaged files may claim to be endless.
const SECONDS: usize = 8;
/// A bad server closes every connection after so many bytes.
const BREAKS_AFTER: usize = 9000;
/// Whoever tries more often would never give up.
const MOST_PAUSES: usize = 100;

struct Memory {
    data: Vec<u8>,
    place: usize,
}

impl File for Memory {
    fn read(&mut self, buffer: &mut [u8]) -> Option<usize> {
        let rest = self.data.get(self.place..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        self.place += count;
        Some(count)
    }

    fn seek(&mut self, to: u64) -> bool {
        self.place = usize::try_from(to).unwrap_or(usize::MAX);
        true
    }

    fn length(&self) -> u64 {
        self.data.len() as u64
    }
}

/// A server that understands ranges.
struct Wire {
    /// Where the file is really.
    location: Option<String>,
    file: Vec<u8>,
    answer: Vec<u8>,
    breaks: bool,
    /// Does not tell the length and always sends the whole file.
    simple: bool,
}

impl Connection for Wire {
    type Error = ();

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
        let count = buffer.len().min(self.answer.len());
        for (to, from) in buffer.iter_mut().zip(self.answer.drain(..count)) {
            *to = from;
        }
        Ok(count)
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), ()> {
        if let Some(location) = &self.location {
            let answer = format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\n\r\n");
            self.answer = answer.into_bytes();
            return Ok(());
        }
        let request = String::from_utf8_lossy(data).into_owned();
        let from = request.split("Range: bytes=").nth(1).and_then(|rest| rest.split('-').next());
        // Without it, the whole file is wanted.
        let from: usize = from.and_then(|from| from.parse().ok()).unwrap_or(0);
        let length = self.file.len();
        if self.simple {
            self.answer = [b"HTTP/1.1 200 OK\r\n\r\n", &self.file[..]].concat();
            return Ok(());
        }
        let Some(body) = self.file.get(from..).filter(|body| !body.is_empty()) else {
            self.answer = b"HTTP/1.1 416 Range Not Satisfiable\r\n\r\n".to_vec();
            return Ok(());
        };
        self.answer = format!(
            "HTTP/1.1 206 OK\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{length}\r\n\r\n",
            body.len(),
            length - 1
        )
        .into_bytes();
        let sent = if self.breaks { body.len().min(BREAKS_AFTER) } else { body.len() };
        self.answer.extend_from_slice(&body[..sent]);
        Ok(())
    }

    fn protected(&self) -> bool {
        true
    }
}

#[derive(Default)]
struct Listener {
    files: HashMap<String, Vec<u8>>,
    breaks: bool,
    simple: bool,
    /// Listens for so many seconds in place of `SECONDS`.
    seconds: Option<usize>,
    /// Stops when it is asked so many times whether it still listens.
    questions: Option<Cell<usize>>,
    /// The one with the files behind `tracker`; it changes from time to time.
    server: &'static str,
    connections: usize,
    pauses: usize,
    samples: Vec<i16>,
    started: Vec<(u64, Option<u64>)>,
    titles: Vec<String>,
    failures: Vec<Error<()>>,
    ended: bool,
}

impl Listener {
    fn with(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        Self { files: files.into_iter().collect(), ..Self::default() }
    }

    fn all() -> Self {
        Self::with(FILES.map(|(name, data)| (name.to_owned(), data.to_vec())))
    }

    /// Seconds of quiet and of loud sound.
    fn heard(&self) -> (f64, f64) {
        let (mut quiet, mut loud) = (0, 0);
        for part in self.samples.chunks(480) {
            let is_loud = part.iter().any(|sample| sample.unsigned_abs() > 3000);
            *(if is_loud { &mut loud } else { &mut quiet }) += part.len();
        }
        let seconds = |samples: i32| f64::from(samples) / f64::from(RATE) / 2.0;
        (seconds(quiet as i32), seconds(loud as i32))
    }
}

impl Radio for Listener {
    type Connection = Wire;
    type File = Memory;

    fn connect(&mut self, url: &Url) -> Result<Wire, ()> {
        self.connections += 1;
        if url.host == "tracker" {
            let location = Some(format!("https://{}{}", self.server, url.path));
            return Ok(Wire {
                location,
                file: Vec::new(),
                answer: Vec::new(),
                breaks: false,
                simple: false,
            });
        }
        if url.host != "host" && url.host != self.server {
            return Err(());
        }
        let file = self.files.get(url.path.trim_start_matches('/')).cloned().ok_or(())?;
        let (breaks, simple) = (self.breaks, self.simple);
        Ok(Wire { location: None, file, answer: Vec::new(), breaks, simple })
    }

    fn open(&mut self, path: &str) -> Result<Option<Memory>, OutOfMemory> {
        let data = self.files.get(path.trim_start_matches('/')).cloned();
        Ok(data.map(|data| Memory { data, place: 0 }))
    }

    fn report(&mut self, event: Event<()>) -> Result<(), Stopped> {
        match event {
            Event::Started { at, length } => self.started.push((at, length)),
            Event::Title(title) => self.titles.push(title),
            Event::Failed(error) => self.failures.push(error),
            Event::Ended => self.ended = true,
            Event::Playing { .. } => {}
        }
        Ok(())
    }

    fn sound(&mut self, mut samples: Vec<i16>) -> Result<(), Stopped> {
        assert_eq!(samples.len(), PIECE);
        self.samples.append(&mut samples);
        let seconds = self.seconds.unwrap_or(SECONDS);
        if self.samples.len() > RATE as usize * 2 * seconds { Err(Stopped) } else { Ok(()) }
    }

    fn finish(&mut self) -> Result<(), Stopped> {
        Ok(())
    }

    fn pause(&mut self, _: u32) -> Result<(), Stopped> {
        self.pauses += 1;
        if self.pauses < MOST_PAUSES { Ok(()) } else { Err(Stopped) }
    }

    fn wanted(&self) -> bool {
        let Some(questions) = &self.questions else { return true };
        let left = questions.get();
        questions.set(left.saturating_sub(1));
        left > 0
    }
}

fn track(address: &str, at: u64) -> Program {
    Program::Track { address: address.to_owned(), at }
}

#[test]
fn files_play_from_every_moment() {
    let mut problems = Vec::new();
    for (name, _) in FILES {
        for place in ["card:/", "https://host/"] {
            for at in [0, 1000, 3000] {
                let mut listener = Listener::all();
                assert_eq!(
                    Deck::default().play(&track(&format!("{place}{name}"), at), &mut listener),
                    Ok(())
                );
                let heard = listener.heard();
                let near = |a: f64, b: f64| (a - b).abs() < 0.35;
                let (begin, length) = listener.started.first().copied().unwrap_or_default();
                let (begin, length) = (begin as f64 / 1000.0, length.unwrap_or(0));
                let (quiet, loud) = ((2.0 - begin).max(0.0), (4.0 - begin).min(2.0));
                let good = near(heard.0, quiet)
                    && near(heard.1, loud)
                    && (begin - at as f64 / 1000.0).abs() < 1.05
                    && near(length as f64 / 1000.0, 4.0)
                    && listener.ended
                    && listener.failures.is_empty();
                if !good {
                    problems.push(format!(
                        "{place}{name} from {at}: {heard:?}, {length} ms, {:?}",
                        listener.failures
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_files_tell_the_song() {
    for name in ["constant.mp3", "end.m4a"] {
        let mut listener = Listener::all();
        assert_eq!(
            Deck::default().play(&track(&format!("card:/{name}"), 0), &mut listener),
            Ok(())
        );
        assert_eq!(listener.titles, ["Band - Song"], "{name}");
    }
}

#[test]
fn one_connection_is_enough() {
    for name in ["constant.mp3", "variable.mp3", "start.m4a", "pcm.wav"] {
        let mut listener = Listener::all();
        assert_eq!(
            Deck::default().play(&track(&format!("https://host/{name}"), 0), &mut listener),
            Ok(())
        );
        assert_eq!(listener.connections, 1, "{name}");
    }
}

#[test]
fn a_known_file_starts_at_once() {
    let (mut deck, mut listener) = (Deck::default(), Listener::all());
    for (at, connections) in [(0, 2), (3000, 3)] {
        let program = track("https://host/end.m4a", at);
        assert_eq!(deck.play(&program, &mut listener), Ok(()));
        // The first time the index at the end has to be read too.
        assert!(listener.connections <= connections, "{}", listener.connections);
    }
    // Another file at the same place.
    listener.files.insert("end.m4a".to_owned(), FILES[1].1.to_vec());
    assert_eq!(deck.play(&track("https://host/end.m4a", 3000), &mut listener), Ok(()));
    assert!(listener.failures.is_empty());
}

#[test]
fn redirections_are_followed_once() {
    let mut deck = Deck::default();
    let mut listener = Listener { server: "one", ..Listener::all() };
    let program = track("https://tracker/constant.mp3", 2000);
    for connections in [2, 3] {
        assert_eq!(deck.play(&program, &mut listener), Ok(()));
        assert_eq!(listener.connections, connections);
    }
    listener.server = "two";
    assert_eq!(deck.play(&program, &mut listener), Ok(()));
    assert_eq!((listener.connections, listener.failures.len(), listener.ended), (6, 0, true));
}

#[test]
fn a_lost_connection_does_not_repeat_anything() {
    for name in ["constant.mp3", "start.m4a", "pcm.wav"] {
        let mut listener = Listener { breaks: true, ..Listener::all() };
        assert_eq!(
            Deck::default().play(&track(&format!("http://host/{name}"), 0), &mut listener),
            Ok(())
        );
        assert!(listener.pauses > 0, "{name}");
        assert_eq!(listener.pauses, listener.failures.len(), "{name}");
        let (quiet, loud) = listener.heard();
        assert!((3.6..4.4).contains(&(quiet + loud)), "{name}: {quiet} {loud}");
        assert!(listener.ended);
    }
}

/// Quiet frames of 44100 Hz without a header that tells their number: 5 s with 320 kbit/s, then 26 s
/// with 32 kbit/s. The first frame promises 8 s.
fn changing() -> Vec<u8> {
    let frame = |rate: u8, length: usize| {
        let mut frame = vec![0xFF, 0xFB, rate << 4, 0xC0];
        frame.resize(length, 0);
        frame
    };
    [frame(14, 1044).repeat(200), frame(1, 104).repeat(1000)].concat()
}

const CHANGING_MS: u64 = 31_347;

fn changing_listener(breaks: bool) -> Listener {
    let files = [("a.mp3".to_owned(), changing())];
    Listener { breaks, seconds: Some(60), ..Listener::with(files) }
}

fn is_near(a: u64, b: u64) -> bool {
    a.abs_diff(b) < b / 10
}

#[test]
fn a_lost_connection_does_not_skip_anything() {
    let mut listener = changing_listener(true);
    assert_eq!(Deck::default().play(&track("http://host/a.mp3", 0), &mut listener), Ok(()));
    let (quiet, loud) = listener.heard();
    // Every new connection costs a part of a frame.
    assert!((30.5..31.7).contains(&(quiet + loud)), "{quiet} {loud}");
    assert!(listener.ended && listener.pauses > 10);
}

#[test]
fn the_length_is_corrected_while_a_track_plays() {
    let mut listener = changing_listener(false);
    assert_eq!(Deck::default().play(&track("card:/a.mp3", 0), &mut listener), Ok(()));
    let lengths: Vec<u64> = listener.started.iter().filter_map(|started| started.1).collect();
    assert!(lengths.len() > 1 && lengths[0] < 10_000, "{lengths:?}");
    assert!(lengths.last().is_some_and(|&last| is_near(last, CHANGING_MS)), "{lengths:?}");
}

#[test]
fn a_track_goes_on_behind_its_promised_end() {
    for place in ["card:/a.mp3", "https://host/a.mp3"] {
        // Heard just now, and after a restart.
        let mut played = Deck::default();
        assert_eq!(played.play(&track(place, 0), &mut changing_listener(false)), Ok(()));
        for mut deck in [played, Deck::default()] {
            let mut listener = changing_listener(false);
            assert_eq!(deck.play(&track(place, 20_000), &mut listener), Ok(()));
            assert!(listener.ended && listener.failures.is_empty(), "{:?}", listener.failures);
            let (at, length) = listener.started[0];
            assert_eq!(at, 20_000);
            assert!(length.is_some_and(|length| is_near(length, CHANGING_MS)), "{length:?}");
            let heard = listener.samples.len() as u64 * 1000 / u64::from(2 * RATE);
            // The bit rate was looked at in a few places only.
            assert!((8_000..16_000).contains(&heard), "{heard}");
        }
    }
}

#[test]
fn nobody_waits_for_the_end_of_a_silent_file() {
    let mut file = FILES[0].1.to_vec();
    file.resize(20_000_000, 0);
    let mut listener = Listener::with([("a.mp3".to_owned(), file)]);
    listener.questions = Some(Cell::new(100));
    assert_eq!(Deck::default().play(&track("card:/a.mp3", 0), &mut listener), Err(Stopped));
    assert!(!listener.samples.is_empty() && !listener.ended);
}

#[test]
fn an_ogg_file_may_end_in_the_header_of_a_page() {
    let file = FILES[9].1;
    let last = file.windows(4).rposition(|name| name == b"OggS").expect("a page");
    for length in 4..40 {
        let files = [("a.ogg".to_owned(), file[..last + length].to_vec())];
        let mut listener = Listener::with(files);
        assert_eq!(Deck::default().play(&track("card:/a.ogg", 3990), &mut listener), Ok(()));
        assert!(listener.ended, "{length}");
    }
}

#[test]
fn a_wav_file_may_hide_its_length() {
    let mut file = FILES[6].1.to_vec();
    let data = file.windows(4).position(|name| name == b"data").expect("sound");
    for size in [0, u32::MAX] {
        file[data + 4..data + 8].copy_from_slice(&size.to_le_bytes());
        let files = [("a.wav".to_owned(), file.clone())];
        let mut listener = Listener { simple: true, ..Listener::with(files) };
        assert_eq!(Deck::default().play(&track("http://host/a.wav", 1000), &mut listener), Ok(()));
        assert_eq!(listener.started, [(1000, None)]);
        let (quiet, loud) = listener.heard();
        assert!((2.8..3.2).contains(&(quiet + loud)), "{quiet} {loud}");
    }
}

#[test]
fn long_titles_are_cut() {
    let mut frame = b"TIT2".to_vec();
    let text = "x".repeat(30_000);
    frame.extend((text.len() as u32 + 1).to_be_bytes());
    frame.extend([0; 3]);
    frame.extend(text.bytes());
    let mut file = b"ID3\x03\0\0\0".to_vec();
    let length = frame.len();
    file.extend([(length >> 14) as u8, (length >> 7 & 0x7F) as u8, (length & 0x7F) as u8]);
    file.extend(frame);
    file.extend(FILES[2].1);
    let mut listener = Listener::with([("a.mp3".to_owned(), file)]);
    assert_eq!(Deck::default().play(&track("card:/a.mp3", 0), &mut listener), Ok(()));
    assert_eq!(listener.titles, ["x".repeat(300)]);
}

#[test]
fn missing_files_are_given_up() {
    let mut listener = Listener::default();
    assert_eq!(Deck::default().play(&track("card:/none.mp3", 0), &mut listener), Ok(()));
    assert_eq!((listener.pauses, listener.ended), (0, false));
    let mut listener = Listener::default();
    assert_eq!(Deck::default().play(&track("https://host/none.mp3", 0), &mut listener), Ok(()));
    assert!((1..10).contains(&listener.pauses));
}

#[test]
fn a_file_without_its_end_is_given_up() {
    // Its header promises places that the server does not have.
    let files = FILES.iter().filter(|(name, _)| *name == "constant.mp3");
    let files =
        files.map(|(name, data)| ((*name).to_owned(), data[..BREAKS_AFTER + 1000].to_vec()));
    let mut listener = Listener { breaks: true, ..Listener::with(files) };
    let mut deck = Deck::default();
    // The second time, the file is known.
    for _ in 0..2 {
        listener.pauses = 0;
        let program = track("https://host/constant.mp3", 3900);
        assert_eq!(deck.play(&program, &mut listener), Ok(()));
        assert!(matches!(listener.failures.last(), Some(Error::Unsupported)));
        assert!((1..10).contains(&listener.pauses), "{}", listener.pauses);
    }
}

#[test]
fn damaged_files_do_no_harm() {
    thread::scope(|scope| {
        for (name, data) in FILES {
            scope.spawn(move || damage(name, data));
        }
    });
}

fn damage(name: &str, data: &[u8]) {
    // A generator that gives the same numbers every time.
    let mut state = 1u32;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize % below.max(1)
    };
    for round in 0..60 {
        let mut data = data.to_vec();
        if round % 3 == 0 {
            data.truncate(random(data.len()));
        }
        // The headers are the interesting part; those of MP4 may stand at the end.
        for _ in 0..=random(8) {
            let length = data.len().max(1);
            let near = random(length.min(800));
            let at = match random(3) {
                0 => near,
                1 => length - 1 - near,
                _ => random(length),
            };
            if let Some(byte) = data.get_mut(at) {
                *byte = random(256) as u8;
            }
        }
        let mut listener = Listener::with([(name.to_owned(), data)]);
        let at = random(5000) as u64;
        // Whatever comes of it, as long as it ends.
        if Deck::default().play(&track(&format!("card:/{name}"), at), &mut listener).is_err() {
            assert!(listener.samples.len() > RATE as usize);
        }
    }
}
