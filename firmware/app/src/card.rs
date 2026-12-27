//! The SD card. It is connected over SPI: the driver for its own bus hangs on this chip.
//!
//! The fetcher looks at the folders and mounts the card when it has to; the receiver plays the
//! files. Nothing is ever written to the card.

use alloc::{borrow::ToOwned, string::String, vec, vec::Vec};
use core::{
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use idf_sys::{
    DT_DIR, EspVfsFatMountConfig, GPIO_MODE_INPUT, GPIO_MODE_OUTPUT, GPIO_PULLUP_ENABLE,
    GpioConfig, O_RDONLY, SEEK_END, SEEK_SET, SPI_DMA_CH_AUTO, SPI2_HOST, SdmmcCard, SpiBusConfig,
};
use log::{info, warn};
use yoradio_extras::{Files, Item, MAX_ITEMS};
use yoradio_memory::{OutOfMemory, composed};
use yoradio_player::File as Track;

use crate::{
    board,
    error::{Error, check},
    task,
};

const ROOT: &str = "/card";
const C_ROOT: &CStr = c"/card";
const MAX_FILES: i32 = 4;
const UNUSED: i32 = -1;
/// The first mount after a restart sometimes fails.
const ATTEMPTS: u32 = 2;
const RETRY_MS: u32 = 50;

/// Whether files can be opened. Set back before the card is unmounted.
static MOUNTED: AtomicBool = AtomicBool::new(false);
/// Open files; the card stays mounted as long as there is one.
static USERS: AtomicU32 = AtomicU32::new(0);

/// Mounts the card. There is one of these, in the task that looks at the folders.
pub struct Card(*mut SdmmcCard);

impl Card {
    /// Does not look for a card yet.
    pub const fn new() -> Self {
        Self(ptr::null_mut())
    }

    /// Looks for a card, also when another one was there before.
    fn mount(&mut self) -> Result<(), Error> {
        self.unmount()?;
        let mut result = Ok(());
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                task::sleep_ms(RETRY_MS);
            }
            result = self.try_mount();
            if result.is_ok() {
                info!("card mounted");
                MOUNTED.store(true, Ordering::SeqCst);
                break;
            }
        }
        result
    }

    fn try_mount(&mut self) -> Result<(), Error> {
        release()?;
        let mut bus = SpiBusConfig::default();
        bus.__bindgen_anon_1.iocfg = [UNUSED; 9];
        // SAFETY: the numbers of the pins are valid in every variant of the union.
        let pins = unsafe { &mut bus.__bindgen_anon_1.iocfg };
        pins[..3].copy_from_slice(&[board::CARD_MOSI, board::CARD_MISO, board::CARD_CLK]);
        // SAFETY: the configuration is only read during the call; nothing else uses the bus.
        check("spi_bus_initialize", unsafe {
            idf_sys::spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO)
        })?;
        let config = EspVfsFatMountConfig {
            // The files of the user are never erased.
            format_if_mount_failed: false,
            max_files: MAX_FILES,
            // Notices that the card was taken out.
            disk_status_check_enable: true,
            ..Default::default()
        };
        // SAFETY: the bus is ready, the configuration is only read during the call, and the card
        // is written when it succeeds.
        let mounted = check("esp_vfs_fat_sdspi_mount", unsafe {
            idf_sys::yoradio_card_mount(
                C_ROOT.as_ptr(),
                SPI2_HOST,
                board::CARD_CS,
                board::CARD_KHZ,
                &config,
                &mut self.0,
            )
        });
        if mounted.is_err() {
            self.0 = ptr::null_mut();
            free_bus()?;
        }
        mounted
    }

    /// An error when a file on it is open.
    fn unmount(&mut self) -> Result<(), Error> {
        if self.0.is_null() {
            return Ok(());
        }
        // Whoever opens a file counts first and looks at this afterwards.
        MOUNTED.store(false, Ordering::SeqCst);
        if USERS.load(Ordering::SeqCst) > 0 {
            MOUNTED.store(true, Ordering::SeqCst);
            return Err(Error::CardInUse);
        }
        let card = core::mem::replace(&mut self.0, ptr::null_mut());
        // SAFETY: the card was mounted at this place and no file is open.
        let unmounted = check("esp_vfs_fat_sdcard_unmount", unsafe {
            idf_sys::esp_vfs_fat_sdcard_unmount(C_ROOT.as_ptr(), card)
        });
        // In any case, or the card could never be mounted again.
        free_bus()?;
        unmounted
    }
}

impl Files for Card {
    fn list(&mut self, path: &str) -> Option<Vec<Item>> {
        if let Some(items) = list(path) {
            return Some(items);
        }
        // There was no card, or it is another one now.
        if let Err(error) = self.mount() {
            warn!("card: {error}");
            return None;
        }
        list(path)
    }

    fn read(&mut self, path: &str, max: usize) -> Option<Vec<u8>> {
        let mut file = File::open(path).ok()??;
        let length = usize::try_from(file.length).ok().filter(|&length| length <= max)?;
        let mut bytes = vec![0; length];
        let mut filled = 0;
        while filled < length {
            filled += file.read(&mut bytes[filled..]).filter(|&count| count > 0)?;
        }
        Some(bytes)
    }
}

fn free_bus() -> Result<(), Error> {
    // SAFETY: `try_mount` has started the bus, and the card is not connected to it any more.
    check("spi_bus_free", unsafe { idf_sys::spi_bus_free(SPI2_HOST) })
}

/// A restart in the middle of a transfer leaves the card waiting, because its power stays on.
/// Clocks it until it has sent what it wanted to.
fn release() -> Result<(), Error> {
    let pins = |pins: &[i32]| pins.iter().fold(0, |mask, &pin| mask | 1u64 << pin);
    let outputs = [board::CARD_POWER, board::CARD_CS, board::CARD_CLK, board::CARD_MOSI];
    let inputs = [board::CARD_MISO, board::CARD_D1, board::CARD_D2];
    for (pins, mode) in [(pins(&outputs), GPIO_MODE_OUTPUT), (pins(&inputs), GPIO_MODE_INPUT)] {
        let config = GpioConfig {
            pin_bit_mask: pins,
            mode,
            pull_up_en: GPIO_PULLUP_ENABLE,
            ..Default::default()
        };
        // SAFETY: the configuration is complete and only read during the call.
        check("gpio_config", unsafe { idf_sys::gpio_config(&config) })?;
    }
    // Low turns the card on.
    level(board::CARD_POWER, 0)?;
    level(board::CARD_MOSI, 1)?;
    for (selected, bytes) in [(false, 10), (true, 1100), (false, 4)] {
        level(board::CARD_CS, u32::from(!selected))?;
        for _ in 0..bytes * 8 {
            level(board::CARD_CLK, 0)?;
            level(board::CARD_CLK, 1)?;
        }
    }
    level(board::CARD_CLK, 0)
}

fn level(pin: i32, level: u32) -> Result<(), Error> {
    // SAFETY: the pin belongs to the card.
    check("gpio_set_level", unsafe { idf_sys::gpio_set_level(pin, level) })
}

/// With a zero at its end.
fn full_path(path: &str) -> Result<String, OutOfMemory> {
    composed(format_args!("{ROOT}{path}\0"))
}

/// `None` when there is a zero in the middle.
fn c_path(path: &str) -> Option<&CStr> {
    CStr::from_bytes_with_nul(path.as_bytes()).ok()
}

/// Counts as a user of the card until it is dropped.
struct Use;

impl Use {
    /// `None` when there is no card.
    fn begin() -> Option<Self> {
        USERS.fetch_add(1, Ordering::SeqCst);
        // Dropping it takes the number back.
        let user = Self;
        MOUNTED.load(Ordering::SeqCst).then_some(user)
    }
}

impl Drop for Use {
    fn drop(&mut self) {
        USERS.fetch_sub(1, Ordering::SeqCst);
    }
}

fn list(path: &str) -> Option<Vec<Item>> {
    let user = Use::begin()?;
    let path = full_path(path.trim_end_matches('/')).ok()?;
    let path = c_path(&path)?;
    // SAFETY: the argument is a C string.
    let folder = unsafe { idf_sys::opendir(path.as_ptr()) };
    if folder.is_null() {
        return None;
    }
    let mut items = Vec::new();
    while items.len() < MAX_ITEMS {
        // SAFETY: the folder is open.
        let entry = unsafe { idf_sys::readdir(folder) };
        if entry.is_null() {
            break;
        }
        // SAFETY: not null, and valid until the next call with this folder.
        let (name, kind) = unsafe { (CStr::from_ptr((*entry).d_name.as_ptr()), (*entry).d_type) };
        if let Ok(name) = name.to_str() {
            items.push(Item { name: name.to_owned(), folder: i32::from(kind) == DT_DIR });
        }
    }
    // SAFETY: the folder is open and not used any more; it was only read.
    unsafe { idf_sys::closedir(folder) };
    drop(user);
    Some(items)
}

/// An open file on the card.
pub struct File {
    descriptor: i32,
    length: u64,
}

impl File {
    /// `None` when it is not there.
    pub fn open(path: &str) -> Result<Option<Self>, OutOfMemory> {
        let path = full_path(path)?;
        Ok(c_path(&path).and_then(Self::open_full))
    }

    fn open_full(path: &CStr) -> Option<Self> {
        let user = Use::begin()?;
        // SAFETY: the argument is a C string; reading needs no third one.
        let descriptor = unsafe { idf_sys::open(path.as_ptr(), O_RDONLY) };
        if descriptor < 0 {
            return None;
        }
        // The file counts itself from now on.
        core::mem::forget(user);
        let mut file = Self { descriptor, length: 0 };
        file.length = file.go(0, SEEK_END)?;
        file.go(0, SEEK_SET)?;
        Some(file)
    }

    /// Returns the new place.
    fn go(&mut self, to: i32, from: i32) -> Option<u64> {
        // SAFETY: the file is open.
        u64::try_from(unsafe { idf_sys::lseek(self.descriptor, to, from) }).ok()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: the file is open and not used any more; it was only read.
        unsafe { idf_sys::close(self.descriptor) };
        drop(Use);
    }
}

impl Track for File {
    fn read(&mut self, buffer: &mut [u8]) -> Option<usize> {
        // SAFETY: the file is open and the buffer has the given size.
        let count =
            unsafe { idf_sys::read(self.descriptor, buffer.as_mut_ptr().cast(), buffer.len()) };
        usize::try_from(count).ok()
    }

    fn seek(&mut self, to: u64) -> bool {
        i32::try_from(to).is_ok_and(|to| self.go(to, SEEK_SET).is_some())
    }

    fn length(&self) -> u64 {
        self.length
    }
}
