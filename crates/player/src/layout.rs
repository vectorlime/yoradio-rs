//! Finds out what kind of file a track is, how long it is and where a moment of it is.

use alloc::{string::String, vec::Vec};
use core::array;

use yoradio_codecs::{Frame, Stream, Wave};
use yoradio_memory::{OutOfMemory, append};

use crate::{id3, mp4};

/// Bytes that are looked at to recognize a file.
const PROBE: usize = 4096;
/// More of a tag only holds pictures.
const MAX_TAG: usize = 64 * 1024;
/// The headers of an Ogg file, with pictures.
const MAX_OGG_HEADERS: usize = 1024 * 1024;
/// The last page of an Ogg file is in there.
const OGG_END: u64 = 64 * 1024;
/// So much of an Ogg file is searched for the next page.
const MAX_SEARCH: u64 = 1024 * 1024;
/// The blocks in front of the sound of a WAV or FLAC file.
const MAX_BLOCKS: usize = 64;
/// Looks at different places of an Ogg file for a moment, and how exactly it has to be found.
const MAX_LOOKS: u32 = 8;
const NEAR_MS: u64 = 1000;
/// Places at which the bit rate of a file is looked at when it changes.
const SAMPLES: usize = 8;
/// The distance between two marks.
const MARK_MS: u64 = 10_000;
/// From this moment on, in milliseconds, what was played tells the bit rate.
const MEASURED_MS: u64 = 10_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Problem<E> {
    Unsupported,
    OutOfMemory,
    Read(E),
}

impl<E> From<E> for Problem<E> {
    fn from(error: E) -> Self {
        Self::Read(error)
    }
}

/// `From` is taken by the errors of a file.
pub fn no_memory<E>(OutOfMemory: OutOfMemory) -> Problem<E> {
    Problem::OutOfMemory
}

/// Appends `more` to `all`.
fn add<E>(all: &mut Vec<u8>, more: &[u8]) -> Result<(), Problem<E>> {
    append(all, more).map_err(no_memory)
}

/// A file that can be read from any place.
pub trait Bytes {
    type Error;

    /// The next bytes; less than `count` only at the end.
    fn up_to(&mut self, count: usize) -> Result<Vec<u8>, Self::Error>;
    fn seek(&mut self, to: u64) -> Result<(), Self::Error>;
    /// `None` when the server does not tell.
    fn length(&self) -> Option<u64>;

    fn exact(&mut self, count: usize) -> Result<Vec<u8>, Problem<Self::Error>> {
        let bytes = self.up_to(count)?;
        if bytes.len() == count { Ok(bytes) } else { Err(Problem::Unsupported) }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Layout {
    Stream {
        stream: Stream,
        /// What the decoder needs before it can start in the middle.
        head: Vec<u8>,
        sound: Sound,
    },
    Wave {
        wave: Wave,
        start: u64,
        end: u64,
    },
    Mp4(mp4::Index),
}

/// The part of a file with the sound.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sound {
    start: u64,
    /// `None` when it is not known.
    end: Option<u64>,
    /// Milliseconds.
    length: Option<u64>,
    /// The length was concluded from the bit rate, which may change.
    guessed: bool,
    /// Samples per second in the count of the pages of an Ogg file.
    pages: Option<u64>,
    /// How far into the sound every hundredth of the time is, in 256ths.
    table: Option<[u8; 100]>,
}

/// A moment that was played, in milliseconds, and its place in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub at: u64,
    pub place: u64,
}

/// Those of a file in their order. The last one is the newest.
#[derive(Debug, Default)]
pub struct Marks(Vec<Mark>);

impl Marks {
    pub fn add(&mut self, mark: Mark) -> Result<(), OutOfMemory> {
        // Somebody has gone back.
        while self.0.pop_if(|last| last.at >= mark.at || last.place >= mark.place).is_some() {}
        let before = self.0.len().checked_sub(2).map_or(0, |index| self.0[index].at);
        if let Some(last) = self.0.last_mut().filter(|_| mark.at - before < MARK_MS) {
            *last = mark;
        } else {
            append(&mut self.0, &[mark])?;
        }
        Ok(())
    }

    fn last(&self) -> Option<Mark> {
        self.0.last().copied()
    }

    /// Between two marks, or behind the last one as fast as so far. The sound begins at `start`.
    fn find(&self, start: u64, at: u64) -> u64 {
        let next = self.0.partition_point(|mark| mark.at <= at);
        let begin = Mark { at: 0, place: start };
        let low = next.checked_sub(1).map_or(begin, |index| self.0[index]);
        let (from, to) = self.0.get(next).map_or((begin, low), |&high| (low, high));
        let bytes = scale(to.place - from.place, at - low.at, to.at - from.at);
        low.place.saturating_add(bytes)
    }
}

/// `a * b / c` without an overflow in between.
fn scale(a: u64, b: u64, c: u64) -> u64 {
    let result = u128::from(a) * u128::from(b) / u128::from(c.max(1));
    u64::try_from(result).unwrap_or(u64::MAX)
}

impl Sound {
    /// The last mark, if it tells more about the file than its headers do.
    fn measured(&self, marks: &Marks) -> Option<Mark> {
        marks
            .last()
            .filter(|mark| self.guessed && mark.at >= MEASURED_MS && mark.place > self.start)
    }

    /// Milliseconds; `None` when it cannot be told.
    pub fn duration(&self, marks: &Marks) -> Option<u64> {
        match (self.measured(marks), self.end) {
            (Some(mark), Some(end)) => {
                Some(scale(end.saturating_sub(self.start), mark.at, mark.place - self.start))
            }
            _ => self.length,
        }
    }

    /// Finds out the length of a file whose bit rate changes. `at` is the moment that is wanted: when
    /// the bit rate is still the same there, no other place has to be looked at.
    pub fn measure<B: Bytes>(
        &mut self,
        bytes: &mut B,
        stream: Stream,
        at: u64,
    ) -> Result<(), B::Error> {
        let frame = match stream {
            Stream::Mp3 => Frame::mp3,
            Stream::Aac => Frame::aac,
            Stream::Flac | Stream::Ogg => return Ok(()),
        };
        let (true, Some(end), Some(length)) = (self.guessed, self.end, self.length) else {
            return Ok(());
        };
        let size = end.saturating_sub(self.start);
        let mut look = |place: u64| {
            bytes.seek(place)?;
            Ok(pace(&bytes.up_to(PROBE)?, frame))
        };
        let last = end.saturating_sub(PROBE as u64).max(self.start);
        let guess = length as f32 / size.max(1) as f32;
        let same = |pace: f32| (pace - guess).abs() < guess / 10.0;
        if look(self.find(at).min(last))?.is_some_and(same) {
            return Ok(());
        }
        let mut paces = [None; SAMPLES];
        for (sample, pace) in (0..).zip(&mut paces) {
            *pace = look(self.start + scale(size, 2 * sample + 1, 2 * SAMPLES as u64))?;
        }
        let known = paces.iter().flatten().count();
        if known > 0 {
            let average = paces.iter().flatten().sum::<f32>() / known as f32;
            let paces = paces.map(|pace| pace.unwrap_or(average));
            let part = size as f32 / SAMPLES as f32;
            self.length = Some((part * paces.iter().sum::<f32>()) as u64);
            self.table = Some(table(&paces));
        }
        Ok(())
    }

    /// Where the moment is, as good as that can be told.
    pub fn find(&self, milliseconds: u64) -> u64 {
        let (Some(end), Some(length)) = (self.end, self.length.filter(|&length| length > 0)) else {
            return self.start;
        };
        let bytes = end.saturating_sub(self.start);
        let time = milliseconds.min(length);
        let Some(table) = &self.table else {
            return self.start + scale(bytes, time, length);
        };
        // Between two entries.
        let percent = time * 100 / length;
        let entry = |index: u64| table.get(index as usize).map_or(256, |&part| u64::from(part));
        let (low, high) = (entry(percent), entry(percent + 1));
        let part = time * 100 - percent * length;
        let place = low * length + high.saturating_sub(low) * part;
        self.start + (u128::from(bytes) * u128::from(place) / u128::from(length * 256)) as u64
    }
}

impl Layout {
    /// Milliseconds; `None` when it cannot be told.
    pub fn duration(&self, marks: &Marks) -> Option<u64> {
        match self {
            Self::Stream { sound, .. } => sound.duration(marks),
            Self::Wave { end: u64::MAX, .. } => None,
            Self::Wave { wave, start, end } => {
                Some(scale(end - start, 1000, wave.bytes_per_second()))
            }
            Self::Mp4(index) => Some(index.duration()),
        }
    }

    /// Where to read for the moment `at`, which becomes 0 when the track was heard to the end.
    /// `begun` when that moment was just played; `None` when nothing is left behind it.
    pub fn start(&self, at: &mut u64, marks: &Marks, begun: bool) -> Option<u64> {
        if let Self::Stream { sound, .. } = self {
            if let Some(mark) = marks.last().filter(|mark| begun && mark.at == *at) {
                return sound.end.is_none_or(|end| mark.place < end).then_some(mark.place);
            }
            if sound.measured(marks).is_some() {
                let place = marks.find(sound.start, *at);
                if sound.end.is_none_or(|end| place < end) {
                    return Some(place);
                }
                *at = 0;
                return Some(sound.start);
            }
        }
        if self.duration(marks).is_some_and(|length| *at >= length) {
            if begun {
                return None;
            }
            *at = 0;
        }
        Some(self.find(*at))
    }

    /// Where the moment is, as good as that can be told without reading.
    fn find(&self, milliseconds: u64) -> u64 {
        match self {
            Self::Stream { sound, .. } => sound.find(milliseconds),
            Self::Wave { wave, start, end } => {
                let frames = milliseconds.saturating_mul(wave.rate.into()) / 1000;
                start.saturating_add(frames.saturating_mul(wave.frame() as u64)).min(*end)
            }
            Self::Mp4(index) => index.take(&mut index.find(milliseconds)).map_or(0, |(at, _)| at),
        }
    }

    /// Also returns the song if the file tells it here.
    pub fn read<B: Bytes>(bytes: &mut B) -> Result<(Self, Option<String>), Problem<B::Error>> {
        bytes.seek(0)?;
        let mut probe = bytes.up_to(PROBE)?;
        let (mut start, mut song) = (0, None);
        if let Some(length) = id3::length(&probe) {
            let wanted = length.min(MAX_TAG);
            if probe.len() < wanted {
                let more = bytes.up_to(wanted - probe.len())?;
                add(&mut probe, &more)?;
            }
            song = id3::song(&probe[..wanted.min(probe.len())]).map_err(no_memory)?;
            start = length as u64;
            bytes.seek(start)?;
            probe = bytes.up_to(PROBE)?;
        }
        let layout = match &probe[..] {
            [b'f', b'L', b'a', b'C', ..] => flac(bytes, start)?,
            [b'O', b'g', b'g', b'S', ..] => ogg(bytes, start)?,
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => wave(bytes, start)?,
            [_, _, _, _, b'f', b't', b'y', b'p', ..] => {
                let length = bytes.length().ok_or(Problem::Unsupported)?;
                let mut index = mp4::Index::read(bytes, length)?;
                song = index.song.take();
                Self::Mp4(index)
            }
            _ => frames(&probe, start, bytes.length()).ok_or(Problem::Unsupported)?,
        };
        Ok((layout, song))
    }
}

fn stream(stream: Stream, head: Vec<u8>, sound: Sound) -> Layout {
    Layout::Stream { stream, head, sound }
}

/// Place and header of the first frame of a kind.
fn first_frame(data: &[u8], frame: fn(&[u8]) -> Option<Frame>) -> Option<(usize, Frame)> {
    // One header alone may be an accident.
    (0..data.len()).find_map(|at| {
        let first = frame(&data[at..])?;
        let rest = data.get(at + first.length..)?;
        (rest.len() < 7 || frame(rest).is_some()).then_some((at, first))
    })
}

/// Milliseconds per byte of the frames in `data`.
fn pace(data: &[u8], frame: fn(&[u8]) -> Option<Frame>) -> Option<f32> {
    let (begin, _) = first_frame(data, frame)?;
    let (mut next, mut milliseconds) = (begin, 0.0);
    while let Some(frame) = data.get(next..).and_then(frame) {
        next += frame.length;
        milliseconds += frame.samples as f32 * 1000.0 / frame.rate as f32;
    }
    Some(milliseconds / (next - begin) as f32)
}

/// The table of a sound of which every part, all with the same number of bytes, has this pace.
fn table(paces: &[f32]) -> [u8; 100] {
    let whole: f32 = paces.iter().sum();
    array::from_fn(|percent| {
        let mut left = whole * percent as f32 / 100.0;
        let mut parts = 0.0;
        for pace in paces {
            if left < *pace {
                parts += left / pace;
                break;
            }
            left -= pace;
            parts += 1.0;
        }
        (parts / paces.len() as f32 * 256.0) as u8
    })
}

/// MP3 or AAC; `probe` is the beginning of the sound, `offset` bytes into the file.
fn frames(probe: &[u8], offset: u64, end: Option<u64>) -> Option<Layout> {
    let (at, first) = match (first_frame(probe, Frame::mp3), first_frame(probe, Frame::aac)) {
        (Some(mp3), Some(aac)) if aac.0 < mp3.0 => {
            return aac_frames(&probe[aac.0..], offset + aac.0 as u64, end);
        }
        (Some(mp3), _) => mp3,
        (None, Some(aac)) => return aac_frames(&probe[aac.0..], offset + aac.0 as u64, end),
        (None, None) => return None,
    };
    let start = offset + at as u64;
    let mut sound = Sound { start, end, ..Sound::default() };
    let frame_time =
        |frames: u64| scale(frames, u64::from(first.samples) * 1000, first.rate.into());
    if let Some(info) = Info::find(&probe[at..probe.len().min(at + first.length)]) {
        sound.length = Some(frame_time(info.frames.into()));
        sound.table = info.table;
        if let Some(bytes) = info.bytes.filter(|&bytes| bytes > 0) {
            sound.end = Some(start + u64::from(bytes));
        }
    } else if let Some(end) = end {
        // Without the padding, which makes some frames one byte longer.
        let bits = end.saturating_sub(start).saturating_mul(8);
        sound.length = Some(scale(bits, 1000, bit_rate(&probe[at..])?));
        sound.guessed = true;
    }
    Some(stream(Stream::Mp3, Vec::new(), sound))
}

/// Bits per second of the MP3 frame at the beginning of `data`.
fn bit_rate(data: &[u8]) -> Option<u64> {
    let frame = Frame::mp3(data)?;
    let padding = usize::from(data[2] >> 1 & 1);
    let bits = (frame.length - padding) as u64 * 8 * u64::from(frame.rate);
    // The length was rounded down; all bit rates are multiples of 8000.
    Some((bits / u64::from(frame.samples)).next_multiple_of(8000))
}

/// `probe` begins with a frame, `start` bytes into the file.
fn aac_frames(probe: &[u8], start: u64, end: Option<u64>) -> Option<Layout> {
    let pace = pace(probe, Frame::aac)?;
    let length = end.map(|end| (end.saturating_sub(start) as f32 * pace) as u64);
    let sound = Sound { start, end, length, guessed: true, ..Sound::default() };
    Some(stream(Stream::Aac, Vec::new(), sound))
}

/// What encoders put into the first frame of an MP3 file.
struct Info {
    frames: u32,
    bytes: Option<u32>,
    table: Option<[u8; 100]>,
}

impl Info {
    fn find(frame: &[u8]) -> Option<Self> {
        let number = |at: usize| {
            let bytes: &[u8; 4] = frame.get(at..)?.first_chunk()?;
            Some(u32::from_be_bytes(*bytes))
        };
        let find = |name: &[u8]| frame.windows(4).position(|part| part == name);
        if let Some(at) = find(b"VBRI") {
            return Some(Self { frames: number(at + 14)?, bytes: number(at + 10), table: None });
        }
        let at = find(b"Xing").or_else(|| find(b"Info"))?;
        let flags = number(at + 4)?;
        if flags & 1 == 0 {
            return None;
        }
        let mut next = at + 12;
        let bytes = if flags & 2 != 0 { number(next) } else { None };
        next += if flags & 2 != 0 { 4 } else { 0 };
        let table = if flags & 4 != 0 { frame.get(next..)?.first_chunk().copied() } else { None };
        Some(Self { frames: number(at + 8)?, bytes, table })
    }
}

fn wave<B: Bytes>(bytes: &mut B, offset: u64) -> Result<Layout, Problem<B::Error>> {
    let (mut at, mut wave) = (offset + 12, None);
    for _ in 0..MAX_BLOCKS {
        bytes.seek(at)?;
        let head = bytes.exact(8)?;
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        let start = at + 8;
        match &head[..4] {
            b"fmt " => {
                let block = bytes.exact(size.min(40) as usize)?;
                wave = Some(Wave::new(&block).map_err(|_| Problem::Unsupported)?);
            }
            b"data" => {
                let wave = wave.ok_or(Problem::Unsupported)?;
                // Programs that do not know the size write 0 or the largest number.
                let end = bytes.length().unwrap_or(u64::MAX);
                let named = match size {
                    0 | u32::MAX => end,
                    size => start + u64::from(size),
                };
                return Ok(Layout::Wave { wave, start, end: named.min(end).max(start) });
            }
            _ => {}
        }
        // Blocks begin at even places.
        at = start + u64::from(size) + u64::from(size % 2);
    }
    Err(Problem::Unsupported)
}

fn flac<B: Bytes>(bytes: &mut B, offset: u64) -> Result<Layout, Problem<B::Error>> {
    const INFO: usize = 34;
    let mut head = Vec::new();
    add(&mut head, b"fLaC")?;
    let mut sound = Sound { start: offset + 4, end: bytes.length(), ..Sound::default() };
    for _ in 0..MAX_BLOCKS {
        bytes.seek(sound.start)?;
        let block = bytes.exact(4)?;
        let size = u32::from_be_bytes([0, block[1], block[2], block[3]]);
        let kind = block[0] & 0x7F;
        if kind == 0 {
            let info = bytes.exact(INFO)?;
            let number = |range: core::ops::Range<usize>| {
                info[range].iter().fold(0u64, |sum, &byte| sum << 8 | u64::from(byte))
            };
            let (rate, samples) = (number(10..13) >> 4, number(13..18) & 0xF_FFFF_FFFF);
            sound.length = (samples * 1000).checked_div(rate).filter(|&length| length > 0);
            add(&mut head, &[0, 0, 0, INFO as u8])?;
            add(&mut head, &info)?;
        } else if kind == 4 && size as usize <= MAX_TAG {
            add(&mut head, &[4, block[1], block[2], block[3]])?;
            add(&mut head, &bytes.exact(size as usize)?)?;
        }
        sound.start += 4 + u64::from(size);
        if block[0] & 0x80 != 0 {
            // An empty block for padding is the last one now.
            add(&mut head, &[0x81, 0, 0, 0])?;
            return Ok(stream(Stream::Flac, head, sound));
        }
    }
    Err(Problem::Unsupported)
}

/// Where to start in an Ogg file to hear the moment, and the moment that is there. The pages know
/// their time, so a few looks are enough even if the quiet parts take less space.
pub fn find_page<B: Bytes>(
    bytes: &mut B,
    sound: &Sound,
    wanted: u64,
) -> Result<(u64, u64), Problem<B::Error>> {
    let begin = (sound.start, 0);
    let (Some(end), Some(length), Some(rate)) = (sound.end, sound.length, sound.pages) else {
        return Ok(begin);
    };
    if wanted == 0 {
        return Ok(begin);
    }
    let (mut low, mut high) = (begin, (end, length));
    for step in 0..MAX_LOOKS {
        let size = high.0.saturating_sub(low.0);
        let (time, all) = (wanted.saturating_sub(low.1), high.1.saturating_sub(low.1).max(1));
        // The first guess may always be wrong in the same direction, the second one halves.
        let part = if step % 2 == 0 {
            (u128::from(size) * u128::from(time) / u128::from(all)) as u64
        } else {
            size / 2
        };
        let place = low.0 + part.min(size);
        match next_page(bytes, place, high.0, rate)? {
            Some(next) if next.1.abs_diff(wanted) <= NEAR_MS && next.0 < end => return Ok(next),
            Some(next) if next.1 < wanted && next.0 > low.0 && next.0 < high.0 => low = next,
            page => high = (place, page.map_or(high.1, |page| page.1.clamp(low.1, high.1))),
        }
    }
    Ok(low)
}

/// Looks for a page that tells its time, from `place` on up to `limit`. Returns where it ends and the
/// moment that is there.
fn next_page<B: Bytes>(
    bytes: &mut B,
    mut place: u64,
    limit: u64,
    rate: u64,
) -> Result<Option<(u64, u64)>, Problem<B::Error>> {
    let limit = limit.min(place.saturating_add(MAX_SEARCH));
    bytes.seek(place)?;
    let mut data = Vec::new();
    loop {
        let more = bytes.up_to(OGG_END as usize)?;
        let is_last = more.len() < OGG_END as usize;
        add(&mut data, &more)?;
        let page = (0..data.len()).find_map(|at| {
            let page = &data[at..];
            let count = granule(page).filter(|_| page.starts_with(b"OggS"))?;
            let pieces = page.get(PAGE..PAGE + usize::from(*page.get(PAGE - 1)?))?;
            let size: usize = pieces.iter().map(|&piece| usize::from(piece)).sum();
            // The count is that of the end of the page.
            let end = place + (at + PAGE + pieces.len() + size) as u64;
            Some((end, scale(count, 1000, rate)))
        });
        // The beginning of the next header may be there already.
        let searched = data.len().saturating_sub(MAX_PAGE_HEADER);
        place += searched as u64;
        if page.is_some() || is_last || place >= limit {
            return Ok(page);
        }
        data.drain(..searched);
    }
}

/// Length of the header of an Ogg page without the table of its pieces.
const PAGE: usize = 27;
const MAX_PAGE_HEADER: usize = PAGE + u8::MAX as usize;

/// The number of samples up to the end of the page.
fn granule(page: &[u8]) -> Option<u64> {
    let bytes: &[u8; 8] = page.get(6..)?.first_chunk()?;
    // -1 for a page in which nothing ends.
    Some(u64::from_le_bytes(*bytes)).filter(|&granule| granule != u64::MAX)
}

/// How many packets a stream has in front of its sound, by its first one; `None` when that is not
/// sound. As many as possible when it does not tell.
fn ogg_headers(first: &[u8]) -> Option<usize> {
    if first.starts_with(b"OpusHead") {
        Some(2)
    } else if first.starts_with(b"\x01vorbis") {
        Some(3)
    } else if first.starts_with(b"\x7FFLAC") {
        // Behind the version; without the first packet.
        let count: &[u8; 2] = first.get(7..)?.first_chunk()?;
        let count = usize::from(u16::from_be_bytes(*count));
        Some(if count == 0 { usize::MAX } else { count + 1 })
    } else {
        None
    }
}

fn ogg<B: Bytes>(bytes: &mut B, offset: u64) -> Result<Layout, Problem<B::Error>> {
    let mut head = Vec::new();
    bytes.seek(offset)?;
    // The number of the stream with the sound, and its packets with headers that are still to come.
    let mut sound = None;
    while sound.is_none_or(|(_, left)| left > 0) {
        let page = bytes.exact(PAGE)?;
        if !page.starts_with(b"OggS") || head.len() > MAX_OGG_HEADERS {
            return Err(Problem::Unsupported);
        }
        // The headers stand at the time 0. Pages in which none of them ends have no time.
        if granule(&page).is_some_and(|time| time > 0) {
            break;
        }
        let pieces = bytes.exact(page[PAGE - 1].into())?;
        let body = bytes.exact(pieces.iter().map(|&piece| usize::from(piece)).sum())?;
        let number = [page[14], page[15], page[16], page[17]];
        if sound.is_none() {
            sound = ogg_headers(&body).map(|left| (number, left));
        }
        if let Some((_, left)) = sound.as_mut().filter(|sound| sound.0 == number) {
            // Only the last piece of a packet is shorter than the others.
            *left = left.saturating_sub(pieces.iter().filter(|&&piece| piece < u8::MAX).count());
        }
        for part in [&page, &pieces, &body] {
            add(&mut head, part)?;
        }
    }
    let mut sound =
        Sound { start: offset + head.len() as u64, end: bytes.length(), ..Sound::default() };
    if let Some(end) = sound.end {
        bytes.seek(end.saturating_sub(OGG_END).max(sound.start))?;
        let tail = bytes.up_to(OGG_END as usize)?;
        let pages = (0..tail.len()).rev().filter(|&at| tail[at..].starts_with(b"OggS"));
        let samples = pages.into_iter().find_map(|at| granule(&tail[at..]));
        sound.pages = ogg_rate(&head).filter(|&rate| rate > 0);
        sound.length = samples.zip(sound.pages).map(|(count, rate)| scale(count, 1000, rate));
    }
    Ok(stream(Stream::Ogg, head, sound))
}

/// Samples per second in the count of the pages.
fn ogg_rate(head: &[u8]) -> Option<u64> {
    let find = |name: &[u8]| head.windows(name.len()).position(|part| part == name);
    if find(b"OpusHead").is_some() {
        return Some(48_000);
    }
    if let Some(at) = find(b"\x01vorbis") {
        let rate: &[u8; 4] = head.get(at + 12..)?.first_chunk()?;
        return Some(u32::from_le_bytes(*rate).into());
    }
    // The information about the stream follows the name and its own header.
    let rate: &[u8; 3] = head.get(find(b"fLaC")? + 18..)?.first_chunk()?;
    Some(u64::from(u32::from_be_bytes([0, rate[0], rate[1], rate[2]]) >> 4))
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    struct Memory(Vec<u8>, usize);

    impl Bytes for Memory {
        type Error = ();

        fn up_to(&mut self, count: usize) -> Result<Vec<u8>, ()> {
            let rest = self.0.get(self.1..).unwrap_or_default();
            let part = rest[..count.min(rest.len())].to_vec();
            self.1 += part.len();
            Ok(part)
        }

        fn seek(&mut self, to: u64) -> Result<(), ()> {
            self.1 = usize::try_from(to).unwrap_or(usize::MAX);
            Ok(())
        }

        fn length(&self) -> Option<u64> {
            Some(self.0.len() as u64)
        }
    }

    const NO_TIME: u64 = u64::MAX;

    fn page(time: u64, pieces: &[u8], body: &[u8]) -> Vec<u8> {
        let mut page = b"OggS\0\0".to_vec();
        page.extend(time.to_le_bytes());
        page.extend([0; 12]);
        page.push(pieces.len() as u8);
        page.extend(pieces);
        page.extend(body);
        page
    }

    /// Vorbis with a picture in the comments and a second of sound in each of its pages. Also
    /// returns where the sound begins.
    fn vorbis(sound: impl IntoIterator<Item = u64>) -> (Vec<u8>, usize) {
        const WHOLE: usize = 255 * 255;
        let mut first = b"\x01vorbis\0\0\0\0\x02".to_vec();
        first.extend(8_000u32.to_le_bytes());
        let mut file = page(0, &[first.len() as u8], &first);
        // As libogg writes them: a page in which no packet ends has no time.
        for _ in 0..3 {
            file.extend(page(NO_TIME, &[255; 255], &[b'A'; WHOLE]));
        }
        // The end of the comments, and the third header.
        file.extend(page(0, &[9, 7], b"AAAAAAAAA\x05vorbis"));
        let start = file.len();
        for time in sound {
            file.extend(page(time, &[255; 16], &[0; 16 * 255]));
        }
        (file, start)
    }

    fn sound(layout: Layout) -> Option<(Vec<u8>, Sound)> {
        if let Layout::Stream { head, sound, .. } = layout { Some((head, sound)) } else { None }
    }

    #[test]
    fn marks_lead_back() {
        let mut marks = Marks::default();
        // Fast in the first 20 seconds.
        for at in (100..=60_000).step_by(100) {
            let place = 500 + if at < 20_000 { at * 10 } else { 180_000 + at };
            assert_eq!(marks.add(Mark { at, place }), Ok(()));
        }
        assert!((6..9).contains(&marks.0.len()), "{}", marks.0.len());
        assert_eq!(marks.last(), Some(Mark { at: 60_000, place: 240_500 }));
        for (at, place) in [(0, 500), (5_000, 50_500), (45_000, 225_500), (60_000, 240_500)] {
            assert!(marks.find(500, at).abs_diff(place) < 2_000, "{at}");
        }
        assert_eq!(marks.find(500, 90_000), 240_500 + 120_000);
        assert_eq!(marks.add(Mark { at: 30_000, place: 210_500 }), Ok(()));
        assert_eq!(marks.last(), Some(Mark { at: 30_000, place: 210_500 }));
        assert_eq!(Marks::default().find(500, 0), 500);
    }

    #[test]
    fn the_table_follows_the_pace() {
        let even = table(&[3.0; 8]);
        assert_eq!([even[0], even[50], even[99]], [0, 128, 253]);
        // The second half of the bytes takes three quarters of the time.
        let slow = table(&[1.0, 3.0]);
        assert_eq!([slow[0], slow[25], slow[50]], [0, 128, 170]);
    }

    #[test]
    fn all_headers_of_an_ogg_file_are_found() {
        let (file, start) = vorbis((1..=200).map(|second| second * 8_000));
        let mut bytes = Memory(file.clone(), 0);
        let layout = Layout::read(&mut bytes).expect("known").0;
        assert_eq!(layout.duration(&Marks::default()), Some(200_000));
        let (head, sound) = sound(layout).expect("a stream");
        assert!(head == file[..start], "{} of {start} bytes", head.len());
        for wanted in [2_000, 20_000, 150_000, 199_000] {
            let (place, at) = find_page(&mut bytes, &sound, wanted).expect("no errors");
            assert!(at.abs_diff(wanted) <= NEAR_MS, "{at} for {wanted}");
            assert!(file[place as usize..].starts_with(b"OggS"));
        }
    }

    #[test]
    fn pages_without_a_time_are_passed_over() {
        // Only one page out of 50 tells its time.
        let time = |second: u64| if second.is_multiple_of(50) { second * 8_000 } else { NO_TIME };
        let (file, _) = vorbis((1..=400).map(time));
        let mut bytes = Memory(file, 0);
        let (_, sound) = sound(Layout::read(&mut bytes).expect("known").0).expect("a stream");
        let found = find_page(&mut bytes, &sound, 200_000).expect("no errors");
        assert_eq!(found.1, 200_000);
    }

    #[test]
    fn a_senseless_time_is_no_harm() {
        let (file, _) = vorbis([8_000, u64::MAX - 1]);
        let layout = Layout::read(&mut Memory(file, 0)).expect("known").0;
        assert!(layout.duration(&Marks::default()).is_some_and(|length| length > 1_000_000));
    }

    #[test]
    fn the_headers_of_every_codec() {
        assert_eq!(ogg_headers(b"OpusHead\x01"), Some(2));
        assert_eq!(ogg_headers(b"\x7FFLAC\x01\0\0\x02fLaC"), Some(3));
        assert_eq!(ogg_headers(b"\x7FFLAC\x01\0\0\0fLaC"), Some(usize::MAX));
        assert_eq!(ogg_headers(b"\x7FFLAC\x01"), None);
        assert_eq!(ogg_headers(b"fishead\0"), None);
    }

    #[test]
    fn an_mp4_file_may_lie_about_its_sizes() {
        let mp4 = |boxes: &[(&[u8; 4], u64)]| {
            let mut file = b"\0\0\0\x10ftypM4A \0\0\0\0".to_vec();
            for (name, size) in boxes {
                file.extend(1u32.to_be_bytes());
                file.extend(*name);
                file.extend(size.to_be_bytes());
            }
            file.extend(vec![0; 64]);
            Layout::read(&mut Memory(file, 0))
        };
        for size in [0, 1, 40, u64::MAX, u64::MAX - 20, u64::MAX - 36] {
            for boxes in [&[(b"moov", size)][..], &[(b"moov", size), (b"free", size)]] {
                assert_eq!(mp4(boxes), Err(Problem::Unsupported), "{size}");
            }
        }
    }
}
