//! A connection to a station that delivers its sound and song titles.

use alloc::{string::String, vec::Vec};

use yoradio_memory::{OutOfMemory, append, copied, room, zeros};

use crate::{
    body::{Chunks, Titles},
    http::{self, Head},
    url::{BadUrl, Url},
};

/// Podcasts pass several services that count the listeners.
const MAX_REDIRECTS: usize = 10;
const MAX_HEAD: usize = 16 * 1024;
const READ_SIZE: usize = 4096;

/// An open connection, encrypted or not. Reading and writing must time out.
pub trait Connection {
    type Error;

    /// 0 is the end.
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Self::Error>;
    fn write_all(&mut self, data: &[u8]) -> Result<(), Self::Error>;
    /// Encrypted, and the certificate proves that the server is the right one.
    fn protected(&self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Mp3,
    Aac,
    Flac,
    /// A container for several codecs.
    Ogg,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Connection(E),
    Address,
    /// Not HTTP, or not what the headers say.
    Response,
    Status(u16),
    Redirects,
    /// The content type.
    Format(String),
    /// The station closed the connection.
    Closed,
    OutOfMemory,
}

impl<E> From<OutOfMemory> for Error<E> {
    fn from(OutOfMemory: OutOfMemory) -> Self {
        Self::OutOfMemory
    }
}

impl<E> From<BadUrl> for Error<E> {
    fn from(error: BadUrl) -> Self {
        match error {
            BadUrl::Invalid => Self::Address,
            BadUrl::OutOfMemory => Self::OutOfMemory,
        }
    }
}

impl<E> Error<E> {
    /// Whether another attempt may end better.
    pub const fn passes(&self) -> bool {
        !matches!(self, Self::Address | Self::Format(_))
    }
}

pub struct Station<C> {
    connection: C,
    pub format: Format,
    /// What the station claims.
    pub kbps: Option<u16>,
    chunks: Option<Chunks>,
    titles: Option<Titles>,
    /// Body bytes that came together with the head.
    early: Vec<u8>,
}

impl<C: Connection> Station<C> {
    /// `connect` opens the connection to an address.
    pub fn open(
        address: &str,
        mut connect: impl FnMut(&Url) -> Result<C, C::Error>,
    ) -> Result<Self, Error<C::Error>> {
        let mut url = Url::parse(address)?;
        let (connection, head, early) = request(&mut url, None, &mut connect)?;
        Self::new(connection, &head, early)
    }

    fn new(connection: C, head: &Head, early: Vec<u8>) -> Result<Self, Error<C::Error>> {
        // Shoutcast stations without a type send MP3.
        let format = format(head.get("content-type").unwrap_or("audio/mpeg"))
            .or_else(|content_type| Err(Error::Format(copied(content_type)?)))?;
        let chunked =
            head.get("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked"));
        let interval = head.number("icy-metaint").filter(|&bytes| bytes > 0);
        Ok(Self {
            connection,
            format,
            kbps: head.number("icy-br").filter(|&kbps| kbps > 0),
            chunks: chunked.then(Chunks::default),
            titles: interval.map(Titles::new),
            early,
        })
    }

    pub fn protected(&self) -> bool {
        self.connection.protected()
    }

    /// Waits for data and appends the sound in it to `sound`. Returns the title when a song starts.
    pub fn read(&mut self, sound: &mut Vec<u8>) -> Result<Option<String>, Error<C::Error>> {
        let mut data = core::mem::take(&mut self.early);
        if data.is_empty() {
            data = receive(&mut self.connection)?;
            if data.is_empty() {
                return Err(Error::Closed);
            }
        }
        if let Some(chunks) = &mut self.chunks {
            data = unpack(chunks, &data)?;
        }
        if let Some(titles) = &mut self.titles {
            return Ok(titles.split(&data, sound)?);
        }
        append(sound, &data)?;
        Ok(None)
    }
}

/// Waits for the next data; none at the end.
pub(crate) fn receive<C: Connection>(connection: &mut C) -> Result<Vec<u8>, Error<C::Error>> {
    let mut data = zeros(READ_SIZE)?;
    let count = connection.read(&mut data).map_err(Error::Connection)?;
    data.truncate(count);
    Ok(data)
}

/// The contents of the chunks in `data`.
pub(crate) fn unpack<E>(chunks: &mut Chunks, data: &[u8]) -> Result<Vec<u8>, Error<E>> {
    let mut body = room(data.len())?;
    chunks.decode(data, &mut body).map_err(|_| Error::Response)?;
    Ok(body)
}

/// Asks for an address and follows redirections, see `http::request`. Returns the connection, the
/// head of the answer and the first bytes of its body. `url` becomes the last address.
pub fn request<C: Connection>(
    url: &mut Url,
    from: Option<u64>,
    connect: &mut impl FnMut(&Url) -> Result<C, C::Error>,
) -> Result<(C, Head, Vec<u8>), Error<C::Error>> {
    for _ in 0..=MAX_REDIRECTS {
        let mut connection = connect(url).map_err(Error::Connection)?;
        connection.write_all(http::request(url, from)?.as_bytes()).map_err(Error::Connection)?;
        let (head, early) = read_head(&mut connection)?;
        match (head.status, head.get("location")) {
            (200 | 206, _) => return Ok((connection, head, early)),
            (300..400, Some(location)) => *url = url.join(location)?,
            (status, _) => return Err(Error::Status(status)),
        }
    }
    Err(Error::Redirects)
}

fn read_head<C: Connection>(connection: &mut C) -> Result<(Head, Vec<u8>), Error<C::Error>> {
    let (mut data, mut buffer) = (Vec::new(), [0; 512]);
    loop {
        if let Some(length) = http::head_length(&data) {
            let head = Head::parse(&data[..length])?.ok_or(Error::Response)?;
            data.drain(..length);
            return Ok((head, data));
        }
        if data.len() > MAX_HEAD {
            return Err(Error::Response);
        }
        match connection.read(&mut buffer).map_err(Error::Connection)? {
            0 => return Err(Error::Closed),
            count => append(&mut data, &buffer[..count])?,
        }
    }
}

fn format(content_type: &str) -> Result<Format, &str> {
    let name = content_type.split(';').next().unwrap_or_default().trim();
    let is = |names: &[&str]| names.iter().any(|n| name.eq_ignore_ascii_case(n));
    if is(&["audio/mpeg", "audio/mp3", "audio/x-mpeg"]) {
        Ok(Format::Mp3)
    } else if is(&["audio/aac", "audio/aacp", "audio/x-aac"]) {
        Ok(Format::Aac)
    } else if is(&["audio/flac", "audio/x-flac"]) {
        Ok(Format::Flac)
    } else if is(&["application/ogg", "audio/ogg", "audio/opus", "audio/vorbis"]) {
        Ok(Format::Ogg)
    } else {
        Err(content_type)
    }
}

/// Artist and title; the artist only when the station does not separate them.
pub fn song(title: &str) -> (&str, &str) {
    title.split_once(" - ").map_or((title, ""), |(artist, title)| (artist.trim(), title.trim()))
}

#[cfg(test)]
mod tests {
    use alloc::borrow::ToOwned;

    use super::*;

    /// Answers with the text that belongs to the host.
    struct Fake(&'static [u8]);

    impl Fake {
        fn open(url: &Url) -> Result<Self, ()> {
            Ok(Self(match url.host.as_str() {
                "moved" => b"HTTP/1.1 302 Found\r\nLocation: http://radio/\r\n\r\n",
                "loop" => b"HTTP/1.1 302 Found\r\nLocation: /\r\n\r\n",
                "radio" => {
                    b"HTTP/1.1 200 OK\r\nContent-Type: audio/aacp\r\nicy-br: 64\r\nicy-metaint: 2\r\n\
                      Transfer-Encoding: chunked\r\n\r\n3\r\nab\x02\r\n22\r\nStreamTitle='A - B';\0\0\0\0\0\0\0\0\0\0\0\0cd\r\n"
                }
                "page" => b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n",
                "gone" => b"HTTP/1.1 404 Not Found\r\n\r\n",
                _ => return Err(()),
            }))
        }
    }

    impl Connection for Fake {
        type Error = ();

        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
            // Small pieces, as a bad network would.
            let count = buffer.len().min(self.0.len()).min(7);
            let (now, later) = self.0.split_at(count);
            buffer[..count].copy_from_slice(now);
            self.0 = later;
            Ok(count)
        }

        fn write_all(&mut self, data: &[u8]) -> Result<(), ()> {
            assert!(data.starts_with(b"GET / HTTP/1.1\r\n"));
            Ok(())
        }

        fn protected(&self) -> bool {
            false
        }
    }

    fn failure(address: &str) -> Option<Error<()>> {
        Station::open(address, Fake::open).err()
    }

    #[test]
    fn a_station_behind_a_redirect() {
        let mut station = Station::open("http://moved/", Fake::open).expect("open");
        assert_eq!((station.format, station.kbps), (Format::Aac, Some(64)));
        let (mut sound, mut title) = (Vec::new(), None);
        let end = loop {
            match station.read(&mut sound) {
                Ok(next) => title = next.or(title),
                Err(error) => break error,
            }
        };
        assert_eq!(end, Error::Closed);
        assert_eq!(sound, b"abcd");
        assert_eq!(title.as_deref().map(song), Some(("A", "B")));
    }

    #[test]
    fn failures() {
        assert_eq!(failure("nowhere"), Some(Error::Address));
        assert_eq!(failure("http://down/"), Some(Error::Connection(())));
        assert_eq!(failure("http://gone/"), Some(Error::Status(404)));
        assert_eq!(failure("http://loop/"), Some(Error::Redirects));
        assert_eq!(failure("http://page/"), Some(Error::Format("text/html".to_owned())));
    }

    #[test]
    fn songs() {
        assert_eq!(song("The Motels - Total Control"), ("The Motels", "Total Control"));
        assert_eq!(song("News"), ("News", ""));
    }
}
