//! Settings that survive a restart, in the NVS partition.

use alloc::{vec, vec::Vec};
use core::ffi::CStr;

use idf_sys::{ESP_ERR_NVS_NOT_FOUND, NVS_READWRITE, NvsHandle};

use log::error;
use yoradio_bluetooth::Speaker;
use yoradio_net::wifi::{self, Network};
use yoradio_ui::{
    alarm::Alarm,
    clock::Zone,
    l10n::{Language, Locale},
    skin::{ClockFace, Delay, Look, MeterStyle, Saver, Skin},
    sound::Gains,
};
use yoradio_weather::Place;

use crate::error::{Error, check};

/// The keys of Bluetooth speakers are there too, under names that start with `bt_cfg_key`.
pub const NAMESPACE: &CStr = c"yoradio-rs";
const STATION: &CStr = c"station";
const VOLUME: &CStr = c"volume";
const LANGUAGE: &CStr = c"language";
const ZONE: &CStr = c"zone";
const SKIN: &CStr = c"skin";
const CRT: &CStr = c"crt";
const CLOCK: &CStr = c"clock";
const METER: &CStr = c"meter";
const SAVER: &CStr = c"saver";
const DELAY: &CStr = c"saver-delay";
/// Whether all stations are equally loud.
const LEVELING: &CStr = c"leveling";
const EQUALIZER: &CStr = c"equalizer";
const ALARM: &CStr = c"alarm";
/// When the alarm was over or changed last.
const ALARM_OVER: &CStr = c"alarm-over";
/// Where the weather is shown for.
const PLACE: &CStr = c"place";
/// All networks in one value, so that a name never gets the password of another.
const NETWORKS: &CStr = c"networks";
/// The Bluetooth speaker.
const SPEAKER: &CStr = c"speaker";
const DEFAULT_VOLUME: u8 = 12;
/// A swipe changes the volume many times; the flash gets only the last value.
const SETTLE_MS: u64 = 2000;

struct Values {
    station: Option<u16>,
    volume: u8,
    locale: Locale,
    look: Look,
    gains: Gains,
    leveling: bool,
    alarm: Alarm,
    alarm_over: Option<u32>,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            station: None,
            volume: DEFAULT_VOLUME,
            locale: Locale::default(),
            look: Look::default(),
            gains: Gains::default(),
            leveling: true,
            alarm: Alarm::default(),
            alarm_over: None,
        }
    }
}

pub struct Settings {
    /// `None` when the partition is unusable: the radio works, but forgets.
    nvs: Option<NvsHandle>,
    values: Values,
    /// When the last change that is not saved yet was made.
    changed_at: Option<u64>,
}

/// A value that has never been saved is not an error.
fn stored<T>(call: &'static str, code: i32, value: T) -> Result<Option<T>, Error> {
    if code == ESP_ERR_NVS_NOT_FOUND {
        return Ok(None);
    }
    check(call, code).map(|()| Some(value))
}

/// Opens the partition. A damaged one is not erased: the networks and settings may
/// still be readable later.
fn open() -> Result<NvsHandle, Error> {
    // SAFETY: has no preconditions.
    check("nvs_flash_init", unsafe { idf_sys::nvs_flash_init() })?;
    let mut nvs: NvsHandle = 0;
    // SAFETY: the name is a C string, the handle is written during the call.
    check("nvs_open", unsafe { idf_sys::nvs_open(NAMESPACE.as_ptr(), NVS_READWRITE, &mut nvs) })?;
    Ok(nvs)
}

fn read_u8(nvs: NvsHandle, key: &CStr) -> Result<Option<u8>, Error> {
    let mut value = 0;
    // SAFETY: the handle is open, the value is written during the call.
    let code = unsafe { idf_sys::nvs_get_u8(nvs, key.as_ptr(), &mut value) };
    stored("nvs_get_u8", code, value)
}

fn read_u32(nvs: NvsHandle, key: &CStr) -> Result<Option<u32>, Error> {
    let mut value = 0;
    // SAFETY: the handle is open, the value is written during the call.
    let code = unsafe { idf_sys::nvs_get_u32(nvs, key.as_ptr(), &mut value) };
    stored("nvs_get_u32", code, value)
}

fn read(nvs: NvsHandle) -> Result<Values, Error> {
    let mut station = 0;
    // SAFETY: the handle is open, the value is written during the call.
    let code = unsafe { idf_sys::nvs_get_u16(nvs, STATION.as_ptr(), &mut station) };
    Ok(Values {
        station: stored("nvs_get_u16", code, station)?,
        volume: read_u8(nvs, VOLUME)?.unwrap_or(DEFAULT_VOLUME),
        locale: Locale {
            language: read_u8(nvs, LANGUAGE)?.and_then(Language::from_code).unwrap_or_default(),
            zone: read_u8(nvs, ZONE)?.and_then(Zone::from_code).unwrap_or_default(),
        },
        look: Look {
            skin: read_u8(nvs, SKIN)?.and_then(Skin::from_code).unwrap_or_default(),
            crt: read_u8(nvs, CRT)?.is_some_and(|crt| crt != 0),
            clock: read_u8(nvs, CLOCK)?.and_then(ClockFace::from_code).unwrap_or_default(),
            meter: read_u8(nvs, METER)?.and_then(MeterStyle::from_code).unwrap_or_default(),
            saver: read_u8(nvs, SAVER)?.and_then(Saver::from_code).unwrap_or_default(),
            delay: read_u8(nvs, DELAY)?.and_then(Delay::from_code).unwrap_or_default(),
        },
        gains: read_u32(nvs, EQUALIZER)?.and_then(Gains::from_code).unwrap_or_default(),
        leveling: read_u8(nvs, LEVELING)?.is_none_or(|on| on != 0),
        alarm: read_u32(nvs, ALARM)?.and_then(Alarm::from_code).unwrap_or_default(),
        alarm_over: read_u32(nvs, ALARM_OVER)?,
    })
}

fn read_networks(nvs: NvsHandle) -> Result<Vec<Network>, Error> {
    let text = read_text(nvs, NETWORKS, wifi::MAX_TEXT)?;
    Ok(text.and_then(|text| wifi::parse(&text)).unwrap_or_default())
}

/// Texts are stored as bytes; `max` is the longest one.
fn read_text(nvs: NvsHandle, key: &CStr, max: usize) -> Result<Option<Vec<u8>>, Error> {
    let mut text = vec![0u8; max];
    let mut length = text.len();
    // SAFETY: the handle is open; the buffer has the given size, which is replaced by that of
    // the value.
    let code =
        unsafe { idf_sys::nvs_get_blob(nvs, key.as_ptr(), text.as_mut_ptr().cast(), &mut length) };
    let length = stored("nvs_get_blob", code, length)?;
    Ok(length.map(|length| {
        text.truncate(length);
        text
    }))
}

fn write_text(nvs: NvsHandle, key: &CStr, text: &[u8]) -> Result<(), Error> {
    // SAFETY: the handle is open, the text is only read during the call.
    check("nvs_set_blob", unsafe {
        idf_sys::nvs_set_blob(nvs, key.as_ptr(), text.as_ptr().cast(), text.len())
    })?;
    // SAFETY: the handle is open.
    check("nvs_commit", unsafe { idf_sys::nvs_commit(nvs) })
}

fn write_u8(nvs: NvsHandle, key: &CStr, value: u8) -> Result<(), Error> {
    // SAFETY: the handle is open and the key is a C string.
    check("nvs_set_u8", unsafe { idf_sys::nvs_set_u8(nvs, key.as_ptr(), value) })
}

fn write_u32(nvs: NvsHandle, key: &CStr, value: u32) -> Result<(), Error> {
    // SAFETY: the handle is open and the key is a C string.
    check("nvs_set_u32", unsafe { idf_sys::nvs_set_u32(nvs, key.as_ptr(), value) })
}

fn write(nvs: NvsHandle, values: &Values) -> Result<(), Error> {
    if let Some(station) = values.station {
        // SAFETY: the handle is open and the key is a C string.
        check("nvs_set_u16", unsafe { idf_sys::nvs_set_u16(nvs, STATION.as_ptr(), station) })?;
    } else {
        // SAFETY: the handle is open and the key is a C string.
        let code = unsafe { idf_sys::nvs_erase_key(nvs, STATION.as_ptr()) };
        stored("nvs_erase_key", code, ())?;
    }
    write_u8(nvs, VOLUME, values.volume)?;
    write_u8(nvs, LANGUAGE, values.locale.language.code())?;
    write_u8(nvs, ZONE, values.locale.zone.code())?;
    write_u8(nvs, SKIN, values.look.skin.code())?;
    write_u8(nvs, CRT, u8::from(values.look.crt))?;
    write_u8(nvs, CLOCK, values.look.clock.code())?;
    write_u8(nvs, METER, values.look.meter.code())?;
    write_u8(nvs, SAVER, values.look.saver.code())?;
    write_u8(nvs, DELAY, values.look.delay.code())?;
    write_u32(nvs, EQUALIZER, values.gains.code())?;
    write_u8(nvs, LEVELING, u8::from(values.leveling))?;
    write_u32(nvs, ALARM, values.alarm.code())?;
    if let Some(over) = values.alarm_over {
        write_u32(nvs, ALARM_OVER, over)?;
    }
    // SAFETY: the handle is open.
    check("nvs_commit", unsafe { idf_sys::nvs_commit(nvs) })
}

impl Settings {
    pub fn load() -> Self {
        let (nvs, values) = match open().and_then(|nvs| Ok((nvs, read(nvs)?))) {
            Ok((nvs, values)) => (Some(nvs), values),
            Err(error) => {
                error!("settings will not be saved: {error}");
                (None, Values::default())
            }
        };
        Self { nvs, values, changed_at: None }
    }

    /// The saved Wi-Fi networks.
    pub fn networks(&self) -> Vec<Network> {
        self.nvs.map_or(Ok(Vec::new()), read_networks).unwrap_or_else(|error| {
            error!("Wi-Fi networks not read: {error}");
            Vec::new()
        })
    }

    pub fn save_networks(&self, networks: &[Network]) -> Result<(), Error> {
        write_text(self.nvs.ok_or(Error::NoSettings)?, NETWORKS, wifi::text(networks).as_bytes())
    }

    pub fn place(&self) -> Option<Place> {
        let text = read_text(self.nvs?, PLACE, yoradio_weather::MAX_TEXT);
        let text = text.unwrap_or_else(|error| {
            error!("place not read: {error}");
            None
        })?;
        Place::parse(&text)
    }

    /// Without a place nothing is stored but an empty text.
    pub fn save_place(&self, place: Option<&Place>) -> Result<(), Error> {
        let text = place.map(Place::text).unwrap_or_default();
        write_text(self.nvs.ok_or(Error::NoSettings)?, PLACE, text.as_bytes())
    }

    /// The Bluetooth speaker to connect to.
    pub fn speaker(&self) -> Option<Speaker> {
        let text = read_text(self.nvs?, SPEAKER, yoradio_bluetooth::MAX_TEXT);
        let text = text.unwrap_or_else(|error| {
            error!("speaker not read: {error}");
            None
        })?;
        Speaker::parse(&text)
    }

    /// Without a speaker nothing is stored but an empty text.
    pub fn save_speaker(&self, speaker: Option<&Speaker>) -> Result<(), Error> {
        let text = speaker.map(Speaker::text).unwrap_or_default();
        write_text(self.nvs.ok_or(Error::NoSettings)?, SPEAKER, &text)
    }

    /// The station of the last run; 1 is the first one.
    pub const fn station(&self) -> Option<u16> {
        self.values.station
    }

    pub const fn volume(&self) -> u8 {
        self.values.volume
    }

    pub const fn locale(&self) -> Locale {
        self.values.locale
    }

    pub const fn look(&self) -> Look {
        self.values.look
    }

    pub const fn alarm(&self) -> Alarm {
        self.values.alarm
    }

    pub const fn set_alarm(&mut self, alarm: Alarm, now: u64) {
        self.values.alarm = alarm;
        self.changed_at = Some(now);
    }

    /// In seconds since 1970.
    pub const fn alarm_over(&self) -> Option<u32> {
        self.values.alarm_over
    }

    pub const fn set_alarm_over(&mut self, utc: Option<u32>, now: u64) {
        self.values.alarm_over = utc;
        self.changed_at = Some(now);
    }

    pub const fn gains(&self) -> Gains {
        self.values.gains
    }

    pub const fn set_gains(&mut self, gains: Gains, now: u64) {
        self.values.gains = gains;
        self.changed_at = Some(now);
    }

    pub const fn leveling(&self) -> bool {
        self.values.leveling
    }

    pub const fn set_leveling(&mut self, on: bool, now: u64) {
        self.values.leveling = on;
        self.changed_at = Some(now);
    }

    /// `None` when it is not in the list any more.
    pub const fn set_station(&mut self, station: Option<u16>, now: u64) {
        self.values.station = station;
        self.changed_at = Some(now);
    }

    pub const fn set_volume(&mut self, volume: u8, now: u64) {
        self.values.volume = volume;
        self.changed_at = Some(now);
    }

    pub const fn set_locale(&mut self, locale: Locale, now: u64) {
        self.values.locale = locale;
        self.changed_at = Some(now);
    }

    pub const fn set_look(&mut self, look: Look, now: u64) {
        self.values.look = look;
        self.changed_at = Some(now);
    }

    /// Writes the changes once they are a moment old. NVS skips values that are the same.
    pub fn save_when_settled(&mut self, now: u64) {
        if self.changed_at.is_none_or(|at| now.saturating_sub(at) < SETTLE_MS) {
            return;
        }
        self.changed_at = None;
        if let Some(nvs) = self.nvs
            && let Err(error) = write(nvs, &self.values)
        {
            error!("settings not saved: {error}");
        }
    }
}
