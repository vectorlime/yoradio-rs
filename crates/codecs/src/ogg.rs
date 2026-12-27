//! The Ogg container: pages with a checksum that hold pieces of packets (RFC 3533).

use alloc::{string::String, vec::Vec};

use yoradio_memory::{append, reserve};

use crate::{Codec, Decoded, Error, comments, flac, opus, vorbis};

const HEADER: usize = 27;
const CONTINUED: u8 = 1;
const FIRST_PAGE: u8 = 2;
/// Only pictures in the comments are longer; their packets are cut off here.
const MAX_PACKET: usize = 256 * 1024;

#[derive(Default)]
pub struct Reader {
    /// The logical stream that is played and the number of its next page.
    stream: Option<(u32, u32)>,
    sound: Option<Sound>,
    pub title: Option<String>,
    /// The packet that is not complete yet.
    packet: Vec<u8>,
    /// Its beginning was lost.
    broken: bool,
    /// Lengths of the pieces in the current page that are still to come, the next one last.
    pieces: Vec<u8>,
    /// Bytes of packets since the last sound.
    bytes: usize,
}

enum Sound {
    Flac(flac::Info),
    /// With the comments, while those are still to come.
    Opus(opus::Opus, bool),
    Vorbis(vorbis::Vorbis, bool),
}

impl Reader {
    pub fn codec(&self) -> Option<Codec> {
        self.sound.as_ref().map(|sound| match sound {
            Sound::Flac(_) => Codec::Flac,
            Sound::Opus(..) => Codec::Opus,
            Sound::Vorbis(..) => Codec::Vorbis,
        })
    }

    /// Decodes up to the next sound and counts the bytes that are used up in `used`.
    pub fn decode(
        &mut self,
        input: &[u8],
        used: &mut usize,
        pcm: &mut Vec<i16>,
    ) -> Result<Option<Decoded>, Error> {
        loop {
            while let Some(piece) = self.pieces.pop() {
                // `page` has seen the whole page.
                let data = &input[*used..][..piece.into()];
                *used += usize::from(piece);
                self.bytes += usize::from(piece);
                let room = MAX_PACKET - self.packet.len();
                let data = &data[..data.len().min(room)];
                append(&mut self.packet, data)?;
                if piece == u8::MAX {
                    continue;
                }
                let mut packet = core::mem::take(&mut self.packet);
                let broken = core::mem::take(&mut self.broken);
                let sound = if broken { None } else { self.play(&mut packet, pcm)? };
                // Keeps the memory for the next one.
                packet.clear();
                self.packet = packet;
                // Headers do not count.
                let bytes = core::mem::take(&mut self.bytes);
                if let Some((rate, samples)) = sound {
                    return Ok(Some(Decoded { rate, samples, bytes }));
                }
            }
            if !self.page(input, used)? {
                return Ok(None);
            }
        }
    }

    /// Goes to the pieces of the next page; false when more input is needed.
    fn page(&mut self, input: &[u8], used: &mut usize) -> Result<bool, Error> {
        loop {
            let input = &input[*used..];
            let Some(start) = input.windows(4).position(|w| w == b"OggS") else {
                *used += input.len().saturating_sub(3);
                return Ok(false);
            };
            *used += start;
            let input = &input[start..];
            let Some((header, rest)) = input.split_first_chunk::<HEADER>() else {
                return Ok(false);
            };
            let Some((pieces, rest)) = rest.split_at_checked(header[26].into()) else {
                return Ok(false);
            };
            let length = pieces.iter().map(|&piece| usize::from(piece)).sum();
            let Some(body) = rest.get(..length) else { return Ok(false) };
            if !is_intact(header, &input[HEADER..HEADER + pieces.len() + length]) {
                *used += 1;
                continue;
            }
            *used += HEADER + pieces.len();
            if self.enter(header, pieces, body)? {
                reserve(&mut self.pieces, pieces.len())?;
                self.pieces.extend(pieces.iter().rev());
                return Ok(true);
            }
            *used += length;
        }
    }

    /// Whether the page belongs to the sound.
    fn enter(&mut self, header: &[u8; HEADER], pieces: &[u8], body: &[u8]) -> Result<bool, Error> {
        let flags = header[5];
        let serial = u32::from_le_bytes([header[14], header[15], header[16], header[17]]);
        let number = u32::from_le_bytes([header[18], header[19], header[20], header[21]]);
        if flags & FIRST_PAGE != 0 {
            // A page of its own holds the first packet of every stream; the next song is a new one.
            let first = &body[..usize::from(pieces.first().copied().unwrap_or(0))];
            let Some(sound) = Sound::new(first)? else { return Ok(false) };
            self.sound = Some(sound);
            self.stream = Some((serial, number.wrapping_add(1)));
            self.packet.clear();
            self.broken = false;
            return Ok(false);
        }
        let Some((current, expected)) = &mut self.stream else {
            // The sound begins without anything we know.
            return Err(Error::Unsupported);
        };
        if *current != serial {
            return Ok(false);
        }
        let lost = *expected != number;
        *expected = number.wrapping_add(1);
        let continued = flags & CONTINUED != 0;
        // The rest of a packet needs its beginning, and the other way round.
        if lost || !continued {
            self.packet.clear();
            self.broken = continued;
        }
        Ok(true)
    }

    /// Decodes a packet; `None` when it has no sound.
    fn play(&mut self, packet: &mut [u8], pcm: &mut Vec<i16>) -> Result<Option<(u32, u32)>, Error> {
        let Some(sound) = &mut self.sound else { return Ok(None) };
        let comments = match sound {
            Sound::Flac(info) => {
                // Sound begins with the synchronisation of a frame, headers with their type.
                if packet.first() == Some(&0xFF) {
                    return flac::decode(packet, info, pcm);
                }
                let comments = packet.first().is_some_and(|&b| b & 0x7F == flac::COMMENTS);
                comments.then(|| packet.get(4..)).flatten()
            }
            Sound::Opus(opus, commented) => {
                if *commented {
                    let samples = opus.decode(packet, pcm)?;
                    return Ok(samples.map(|samples| (opus::RATE, samples)));
                }
                *commented = true;
                packet.strip_prefix(b"OpusTags")
            }
            Sound::Vorbis(vorbis, commented) => {
                if let Some(rate) = vorbis.rate() {
                    return Ok(vorbis.decode(packet, pcm)?.map(|samples| (rate, samples)));
                }
                if *commented {
                    vorbis.start(packet)?;
                    return Ok(None);
                }
                *commented = true;
                packet.strip_prefix(b"\x03vorbis")
            }
        };
        if let Some(song) = comments.map(comments::song).transpose()?.flatten() {
            self.title = Some(song);
        }
        Ok(None)
    }
}

impl Sound {
    /// `None` when the first packet belongs to something else, such as a picture.
    fn new(packet: &[u8]) -> Result<Option<Self>, Error> {
        Ok(if packet.starts_with(b"OpusHead") {
            Some(Self::Opus(opus::Opus::new(packet)?, false))
        } else if packet.starts_with(b"\x01vorbis") {
            let mut first = Vec::new();
            append(&mut first, packet)?;
            Some(Self::Vorbis(vorbis::Vorbis::new(&mut first)?, false))
        } else if packet.starts_with(b"\x7FFLAC") {
            // Version, number of headers and the beginning of a FLAC file.
            let info = packet.get(17..).and_then(flac::Info::new).ok_or(Error::Unsupported)?;
            Some(Self::Flac(info))
        } else {
            None
        })
    }
}

fn is_intact(header: &[u8; HEADER], rest: &[u8]) -> bool {
    let (sum, mut header) = (&header[22..26], *header);
    let sum = u32::from_le_bytes([sum[0], sum[1], sum[2], sum[3]]);
    header[22..26].fill(0);
    header[4] == 0 && checksum(checksum(0, &header), rest) == sum
}

fn checksum(start: u32, data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut sum, mut bit) = ((i as u32) << 24, 0);
            while bit < 8 {
                sum = sum << 1 ^ if sum >> 31 != 0 { 0x04C1_1DB7 } else { 0 };
                bit += 1;
            }
            table[i] = sum;
            i += 1;
        }
        table
    };
    data.iter().fold(start, |sum, &b| sum << 8 ^ TABLE[usize::from((sum >> 24) as u8 ^ b)])
}
