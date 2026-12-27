//! Request and response head.

use alloc::{string::String, vec::Vec};

use yoradio_memory::{OutOfMemory, collected, composed, copied, reserve};

use crate::url::Url;

/// The beginning of a response.
#[derive(Debug, PartialEq, Eq)]
pub struct Head {
    pub status: u16,
    headers: Vec<(String, String)>,
}

/// Asks for a station, or for the part of a file that starts at `from`.
pub fn request(url: &Url, from: Option<u64>) -> Result<String, OutOfMemory> {
    let wish = match from {
        None => copied("Icy-MetaData: 1\r\n")?,
        Some(0) => String::new(),
        Some(from) => composed(format_args!("Range: bytes={from}-\r\n"))?,
    };
    composed(format_args!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: yoradio-rs\r\nAccept: */*\r\n\
         {wish}Connection: close\r\n\r\n",
        url.path,
        url.authority()?
    ))
}

/// Length of the head with the empty line; `None` when that has not arrived yet.
pub fn head_length(data: &[u8]) -> Option<usize> {
    data.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4)
}

impl Head {
    /// Takes `ICY 200 OK`, the answer of old Shoutcast servers, too. `None` when it is not HTTP.
    pub fn parse(data: &[u8]) -> Result<Option<Self>, OutOfMemory> {
        // The whole head as one text would need a lot of memory at once.
        let mut lines = data.split(|&byte| byte == b'\n').map(text);
        let first = lines.next().unwrap_or(Ok(String::new()))?;
        let mut first = first.split_whitespace();
        let known = first.next().is_some_and(|name| name == "ICY" || name.starts_with("HTTP/"));
        let status = first.next().and_then(|status| status.parse().ok());
        let Some(status) = status.filter(|_| known) else { return Ok(None) };
        let mut headers = Vec::new();
        for line in lines {
            if let Some((name, value)) = line?.split_once(':') {
                reserve(&mut headers, 1)?;
                headers.push((copied(name.trim())?, copied(value.trim())?));
            }
        }
        Ok(Some(Self { status, headers }))
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn number<T: core::str::FromStr>(&self, name: &str) -> Option<T> {
        // Some servers send several values: "128, 128".
        self.get(name)?.split(',').next()?.trim().parse().ok()
    }
}

/// Stations send UTF-8, Windows-1251 or Latin-1 without saying which.
pub fn text(data: &[u8]) -> Result<String, OutOfMemory> {
    if let Ok(text) = core::str::from_utf8(data) {
        return copied(text);
    }
    // Accented letters stand alone in Latin-1, Cyrillic words consist of nothing else.
    let cyrillic = data.windows(3).any(|w| w.iter().all(|&b| b >= 0xC0));
    collected(data.iter().map(|&b| if cyrillic { windows_1251(b) } else { char::from(b) }))
}

/// Letters and the punctuation of titles; the rest is taken as Latin-1.
fn windows_1251(byte: u8) -> char {
    match byte {
        0xC0.. => char::from_u32(0x0410 + u32::from(byte - 0xC0)).unwrap_or_default(),
        0xA8 => 'Ё',
        0xB8 => 'ё',
        0xA1 => 'Ў',
        0xA2 => 'ў',
        0xA5 => 'Ґ',
        0xB4 => 'ґ',
        0xAA => 'Є',
        0xBA => 'є',
        0xAF => 'Ї',
        0xBF => 'ї',
        0xB2 => 'І',
        0xB3 => 'і',
        0x84 => '\u{201E}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads() {
        let data =
            b"HTTP/1.1 200 OK\r\nContent-Type:audio/mpeg\r\nicy-br: 128, 128\r\n\r\n\xFF\xFB";
        let length = head_length(data).expect("complete");
        assert_eq!(&data[length..], b"\xFF\xFB");
        let head = Head::parse(&data[..length]).expect("memory").expect("valid");
        assert_eq!(head.status, 200);
        assert_eq!(head.get("content-type"), Some("audio/mpeg"));
        assert_eq!(head.number::<u16>("icy-br"), Some(128));
        assert_eq!(Head::parse(b"ICY 200 OK\r\n\r\n").map(|h| h.map(|h| h.status)), Ok(Some(200)));
        assert_eq!(Head::parse(b"SSH-2.0\r\n\r\n"), Ok(None));
        assert_eq!(head_length(b"HTTP/1.1 200 OK\r\n"), None);
    }

    #[test]
    fn encodings() {
        let text = |data| text(data).expect("memory");
        assert_eq!(text("Rádió".as_bytes()), "Rádió");
        assert_eq!(text(b"R\xE1di\xF3"), "Rádió");
        assert_eq!(text(b"\xCA\xE8\xED\xEE - \xCF\xB8\xF1"), "Кино - Пёс");
    }
}
