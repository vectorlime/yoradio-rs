//! Firmware of the radio for the Guition JC8048F550C_I board (ESP32-S31).

#![no_std]

extern crate alloc;

mod address;
mod backlight;
mod bluetooth;
mod board;
mod card;
mod clock;
mod connection;
mod console;
mod display;
mod error;
mod es8389;
mod fetcher;
mod heap;
mod http;
mod i2c;
mod logger;
mod player;
mod queue;
mod settings;
mod sound;
mod storage;
mod task;
mod touch;
mod wifi;

use alloc::{borrow::ToOwned, vec::Vec};

use log::{error, info, warn};
use yoradio_extras::Extras;
use yoradio_net::{station, wifi::Network};
use yoradio_player::{
    Analyzer, Event, Known, Program, show_connecting, show_event, show_failure, show_ringing,
    show_stopped,
};
use yoradio_ui::{
    app::{App, Command},
    backdrop::Backdrop,
    library::{Places, Podcast, parse_podcasts, podcasts_text},
    painter::Painter,
    playlist::{self, Station},
};
use yoradio_weather::Place;

use crate::{
    backlight::Backlight, bluetooth::Bluetooth, clock::Clock, console::Console, display::Display,
    error::Error, fetcher::Fetcher, http::Server, i2c::Bus, player::Player, settings::Settings,
    storage::Document, touch::Touch, wifi::Wifi,
};

/// Time between two looks at the touch panel.
const FRAME_MS: u32 = 10;

/// Called by ESP-IDF when the system is up.
#[unsafe(no_mangle)]
extern "C" fn app_main() {
    logger::init();
    if let Err(error) = run() {
        error!("fatal: {error}");
        // Restarts the chip.
        task::abort();
    }
}

fn run() -> Result<(), Error> {
    info!("yoradio-rs {}", env!("CARGO_PKG_VERSION"));
    let backlight = Backlight::new()?;
    let display = Display::new()?;
    let mut settings = Settings::load();
    let mounted = storage::mount();
    let stations = load_stations();
    info!("{} stations", stations.len());

    let started = task::now_ms();
    let backdrop = Backdrop::new(settings.look());
    info!("background ready in {} ms", task::now_ms() - started);

    let mut painter = Painter::new(display, backdrop);
    let mut app = App::new(
        settings.locale(),
        settings.look(),
        stations,
        settings.station(),
        settings.volume(),
    );
    app.set_equalizer(settings.gains());
    app.set_leveling(settings.leveling());
    app.set_alarm(settings.alarm());
    app.set_alarm_over(settings.alarm_over());
    app.set_podcasts(parse_podcasts(&storage::PODCASTS.load().unwrap_or_default()));
    app.set_places(Places::parse(&storage::PLACES.load().unwrap_or_default()));
    app.render(&mut painter, task::now_ms())?;
    backlight.set(board::BRIGHTNESS_PERCENT)?;
    if !mounted {
        // Only now, so that the display is not dark in the meantime.
        storage::prepare_blank();
    }

    let bus = Bus::new()?;
    let mut touch = match Touch::new(&bus) {
        Ok(touch) => Some(touch),
        // Without it the radio can still be used from the web interface.
        Err(error) => {
            error!("no touch panel: {error}");
            None
        }
    };
    let mut wifi = match Wifi::start(settings.networks()) {
        Ok(wifi) => Some(wifi),
        Err(error) => {
            error!("no Wi-Fi: {error}");
            None
        }
    };
    let server = match wifi.is_some().then(Server::start).transpose() {
        Ok(server) => server,
        Err(error) => {
            error!("no web interface: {error}");
            None
        }
    };
    let mut console = match Console::new() {
        Ok(console) => Some(console),
        Err(error) => {
            error!("no input from the cable: {error}");
            None
        }
    };
    let mut clock = Clock::default();
    let mut bluetooth = Bluetooth::new(settings.speaker());
    let known = Known::parse(&storage::LOUDNESS.load().unwrap_or_default());
    let mut player = match Player::new(&bus, settings.volume(), settings.gains(), known) {
        Ok(mut player) => {
            player.set_leveling(settings.leveling());
            Some(player)
        }
        Err(error) => {
            error!("no sound: {error}");
            None
        }
    };
    let (internal, psram) = heap::free();
    info!("free memory: {internal} bytes internal, {psram} bytes PSRAM");

    let fetcher = match Fetcher::new() {
        Ok(fetcher) => Some(fetcher),
        Err(error) => {
            error!("no weather and pictures: {error}");
            None
        }
    };
    let mut extras = Extras::new(settings.place());
    let (mut analyzer, mut dark, mut online) = (Analyzer::default(), false, false);
    loop {
        let now = task::now_ms();
        let finger = touch.as_mut().and_then(Touch::finger);
        if let Some(command) = app.touch(finger, now) {
            execute(command, &mut app, &mut settings, (player.as_mut(), &mut bluetooth), now);
        }
        while let Some(request) = server.as_ref().and_then(Server::request) {
            let mut keeper = Keeper { settings: &settings, networks: None, place_changed: false };
            let (response, command) = yoradio_web::answer(&request, &mut app, &mut keeper);
            let Keeper { networks, place_changed, .. } = keeper;
            if let Some(server) = &server {
                server.respond(response);
            }
            if let Some(wifi) = &mut wifi {
                wifi.used(now);
                if let Some(networks) = networks {
                    wifi.set_networks(networks, now);
                }
            }
            if place_changed {
                extras.set_place(settings.place(), &mut app);
            }
            // A new list may have given the last station another number, or lack it.
            if settings.station().is_some() && settings.station() != app.last_station() {
                settings.set_station(app.last_station(), now);
            }
            if let Some(command) = command {
                execute(command, &mut app, &mut settings, (player.as_mut(), &mut bluetooth), now);
            }
        }
        while let Some(event) = player.as_ref().and_then(Player::event) {
            match &event {
                Event::Title(title) => info!("{title}"),
                Event::Failed(yoradio_player::Error::Station(station::Error::Connection(
                    failure,
                ))) => {
                    warn!("connection: {failure}");
                }
                Event::Failed(error) => warn!("{error:?}"),
                Event::Playing { .. } | Event::Started { .. } | Event::Ended => {}
            }
            if let Some(command) = show_event(&mut app, &event) {
                execute(command, &mut app, &mut settings, (player.as_mut(), &mut bluetooth), now);
            }
        }
        if let Some(networks) = console.as_mut().and_then(Console::networks) {
            // `scripts/send_wifi.py` waits for these messages.
            match settings.save_networks(&networks) {
                Ok(()) => info!("Wi-Fi networks saved"),
                Err(error) => error!("Wi-Fi networks not saved: {error}"),
            }
            if let Some(wifi) = &mut wifi {
                wifi.set_networks(networks, now);
            }
        }
        if let Some(link) = wifi.as_mut().and_then(|wifi| wifi.update(now)) {
            online = link.address.is_some();
            if online {
                clock.start();
            }
            app.set_network(link.address, link.signal_dbm);
            app.set_setup(link.setup);
        }
        let (wanted, playing) = (app.wants_speakers(), app.view().playing);
        if let Some(view) = bluetooth.update(wanted, playing, &settings, now) {
            app.set_bluetooth(view);
        }
        if let Some(player) = &mut player {
            player.set_output(bluetooth.output());
            app.set_elapsed(player.elapsed());
            if let Some(text) = player.learn(app.stations()) {
                save(&storage::LOUDNESS, &text);
            }
        }
        if let Some(utc) = clock::now() {
            app.set_time(utc);
        }
        if let Some(command) = app.tick(now) {
            execute(command, &mut app, &mut settings, (player.as_mut(), &mut bluetooth), now);
        }
        if app.alarm_over() != settings.alarm_over() {
            settings.set_alarm_over(app.alarm_over(), now);
        }
        if let Some(fetcher) = &fetcher {
            if let Some(reply) = fetcher.reply() {
                extras.take(reply, &mut app, now);
            }
            if let Some(order) = extras.update(&mut app, online, now) {
                fetcher.order(order);
            }
        }
        while let Some(samples) = player.as_ref().and_then(Player::played) {
            if app.needs_levels()
                && let Some(levels) = analyzer.push(&samples)
            {
                app.set_levels(&levels);
            }
        }
        app.render(&mut painter, now)?;
        if app.is_dark() != dark {
            dark = !dark;
            backlight.set(if dark { 0 } else { board::BRIGHTNESS_PERCENT })?;
        }
        settings.save_when_settled(now);
        task::sleep_ms(FRAME_MS);
    }
}

/// The user's station list; the built-in one when there is none.
fn load_stations() -> Vec<Station> {
    let text = storage::STATIONS.load();
    if text.is_none() {
        warn!("no station list on the file system, using the built-in one");
    }
    playlist::parse(text.as_deref().unwrap_or(playlist::DEFAULT))
}

/// Returns whether that worked.
fn save(document: &Document, text: &str) -> bool {
    let saved = document.save(text);
    if let Err(error) = &saved {
        error!("{}: {error}", document.name());
    }
    saved.is_ok()
}

/// Keeps what the web interface changes.
struct Keeper<'a> {
    settings: &'a Settings,
    /// New ones to join.
    networks: Option<Vec<Network>>,
    place_changed: bool,
}

impl yoradio_web::Host for Keeper<'_> {
    fn save_stations(&mut self, stations: &[Station]) -> bool {
        save(&storage::STATIONS, &playlist::text(stations))
    }

    fn save_podcasts(&mut self, podcasts: &[Podcast]) -> bool {
        save(&storage::PODCASTS, &podcasts_text(podcasts))
    }

    fn networks(&self) -> Vec<Network> {
        self.settings.networks()
    }

    fn save_networks(&mut self, networks: Vec<Network>) -> bool {
        if let Err(error) = self.settings.save_networks(&networks) {
            error!("Wi-Fi networks not saved: {error}");
            return false;
        }
        self.networks = Some(networks);
        true
    }

    fn place(&self) -> Option<Place> {
        self.settings.place()
    }

    fn save_place(&mut self, place: Option<Place>) -> bool {
        if let Err(error) = self.settings.save_place(place.as_ref()) {
            error!("place not saved: {error}");
            return false;
        }
        self.place_changed = true;
        true
    }
}

fn execute(
    command: Command,
    app: &mut App,
    settings: &mut Settings,
    (player, bluetooth): (Option<&mut Player>, &mut Bluetooth),
    now: u64,
) {
    match command {
        Command::Play(number) => {
            settings.set_station(Some(number), now);
            play(number, app, player);
        }
        Command::PlayTrack => play_track(app, player),
        Command::Stop => {
            if let Some(player) = player {
                player.stop();
            }
            show_stopped(app);
        }
        Command::SetVolume(volume) => {
            settings.set_volume(volume, now);
            if let Some(player) = player {
                player.set_volume(volume);
            }
        }
        Command::SetLocale(locale) => settings.set_locale(locale, now),
        Command::SetLook(look) => settings.set_look(look, now),
        Command::SetEqualizer(gains) => {
            settings.set_gains(gains, now);
            if let Some(player) = player {
                player.set_equalizer(gains);
            }
        }
        Command::SetLeveling(on) => {
            settings.set_leveling(on, now);
            if let Some(player) = player {
                player.set_leveling(on);
            }
        }
        Command::SetAlarm(alarm) => settings.set_alarm(alarm, now),
        Command::Ring => {
            if let Some(player) = player {
                player.play(Program::Alarm, 0);
            }
            show_ringing(app);
        }
        Command::SaveStations => {
            save(&storage::STATIONS, &playlist::text(app.stations()));
        }
        Command::SavePlaces => {
            save(&storage::PLACES, &app.places().text());
        }
        Command::ChooseSpeaker(index) => bluetooth.choose(index, now),
        Command::ForgetSpeaker => bluetooth.forget(),
    }
}

fn play(number: u16, app: &mut App, player: Option<&mut Player>) {
    let Some(station) = app.station(number) else { return };
    info!("{}: {}", station.name, station.url);
    if let Some(player) = player {
        player.play(Program::Station(station.url.clone()), station.volume_correction);
        show_connecting(app);
    } else {
        show_failure(app, false);
    }
}

fn play_track(app: &mut App, player: Option<&mut Player>) {
    let Some((address, second)) = app.track() else { return };
    let (address, at) = (address.to_owned(), u64::from(second) * 1000);
    if let Some(player) = player {
        player.play(Program::Track { address, at }, 0);
        show_connecting(app);
    } else {
        show_failure(app, false);
    }
}
