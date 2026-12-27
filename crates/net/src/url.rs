use alloc::string::String;
use core::fmt::{self, Display, Formatter, Write};

use yoradio_memory::{OutOfMemory, composed, copied};

/// An `http` or `https` address.
#[derive(Debug, PartialEq, Eq)]
pub struct Url {
    pub tls: bool,
    pub host: String,
    pub port: u16,
    /// With the query, starts with a slash.
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadUrl {
    /// Not an address, or one of a kind that is not supported.
    Invalid,
    OutOfMemory,
}

impl From<OutOfMemory> for BadUrl {
    fn from(OutOfMemory: OutOfMemory) -> Self {
        Self::OutOfMemory
    }
}

/// The parts of an address.
struct Parts<'a> {
    tls: bool,
    host: &'a str,
    port: u16,
    path: &'a str,
}

impl<'a> Parts<'a> {
    fn find(text: &'a str) -> Option<Self> {
        let (scheme, rest) = text.trim().split_once("://")?;
        let tls = if scheme.eq_ignore_ascii_case("https") {
            true
        } else if scheme.eq_ignore_ascii_case("http") {
            false
        } else {
            return None;
        };
        let rest = rest.split('#').next()?;
        let (authority, path) = match rest.find(['/', '?']) {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (authority, if tls { 443 } else { 80 }),
        };
        // Names and passwords in front of the host are not supported. A line break in the path
        // would end up in the request.
        let valid = !host.is_empty() && host.bytes().all(|b| b.is_ascii_graphic() && b != b'@');
        if !valid || path.contains(|c: char| c.is_ascii_control()) {
            return None;
        }
        Some(Self { tls, host, port, path })
    }
}

impl Url {
    pub fn parse(text: &str) -> Result<Self, BadUrl> {
        let Parts { tls, host, port, path } = Parts::find(text).ok_or(BadUrl::Invalid)?;
        let slash = if path.starts_with('/') { "" } else { "/" };
        let path = composed(format_args!("{slash}{}", Encoded(path)))?;
        Ok(Self { tls, host: copied(host)?, port, path })
    }

    pub fn copy(&self) -> Result<Self, OutOfMemory> {
        let Self { tls, port, .. } = *self;
        Ok(Self { tls, host: copied(&self.host)?, port, path: copied(&self.path)? })
    }

    /// Where a `Location` header of this address leads.
    pub fn join(&self, location: &str) -> Result<Self, BadUrl> {
        // The query of a relative address may contain a whole other address.
        if location.split(['/', '?', '#']).next().is_some_and(|start| start.ends_with(':')) {
            return Self::parse(location);
        }
        let scheme = if self.tls { "https" } else { "http" };
        if let Some(rest) = location.strip_prefix("//") {
            return Self::parse(&composed(format_args!("{scheme}://{rest}"))?);
        }
        let path = self.path.split_once('?').map_or(&*self.path, |(path, _)| path);
        let folder = if location.starts_with('?') {
            path
        } else if location.starts_with('/') {
            ""
        } else {
            // With the slash at its end.
            path.rfind('/').map_or("", |slash| &path[..=slash])
        };
        let (host, port) = (&self.host, self.port);
        Self::parse(&composed(format_args!("{scheme}://{host}:{port}{folder}{location}"))?)
    }

    /// Value of the `Host` header.
    pub fn authority(&self) -> Result<String, OutOfMemory> {
        if self.port == if self.tls { 443 } else { 80 } {
            copied(&self.host)
        } else {
            composed(format_args!("{}:{}", self.host, self.port))
        }
    }
}

/// Servers and feeds send spaces and letters of other alphabets, which a request must not contain.
struct Encoded<'a>(&'a str);

impl Display for Encoded<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for byte in self.0.bytes() {
            if byte.is_ascii_graphic() {
                f.write_char(char::from(byte))?;
            } else {
                write!(f, "%{byte:02X}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect("valid")
    }

    #[test]
    fn parts() {
        let u = url("https://radio.example:8443/a/b?c=d#e");
        assert_eq!((u.tls, u.port, u.path.as_str()), (true, 8443, "/a/b?c=d"));
        assert_eq!(u.authority().as_deref(), Ok("radio.example:8443"));
        let u = url("HTTP://radio.example");
        assert_eq!((u.tls, u.port, u.path.as_str()), (false, 80, "/"));
        assert_eq!(u.authority().as_deref(), Ok("radio.example"));
        assert_eq!(url("http://a?b").path, "/?b");
    }

    #[test]
    fn nonsense_is_refused() {
        let addresses = [
            "",
            "radio",
            "ftp://a/",
            "http://",
            "http://a:b/",
            "http://a b/",
            "http://a/\r\nX: y",
            "http://name:password@a:80/",
        ];
        for text in addresses {
            assert_eq!(Url::parse(text), Err(BadUrl::Invalid), "{text}");
        }
    }

    #[test]
    fn unusual_characters_are_encoded() {
        assert_eq!(url("http://a/b c?d=я").path, "/b%20c?d=%D1%8F");
        assert_eq!(url("http://a/b%20c").path, "/b%20c");
    }

    #[test]
    fn redirects() {
        let base = url("https://a:8443/x/y?z=1");
        assert_eq!(base.join("http://b/c"), Ok(url("http://b/c")));
        assert_eq!(base.join("//b/c"), Ok(url("https://b/c")));
        assert_eq!(base.join("/c"), Ok(url("https://a:8443/c")));
        assert_eq!(base.join("c"), Ok(url("https://a:8443/x/c")));
        assert_eq!(base.join("?q=2"), Ok(url("https://a:8443/x/y?q=2")));
        assert_eq!(base.join("/c?u=http://b/"), Ok(url("https://a:8443/c?u=http://b/")));
        assert_eq!(base.join("/б"), Ok(url("https://a:8443/%D0%B1")));
    }
}
