//! Tries every station of the built-in list, without sound.

use std::thread;

use yoradio_codecs::{Decoder, Stream};
use yoradio_net::station::{Format, Station};
use yoradio_ui::playlist;

use crate::connection::Connection;

/// Enough to know that a station plays.
const SECONDS: usize = 3;

pub fn run() {
    let stations = playlist::parse(playlist::DEFAULT);
    let total = stations.len();
    let threads: Vec<_> = stations
        .into_iter()
        .map(|station| {
            let address = station.url.clone();
            (station, thread::spawn(move || listen(&address)))
        })
        .collect();
    let mut playing = 0;
    for (station, thread) in threads {
        let result = match thread.join() {
            Ok(Ok(result)) => {
                playing += 1;
                format!("ok      {:28} {result}", station.name)
            }
            Ok(Err(error)) => format!("FAILED  {:28} {error}  {}", station.name, station.url),
            Err(_) => format!("CRASHED {:28} {}", station.name, station.url),
        };
        println!("{result}");
    }
    println!("{playing} of {total} stations play");
}

fn listen(address: &str) -> Result<String, String> {
    let mut station =
        Station::open(address, Connection::open).map_err(|error| format!("{error:?}"))?;
    let stream = match station.format {
        Format::Mp3 => Stream::Mp3,
        Format::Aac => Stream::Aac,
        Format::Flac => Stream::Flac,
        Format::Ogg => Stream::Ogg,
    };
    let mut decoder = Decoder::new(stream).map_err(|error| format!("{error:?}"))?;
    let (mut pcm, mut hz, mut title) = (Vec::new(), 0, None);
    while hz == 0 || pcm.len() < SECONDS * 2 * hz as usize {
        let next = station.read(decoder.input()).map_err(|error| format!("{error:?}"))?;
        title = next.or(title);
        while let Some(rate) = decoder.decode(&mut pcm).map_err(|error| format!("{error:?}"))? {
            hz = rate;
        }
        title = decoder.title().or(title);
    }
    let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or_default();
    let lock = if station.protected() { "" } else { " unprotected" };
    let kbps = decoder.kbps().unwrap_or_default();
    let codec = decoder.codec();
    Ok(format!("{codec:?} {kbps} kbit/s {hz} Hz peak {peak}{lock} {title:?}"))
}
