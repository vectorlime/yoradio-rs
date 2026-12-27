//! AAC in an MP4 container: M4A and the audio books M4B. The table of the frames is read piece by
//! piece, because that of a long book has several megabytes.

use alloc::{string::String, vec::Vec};
use core::hint::black_box;

use yoradio_memory::{OutOfMemory, composed, copied, room};

use crate::{
    layout::{Bytes, Problem, no_memory},
    shortened,
};

/// Larger ones are not text.
const MAX_BOX: u64 = 64 * 1024;
/// Some 24 hours.
const MAX_FRAMES: usize = 4_000_000;
/// Read at a time.
const PIECE: usize = 4096;
/// Must stay free beside a table, for the sound and for the other parts of the radio.
const SPARE: usize = 512 * 1024;
/// In front of every frame, so that the decoder finds it.
pub const HEADER: usize = 7;
/// The largest length that fits into the header.
const MAX_FRAME: usize = 0x1FFF;

/// Where the frames are.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Index {
    /// Profile, number of the sample rate and channels.
    config: Option<[u8; 3]>,
    /// Units of time per second, and how many of them there are in the file and in a frame.
    scale: u64,
    length: u64,
    frame: u64,
    sizes: Vec<u16>,
    chunks: Vec<u64>,
    /// The first chunk of every run, from 1, and the number of frames in each of its chunks.
    runs: Vec<(u32, u32)>,
    pub song: Option<String>,
}

/// The place of the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    frame: usize,
    chunk: usize,
    /// Frames of the chunk that are still to come.
    left: u32,
    offset: u64,
}

impl Index {
    /// `length` is that of the file.
    pub fn read<B: Bytes>(bytes: &mut B, length: u64) -> Result<Self, Problem<B::Error>> {
        let mut index = Self::default();
        let (mut at, mut end) = (0, length);
        let (mut artist, mut title) = (None, None);
        // Another track, such as a picture or the names of the chapters.
        let mut foreign = false;
        while end.saturating_sub(at) >= 8 {
            bytes.seek(at)?;
            let head = bytes.exact(8)?;
            let kind = [head[4], head[5], head[6], head[7]];
            let mut size = u64::from(u32_at(&head, 0));
            let mut start = at + 8;
            if size == 1 {
                size = u64_at(&bytes.exact(8)?, 0);
                start += 8;
            } else if size == 0 {
                size = end - at;
            }
            let next = at.checked_add(size).filter(|&next| next >= start);
            let next = next.ok_or(Problem::Unsupported)?;
            // A box may claim to be longer than the file.
            let content = next.min(length).saturating_sub(start);
            let read = |bytes: &mut B| bytes.exact(content.min(MAX_BOX) as usize);
            match &kind {
                // Nothing behind it matters.
                b"moov" => end = next.min(end),
                b"mdia" | b"minf" | b"stbl" | b"udta" | b"ilst" => {}
                b"trak" => foreign = index.config.is_some(),
                // Has a version in front of its contents.
                b"meta" => start += 4,
                b"\xA9ART" | b"\xA9nam" => {
                    let text = text(&read(bytes)?).map_err(no_memory)?;
                    if kind == *b"\xA9ART" { artist = text } else { title = text }
                }
                b"mdhd" if !foreign => {
                    let data = read(bytes)?;
                    let (scale, length) = if data.first() == Some(&1) {
                        (u32_in(&data, 20)?, data.get(24..32).map(|d| u64_at(d, 0)))
                    } else {
                        (u32_in(&data, 12)?, Some(u64::from(u32_in(&data, 16)?)))
                    };
                    index.scale = scale.into();
                    index.length = length.ok_or(Problem::Unsupported)?;
                }
                b"stsd" if !foreign => {
                    index.config = config(&read(bytes)?);
                    foreign = index.config.is_none();
                }
                b"stts" if !foreign => index.frame = u32_in(&read(bytes)?, 12)?.into(),
                b"stsc" if !foreign => {
                    let run = |run: &[u8]| Some((u32_at(run, 0), u32_at(run, 4)));
                    index.runs = table(bytes, content, (12, 4), run)?;
                }
                b"stsz" if !foreign => {
                    index.sizes =
                        table(bytes, content, (4, 8), |size| u16::try_from(u32_at(size, 0)).ok())?;
                }
                b"stco" if !foreign => {
                    index.chunks = table(bytes, content, (4, 4), |at| Some(u32_at(at, 0).into()))?;
                }
                b"co64" if !foreign => {
                    index.chunks = table(bytes, content, (8, 4), |at| Some(u64_at(at, 0)))?;
                }
                _ => start = next,
            }
            let enters = matches!(
                &kind,
                b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"udta" | b"meta" | b"ilst"
            );
            at = if enters { start } else { next };
        }
        index.song = match (artist, title) {
            (Some(artist), Some(title)) => {
                Some(composed(format_args!("{artist} - {title}")).map_err(no_memory)?)
            }
            (_, title) => title,
        };
        let complete = index.config.is_some()
            && index.scale > 0
            && index.frame > 0
            && index.runs.first().is_some_and(|run| run.0 == 1)
            && index.runs.is_sorted_by(|a, b| a.0 < b.0)
            && !index.chunks.is_empty()
            && index.sizes.iter().all(|&size| usize::from(size) <= MAX_FRAME - HEADER);
        if complete { Ok(index) } else { Err(Problem::Unsupported) }
    }

    /// Milliseconds.
    pub fn duration(&self) -> u64 {
        self.length.saturating_mul(1000) / self.scale
    }

    /// The frame that is heard after so many milliseconds.
    pub fn find(&self, milliseconds: u64) -> Cursor {
        let wanted = milliseconds.saturating_mul(self.scale) / 1000 / self.frame;
        let wanted = usize::try_from(wanted).unwrap_or(usize::MAX).min(self.sizes.len());
        let mut cursor = Cursor { frame: 0, chunk: 0, left: 0, offset: 0 };
        for chunk in 0..self.chunks.len() {
            let frames = self.frames(chunk);
            cursor =
                Cursor { frame: cursor.frame, chunk, left: frames, offset: self.chunks[chunk] };
            if wanted < cursor.frame.saturating_add(frames as usize) {
                break;
            }
            cursor.frame = cursor.frame.saturating_add(frames as usize);
            cursor.left = 0;
        }
        while cursor.frame < wanted && self.take(&mut cursor).is_some() {}
        cursor
    }

    fn frames(&self, chunk: usize) -> u32 {
        let run = self.runs.partition_point(|run| run.0 as usize <= chunk + 1);
        self.runs[run - 1].1
    }

    /// The place and the length of the next frame; `None` at the end.
    pub fn take(&self, cursor: &mut Cursor) -> Option<(u64, usize)> {
        let size = *self.sizes.get(cursor.frame)?;
        while cursor.left == 0 {
            cursor.chunk += 1;
            cursor.offset = *self.chunks.get(cursor.chunk)?;
            cursor.left = self.frames(cursor.chunk);
        }
        let place = (cursor.offset, size.into());
        cursor.offset += u64::from(size);
        cursor.left -= 1;
        cursor.frame += 1;
        Some(place)
    }

    /// The header of a frame, as in a stream without a container.
    pub fn header(&self, size: usize) -> [u8; HEADER] {
        let [profile, rate, channels] = self.config.unwrap_or_default();
        let length = size + HEADER;
        [
            0xFF,
            0xF1,
            profile << 6 | rate << 2 | channels >> 2,
            channels << 6 | (length >> 11) as u8,
            (length >> 3) as u8,
            (length << 5) as u8 | 0x1F,
            0xFC,
        ]
    }
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from(u32_at(data, at)) << 32 | u64::from(u32_at(data, at + 4))
}

fn u32_in<E>(data: &[u8], at: usize) -> Result<u32, Problem<E>> {
    data.get(at..at + 4).map(|data| u32_at(data, 0)).ok_or(Problem::Unsupported)
}

/// Reads a table with entries of `size` bytes, `skip` bytes into a box with `content` bytes; the
/// last four of those in front are the number of the entries.
fn table<B: Bytes, T>(
    bytes: &mut B,
    content: u64,
    (size, skip): (usize, usize),
    entry: impl Fn(&[u8]) -> Option<T>,
) -> Result<Vec<T>, Problem<B::Error>> {
    let head = bytes.exact(skip + 4)?;
    // All frames of the same size do not occur with AAC.
    if skip == 8 && u32_at(&head, 4) != 0 {
        return Err(Problem::Unsupported);
    }
    let count = u32_at(&head, skip) as usize;
    if count > MAX_FRAMES || (skip + 4 + count * size) as u64 > content {
        return Err(Problem::Unsupported);
    }
    let mut out = room(count).map_err(no_memory)?;
    // Whoever needs memory next may have no way to do without.
    let spare = room::<u8>(SPARE).map_err(no_memory)?;
    // Without this the compiler leaves out memory that nobody uses.
    drop(black_box(spare));
    while out.len() < count {
        let entries = (count - out.len()).min(PIECE / size);
        for data in bytes.exact(entries * size)?.chunks_exact(size) {
            out.push(entry(data).ok_or(Problem::Unsupported)?);
        }
    }
    Ok(out)
}

/// The text in a box of a song: a box `data` with a type and a country in front.
fn text(data: &[u8]) -> Result<Option<String>, OutOfMemory> {
    let text = data.get(16..).and_then(|text| core::str::from_utf8(text).ok()).map(str::trim);
    text.filter(|text| !text.is_empty()).map(|text| copied(shortened(text))).transpose()
}

/// Profile, sample rate and channels from the description of the sound; `None` when it is not AAC.
fn config(description: &[u8]) -> Option<[u8; 3]> {
    let at = description.windows(4).position(|name| name == b"esds")?;
    // Version, then descriptions inside of each other: a type, a length and the contents.
    let mut data = description.get(at + 8..)?;
    let mut enter = |kind: u8, skip: usize| {
        let (&found, mut rest) = data.split_first()?;
        // Seven bits per byte, and whether there is another one.
        while rest.split_off_first()? & 0x80 != 0 {}
        data = rest.get(skip..)?;
        (found == kind).then_some(rest)
    };
    enter(3, 3)?;
    // MPEG-4 audio.
    if *enter(4, 13)?.first()? != 0x40 {
        return None;
    }
    let config: &[u8; 2] = enter(5, 0)?.first_chunk()?;
    let mut bits = u16::from_be_bytes(*config);
    let kind = bits >> 11;
    // With the extensions of HE-AAC the sample rate is that of the part every decoder understands,
    // which is the low complexity profile.
    let profile = if matches!(kind, 5 | 29) { 2 } else { kind };
    bits <<= 5;
    let rate = bits >> 12;
    let channels = bits << 4 >> 12;
    let valid = (1..=4).contains(&profile) && rate < 13 && (1..=7).contains(&channels);
    valid.then(|| [profile as u8 - 1, rate as u8, channels as u8])
}
