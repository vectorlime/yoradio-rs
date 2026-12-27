//! The folders of the card.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};
use core::cmp::Ordering;

use yoradio_ui::library::{Entry, Listing};

/// What the player understands.
const SOUND: [&str; 10] = ["mp3", "aac", "flac", "ogg", "oga", "opus", "m4a", "m4b", "mp4", "wav"];
const PICTURES: [&str; 3] = ["jpg", "jpeg", "png"];
/// Names of the picture that belongs to the whole folder, the best first.
const COVERS: [&str; 4] = ["cover", "folder", "front", "album"];
/// The interface keeps all of them in memory.
pub const MAX_ITEMS: usize = 1000;

/// Something in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub folder: bool,
}

/// The files on the card. Paths begin with a slash.
pub trait Files {
    /// At most `MAX_ITEMS`; `None` when there is no card or no such folder.
    fn list(&mut self, path: &str) -> Option<Vec<Item>>;
    /// The whole file unless it has more than `max` bytes.
    fn read(&mut self, path: &str, max: usize) -> Option<Vec<u8>>;
}

/// `address` is that of the folder.
pub fn listing(address: &str, items: Vec<Item>) -> Listing {
    let place = |name: &str| format!("{}/{name}", address.trim_end_matches('/'));
    let mut listing = Listing::default();
    let mut best = None;
    for Item { name, folder } in items {
        // The systems of computers hide their own files this way.
        if name.starts_with(['.', '$']) || name == "System Volume Information" {
            continue;
        }
        let address = place(&name);
        if folder {
            listing.entries.push(Entry { name, address, folder, ..Entry::default() });
            continue;
        }
        let Some((stem, extension)) = name.rsplit_once('.') else { continue };
        let is = |known: &&str| known.eq_ignore_ascii_case(extension);
        if SOUND.iter().any(is) {
            let name = stem.to_owned();
            listing.entries.push(Entry { name, address, ..Entry::default() });
        } else if PICTURES.iter().any(is) {
            let place = COVERS.iter().position(|known| known.eq_ignore_ascii_case(stem));
            let rank = (place.unwrap_or(COVERS.len()), name);
            if best.as_ref().is_none_or(|best| rank < *best) {
                best = Some(rank);
                listing.picture = address;
            }
        }
    }
    listing.entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| order(&a.name, &b.name)));
    listing
}

/// The way people sort: `2` stands before `10`.
fn order(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a, b);
    while let (Some(first), Some(second)) = (left.chars().next(), right.chars().next()) {
        let ordering = if first.is_ascii_digit() && second.is_ascii_digit() {
            let (one, two) = (number(&mut left), number(&mut right));
            one.len().cmp(&two.len()).then_with(|| one.cmp(two))
        } else {
            left = &left[first.len_utf8()..];
            right = &right[second.len_utf8()..];
            first.to_lowercase().cmp(second.to_lowercase())
        };
        if ordering.is_ne() {
            return ordering;
        }
    }
    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

/// Takes the digits at the beginning; returns them without zeros in front.
fn number<'a>(text: &mut &'a str) -> &'a str {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    *text = rest;
    digits.trim_start_matches('0')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_sorted_and_filtered() {
        let file = |name: &str| Item { name: name.to_owned(), folder: false };
        let folder = |name: &str| Item { name: name.to_owned(), folder: true };
        let items = [
            file("10.mp3"),
            file("2.MP3"),
            file("a 01b.flac"),
            file("A 1a.flac"),
            folder("z"),
            folder("Книги"),
            folder(".Trashes"),
            folder("System Volume Information"),
            file("._2.mp3"),
            file("scan.png"),
            file("Folder.jpg"),
            file("notes.txt"),
            file("mp3"),
        ];
        let listing = listing("card:/", items.into());
        let names: Vec<_> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["z", "Книги", "2", "10", "A 1a", "a 01b"]);
        assert_eq!(listing.entries[2].address, "card:/2.MP3");
        assert_eq!(listing.picture, "card:/Folder.jpg");
        let inner = super::listing("card:/z", [file("x.wav")].into());
        assert_eq!(inner.entries[0].address, "card:/z/x.wav");
        assert_eq!(inner.picture, "");
    }

    #[test]
    fn numbers_count_as_a_whole() {
        assert_eq!(order("x99999999999999999999", "x100000000000000000000"), Ordering::Less);
        assert_eq!(order("7", "007"), Ordering::Greater);
        assert_eq!(order("a", "a1"), Ordering::Less);
    }
}
