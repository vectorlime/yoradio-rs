//! Joins the known Wi-Fi networks and stays connected; without a connection it offers a network of
//! its own, where the web interface takes the names and passwords. Asks ESP-IDF for its state now and then
//! instead of handling events, so nothing is shared with the tasks of the network stack.

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};
use core::{iter, ptr};

use idf_sys::{
    ESP_ERR_WIFI_NOT_CONNECT, EspNetif, EspNetifIpInfo, WIFI_ALL_CHANNEL_SCAN, WIFI_AUTH_WPA2_PSK,
    WIFI_IF_AP, WIFI_IF_STA, WIFI_MODE_APSTA, WIFI_MODE_STA, WIFI_PS_NONE, WIFI_STORAGE_RAM,
    WifiApRecord, WifiConfig, WifiMode,
};
use log::{info, warn};
use yoradio_net::wifi::{Joiner, Network, Portal, Step};
use yoradio_ui::l10n::Setup;

use crate::error::{Error, check};

const UPDATE_MS: u64 = 1000;
const OWN_NAME: &str = "yoRadio";
/// The one ESP-IDF gives to the own network.
const OWN_ADDRESS: &str = "192.168.4.1";
const OWN_GUESTS: u8 = 4;
/// Without those that look alike.
const PASSWORD_CHARACTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
const PASSWORD_LENGTH: usize = 8;

/// What the display shows about the connection.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Link {
    pub address: Option<String>,
    pub signal_dbm: Option<i8>,
    /// How to reach the web interface without a connection.
    pub setup: Option<Setup>,
}

pub struct Wifi {
    interface: *mut EspNetif,
    networks: Vec<Network>,
    joiner: Joiner,
    portal: Portal,
    /// The own network is there.
    open: bool,
    /// For the own network, another one after each start.
    password: String,
    link: Link,
    next_update: u64,
}

impl Wifi {
    /// The settings partition must be open: the radio calibration is stored there.
    pub fn start(networks: Vec<Network>) -> Result<Self, Error> {
        if networks.is_empty() {
            warn!("no Wi-Fi network is configured");
        }
        // SAFETY: called once, from the main task, in the order ESP-IDF asks for.
        check("esp_netif_init", unsafe { idf_sys::esp_netif_init() })?;
        // SAFETY: as above.
        check("esp_event_loop_create_default", unsafe {
            idf_sys::esp_event_loop_create_default()
        })?;
        // SAFETY: as above; the interface is never destroyed.
        let interface = unsafe { idf_sys::esp_netif_create_default_wifi_sta() };
        // SAFETY: as above.
        unsafe { idf_sys::esp_netif_create_default_wifi_ap() };
        // SAFETY: as above.
        check("esp_wifi_init", unsafe { idf_sys::yoradio_wifi_init() })?;
        // The networks are in our own settings.
        // SAFETY: Wi-Fi is initialized, here and below.
        check("esp_wifi_set_storage", unsafe { idf_sys::esp_wifi_set_storage(WIFI_STORAGE_RAM) })?;
        // The own network must have its password before it appears for the first time.
        set_mode(WIFI_MODE_APSTA)?;
        let password = random_password();
        protect(&password)?;
        set_mode(WIFI_MODE_STA)?;
        // SAFETY: see above.
        check("esp_wifi_start", unsafe { idf_sys::esp_wifi_start() })?;
        // Saving power makes the stream stutter.
        // SAFETY: see above.
        check("esp_wifi_set_ps", unsafe { idf_sys::esp_wifi_set_ps(WIFI_PS_NONE) })?;
        let joiner = Joiner::new(networks.len());
        Ok(Self {
            interface,
            networks,
            joiner,
            portal: Portal::default(),
            open: false,
            password,
            link: Link::default(),
            next_update: 0,
        })
    }

    /// Changes to another list of networks; the same one does not interrupt the connection.
    pub fn set_networks(&mut self, networks: Vec<Network>, now: u64) {
        self.portal.entered(now);
        if networks != self.networks {
            // The browser that has sent them gets its answer first.
            self.next_update = now + UPDATE_MS;
            self.joiner.change(networks.len());
            self.networks = networks;
        }
    }

    /// To be called for each request to the web interface.
    pub const fn used(&mut self, now: u64) {
        self.portal.used(now);
    }

    /// Looks after the connection; returns its state when that has changed.
    pub fn update(&mut self, now: u64) -> Option<Link> {
        if now < self.next_update {
            return None;
        }
        self.next_update = now + UPDATE_MS;
        let mut link = self.link();
        let connected = link.address.is_some();
        let open = self.portal.update(self.networks.len(), connected, now);
        if let Err(error) = self.offer(open).and_then(|()| self.join(connected, now)) {
            warn!("Wi-Fi: {error}");
        }
        link.setup = (self.open && !connected).then(|| Setup {
            network: OWN_NAME.to_owned(),
            password: self.password.clone(),
            address: OWN_ADDRESS.to_owned(),
        });
        if link == self.link {
            return None;
        }
        if link.address != self.link.address {
            info!("address: {}", link.address.as_deref().unwrap_or("none"));
        }
        self.link = link;
        Some(self.link.clone())
    }

    /// Makes the own network appear or disappear.
    fn offer(&mut self, open: bool) -> Result<(), Error> {
        if open != self.open {
            info!("own network: {}", if open { "on" } else { "off" });
            set_mode(if open { WIFI_MODE_APSTA } else { WIFI_MODE_STA })?;
            self.open = open;
        }
        Ok(())
    }

    fn join(&mut self, connected: bool, now: u64) -> Result<(), Error> {
        if !self.portal.may_join(now) {
            return Ok(());
        }
        match self.joiner.update(connected, now) {
            Step::Wait => Ok(()),
            Step::Leave => leave(),
            Step::Join(index) => self.networks.get(index).map_or(Ok(()), join),
        }
    }

    fn link(&self) -> Link {
        let mut station = WifiApRecord::default();
        // SAFETY: Wi-Fi is started, the record is written during the call. Fails when there is no
        // connection.
        if unsafe { idf_sys::esp_wifi_sta_get_ap_info(&mut station) } != idf_sys::ESP_OK {
            return Link::default();
        }
        let mut info = EspNetifIpInfo::default();
        // SAFETY: the interface lives as long as the firmware, the structure is written during
        // the call.
        let code = unsafe { idf_sys::esp_netif_get_ip_info(self.interface, &mut info) };
        let address = (code == idf_sys::ESP_OK && info.ip.addr != 0).then(|| {
            // The first number is in the lowest byte.
            let [a, b, c, d] = info.ip.addr.to_le_bytes();
            format!("{a}.{b}.{c}.{d}")
        });
        Link { address, signal_dbm: Some(station.rssi), setup: None }
    }
}

fn set_mode(mode: WifiMode) -> Result<(), Error> {
    // SAFETY: Wi-Fi is initialized.
    check("esp_wifi_set_mode", unsafe { idf_sys::esp_wifi_set_mode(mode) })
}

fn random_password() -> String {
    let characters = iter::repeat_with(|| {
        // SAFETY: has no preconditions.
        let number = unsafe { idf_sys::esp_random() } as usize;
        char::from(PASSWORD_CHARACTERS[number % PASSWORD_CHARACTERS.len()])
    });
    characters.take(PASSWORD_LENGTH).collect()
}

/// Sets the name and the password of the own network, which must be part of the mode.
fn protect(password: &str) -> Result<(), Error> {
    let mut config = WifiConfig::default();
    // SAFETY: all bytes of the union are zero, which is valid for the access point part.
    let own = unsafe { &mut config.ap };
    copy(OWN_NAME, &mut own.ssid);
    copy(password, &mut own.password);
    own.authmode = WIFI_AUTH_WPA2_PSK;
    own.max_connection = OWN_GUESTS;
    // SAFETY: Wi-Fi is initialized, the configuration is copied during the call.
    check("esp_wifi_set_config", unsafe {
        idf_sys::esp_wifi_set_config(WIFI_IF_AP, ptr::from_mut(&mut config))
    })
}

fn leave() -> Result<(), Error> {
    // SAFETY: Wi-Fi is started.
    match unsafe { idf_sys::esp_wifi_disconnect() } {
        // The connection is lost already.
        ESP_ERR_WIFI_NOT_CONNECT => Ok(()),
        code => check("esp_wifi_disconnect", code),
    }
}

fn join(network: &Network) -> Result<(), Error> {
    info!("joining {}", network.name);
    let mut config = WifiConfig::default();
    // SAFETY: all bytes of the union are zero, which is valid for the station part.
    let station = unsafe { &mut config.sta };
    copy(&network.name, &mut station.ssid);
    copy(&network.password, &mut station.password);
    // The strongest access point of the name, not the first.
    station.scan_method = WIFI_ALL_CHANNEL_SCAN;
    // SAFETY: Wi-Fi is started, the configuration is copied during the call.
    check("esp_wifi_set_config", unsafe {
        idf_sys::esp_wifi_set_config(WIFI_IF_STA, ptr::from_mut(&mut config))
    })?;
    // SAFETY: as above.
    check("esp_wifi_connect", unsafe { idf_sys::esp_wifi_connect() })
}

/// Fills a field that is already zero; the lengths were checked when the networks were read.
fn copy(text: &str, field: &mut [u8]) {
    for (to, from) in field.iter_mut().zip(text.bytes()) {
        *to = from;
    }
}
