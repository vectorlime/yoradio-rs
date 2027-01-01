//! How loud the stations were the last time, so that the next time begins with the right volume.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

use yoradio_ui::playlist::Station;

/// Smaller changes, in decibels, are not worth writing to the flash.
const CHANGE: u8 = 3;

/// The addresses of the stations with their loudness in LUFS.
#[derive(Default)]
pub struct Known(Vec<(String, i8)>);

impl Known {
    /// Reads `address<TAB>loudness` lines; others are skipped.
    pub fn parse(text: &str) -> Self {
        let line = |line: &str| {
            let (url, loudness) = line.split_once('\t')?;
            Some((url.to_owned(), loudness.trim().parse().ok()?))
        };
        Self(text.lines().filter_map(line).collect())
    }

    /// The text `parse` reads.
    pub fn text(&self) -> String {
        self.0.iter().map(|(url, loudness)| format!("{url}\t{loudness}\n")).collect()
    }

    pub fn get(&self, url: &str) -> Option<i8> {
        self.0.iter().find(|(known, _)| known == url).map(|&(_, loudness)| loudness)
    }

    /// Returns whether there is something new to save. Forgets what is not in the list any more.
    pub fn learn(&mut self, url: &str, loudness: i8, stations: &[Station]) -> bool {
        let is_listed = |url: &str| stations.iter().any(|station| station.url == url);
        if self.get(url).is_some_and(|old| old.abs_diff(loudness) < CHANGE) || !is_listed(url) {
            return false;
        }
        self.0.retain(|(known, _)| known != url && is_listed(known));
        self.0.push((url.to_owned(), loudness));
        true
    }
}

#[cfg(test)]
mod tests {
    use yoradio_ui::playlist;

    use super::*;

    #[test]
    fn only_real_changes_are_saved() {
        let stations = playlist::parse("A\thttp://a/\t0\nB\thttp://b/\t0\n");
        let mut known = Known::parse("http://a/\t-20\nhttp://gone/\t-9\nhttp://b/\tloud\n\n");
        assert_eq!(known.get("http://a/"), Some(-20));
        assert_eq!(known.get("http://b/"), None);
        assert!(!known.learn("http://a/", -18, &stations));
        assert!(!known.learn("http://other/", -18, &stations));
        assert!(known.learn("http://b/", -10, &stations));
        assert!(known.learn("http://a/", -17, &stations));
        assert_eq!(known.text(), "http://b/\t-10\nhttp://a/\t-17\n");
        assert_eq!(Known::parse(&known.text()).text(), known.text());
    }
}
