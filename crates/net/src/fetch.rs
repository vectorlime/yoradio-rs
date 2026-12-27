//! Gets a whole file.

use alloc::vec::Vec;

use crate::{
    Download, Url,
    station::{Connection, Error},
};

/// The body of the answer; one with more than `max` bytes is an error.
pub fn fetch<C: Connection>(
    address: &str,
    max: usize,
    connect: impl FnMut(&Url) -> Result<C, C::Error>,
) -> Result<Vec<u8>, Error<C::Error>> {
    let mut download = Download::open(address, 0, connect)?;
    let mut body = Vec::new();
    let large = |length| length > max as u64;
    if download.length.is_some_and(large) {
        return Err(Error::Response);
    }
    while download.read(&mut body)? {
        if large(body.len() as u64) {
            return Err(Error::Response);
        }
    }
    Ok(body)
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

        fn write_all(&mut self, _: &[u8]) -> Result<(), ()> {
            Ok(())
        }

        fn protected(&self) -> bool {
            true
        }
    }

    fn body(answer: &'static [u8]) -> Result<Vec<u8>, Error<()>> {
        fetch("https://host/", 12, |_| Ok(Wire(answer)))
    }

    #[test]
    fn bodies_end_in_three_ways() {
        let hello = b"hello".to_vec();
        let length = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello, more";
        assert_eq!(body(length), Ok(hello.clone()));
        assert_eq!(body(b"HTTP/1.1 200 OK\r\n\r\nhello"), Ok(hello.clone()));
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
            2\r\nhe\r\n3\r\nllo\r\n0\r\n\r\n";
        assert_eq!(body(chunked), Ok(hello));
    }

    #[test]
    fn incomplete_and_large_bodies_are_errors() {
        let short = b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhello";
        assert_eq!(body(short), Err(Error::Closed));
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhe\r\n";
        assert_eq!(body(chunked), Err(Error::Closed));
        let announced = b"HTTP/1.1 200 OK\r\nContent-Length: 900\r\n\r\nhello";
        assert_eq!(body(announced), Err(Error::Response));
        assert_eq!(body(b"HTTP/1.1 200 OK\r\n\r\nhello hello hello"), Err(Error::Response));
        assert_eq!(body(b"HTTP/1.1 404 Not Found\r\n\r\n"), Err(Error::Status(404)));
    }
}
