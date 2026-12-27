//! What stations and files contain besides whole songs of one format, also with bad intentions.

use std::thread;

use yoradio_codecs::{Decoder, Error, Frame, Stream};

const LC: &[u8] = include_bytes!("tones/lc.aac");
const HE_V2: &[u8] = include_bytes!("tones/hev2.aac");
const MP3: &[u8] = include_bytes!("tones/stereo.mp3");
const FLAC: &[u8] = include_bytes!("tones/stereo.flac");
const VORBIS: &[u8] = include_bytes!("tones/vorbis.ogg");

/// The stack of the task that decodes on the board.
const STACK: usize = 40 * 1024;

type Decoded = Result<Vec<(u32, Vec<i16>)>, Error>;

/// The rate and the samples of every frame.
fn decode(stream: Stream, data: &[u8]) -> Decoded {
    let mut decoder = Decoder::new(stream).expect("memory");
    decoder.input().extend_from_slice(data);
    let mut frames = Vec::new();
    loop {
        let mut pcm = Vec::new();
        let Some(rate) = decoder.decode(&mut pcm)? else { return Ok(frames) };
        frames.push((rate, pcm));
    }
}

/// The frames of an AAC file without anything between them.
fn aac_frames(mut file: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    while let Some(Frame { length, .. }) = Frame::aac(file)
        && let Some((frame, rest)) = file.split_at_checked(length)
    {
        frames.push(frame);
        file = rest;
    }
    frames
}

fn is_loud((_, pcm): &(u32, Vec<i16>)) -> bool {
    pcm.iter().any(|sample| sample.unsigned_abs() > 5_000)
}

/// Writes bits, the highest first as in AAC or the lowest first as in Vorbis.
#[derive(Default)]
struct Bits {
    bits: Vec<bool>,
}

impl Bits {
    fn high(&mut self, value: u32, count: u32) -> &mut Self {
        self.bits.extend((0..count).rev().map(|bit| value >> bit & 1 != 0));
        self
    }

    fn low(&mut self, value: u32, count: u32) -> &mut Self {
        self.bits.extend((0..count).map(|bit| value >> bit & 1 != 0));
        self
    }

    fn high_bytes(&self) -> Vec<u8> {
        let byte =
            |bits: &[bool]| (0..8).fold(0, |b, i| b << 1 | u8::from(bits.get(i) == Some(&true)));
        self.bits.chunks(8).map(byte).collect()
    }

    fn low_bytes(&self) -> Vec<u8> {
        self.high_bytes()
            .into_iter()
            .zip(self.bits.chunks(8))
            .map(|(b, _)| b.reverse_bits())
            .collect()
    }

    /// A silent channel of AAC.
    fn mono(&mut self) -> &mut Self {
        self.high(0, 3 + 4).high(100, 8).high(0, 11 + 3)
    }

    /// Two of them.
    fn pair(&mut self) -> &mut Self {
        self.high(1, 3).high(0, 4 + 1);
        for _ in 0..2 {
            self.high(100, 8).high(0, 11 + 3);
        }
        self
    }

    /// The elements of a frame without its header and its end.
    fn elements(&mut self, frame: &[u8]) -> &mut Self {
        let bits: Vec<bool> =
            frame[7..].iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 != 0)).collect();
        // The end is three ones, and zeros up to the next byte.
        let last = bits.iter().rposition(|&bit| bit).expect("end");
        self.bits.extend(&bits[..last - 2]);
        self
    }

    /// Ends the frame and puts a header in front, like that of the tone with one channel. The
    /// profile 1 is LC; the rates have numbers.
    fn frame(&mut self, profile: u8, rate: u8) -> Vec<u8> {
        let data = self.high(7, 3).high_bytes();
        let length = u16::try_from(data.len() + 7).expect("short");
        let mut frame = vec![0xFF, 0xF1, profile << 6 | rate << 2, 0x40 | (length >> 11) as u8];
        frame.extend([(length >> 3) as u8, (length as u8) << 5 | 0x1F, 0xFC]);
        frame.extend(data);
        frame
    }
}

#[test]
fn frames_of_low_bit_rates_are_played() {
    let frames = decode(Stream::Mp3, include_bytes!("tones/low.mp3")).expect("supported");
    assert!(frames.iter().all(|&(rate, _)| rate == 16_000));
    let loud = frames.iter().filter(|frame| is_loud(frame)).count();
    assert!(loud > 20, "{loud} of {}", frames.len());
}

#[test]
fn the_last_frame_is_played() {
    let mut frames = 0;
    let mut rest = MP3;
    while let Some(Frame { length, .. }) = Frame::mp3(rest) {
        frames += 1;
        rest = &rest[length..];
    }
    assert!(rest.is_empty());
    let samples: usize =
        decode(Stream::Mp3, MP3).expect("supported").iter().map(|(_, pcm)| pcm.len()).sum();
    assert_eq!(samples, frames * 2 * 1152);
    // FAAD keeps the first one to itself.
    let samples: usize =
        decode(Stream::Aac, LC).expect("supported").iter().map(|(_, pcm)| pcm.len()).sum();
    assert_eq!(samples, (aac_frames(LC).len() - 1) * 2 * 1024);
}

#[test]
fn aac_may_change_its_rate() {
    let mut faster = Vec::new();
    for frame in aac_frames(LC) {
        let mut frame = frame.to_vec();
        frame[2] = frame[2] & !0x3C | 3 << 2;
        faster.extend(frame);
    }
    let frames = decode(Stream::Aac, &[LC, &faster, LC].concat()).expect("supported");
    let mut rates: Vec<u32> = frames.iter().map(|&(rate, _)| rate).collect();
    rates.dedup();
    assert_eq!(rates, [44_100, 48_000, 44_100]);
    assert_eq!(frames.len(), 3 * (aac_frames(LC).len() - 1));
}

#[test]
fn aac_may_change_its_channels() {
    // One channel that carries the difference of two, and two channels.
    let frames = decode(Stream::Aac, &[HE_V2, LC, HE_V2].concat()).expect("supported");
    // Every time the first frame stays in the decoder.
    let (mono, stereo) = (aac_frames(HE_V2).len() - 1, aac_frames(LC).len() - 1);
    assert_eq!(frames.len(), 2 * mono + stereo);
    let (first, rest) = frames.split_at(mono);
    let (second, third) = rest.split_at(stereo);
    for (part, name) in [(first, "mono"), (second, "stereo"), (third, "mono again")] {
        let loud = part.iter().filter(|frame| is_loud(frame)).count();
        assert!(loud * 2 > part.len(), "{name}: {loud} of {}", part.len());
    }
}

#[test]
fn a_damaged_header_costs_one_frame() {
    let whole = decode(Stream::Aac, &LC.repeat(3)).expect("supported").len();
    let mut damaged: Vec<Vec<u8>> = aac_frames(LC).into_iter().map(<[u8]>::to_vec).collect();
    // Now it has a profile that is not supported.
    damaged[20][2] ^= 0x40;
    damaged.extend([LC.to_vec(), LC.to_vec()]);
    assert_eq!(decode(Stream::Aac, &damaged.concat()).expect("supported").len(), whole - 1);
}

#[test]
fn an_unknown_profile_is_refused() {
    let main = Bits::default().mono().frame(0, 4);
    assert_eq!(decode(Stream::Aac, &main.repeat(3)), Err(Error::Unsupported));
}

/// The second channel of a pair may take the place of one that did not exist yet.
#[test]
fn aac_elements_may_move() {
    let tone = aac_frames(HE_V2);
    let rate = tone[0][2] >> 2 & 0xF;
    let mut stream = Bits::default().mono().pair().frame(1, rate).repeat(3);
    stream.extend(tone[..8].concat());
    for frame in &tone[8..] {
        stream.extend(Bits::default().elements(frame).pair().frame(1, rate));
    }
    let frames = decode(Stream::Aac, &stream).expect("supported");
    assert!(frames.iter().all(|(rate, _)| *rate == 44_100));
}

/// The place for channels ends at 64.
#[test]
fn aac_with_too_many_channels_is_survived() {
    let tone = aac_frames(HE_V2);
    let rate = tone[0][2] >> 2 & 0xF;
    let mut stream = Vec::new();
    for frame in &tone {
        let mut bits = Bits::default();
        bits.mono();
        for _ in 0..31 {
            bits.pair();
        }
        stream.extend(bits.elements(frame).frame(1, rate));
    }
    assert_eq!(decode(Stream::Aac, &stream), Ok(Vec::new()));
}

fn checksum32(data: &[u8]) -> u32 {
    data.iter().fold(0, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte) << 24, |sum: u32, _| {
            sum << 1 ^ if sum >> 31 != 0 { 0x04C1_1DB7 } else { 0 }
        })
    })
}

/// A Vorbis stream whose third header has a single codebook with 2^`power` entries.
fn vorbis(power: u32) -> Vec<u8> {
    let mut setup = Bits::default();
    // Synchronisation, dimensions, entries; all are in use and equally long; no values.
    setup.low(0x56_43_42, 24).low(1, 16).low(1 << power, 24);
    setup.low(1, 1).low(power - 1, 5).low(1 << power, power + 1).low(0, 4);
    // One entry of every other list: time, floor 1, residue, mapping and mode.
    setup.low(0, 6 + 16);
    setup.low(0, 6).low(1, 16).low(0, 5 + 2 + 4);
    setup.low(0, 6 + 16).low(0, 24).low(64, 24).low(31, 24).low(0, 6 + 8 + 3 + 1);
    setup.low(0, 6 + 16 + 1 + 1 + 2).low(0, 8 + 8 + 8);
    setup.low(0, 6 + 1 + 16).low(0, 16 + 8).low(1, 1);
    let packet = [b"\x05vorbis\0".as_slice(), &setup.low_bytes()].concat();
    // The first page of the tone has the first header alone.
    let first = &VORBIS[..27 + 1 + usize::from(VORBIS[27])];
    let comments = b"\x03vorbis\0\0\0\0\0\0\0\0\x01";
    let mut page = first[..26].to_vec();
    page[5] = 0;
    page[18] = 1;
    page[22..26].fill(0);
    page.extend([2, comments.len() as u8, u8::try_from(packet.len()).expect("short")]);
    page.extend(comments);
    page.extend(packet);
    let sum = checksum32(&page).to_le_bytes();
    page[22..26].copy_from_slice(&sum);
    [first, &page].concat()
}

#[test]
fn vorbis_books_leave_the_stack_alone() {
    let stream = vorbis(16);
    let decode = move || decode(Stream::Ogg, &stream);
    let thread = thread::Builder::new().stack_size(STACK).spawn(decode).expect("thread");
    assert_eq!(thread.join().expect("no panic"), Ok(Vec::new()));
}

#[test]
fn vorbis_books_of_any_size_are_refused() {
    assert_eq!(decode(Stream::Ogg, &vorbis(20)), Err(Error::Unsupported));
}

#[test]
fn flac_headers_may_follow_each_other() {
    let decode = || decode(Stream::Flac, &b"fLaC\x81\0\0\0".repeat(20_000));
    let thread = thread::Builder::new().stack_size(STACK).spawn(decode).expect("thread");
    assert_eq!(thread.join().expect("no panic"), Ok(Vec::new()));
}

/// Data that looks like the beginning of a frame again and again, with the sound behind it.
#[test]
fn flac_headers_without_frames_end() {
    let start = FLAC.windows(2).position(|w| w == [0xFF, 0xF8]).expect("frame");
    let mut false_start = FLAC[start..start + 16].to_vec();
    false_start.resize(4_000, 1);
    let mut decoder = Decoder::new(Stream::Flac).expect("memory");
    decoder.input().extend(false_start.repeat(100));
    assert_eq!(decoder.decode(&mut Vec::new()), Ok(None));
    // 256 KB are searched for the end of each, so few of them may be tried.
    let left = decoder.input().len();
    assert!(left < 150_000, "{left}");
    decoder.input().extend_from_slice(&FLAC[start..]);
    let mut pcm = Vec::new();
    while decoder.decode(&mut pcm).expect("supported").is_some() {}
    assert!(pcm.len() > 44_100, "{}", pcm.len());
}
