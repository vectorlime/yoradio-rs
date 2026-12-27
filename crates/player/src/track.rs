//! Plays a file from any moment of it.

use alloc::{string::String, vec::Vec};

use yoradio_codecs::{Codec, Decoder, Stream};
use yoradio_memory::{OutOfMemory, append, copied, reserve, room};
use yoradio_net::{
    Download, Url,
    station::{self, Connection},
};

use crate::{
    CARD, End, EndOf, Error, Event, FIRST_PAUSE_MS, File, Output, Radio, Stopped,
    layout::{Bytes, Layout, Mark, Marks, Problem, Sound, find_page},
    mp4, shorten,
};

type Failure<R> = Error<<<R as Radio>::Connection as Connection>::Error>;

/// Nearer places are reached by reading on, without a new connection.
const NEAR: u64 = 128 * 1024;
/// Read from the card at a time.
const BLOCK: usize = 16 * 1024;
/// Decoded at a time. After an error, less than this is lost.
const PORTION: usize = 4 * 1024;
/// Stays in the buffer: whoever looks at the beginning of a file wants to go back to it.
const KEPT: usize = 8 * 1024;
/// Frames of an MP4 file that are handed to the decoder at a time.
const FRAMES: usize = 8;
/// A new length is reported when it differs from the last one by more than one part in so many.
const TOLERANCE: u64 = 20;
/// A track that did not get any further so many times is given up.
const ATTEMPTS: u32 = 5;

/// What is known about a file.
pub struct Known {
    address: String,
    /// Behind the redirections, which take seconds with some podcasts. Not valid for ever.
    url: Option<Url>,
    length: Option<u64>,
    layout: Layout,
    song: Option<String>,
    /// The places in the file that were played.
    marks: Marks,
}

/// `known` is about the file that was played last.
pub fn play<R: Radio>(
    address: &str,
    mut at: u64,
    known: &mut Option<Known>,
    radio: &mut R,
) -> Result<(), Stopped> {
    known.take_if(|known| known.address != address);
    let begin = at;
    let mut attempts = 0;
    loop {
        let started = at;
        let remembered = known.as_ref().is_some_and(|known| known.url.is_some());
        let result = play_once(address, &mut at, begin, known, radio);
        let error = match result {
            Ok(()) => {
                radio.finish()?;
                return radio.report(Event::Ended);
            }
            Err(End::Stopped) => return Err(Stopped),
            Err(End::Failed(error)) => error,
        };
        if let Some(known) = known {
            known.url = None;
        }
        if remembered && at == started {
            continue;
        }
        attempts = if at > started { 1 } else { attempts + 1 };
        // Another file may have taken the place of the one that is known.
        let forgotten =
            matches!(error, Error::Station(station::Error::Status(416))) && known.take().is_some();
        let error = match error {
            _ if attempts >= ATTEMPTS => Error::Unsupported,
            // The file is not there, and it will not be.
            Error::Station(station::Error::Status(400..500)) if !forgotten => Error::Unsupported,
            error => error,
        };
        let again = error.passes();
        radio.report(Event::Failed(error))?;
        if !again {
            return Ok(());
        }
        radio.pause(FIRST_PAUSE_MS)?;
    }
}

impl<E> From<Problem<End<E>>> for End<E> {
    fn from(problem: Problem<Self>) -> Self {
        match problem {
            Problem::Unsupported => Self::Failed(Error::Unsupported),
            Problem::OutOfMemory => Self::Failed(Error::OutOfMemory),
            Problem::Read(end) => end,
        }
    }
}

/// Plays to the end of the file. `at` follows the sound, in milliseconds; it was `begin` when the
/// user started the track.
fn play_once<R: Radio>(
    address: &str,
    at: &mut u64,
    begin: u64,
    known: &mut Option<Known>,
    radio: &mut R,
) -> Result<(), EndOf<R>> {
    let begun = *at != begin;
    let place = known.as_ref().map_or(Some(0), |known| known.layout.start(at, &known.marks, begun));
    let Some(place) = place else { return Ok(()) };
    let url = known.as_ref().and_then(|known| known.url.as_ref()).map(Url::copy).transpose()?;
    let mut reader = Reader::open(address, url, place, radio)?;
    // Another file may have taken its place.
    known.take_if(|known| known.length != reader.length);
    let Known { layout, song, marks, .. } = if let Some(known) = known {
        known.url = reader.url()?;
        known
    } else {
        let (mut layout, mut song) = Layout::read(&mut reader)?;
        if let Some(song) = &mut song {
            shorten(song);
        }
        if let Layout::Stream { stream, sound, .. } = &mut layout
            && *at > 0
        {
            sound.measure(&mut reader, *stream, *at)?;
        }
        let (address, url, length) = (copied(address)?, reader.url()?, reader.length);
        known.insert(Known { address, url, length, layout, song, marks: Marks::default() })
    };
    if let Some(song) = song {
        reader.radio.report(Event::Title(copied(song)?))?;
    }
    let Some(mut place) = layout.start(at, marks, begun) else { return Ok(()) };
    let length = layout.duration(marks);
    if let Layout::Stream { stream: Stream::Ogg, sound, .. } = layout {
        (place, *at) = find_page(&mut reader, sound, *at)?;
    }
    reader.radio.report(Event::Started { at: *at, length })?;
    match layout {
        Layout::Stream { stream, head, sound } => {
            let progress = Progress { sound, at, marks, length };
            play_stream(reader, *stream, head, place, progress)
        }
        Layout::Wave { wave, start, end } => {
            let frame = wave.frame() as u64;
            let offset = place - *start;
            reader.seek(place)?;
            let kbps = u16::try_from(wave.bytes_per_second() * 8 / 1000).ok();
            let protected = reader.protected;
            reader.radio.report(Event::Playing { codec: Codec::Wav, kbps, protected })?;
            let mut output = Output::default();
            let begin = *at;
            let mut done = 0;
            while *start + offset + done < *end {
                let left = *end - *start - offset - done;
                let count = left.min((PORTION as u64).next_multiple_of(frame));
                let data = reader.up_to(count as usize)?;
                if data.is_empty() {
                    break;
                }
                wave.decode(&data, &mut output.decoded)?;
                output.play(wave.rate, reader.radio)?;
                done += data.len() as u64;
                *at = begin + done * 1000 / wave.bytes_per_second();
            }
            Ok(output.finish(reader.radio)?)
        }
        Layout::Mp4(index) => play_mp4(reader, index, at),
    }
}

/// How far a stream was played, and what that says about its length.
struct Progress<'a> {
    sound: &'a Sound,
    at: &'a mut u64,
    marks: &'a mut Marks,
    /// The length that was reported last.
    length: Option<u64>,
}

fn play_stream<R: Radio>(
    mut reader: Reader<R>,
    stream: Stream,
    head: &[u8],
    place: u64,
    Progress { sound, at, marks, mut length }: Progress,
) -> Result<(), EndOf<R>> {
    reader.seek(place)?;
    let mut voice = Voice::new(stream, at)?;
    append(voice.decoder.input(), head)?;
    loop {
        let data = reader.up_to(PORTION)?;
        if data.is_empty() {
            break;
        }
        append(voice.decoder.input(), &data)?;
        voice.play(&mut reader)?;
        // The pages of an Ogg file tell their time themselves.
        if stream != Stream::Ogg {
            let place = reader.place.saturating_sub(voice.decoder.input().len() as u64);
            marks.add(Mark { at: *voice.at, place })?;
        }
        let known = sound.duration(marks);
        if let (Some(old), Some(new)) = (length, known)
            && old.abs_diff(new) > new / TOLERANCE
        {
            length = known;
            reader.radio.report(Event::Started { at: *voice.at, length })?;
        }
    }
    if stream == Stream::Flac {
        // The end of a frame is recognized by what follows it.
        append(voice.decoder.input(), b"fLaC\0\0\0\0\0\0\0\0\0\0\0\0\0")?;
        voice.play(&mut reader)?;
    }
    Ok(voice.output.finish(reader.radio)?)
}

fn play_mp4<R: Radio>(
    mut reader: Reader<R>,
    index: &mp4::Index,
    at: &mut u64,
) -> Result<(), EndOf<R>> {
    let mut cursor = index.find(*at);
    let mut voice = Voice::new(Stream::Aac, at)?;
    loop {
        let mut last = true;
        for _ in 0..FRAMES {
            let Some((place, size)) = index.take(&mut cursor) else { break };
            last = false;
            reader.seek(place)?;
            let data = reader.up_to(size)?;
            if data.len() < size {
                return Err(Error::Unsupported.into());
            }
            let input = voice.decoder.input();
            append(input, &index.header(size))?;
            append(input, &data)?;
        }
        voice.play(&mut reader)?;
        if last {
            return Ok(voice.output.finish(reader.radio)?);
        }
    }
}

/// Decodes a stream and follows its time.
struct Voice<'a> {
    decoder: Decoder,
    output: Output,
    reported: Option<(Codec, bool)>,
    /// Milliseconds at the beginning, and what was played since.
    begin: u64,
    micros: u64,
    at: &'a mut u64,
}

impl<'a> Voice<'a> {
    fn new(stream: Stream, at: &'a mut u64) -> Result<Self, OutOfMemory> {
        let decoder = Decoder::new(stream)?;
        let output = Output::default();
        Ok(Self { decoder, output, reported: None, begin: *at, micros: 0, at })
    }

    /// Plays all there is in the decoder.
    fn play<R: Radio>(&mut self, reader: &mut Reader<R>) -> Result<(), EndOf<R>> {
        while let Some(rate) = self.decoder.decode(&mut self.output.decoded)? {
            if let Some(title) = self.decoder.title() {
                reader.radio.report(Event::title(title))?;
            }
            let (codec, kbps) = (self.decoder.codec(), self.decoder.kbps());
            if let Some(codec) = codec
                && self.reported != Some((codec, kbps.is_some()))
            {
                self.reported = Some((codec, kbps.is_some()));
                let protected = reader.protected;
                reader.radio.report(Event::Playing { codec, kbps, protected })?;
            }
            self.micros += self.output.decoded.len() as u64 / 2 * 1_000_000 / u64::from(rate);
            self.output.play(rate, reader.radio)?;
            *self.at = self.begin + self.micros / 1000;
        }
        Ok(())
    }
}

enum Source<R: Radio> {
    Download(Download<R::Connection>),
    File(R::File),
}

struct Reader<'a, R: Radio> {
    radio: &'a mut R,
    source: Source<R>,
    /// What was read; the first `used` bytes were used.
    buffer: Vec<u8>,
    used: usize,
    /// The place of the next byte.
    place: u64,
    length: Option<u64>,
    protected: bool,
}

impl<'a, R: Radio> Reader<'a, R> {
    /// `url` is used in place of the address when it is known.
    fn open(
        address: &str,
        url: Option<Url>,
        place: u64,
        radio: &'a mut R,
    ) -> Result<Self, Failure<R>> {
        let (source, length, protected) = if let Some(path) = address.strip_prefix(CARD) {
            let mut file = radio.open(path)?.ok_or(Error::File)?;
            if !file.seek(place) {
                return Err(Error::File);
            }
            let length = file.length();
            (Source::File(file), Some(length), true)
        } else {
            let url = match url {
                Some(url) => url,
                None => Url::parse(address).map_err(station::Error::from)?,
            };
            let download = Download::open_url(url, place, |url| radio.connect(url))?;
            let (length, protected) = (download.length, download.protected());
            (Source::Download(download), length, protected)
        };
        Ok(Self { radio, source, buffer: Vec::new(), used: 0, place, length, protected })
    }

    fn url(&self) -> Result<Option<Url>, OutOfMemory> {
        match &self.source {
            Source::Download(download) => download.url.copy().map(Some),
            Source::File(_) => Ok(None),
        }
    }

    /// Gets more when everything was used; false at the end.
    fn fill(&mut self) -> Result<bool, Failure<R>> {
        self.buffer.drain(..self.used.saturating_sub(KEPT));
        self.used = self.buffer.len();
        match &mut self.source {
            // Some pieces hold nothing yet.
            Source::Download(download) => {
                while self.used == self.buffer.len() {
                    if !download.read(&mut self.buffer)? {
                        return Ok(false);
                    }
                }
            }
            Source::File(file) => {
                reserve(&mut self.buffer, BLOCK)?;
                self.buffer.resize(self.used + BLOCK, 0);
                let count = file.read(&mut self.buffer[self.used..]).ok_or(Error::File)?;
                self.buffer.truncate(self.used + count);
            }
        }
        Ok(self.used < self.buffer.len())
    }
}

impl<R: Radio> Bytes for Reader<'_, R> {
    type Error = EndOf<R>;

    fn up_to(&mut self, count: usize) -> Result<Vec<u8>, Self::Error> {
        let mut out = room(count.min(BLOCK))?;
        while out.len() < count {
            if self.used == self.buffer.len() {
                // A damaged file may have no sound for a long time.
                if !self.radio.wanted() {
                    return Err(End::Stopped);
                }
                if !self.fill()? {
                    break;
                }
            }
            let part = (count - out.len()).min(self.buffer.len() - self.used);
            append(&mut out, &self.buffer[self.used..self.used + part])?;
            self.used += part;
            self.place += part as u64;
        }
        Ok(out)
    }

    fn seek(&mut self, to: u64) -> Result<(), Self::Error> {
        // Inside of the buffer, in both directions.
        let begin = self.place - self.used as u64;
        if (begin..=begin + self.buffer.len() as u64).contains(&to) {
            self.used = (to - begin) as usize;
            self.place = to;
            return Ok(());
        }
        match &mut self.source {
            Source::File(file) => {
                if !file.seek(to) {
                    return Err(Error::File.into());
                }
            }
            Source::Download(_) if to > self.place && to - self.place <= NEAR => {
                self.up_to((to - self.place) as usize)?;
                return Ok(());
            }
            Source::Download(download) => {
                let url = download.url.copy()?;
                let connect = |url: &Url| self.radio.connect(url);
                *download = Download::open_url(url, to, connect).map_err(Error::from)?;
            }
        }
        self.buffer.clear();
        self.used = 0;
        self.place = to;
        Ok(())
    }

    fn length(&self) -> Option<u64> {
        self.length
    }
}
