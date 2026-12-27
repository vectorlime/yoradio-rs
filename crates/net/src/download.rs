//! A file, unlike a station that never ends. Can be read from any place.

use alloc::vec::Vec;

use yoradio_memory::append;

use crate::{
    Url,
    body::Chunks,
    http::Head,
    station::{Connection, Error, receive, request, unpack},
};

/// A server that cannot start in the middle sends the beginning again; more of it is not worth
/// waiting for.
const MAX_SKIPPED: u64 = 16 * 1024 * 1024;

pub struct Download<C> {
    connection: C,
    /// Behind all redirections. It may be valid only for some time.
    pub url: Url,
    /// Body bytes that came together with the head.
    early: Vec<u8>,
    chunks: Option<Chunks>,
    /// Bytes of the body that are still to come.
    left: Option<u64>,
    /// Bytes in front of the wanted place.
    skip: u64,
    /// Of the whole file.
    pub length: Option<u64>,
}

impl<C: Connection> Download<C> {
    /// See `open_url`.
    pub fn open(
        address: &str,
        from: u64,
        connect: impl FnMut(&Url) -> Result<C, C::Error>,
    ) -> Result<Self, Error<C::Error>> {
        Self::open_url(Url::parse(address)?, from, connect)
    }

    /// Starts `from` bytes after the beginning of the file. `connect` opens the connection to an
    /// address.
    pub fn open_url(
        mut url: Url,
        from: u64,
        mut connect: impl FnMut(&Url) -> Result<C, C::Error>,
    ) -> Result<Self, Error<C::Error>> {
        let (connection, head, early) = request(&mut url, Some(from), &mut connect)?;
        let chunks = head
            .get("transfer-encoding")
            .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
            .then(Chunks::default);
        // Does not count for chunks.
        let left = head.number::<u64>("content-length").filter(|_| chunks.is_none());
        let skip = if head.status == 206 { 0 } else { from };
        if skip > MAX_SKIPPED {
            return Err(Error::Response);
        }
        let length = total(&head).or(if skip == from { left } else { None });
        Ok(Self { connection, url, early, chunks, left, skip, length })
    }

    pub fn protected(&self) -> bool {
        self.connection.protected()
    }

    /// Waits for data and appends it to `out`; false at the end of the file.
    pub fn read(&mut self, out: &mut Vec<u8>) -> Result<bool, Error<C::Error>> {
        if self.left == Some(0) || self.chunks.as_ref().is_some_and(Chunks::finished) {
            return Ok(false);
        }
        let mut data = core::mem::take(&mut self.early);
        if data.is_empty() {
            data = receive(&mut self.connection)?;
            if data.is_empty() {
                let complete = self.left.is_none() && self.chunks.is_none();
                return if complete { Ok(false) } else { Err(Error::Closed) };
            }
        }
        if let Some(chunks) = &mut self.chunks {
            data = unpack(chunks, &data)?;
        }
        if let Some(left) = &mut self.left {
            data.truncate(usize::try_from(*left).unwrap_or(usize::MAX));
            *left -= data.len() as u64;
        }
        let skipped = data.len().min(usize::try_from(self.skip).unwrap_or(usize::MAX));
        self.skip -= skipped as u64;
        append(out, &data[skipped..])?;
        Ok(true)
    }
}

/// The length of the whole file, from `Content-Range: bytes 5-9/10`.
fn total(head: &Head) -> Option<u64> {
    head.get("content-range")?.rsplit_once('/')?.1.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Wire(&'static [u8]);

    impl Connection for Wire {
        type Error = ();

        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
            let (now, later) = self.0.split_at(buffer.len().min(self.0.len()).min(9));
            buffer[..now.len()].copy_from_slice(now);
            self.0 = later;
            Ok(now.len())
        }

        fn write_all(&mut self, data: &[u8]) -> Result<(), ()> {
            assert!(data.windows(16).any(|w| w == b"Range: bytes=5-\r"));
            Ok(())
        }

        fn protected(&self) -> bool {
            true
        }
    }

    fn rest(answer: &'static [u8]) -> Result<(Option<u64>, Vec<u8>), Error<()>> {
        let mut download = Download::open("https://host/", 5, |_| Ok(Wire(answer)))?;
        let mut out = Vec::new();
        while download.read(&mut out)? {}
        Ok((download.length, out))
    }

    #[test]
    fn files_are_read_from_the_middle() {
        let part =
            b"HTTP/1.1 206 OK\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\n\r\n56789";
        assert_eq!(rest(part), Ok((Some(10), b"56789".to_vec())));
        let whole = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n0123456789";
        assert_eq!(rest(whole), Ok((Some(10), b"56789".to_vec())));
        let cut = b"HTTP/1.1 206 OK\r\nContent-Length: 5\r\n\r\n567";
        assert_eq!(rest(cut), Err(Error::Closed));
    }
}
