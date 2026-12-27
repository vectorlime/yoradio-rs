//! The list of the episodes of a podcast: an RSS file. It may have many megabytes, so it is read
//! piece by piece, and only the newest episodes are taken.

use alloc::{borrow::ToOwned, string::String, vec::Vec};

use yoradio_net::Url;
use yoradio_ui::{
    library::{Entry, Listing},
    screens::player::Date,
};

const MAX_EPISODES: usize = 100;
/// Of one text or tag, in bytes; the rest of a longer one is left out.
const MAX_TEXT: usize = 2048;
const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// What the next bytes belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Text,
    /// With the quotation mark that is open.
    Tag(Option<u8>),
    /// Text in which nothing has a meaning.
    Raw,
    Comment,
}

/// The parts of an episode that are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Title,
    Duration,
    Date,
}

/// Reads the file.
pub struct Feed {
    part: Part,
    tag: Vec<u8>,
    /// The end of a comment or of raw text is recognized by its last bytes.
    last: [u8; 2],
    field: Option<Field>,
    text: Vec<u8>,
    /// The episode that is being read.
    episode: Option<Entry>,
    entries: Vec<Entry>,
}

impl Feed {
    pub const fn new() -> Self {
        Self {
            part: Part::Text,
            tag: Vec::new(),
            last: [0; 2],
            field: None,
            text: Vec::new(),
            episode: None,
            entries: Vec::new(),
        }
    }

    /// Takes the next bytes; returns whether more are wanted.
    pub fn push(&mut self, data: &[u8]) -> bool {
        for &byte in data {
            if self.entries.len() == MAX_EPISODES {
                return false;
            }
            self.take(byte);
        }
        true
    }

    pub fn listing(self) -> Listing {
        Listing { entries: self.entries, picture: String::new() }
    }

    fn take(&mut self, byte: u8) {
        match self.part {
            Part::Text if byte == b'<' => {
                self.part = Part::Tag(None);
                self.tag.clear();
            }
            Part::Text => self.add_text(byte),
            Part::Tag(Some(quote)) => {
                self.add_to_tag(byte);
                if byte == quote {
                    self.part = Part::Tag(None);
                }
            }
            Part::Tag(None) if byte == b'>' => {
                self.part = Part::Text;
                self.end_tag();
            }
            Part::Tag(None) => {
                self.add_to_tag(byte);
                self.last = [0; 2];
                match &self.tag[..] {
                    b"![CDATA[" => self.part = Part::Raw,
                    b"!--" => self.part = Part::Comment,
                    _ if matches!(byte, b'"' | b'\'') => self.part = Part::Tag(Some(byte)),
                    _ => {}
                }
            }
            Part::Raw | Part::Comment => {
                let raw = self.part == Part::Raw;
                let end = if raw { *b"]]" } else { *b"--" };
                if raw {
                    self.add_text(byte);
                }
                if byte == b'>' && self.last == end {
                    if raw && self.field.is_some() {
                        // The three bytes of the end are not part of it.
                        self.text.truncate(self.text.len().saturating_sub(3));
                    }
                    self.part = Part::Text;
                }
                self.last = [self.last[1], byte];
            }
        }
    }

    fn add_text(&mut self, byte: u8) {
        if self.field.is_some() && self.text.len() < MAX_TEXT {
            self.text.push(byte);
        }
    }

    fn add_to_tag(&mut self, byte: u8) {
        if self.tag.len() < MAX_TEXT {
            self.tag.push(byte);
        }
    }

    fn end_tag(&mut self) {
        let tag = String::from_utf8_lossy(&self.tag).into_owned();
        let name = tag.split([' ', '\t', '\r', '\n']).next().unwrap_or_default();
        match name.trim_end_matches('/') {
            "item" => self.episode = Some(Entry::default()),
            "/item" => {
                self.field = None;
                let episode = self.episode.take();
                // Announcements have no sound.
                self.entries.extend(episode.filter(|episode| !episode.address.is_empty()));
            }
            "enclosure" => {
                if let Some(episode) = &mut self.episode
                    && let Some(address) = attribute(&tag, "url").map(|url| decode(url.trim()))
                    && Url::parse(&address).is_ok()
                {
                    episode.address = address;
                }
            }
            "title" => self.begin(Field::Title),
            "itunes:duration" => self.begin(Field::Duration),
            "pubDate" => self.begin(Field::Date),
            "/title" | "/itunes:duration" | "/pubDate" => self.end_field(),
            _ => {}
        }
    }

    fn begin(&mut self, field: Field) {
        self.field = self.episode.is_some().then_some(field);
        self.text.clear();
    }

    fn end_field(&mut self) {
        let (Some(field), Some(episode)) = (self.field.take(), &mut self.episode) else { return };
        let text = decode(&String::from_utf8_lossy(&self.text));
        match field {
            Field::Title => {
                let words: Vec<&str> = text.split_whitespace().collect();
                episode.name = words.join(" ");
            }
            Field::Duration => episode.seconds = duration(&text),
            Field::Date => episode.date = date(&text),
        }
    }
}

/// The value between quotation marks.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        rest = &rest[rest.find(name)?..];
        let is_name = rest[name.len()..].trim_start().strip_prefix('=');
        rest = &rest[name.len()..];
        let Some(value) = is_name.map(str::trim_start) else { continue };
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        return value[1..].split(quote).next();
    }
}

/// Replaces names of characters such as `&amp;`.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let name = rest[1..].split_once(';').map(|(name, _)| name);
        if let Some((name, c)) = name.and_then(|name| Some((name, character(name)?))) {
            out.push(c);
            rest = &rest[name.len() + 2..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn character(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "laquo" => '«',
        "raquo" => '»',
        "ndash" => '–',
        "mdash" => '—',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(digits) => u32::from_str_radix(digits, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)?
        }
    })
}

/// Seconds, minutes and seconds, or hours too.
fn duration(text: &str) -> Option<u32> {
    let add = |sum: u32, part: &str| {
        // Some write fractions of a second.
        let part = part.split('.').next()?.trim().parse().ok()?;
        sum.checked_mul(60)?.checked_add(part)
    };
    text.trim().split(':').try_fold(0, add).filter(|&seconds| seconds > 0)
}

/// Such as `Thu, 03 Aug 2023 10:00:00 GMT`; the day of the week may be missing.
fn date(text: &str) -> Option<Date> {
    let mut words = text.split_whitespace().skip_while(|word| word.ends_with(','));
    let day = words.next()?.parse().ok().filter(|day| (1..=31).contains(day))?;
    let name = words.next()?.get(..3)?.to_owned();
    let month = (1..).zip(MONTHS).find(|(_, month)| month.eq_ignore_ascii_case(&name))?.0;
    let year: u16 = words.next()?.parse().ok()?;
    Some(Date { year: if year < 100 { year + 2000 } else { year }, month, day })
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- a comment with <item> and "quotes -->
<rss><channel><title>The podcast</title>
<item>
  <title><![CDATA[Tom & "Jerry" <3]]></title><itunes:title>Another</itunes:title>
  <description><![CDATA[<title>no</title> ]] > ]]></description>
  <enclosure length="1" type="audio/mpeg" url="https://host/a.mp3?v=2&amp;x=%3E"/>
  <itunes:duration>116:56</itunes:duration>
  <pubDate>Thu, 03 Aug 2023 10:00:00 GMT</pubDate>
</item>
<item><title>Only a text</title></item>
<item><enclosure
   url='http://host/b.mp3' /><title>
   Кофе &#171;&#x41;&raquo; &amp;&unknown; &
   ещё</title><itunes:duration>1:02:03.5</itunes:duration><pubDate>soon</pubDate></item>
</channel></rss>"#;

    fn read(text: &str, piece: usize) -> Vec<Entry> {
        let mut feed = Feed::new();
        for data in text.as_bytes().chunks(piece) {
            feed.push(data);
        }
        feed.listing().entries
    }

    #[test]
    fn episodes_are_found() {
        let entries = read(RSS, 7);
        assert_eq!(entries, read(RSS, RSS.len()));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, r#"Tom & "Jerry" <3"#);
        assert_eq!(entries[0].address, "https://host/a.mp3?v=2&x=%3E");
        assert_eq!(entries[0].seconds, Some(116 * 60 + 56));
        let date = entries[0].date.map(|date| (date.day, date.month, date.year));
        assert_eq!(date, Some((3, 8, 2023)));
        assert_eq!(entries[1].name, "Кофе «A» &&unknown; & ещё");
        assert_eq!((entries[1].seconds, entries[1].date), (Some(3723), None));
    }

    #[test]
    fn the_rest_of_a_long_list_is_not_read() {
        let item = "<item><title>x</title><enclosure url='http://a/b'/></item>";
        let mut feed = Feed::new();
        assert!(!feed.push(item.repeat(MAX_EPISODES + 5).as_bytes()));
        assert_eq!(feed.listing().entries.len(), MAX_EPISODES);
    }

    #[test]
    fn damaged_lists_do_no_harm() {
        assert!(read("not a list <", 1).is_empty());
        assert!(read("<item><enclosure url=><enclosure url></item>", 1).is_empty());
        for end in 0..RSS.len() {
            let mut damaged = RSS.as_bytes().to_vec();
            damaged[end] = b'>';
            let mut feed = Feed::new();
            feed.push(&damaged);
            feed.push(&RSS.as_bytes()[..end]);
            assert!(feed.listing().entries.len() < 6);
        }
        let long = format!("<item><title>{}</title>", "x".repeat(9000));
        assert!(read(&long, 100).is_empty());
    }
}
