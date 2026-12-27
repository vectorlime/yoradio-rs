//! A folder of this computer that takes the place of the SD card.

use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
};

use yoradio_extras::{Files, Item, MAX_ITEMS};

/// `None` when there is no card.
#[derive(Clone)]
pub struct Card(pub Option<PathBuf>);

impl Card {
    /// `path` begins with a slash.
    fn place(&self, path: &str) -> Option<PathBuf> {
        Some(self.0.as_ref()?.join(path.trim_start_matches('/')))
    }

    pub fn open(&self, path: &str) -> Option<File> {
        let file = fs::File::open(self.place(path)?).ok()?;
        let length = file.metadata().ok()?.len();
        Some(File { file, length })
    }
}

impl Files for Card {
    fn list(&mut self, path: &str) -> Option<Vec<Item>> {
        let entries = fs::read_dir(self.place(path)?).ok()?.take(MAX_ITEMS);
        let item = |entry: fs::DirEntry| {
            let name = entry.file_name().into_string().ok()?;
            Some(Item { name, folder: entry.path().is_dir() })
        };
        Some(entries.filter_map(Result::ok).filter_map(item).collect())
    }

    fn read(&mut self, path: &str, max: usize) -> Option<Vec<u8>> {
        fs::read(self.place(path)?).ok().filter(|bytes| bytes.len() <= max)
    }
}

pub struct File {
    file: fs::File,
    length: u64,
}

impl yoradio_player::File for File {
    fn read(&mut self, buffer: &mut [u8]) -> Option<usize> {
        self.file.read(buffer).ok()
    }

    fn seek(&mut self, to: u64) -> bool {
        self.file.seek(SeekFrom::Start(to)).is_ok()
    }

    fn length(&self) -> u64 {
        self.length
    }
}
