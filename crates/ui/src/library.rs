//! What there is to hear besides the stations: podcasts and the files on the card.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

use crate::screens::player::Date;

/// The top folder of the card. Files on it have `CARD` in front of their paths.
pub const CARD: &str = "card:/";
/// From this length on, in seconds, a file is worth going on with later.
const LONG: u32 = 10 * 60;
/// Goes on a bit earlier than it stopped, in seconds.
const REPEATED: u32 = 3;
/// What is remembered at the same time.
const MAX_PLACES: usize = 200;

/// A podcast the user has chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Podcast {
    pub name: String,
    /// The address of the list of its episodes.
    pub feed: String,
    /// The address of its picture, or empty.
    pub picture: String,
}

/// Reads what `podcasts_text` has written.
pub fn parse_podcasts(text: &str) -> Vec<Podcast> {
    let podcast = |line: &str| {
        let mut fields = line.split('\t').map(ToOwned::to_owned);
        let (name, feed) = (fields.next()?, fields.next()?);
        let picture = fields.next().unwrap_or_default();
        (!name.is_empty() && !feed.is_empty()).then_some(Podcast { name, feed, picture })
    };
    text.lines().filter_map(podcast).collect()
}

/// One podcast per line, the fields separated by tabs.
pub fn podcasts_text(podcasts: &[Podcast]) -> String {
    let line = |podcast: &Podcast| {
        let Podcast { name, feed, picture } = podcast;
        format!("{name}\t{feed}\t{picture}\n")
    };
    podcasts.iter().map(line).collect()
}

/// A line of a list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// Of the file, the folder or the list of episodes.
    pub address: String,
    /// Holds other entries.
    pub folder: bool,
    /// The address of a picture, or empty.
    pub picture: String,
    pub date: Option<Date>,
    pub seconds: Option<u32>,
}

/// What is in a folder or a podcast.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    /// The address of the picture that belongs to all of them, or empty.
    pub picture: String,
}

/// How much of a file was heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Seconds from the beginning.
    Until(u32),
    All,
}

/// Remembers where the files were stopped, and the last one of every folder.
#[derive(Default)]
pub struct Places(Vec<Place>);

#[derive(Debug, PartialEq, Eq)]
struct Place {
    address: String,
    what: What,
}

#[derive(Debug, PartialEq, Eq)]
enum What {
    File(Heard),
    /// The address of the file that was played last.
    Folder(String),
}

const ALL: &str = "*";

impl Places {
    /// Reads what `text` has written.
    pub fn parse(text: &str) -> Self {
        let place = |line: &str| {
            let (address, what) = line.split_once('\t')?;
            let what = if what == ALL {
                What::File(Heard::All)
            } else if let Ok(seconds) = what.parse() {
                What::File(Heard::Until(seconds))
            } else {
                What::Folder(what.to_owned())
            };
            Some(Place { address: address.to_owned(), what })
        };
        Self(text.lines().filter_map(place).collect())
    }

    pub fn text(&self) -> String {
        let line = |Place { address, what }: &Place| match what {
            What::File(Heard::All) => format!("{address}\t{ALL}\n"),
            What::File(Heard::Until(seconds)) => format!("{address}\t{seconds}\n"),
            What::Folder(last) => format!("{address}\t{last}\n"),
        };
        self.0.iter().map(line).collect()
    }

    pub fn heard(&self, address: &str) -> Option<Heard> {
        self.0.iter().find_map(|place| match place.what {
            What::File(heard) if place.address == address => Some(heard),
            _ => None,
        })
    }

    /// Where to go on, in seconds; one that was heard begins again.
    pub fn start(&self, address: &str) -> u32 {
        match self.heard(address) {
            Some(Heard::Until(seconds)) => seconds.saturating_sub(REPEATED),
            _ => 0,
        }
    }

    /// The file of the folder that was played last.
    pub fn last(&self, folder: &str) -> Option<&str> {
        self.0.iter().find_map(|place| match &place.what {
            What::Folder(last) if place.address == folder => Some(last.as_str()),
            _ => None,
        })
    }

    fn set(&mut self, address: &str, what: What) {
        // Tabs and line breaks separate the fields.
        if address.contains(char::is_control) {
            return;
        }
        self.0.retain(|place| place.address != address);
        if self.0.len() == MAX_PLACES {
            self.0.remove(0);
        }
        self.0.push(Place { address: address.to_owned(), what });
    }

    pub fn set_last(&mut self, folder: &str, file: &str) {
        if !file.contains(char::is_control) {
            self.set(folder, What::Folder(file.to_owned()));
        }
    }

    /// Only long files are remembered: nobody goes on in the middle of a song. Returns whether
    /// this is one.
    pub fn set_heard(&mut self, address: &str, heard: Heard, length: Option<u32>) -> bool {
        let is_long = length.is_none_or(|length| length >= LONG);
        if is_long {
            self.set(address, What::File(heard));
        }
        is_long
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn podcasts_are_stored_as_text() {
        let text = "Наука\thttps://a/feed\thttps://a/a.jpg\nB\thttps://b/\t\n";
        let podcasts = parse_podcasts(text);
        assert_eq!(podcasts.len(), 2);
        assert_eq!(podcasts_text(&podcasts), text);
        assert!(parse_podcasts("only a name\n\thttps://x\n").is_empty());
    }

    #[test]
    fn places_are_remembered() {
        let mut places = Places::default();
        places.set_heard("card:/book.m4b", Heard::Until(1000), Some(9000));
        assert!(!places.set_heard("card:/song.mp3", Heard::Until(100), Some(200)));
        places.set_heard("https://a/1.mp3", Heard::All, None);
        places.set_last("card:/", "card:/book.m4b");
        let places = Places::parse(&places.text());
        assert_eq!(places.start("card:/book.m4b"), 997);
        assert_eq!(places.heard("card:/song.mp3"), None);
        assert_eq!(places.heard("https://a/1.mp3"), Some(Heard::All));
        assert_eq!(places.start("https://a/1.mp3"), 0);
        assert_eq!(places.last("card:/"), Some("card:/book.m4b"));
    }

    #[test]
    fn the_oldest_place_is_forgotten() {
        let mut places = Places::default();
        for number in 0..=MAX_PLACES {
            places.set_heard(&format!("{number}"), Heard::Until(9), None);
        }
        assert_eq!(places.0.len(), MAX_PLACES);
        assert_eq!(places.heard("0"), None);
        assert_eq!(places.heard("1"), Some(Heard::Until(9)));
    }
}
