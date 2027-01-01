//! The lists of the user on the SPIFFS partition: stations, podcasts, places in files, and the
//! loudness of the stations.

use alloc::{borrow::Cow, string::String, vec, vec::Vec};
use core::ffi::CStr;

use idf_sys::{ESP_PARTITION_SUBTYPE_DATA_SPIFFS, ESP_PARTITION_TYPE_DATA, EspVfsSpiffsConf};
use log::{info, warn};

use crate::error::{Error, check};

const PARTITION: &CStr = c"spiffs";

/// A text file.
pub struct Document {
    path: &'static CStr,
    /// The new text until it is complete; it gets the other name then.
    new: &'static CStr,
}

pub const STATIONS: Document =
    Document { path: c"/spiffs/data/playlist.csv", new: c"/spiffs/data/playlist.new" };
pub const PODCASTS: Document =
    Document { path: c"/spiffs/data/podcasts.csv", new: c"/spiffs/data/podcasts.new" };
/// How much was heard of the files.
pub const PLACES: Document =
    Document { path: c"/spiffs/data/places.csv", new: c"/spiffs/data/places.new" };
/// How loud the stations are.
pub const LOUDNESS: Document =
    Document { path: c"/spiffs/data/loudness.csv", new: c"/spiffs/data/loudness.new" };

const CHUNK: u32 = 512;
/// Of the flash.
const BLOCK: usize = 4096;

/// Mounts the partition; without it the files are simply missing. Returns whether that worked.
pub fn mount() -> bool {
    register(false)
}

/// Prepares the partition of a new board when `mount` has failed. Takes a while. One that holds
/// anything, even damaged, stays as it is.
pub fn prepare_blank() {
    if is_blank() {
        info!("preparing the file system");
        if register(true) {
            info!("the file system is ready");
        }
    }
}

/// Whether nothing was ever written to the partition: erased flash reads as ones.
fn is_blank() -> bool {
    // SAFETY: the name is a C string; the result is null or valid as long as the firmware runs.
    let partition = unsafe {
        idf_sys::esp_partition_find_first(
            ESP_PARTITION_TYPE_DATA,
            ESP_PARTITION_SUBTYPE_DATA_SPIFFS,
            PARTITION.as_ptr(),
        )
    };
    if partition.is_null() {
        return false;
    }
    // SAFETY: not null, see above.
    let size = unsafe { (*partition).size } as usize;
    let mut chunk = vec![0u8; BLOCK];
    (0..size).step_by(BLOCK).all(|offset| {
        let part = &mut chunk[..BLOCK.min(size - offset)];
        // SAFETY: the partition is valid and the buffer has the given size.
        let code = unsafe {
            idf_sys::esp_partition_read(partition, offset, part.as_mut_ptr().cast(), part.len())
        };
        code == idf_sys::ESP_OK && part.iter().all(|&byte| byte == 0xFF)
    })
}

/// Returns whether the partition is mounted; `format` erases one without a file system.
fn register(format: bool) -> bool {
    let config = EspVfsSpiffsConf {
        base_path: c"/spiffs".as_ptr(),
        partition_label: PARTITION.as_ptr(),
        max_files: 4,
        format_if_mount_failed: format,
    };
    // SAFETY: the strings are constants, the structure is only read during the call.
    let mounted =
        check("esp_vfs_spiffs_register", unsafe { idf_sys::esp_vfs_spiffs_register(&config) });
    if let Err(error) = mounted {
        warn!("no file system: {error}");
        return false;
    }
    true
}

impl Document {
    pub fn name(&self) -> Cow<'static, str> {
        self.path.to_string_lossy()
    }

    /// `None` when it was never saved.
    pub fn load(&self) -> Option<String> {
        // Only the new one is there when the power failed while the text was being replaced.
        let bytes = read(self.path).or_else(|| read(self.new))?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// At any moment one of the two files is complete, and the new one only counts without the
    /// other.
    pub fn save(&self, text: &str) -> Result<(), Error> {
        // After an interruption the new one may be the only one: it must not be overwritten.
        let ready = exists(self.path) || !exists(self.new) || rename(self.new, self.path);
        let saved = ready
            && write(self.new, text.as_bytes())
            && delete(self.path)
            && rename(self.new, self.path);
        if saved { Ok(()) } else { Err(Error::NotSaved) }
    }
}

fn rename(from: &CStr, to: &CStr) -> bool {
    // SAFETY: both arguments are C strings.
    unsafe { idf_sys::rename(from.as_ptr(), to.as_ptr()) == 0 }
}

fn exists(path: &CStr) -> bool {
    // SAFETY: both arguments are C strings.
    let file = unsafe { idf_sys::fopen(path.as_ptr(), c"rb".as_ptr()) };
    if file.is_null() {
        return false;
    }
    // SAFETY: the file is open and not used any more; nothing was written.
    unsafe { idf_sys::fclose(file) };
    true
}

/// Returns whether the file is gone; it need not have been there.
fn delete(path: &CStr) -> bool {
    // SAFETY: the argument is a C string.
    unsafe { idf_sys::remove(path.as_ptr()) == 0 || !exists(path) }
}

fn write(path: &CStr, bytes: &[u8]) -> bool {
    // SAFETY: both arguments are C strings.
    let file = unsafe { idf_sys::fopen(path.as_ptr(), c"wb".as_ptr()) };
    if file.is_null() {
        return false;
    }
    // SAFETY: the file is open and the buffer has the given size.
    let count = unsafe { idf_sys::fwrite(bytes.as_ptr().cast(), 1, bytes.len() as u32, file) };
    // SAFETY: the file is open and not used any more. Writes the rest, which may fail too.
    let closed = unsafe { idf_sys::fclose(file) } == 0;
    closed && count as usize == bytes.len()
}

/// The whole file; `None` when it does not exist or cannot be read.
fn read(path: &CStr) -> Option<Vec<u8>> {
    // SAFETY: both arguments are C strings.
    let file = unsafe { idf_sys::fopen(path.as_ptr(), c"rb".as_ptr()) };
    if file.is_null() {
        return None;
    }
    let (mut bytes, mut chunk) = (Vec::new(), [0u8; CHUNK as usize]);
    loop {
        // SAFETY: the file is open and the buffer has the given size.
        let count = unsafe { idf_sys::fread(chunk.as_mut_ptr().cast(), 1, CHUNK, file) };
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..count as usize]);
    }
    // SAFETY: the file is open.
    let failed = unsafe { idf_sys::ferror(file) } != 0;
    // SAFETY: the file is open and not used any more; it was only read, so nothing can get lost.
    unsafe { idf_sys::fclose(file) };
    (!failed).then_some(bytes)
}
