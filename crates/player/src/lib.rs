//! Plays a station: receives, decodes, brings the sound to one rate and reports what happens.
//! Threads, network and sound device come from the user: the firmware or the simulator.

#![no_std]

extern crate alloc;

mod alarm;
mod analyzer;
mod display;
mod equalizer;
mod heard;
mod id3;
mod known;
mod layout;
mod leveler;
mod mp4;
mod resampler;
mod track;
mod volume;

use alloc::{string::String, vec::Vec};
use core::{convert::Infallible, mem};

use yoradio_codecs::{Codec, Decoder, Stream};
use yoradio_memory::OutOfMemory;
use yoradio_net::{
    Url,
    station::{self, Connection, Format, Station},
};

pub use crate::{
    analyzer::Analyzer,
    display::{show_connecting, show_event, show_failure, show_ringing, show_stopped},
    equalizer::Equalizer,
    heard::Heard,
    known::Known,
    leveler::{Leveler, Measured, Start},
    resampler::Resampler,
    volume::{Fader, level},
};

/// All sound leaves with this rate: the codec of the board is set up for it.
pub const RATE: u32 = 48_000;

/// Stereo samples that are handed over at a time, whatever the frames of the codec: 25 ms.
pub const PIECE: usize = 2 * RATE as usize / 40;

/// Of a title, in characters. Tags have room for whole books, and the interface measures the text
/// again and again.
const MAX_TITLE: usize = 300;
/// Pauses between the attempts to reach a station. They grow while nothing can be heard.
const FIRST_PAUSE_MS: u32 = 3_000;
const LONGEST_PAUSE_MS: u32 = 60_000;

pub enum Event<E> {
    /// The station sends.
    Playing {
        codec: Codec,
        /// Not always known at the beginning.
        kbps: Option<u16>,
        /// See `Connection::protected`.
        protected: bool,
    },
    Title(String),
    Failed(Error<E>),
    /// A track goes on from this place, in milliseconds. The length is not always known.
    Started {
        at: u64,
        length: Option<u64>,
    },
    /// The last sound of a track has been played.
    Ended,
}

impl<E> Event<E> {
    fn title(mut title: String) -> Self {
        shorten(&mut title);
        Self::Title(title)
    }
}

fn shorten(title: &mut String) {
    title.truncate(shortened(title).len());
}

fn shortened(title: &str) -> &str {
    title.char_indices().nth(MAX_TITLE).map_or(title, |(end, _)| &title[..end])
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Station(station::Error<E>),
    /// A codec that no decoder is made for.
    Unsupported,
    /// The card or the file on it is gone.
    File,
    OutOfMemory,
}

impl<E> From<yoradio_codecs::Error> for Error<E> {
    fn from(error: yoradio_codecs::Error) -> Self {
        match error {
            yoradio_codecs::Error::OutOfMemory => Self::OutOfMemory,
            yoradio_codecs::Error::Unsupported => Self::Unsupported,
        }
    }
}

impl<E> From<OutOfMemory> for Error<E> {
    fn from(OutOfMemory: OutOfMemory) -> Self {
        Self::OutOfMemory
    }
}

impl<E> From<station::Error<E>> for Error<E> {
    fn from(error: station::Error<E>) -> Self {
        match error {
            station::Error::OutOfMemory => Self::OutOfMemory,
            error => Self::Station(error),
        }
    }
}

impl<E> Error<E> {
    /// Whether another attempt may end better.
    pub const fn passes(&self) -> bool {
        match self {
            Self::Station(error) => error.passes(),
            Self::Unsupported | Self::File => false,
            Self::OutOfMemory => true,
        }
    }
}

/// Nobody listens to the station any more.
#[derive(Debug, PartialEq, Eq)]
pub struct Stopped;

/// Why a program does not go on.
enum End<E> {
    Stopped,
    Failed(Error<E>),
}

impl<E> From<Stopped> for End<E> {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

impl<E, F: Into<Error<E>>> From<F> for End<E> {
    fn from(error: F) -> Self {
        Self::Failed(error.into())
    }
}

/// `End` for the errors of a radio.
type EndOf<R> = End<<<R as Radio>::Connection as Connection>::Error>;

/// The surroundings of a station that plays.
pub trait Radio {
    type Connection: Connection;
    type File: File;

    fn connect(
        &mut self,
        url: &Url,
    ) -> Result<Self::Connection, <Self::Connection as Connection>::Error>;
    /// Opens a file on the card; `None` when it is not there.
    fn open(&mut self, path: &str) -> Result<Option<Self::File>, OutOfMemory>;
    fn report(
        &mut self,
        event: Event<<Self::Connection as Connection>::Error>,
    ) -> Result<(), Stopped>;
    /// `PIECE` stereo samples at `RATE`. Waits while there are enough of them.
    fn sound(&mut self, samples: Vec<i16>) -> Result<(), Stopped>;
    /// Waits until all of the sound has been heard.
    fn finish(&mut self) -> Result<(), Stopped>;
    /// Waits so many milliseconds before the next attempt to reach the station.
    fn pause(&mut self, milliseconds: u32) -> Result<(), Stopped>;
    /// Whether anybody still listens. Asked when a file is read for a long time without a sound.
    fn wanted(&self) -> bool;
}

/// A file on the card.
pub trait File {
    /// 0 is the end; `None` when the card does not answer.
    fn read(&mut self, buffer: &mut [u8]) -> Option<usize>;
    /// Goes to a place, counted from the beginning. Returns whether that worked.
    fn seek(&mut self, to: u64) -> bool;
    fn length(&self) -> u64;
}

/// In front of the path of a file on the card.
pub const CARD: &str = "card:";

/// What there is to hear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    Station(String),
    /// A file, either from the internet or `CARD` with a path. Starts after so many milliseconds.
    Track {
        address: String,
        at: u64,
    },
    /// The sound of the alarm.
    Alarm,
}

/// Plays one program after the other.
#[derive(Default)]
pub struct Deck {
    /// Makes it faster to go to another moment of the same track.
    known: Option<track::Known>,
}

impl Deck {
    /// Plays until nobody listens any more, the program turns out to be unplayable or the track is
    /// over.
    pub fn play<R: Radio>(&mut self, program: &Program, radio: &mut R) -> Result<(), Stopped> {
        match program {
            Program::Station(address) => {
                self.known = None;
                play_station(address, radio)
            }
            Program::Track { address, at } => track::play(address, *at, &mut self.known, radio),
            Program::Alarm => Err(alarm::ring(radio)),
        }
    }
}

fn play_station<R: Radio>(address: &str, radio: &mut R) -> Result<(), Stopped> {
    let mut pause = FIRST_PAUSE_MS;
    loop {
        let mut output = Output::default();
        let Err(end) = play_once(address, &mut output, radio);
        let error = match end {
            End::Stopped => return Err(Stopped),
            End::Failed(error) => error,
        };
        let again = error.passes();
        radio.report(Event::Failed(error))?;
        if !again {
            return Ok(());
        }
        if output.began {
            pause = FIRST_PAUSE_MS;
        }
        radio.pause(pause)?;
        pause = (2 * pause).min(LONGEST_PAUSE_MS);
    }
}

/// Plays until the connection ends; returns why.
fn play_once<R: Radio>(
    address: &str,
    output: &mut Output,
    radio: &mut R,
) -> Result<Infallible, EndOf<R>> {
    let mut station = Station::open(address, |url| radio.connect(url))?;
    let stream = match station.format {
        Format::Mp3 => Stream::Mp3,
        Format::Aac => Stream::Aac,
        Format::Flac => Stream::Flac,
        Format::Ogg => Stream::Ogg,
    };
    let mut decoder = Decoder::new(stream)?;
    let protected = station.protected();
    // What the interface knows already.
    let mut reported = None;
    // Whether the sound itself brings the titles.
    let mut titled = false;

    loop {
        if let Some(codec) = decoder.codec() {
            let kbps = station.kbps.or_else(|| decoder.kbps());
            if reported != Some((codec, kbps.is_some())) {
                reported = Some((codec, kbps.is_some()));
                radio.report(Event::Playing { codec, kbps, protected })?;
            }
        }
        // Stations with titles in the sound send empty ones beside it.
        if let Some(title) = station.read(decoder.input())?
            && !(title.is_empty() && titled)
        {
            radio.report(Event::title(title))?;
        }
        loop {
            let rate = decoder.decode(&mut output.decoded)?;
            if let Some(title) = decoder.title() {
                titled = true;
                radio.report(Event::title(title))?;
            }
            let Some(rate) = rate else { break };
            output.play(rate, radio)?;
        }
    }
}

/// Brings decoded sound to one rate and into pieces.
#[derive(Default)]
struct Output {
    /// The place for the next samples.
    decoded: Vec<i16>,
    resampler: Resampler,
    /// The same with the right rate.
    converted: Vec<i16>,
    /// The next piece, which has room for all of its samples.
    ready: Vec<i16>,
    /// There was some sound.
    began: bool,
}

impl Output {
    /// Plays what is in `decoded`.
    fn play<R: Radio>(&mut self, rate: u32, radio: &mut R) -> Result<(), EndOf<R>> {
        self.began |= !self.decoded.is_empty();
        let mut samples = if rate == RATE {
            &self.decoded[..]
        } else {
            self.resampler.convert(rate, &self.decoded, &mut self.converted)?;
            &self.converted
        };
        while !samples.is_empty() {
            let room = PIECE - self.ready.len();
            self.ready.try_reserve_exact(room).map_err(|_| OutOfMemory)?;
            let (now, later) = samples.split_at(room.min(samples.len()));
            self.ready.extend_from_slice(now);
            samples = later;
            if self.ready.len() == PIECE {
                radio.sound(mem::take(&mut self.ready))?;
            }
        }
        self.decoded.clear();
        Ok(())
    }

    /// Plays the rest that is not a whole piece.
    fn finish<R: Radio>(&mut self, radio: &mut R) -> Result<(), Stopped> {
        if self.ready.is_empty() {
            return Ok(());
        }
        self.ready.resize(PIECE, 0);
        radio.sound(mem::take(&mut self.ready))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\n\r\n";
    const TONE: &[u8] = include_bytes!("../../codecs/tests/tones/stereo.mp3");

    struct Wire(Vec<u8>);

    impl Connection for Wire {
        type Error = ();

        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
            let count = buffer.len().min(self.0.len());
            for (to, from) in buffer.iter_mut().zip(self.0.drain(..count)) {
                *to = from;
            }
            Ok(count)
        }

        fn write_all(&mut self, _: &[u8]) -> Result<(), ()> {
            Ok(())
        }

        fn protected(&self) -> bool {
            true
        }
    }

    struct NoFile;

    impl File for NoFile {
        fn read(&mut self, _: &mut [u8]) -> Option<usize> {
            None
        }

        fn seek(&mut self, _: u64) -> bool {
            false
        }

        fn length(&self) -> u64 {
            0
        }
    }

    /// Listens until there were as many pauses as wanted.
    #[derive(Default)]
    struct Listener {
        /// The answers of a station that works only now and then; without them it always does.
        answers: Vec<bool>,
        patience: usize,
        pauses: Vec<u32>,
        playing: usize,
        failure: Option<Error<()>>,
        samples: usize,
    }

    impl Radio for Listener {
        type Connection = Wire;
        type File = NoFile;

        fn open(&mut self, _: &str) -> Result<Option<NoFile>, OutOfMemory> {
            Ok(None)
        }

        fn finish(&mut self) -> Result<(), Stopped> {
            Ok(())
        }

        fn connect(&mut self, url: &Url) -> Result<Wire, ()> {
            if self.answers.get(self.pauses.len()) == Some(&false) {
                return Err(());
            }
            let mut answer = if url.host == "page" {
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n".to_vec()
            } else {
                HEAD.to_vec()
            };
            answer.extend_from_slice(TONE);
            Ok(Wire(answer))
        }

        fn report(&mut self, event: Event<()>) -> Result<(), Stopped> {
            match event {
                Event::Playing { .. } => self.playing += 1,
                Event::Failed(error) => self.failure = Some(error),
                Event::Title(_) | Event::Started { .. } | Event::Ended => {}
            }
            Ok(())
        }

        fn sound(&mut self, samples: Vec<i16>) -> Result<(), Stopped> {
            self.samples += samples.len();
            Ok(())
        }

        fn pause(&mut self, milliseconds: u32) -> Result<(), Stopped> {
            self.pauses.push(milliseconds);
            if self.pauses.len() > self.patience { Err(Stopped) } else { Ok(()) }
        }

        fn wanted(&self) -> bool {
            true
        }
    }

    #[test]
    fn a_station_plays_until_it_closes() {
        let mut listener = Listener::default();
        assert_eq!(
            Deck::default().play(&Program::Station("http://radio/".into()), &mut listener),
            Err(Stopped)
        );
        assert!(listener.playing > 0);
        assert!(listener.samples > 0);
        assert_eq!(listener.failure, Some(Error::Station(station::Error::Closed)));
    }

    #[test]
    fn the_pauses_grow_until_there_is_sound() {
        let mut answers = [false; 9];
        answers[7] = true;
        let mut listener = Listener { answers: answers.into(), patience: 8, ..Listener::default() };
        assert_eq!(
            Deck::default().play(&Program::Station("http://radio/".into()), &mut listener),
            Err(Stopped)
        );
        let seconds: Vec<u32> = listener.pauses.iter().map(|pause| pause / 1000).collect();
        assert_eq!(seconds, [3, 6, 12, 24, 48, 60, 60, 3, 6]);
    }

    #[test]
    fn long_titles_are_cut() {
        let mut title = "ж".repeat(MAX_TITLE + 5);
        shorten(&mut title);
        assert_eq!(title.chars().count(), MAX_TITLE);
        shorten(&mut title);
        assert_eq!(title.chars().count(), MAX_TITLE);
    }

    #[test]
    fn an_unknown_format_is_not_tried_again() {
        let mut listener = Listener::default();
        assert_eq!(
            Deck::default().play(&Program::Station("http://page/".into()), &mut listener),
            Ok(())
        );
        assert!(listener.failure.is_some());
        assert_eq!(listener.samples, 0);
    }
}
