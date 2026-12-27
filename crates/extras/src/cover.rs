//! Finds the album cover of a song in the catalogue of Apple.

use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;

use serde::Deserialize;

/// The largest answer that makes sense, in bytes.
pub const MAX_ANSWER: usize = 32 * 1024;
/// The first results may be other songs.
const RESULTS: u8 = 5;
/// Of the search words, in bytes. Longer titles are advertisements.
const MAX_WORDS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub artist: String,
    pub title: String,
}

impl Song {
    /// The address that searches for it; `None` when this is not a song.
    pub fn address(&self) -> Option<String> {
        let (artist, title) = (plain(&self.artist), plain(&self.title));
        let words = format!("{artist} {title}");
        if letters(&artist).is_empty() || letters(&title).is_empty() || words.len() > MAX_WORDS {
            return None;
        }
        let mut address = format!(
            "https://itunes.apple.com/search?media=music&entity=song&limit={RESULTS}&term="
        );
        for byte in words.bytes() {
            if byte.is_ascii_alphanumeric() {
                address.push(char::from(byte));
            } else {
                // Writing into a `String` cannot fail.
                write!(address, "%{byte:02X}").ok()?;
            }
        }
        Some(address)
    }

    /// The address of the cover in the answer of the catalogue.
    pub fn cover(&self, answer: &[u8]) -> Option<String> {
        let Answer { results } = serde_json::from_slice(answer).ok()?;
        let (artist, title) = (letters(&plain(&self.artist)), letters(&plain(&self.title)));
        let same = |a: &str, b: &str| {
            let (a, b) = (letters(&plain(a)), b);
            !a.is_empty() && (a.contains(b) || b.contains(&a))
        };
        // The catalogue writes some names in other letters, so one of the two may differ.
        let matches = |r: &&Found| same(&r.track_name, &title) || same(&r.artist_name, &artist);
        let both = |r: &&Found| same(&r.track_name, &title) && same(&r.artist_name, &artist);
        let found = results.iter().find(both).or_else(|| results.iter().find(matches))?;
        // The catalogue makes every size that is in the address.
        let (start, _) = found.artwork_url100.rsplit_once('/')?;
        Some(format!("{start}/480x480bb.jpg"))
    }
}

#[derive(Deserialize)]
struct Answer {
    results: Vec<Found>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Found {
    artist_name: String,
    track_name: String,
    artwork_url100: String,
}

/// Without additions like "(Remastered 2009)".
fn plain(text: &str) -> String {
    let mut depth = 0u32;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    String::from(out.trim())
}

/// What two spellings of a name have in common.
fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(artist: &str, title: &str) -> Song {
        Song { artist: artist.into(), title: title.into() }
    }

    const ANSWER: &str = r#"{"resultCount":3,"results":[
        {"artistName":"Kids","trackName":"Songs","artworkUrl100":"https://a/1.jpg/100x100bb.jpg"},
        {"artistName":"Kino","trackName":"Группа крови","artworkUrl100":"https://a/2.jpg/100x100bb.jpg"},
        {"kind":"other"}]}"#;

    #[test]
    fn songs_are_searched_without_additions() {
        let address = song("Sigur Rós", "Hoppípolla (Live) [2005]").address();
        assert!(address.is_some_and(|a| a.ends_with("term=Sigur%20R%C3%B3s%20Hopp%C3%ADpolla")));
        for (artist, title) in [("Radio 1", ""), ("", "News"), ("A", "(B)"), ("-", "...")] {
            assert_eq!(song(artist, title).address(), None);
        }
        assert_eq!(song("A", &"b".repeat(MAX_WORDS)).address(), None);
    }

    #[test]
    fn a_cover_must_belong_to_the_song() {
        let cover = |artist, title| song(artist, title).cover(ANSWER.as_bytes());
        assert_eq!(cover("Кино", "Группа крови").as_deref(), Some("https://a/2.jpg/480x480bb.jpg"));
        assert_eq!(cover("KIDS", "Another").as_deref(), Some("https://a/1.jpg/480x480bb.jpg"));
        assert_eq!(cover("Tarkan", "Şımarık"), None);
        assert_eq!(song("A", "B").cover(b"not json"), None);
    }
}
