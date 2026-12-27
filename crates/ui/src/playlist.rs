//! The station list: one station per line, `name<TAB>url<TAB>volume correction`, then
//! `<TAB>*` for a favorite and another `<TAB>` with the address of the logo.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Station {
    pub name: String,
    pub url: String,
    pub volume_correction: i8,
    pub favorite: bool,
    /// The address of the picture, or empty.
    pub logo: String,
}

/// The list a new radio starts with.
pub const DEFAULT: &str = include_str!("../assets/playlist.csv");

const FAVORITE: &str = "*";

/// Lines without a name or an address are skipped.
pub fn parse(text: &str) -> Vec<Station> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<Station> {
    let mut fields = line.split('\t').map(str::trim);
    let (name, url) = (fields.next()?, fields.next()?);
    if name.is_empty() || url.is_empty() {
        return None;
    }
    let volume_correction = fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let favorite = fields.next() == Some(FAVORITE);
    let logo = fields.next().unwrap_or_default().to_owned();
    Some(Station { name: name.to_owned(), url: url.to_owned(), volume_correction, favorite, logo })
}

/// The text `parse` reads.
pub fn text(stations: &[Station]) -> String {
    let line = |station: &Station| {
        let Station { name, url, volume_correction, favorite, logo } = station;
        let mark = if *favorite { FAVORITE } else { "" };
        format!("{name}\t{url}\t{volume_correction}\t{mark}\t{logo}\n")
    };
    stations.iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_playlist_is_complete() {
        let stations = parse(DEFAULT);
        assert_eq!(stations.len(), DEFAULT.lines().filter(|l| !l.trim().is_empty()).count());
        assert_eq!(stations[1].name, "Brian FM");
    }

    #[test]
    fn what_is_written_can_be_read() {
        let mut stations = parse("One\thttp://one\t-5\nTwo\thttp://two\t0\n");
        stations[1].favorite = true;
        stations[0].logo = "http://one/logo.png".to_owned();
        assert_eq!(parse(&text(&stations)), stations);
    }

    #[test]
    fn broken_lines_are_skipped() {
        let stations =
            parse("One\thttp://one\t-5\r\n\nno address\n\thttp://x\t0\nTwo\thttp://two\n");
        assert_eq!(stations.len(), 2);
        assert_eq!(stations[0].volume_correction, -5);
        assert_eq!(stations[1].volume_correction, 0);
    }
}
