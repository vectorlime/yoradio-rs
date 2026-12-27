//! Decodes one second of a 1000 Hz tone in every format the stations use.

use yoradio_codecs::{Codec, Decoder, Stream};

/// Feeds the file in pieces of `piece` bytes.
fn decode(stream: Stream, file: &[u8], piece: usize) -> (u32, Vec<i16>, Option<u16>) {
    let mut decoder = Decoder::new(stream).expect("memory");
    let (mut pcm, mut rate) = (Vec::new(), 0);
    for part in file.chunks(piece) {
        decoder.input().extend_from_slice(part);
        while let Ok(Some(next)) = decoder.decode(&mut pcm) {
            rate = next;
        }
    }
    (rate, pcm, decoder.kbps())
}

/// Checks length, pitch and loudness of both channels.
fn check(name: &str, stream: Stream, file: &[u8], hz: u32) {
    let (rate, pcm, kbps) = decode(stream, file, 1000);
    assert_eq!(rate, hz, "{name}");
    let samples = pcm.len() / 2;
    let missing = hz as i64 - samples as i64;
    assert!(missing.abs() < 6000, "{name}: {samples} samples");
    for channel in 0..2 {
        // The middle half: the codecs fade in and out.
        let middle = samples / 4..samples * 3 / 4;
        let part: Vec<i16> = middle.map(|i| pcm[2 * i + channel]).collect();
        let rises = part.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f64;
        let pitch = rises * f64::from(hz) / part.len() as f64;
        assert!((pitch - 1000.0).abs() < 10.0, "{name}: {pitch} Hz in channel {channel}");
        let peak = part.iter().map(|s| s.unsigned_abs()).max();
        assert!(peak.is_some_and(|p| (10_000..19_000).contains(&p)), "{name}: peak {peak:?}");
    }
    println!("{name}: {samples} samples, {kbps:?} kbit/s");
}

#[test]
fn every_format() {
    check("MP3", Stream::Mp3, include_bytes!("tones/stereo.mp3"), 44100);
    check("MP3 mono", Stream::Mp3, include_bytes!("tones/mono.mp3"), 22050);
    check("AAC-LC", Stream::Aac, include_bytes!("tones/lc.aac"), 44100);
    check("HE-AAC", Stream::Aac, include_bytes!("tones/he.aac"), 44100);
    check("HE-AAC v2", Stream::Aac, include_bytes!("tones/hev2.aac"), 44100);
    check("FLAC", Stream::Flac, include_bytes!("tones/stereo.flac"), 44100);
    check("FLAC mono, 24 bits", Stream::Flac, include_bytes!("tones/mono24.flac"), 96000);
    check("FLAC in Ogg", Stream::Ogg, include_bytes!("tones/flac.ogg"), 44100);
    check("Opus, CELT", Stream::Ogg, include_bytes!("tones/celt.opus"), 48000);
    check("Opus, SILK mono", Stream::Ogg, include_bytes!("tones/silk.opus"), 48000);
    check("Opus, hybrid", Stream::Ogg, include_bytes!("tones/hybrid.opus"), 48000);
    check("Vorbis", Stream::Ogg, include_bytes!("tones/vorbis.ogg"), 44100);
}

#[test]
fn the_bit_rate_is_measured() {
    let (.., kbps) = decode(Stream::Mp3, include_bytes!("tones/stereo.mp3"), 4096);
    assert!(kbps.is_none_or(|k| k == 128), "{kbps:?}");
}

#[test]
fn pieces_do_not_matter() {
    for (stream, file) in [
        (Stream::Mp3, include_bytes!("tones/stereo.mp3").as_slice()),
        (Stream::Aac, include_bytes!("tones/he.aac").as_slice()),
        (Stream::Flac, include_bytes!("tones/stereo.flac").as_slice()),
        (Stream::Ogg, include_bytes!("tones/flac.ogg").as_slice()),
        (Stream::Ogg, include_bytes!("tones/hybrid.opus").as_slice()),
        (Stream::Ogg, include_bytes!("tones/vorbis.ogg").as_slice()),
    ] {
        assert_eq!(decode(stream, file, 1), decode(stream, file, file.len()));
    }
}

/// The song and the codec of a file, one after the other as a station sends them.
#[test]
fn songs_follow_each_other() {
    for (stream, codec, file) in [
        (Stream::Flac, Codec::Flac, include_bytes!("tones/stereo.flac").as_slice()),
        (Stream::Ogg, Codec::Flac, include_bytes!("tones/flac.ogg").as_slice()),
        (Stream::Ogg, Codec::Opus, include_bytes!("tones/celt.opus").as_slice()),
        (Stream::Ogg, Codec::Vorbis, include_bytes!("tones/vorbis.ogg").as_slice()),
    ] {
        let mut decoder = Decoder::new(stream).expect("memory");
        decoder.input().extend_from_slice(&[file, file].concat());
        let (mut pcm, mut titles) = (Vec::new(), Vec::new());
        while let Some(rate) = decoder.decode(&mut pcm).expect("supported") {
            titles.extend(decoder.title());
            assert!(rate > 0);
        }
        assert_eq!(decoder.codec(), Some(codec));
        assert_eq!(titles, ["Test - Tone", "Test - Tone"], "{codec:?}");
        let (_, one, _) = decode(stream, file, file.len());
        assert!(pcm.len() >= 2 * one.len(), "{codec:?}: {} and {}", pcm.len(), one.len());
    }
}

#[test]
fn an_unknown_codec_is_refused() {
    // The page of a codec that does not exist.
    let mut file = include_bytes!("tones/celt.opus").to_vec();
    file.drain(..47);
    let mut decoder = Decoder::new(Stream::Ogg).expect("memory");
    decoder.input().extend(file);
    assert_eq!(decoder.decode(&mut Vec::new()), Err(yoradio_codecs::Error::Unsupported));
}

#[test]
fn garbage_is_survived() {
    // A simple generator, so that a failure can be repeated.
    let mut state = 1u32;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    for (stream, file) in [
        (Stream::Mp3, include_bytes!("tones/stereo.mp3").as_slice()),
        (Stream::Aac, include_bytes!("tones/lc.aac").as_slice()),
        (Stream::Aac, include_bytes!("tones/hev2.aac").as_slice()),
        (Stream::Flac, include_bytes!("tones/stereo.flac").as_slice()),
        (Stream::Ogg, include_bytes!("tones/flac.ogg").as_slice()),
        (Stream::Ogg, include_bytes!("tones/hybrid.opus").as_slice()),
        (Stream::Ogg, include_bytes!("tones/vorbis.ogg").as_slice()),
    ] {
        for _ in 0..200 {
            let mut damaged = file.to_vec();
            for _ in 0..1 + random() % 30 {
                let at = random() as usize % damaged.len();
                damaged[at] = random() as u8;
            }
            decode(stream, &damaged, 1000);
        }
    }
}
