//! The state of the interface: which screen is open and what touches do.

use alloc::{borrow::ToOwned, string::String, vec::Vec};

use crate::{
    alarm::{self, Alarm},
    backdrop::Layer,
    bluetooth::Bluetooth,
    geometry::Point,
    l10n::{Language, Locale, Setup, Strings},
    library::{Entry, Heard, Listing, Places, Podcast},
    painter::{Painter, Panel},
    picture::{Art, Logos, Picture},
    playlist::Station,
    screens::{
        appearance::{self, Appearance},
        artwork,
        bluetooth::{self, Speakers},
        equalizer::{self, Equalizer},
        meter::{self, Meter},
        pager::Tab,
        player::{
            self, Button, Codec, FORWARD_SECONDS, Player, REWIND_SECONDS, Target, Timeline, View,
        },
        saver::Screensaver,
        settings::{self, Settings},
        shelf::{self, Shelf},
        skins::{self, Skins},
        stations::{Stations, Tap},
        timers::{self, Timers},
        volume,
        zones::{self, Zones},
    },
    skin::{Look, MeterStyle, Saver},
    sound::{Gains, Levels},
    touch::{Gesture, Swipe, Tracker},
    weather::Weather,
};

/// Screens other than the player close by themselves.
const VOLUME_MS: u64 = 2_000;
const LIST_MS: u64 = 30_000;
/// The speaker has to be turned on first.
const SPEAKERS_MS: u64 = 120_000;
/// How often the place in a track is stored.
const PLACE_MS: u64 = 2 * MINUTE_MS;
/// After so many seconds the previous button goes to the beginning of the track.
const BEGINNING: u32 = 10;
const MAX_VOLUME: u8 = 100;
const MINUTE_MS: u64 = 60_000;
/// How long the alarm waits for a station before it makes a sound of its own.
const SILENCE_MS: u64 = 30_000;
/// Nobody is at home.
const RINGING_MS: u64 = 30 * MINUTE_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Player,
    Volume,
    Stations,
    /// Podcasts and the card.
    Shelf,
    Settings,
    Appearance,
    Skins,
    Equalizer,
    Timers,
    /// The time zones.
    Zones,
    /// The Bluetooth speakers.
    Bluetooth,
    /// The cover or the logo alone.
    Artwork,
    Saver,
}

impl Screen {
    /// Whether it fills the display with things to choose from.
    const fn is_list(self) -> bool {
        matches!(
            self,
            Self::Stations
                | Self::Shelf
                | Self::Settings
                | Self::Appearance
                | Self::Skins
                | Self::Equalizer
                | Self::Timers
                | Self::Zones
                | Self::Bluetooth
        )
    }
}

/// What the user wants from the rest of the radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// 1 is the first station.
    Play(u16),
    /// Play `App::track`.
    PlayTrack,
    Stop,
    SetVolume(u8),
    SetLocale(Locale),
    SetLook(Look),
    SetEqualizer(Gains),
    /// Whether all stations are equally loud.
    SetLeveling(bool),
    SetAlarm(Alarm),
    /// Make a sound without a station.
    Ring,
    /// The marks in `App::stations` are different now.
    SaveStations,
    /// `App::places` has changed.
    SavePlaces,
    /// Connect to this one of `Bluetooth::found`.
    ChooseSpeaker(usize),
    /// Disconnect from the chosen speaker and stay away from it.
    ForgetSpeaker,
}

/// A file on the player and those that belong to it.
struct Track {
    /// The list it was chosen from.
    queue: Vec<Entry>,
    index: usize,
    folder: String,
    picture: String,
    podcast: bool,
    /// The one that was on the player before.
    station: Option<u16>,
    /// The player has confirmed `begin`.
    started: bool,
    /// Seconds at which it was started, and where it is now.
    begin: u32,
    at: u32,
    length: Option<u32>,
    /// Artist and title, when the file tells them.
    song: Option<(String, String)>,
}

impl Track {
    fn entry(&self) -> &Entry {
        &self.queue[self.index]
    }
}

/// An alarm that nobody has answered yet.
struct Ringing {
    since: u64,
    /// When the station was heard last.
    heard_at: u64,
    /// The station still has to be started.
    starting: bool,
    /// There is a sound without a station.
    tone: bool,
}

pub struct App {
    locale: Locale,
    look: Look,
    /// Seconds since 1970; `None` until the clock is set.
    utc: Option<u32>,
    screen: Screen,
    /// The screen on the display; differs from `screen` until the next `render`.
    shown: Option<(Screen, u8)>,
    closes_at: u64,
    tracker: Tracker,
    view: View,
    stations: Vec<Station>,
    /// Counts the changes of the list.
    revision: u32,
    player: Player,
    list: Stations,
    settings: Settings,
    zones: Zones,
    bluetooth: Bluetooth,
    speakers: Speakers,
    appearance: Appearance,
    skins: Skins,
    gains: Gains,
    equalizer: Equalizer,
    /// All stations are equally loud.
    leveling: bool,
    meter: Meter,
    saver: Screensaver,
    touched_at: u64,
    /// The finger that has ended the screensaver is still there; it means nothing else.
    waking: bool,
    /// The finger moves a slider; it presses no button until it is gone.
    dragging: bool,
    timers: Timers,
    /// The chosen minutes and when they are over.
    sleep: Option<(u8, u64)>,
    alarm: Alarm,
    /// The time of the alarm has come.
    alarm_due: bool,
    ringing: Option<Ringing>,
    /// It was ringing when `tick` was called last.
    rang: bool,
    /// When an alarm was over or changed last, in seconds since 1970.
    alarm_over: Option<u32>,
    /// The station can be heard.
    on_air: bool,
    cover: Option<Art>,
    logo: Option<Art>,
    logos: Logos,
    /// What fills the display on `Screen::Artwork`.
    artwork: Option<Art>,
    podcasts: Vec<Podcast>,
    shelf: Shelf,
    places: Places,
    /// When they were stored last.
    places_saved_at: u64,
    places_changed: bool,
    track: Option<Track>,
}

impl App {
    /// `current` is the station of the last run, `volume` is 0..=100.
    pub fn new(
        locale: Locale,
        look: Look,
        stations: Vec<Station>,
        current: Option<u16>,
        volume: u8,
    ) -> Self {
        let strings = locale.language.strings();
        let mut app = Self {
            locale,
            look,
            utc: None,
            screen: Screen::Player,
            shown: None,
            closes_at: 0,
            tracker: Tracker::default(),
            view: View { volume: volume.min(MAX_VOLUME), clock: look.clock, ..View::default() },
            stations,
            revision: 0,
            player: Player::new(strings),
            list: Stations::new(strings),
            settings: Settings::default(),
            zones: Zones::default(),
            bluetooth: Bluetooth::default(),
            speakers: Speakers::new(strings),
            appearance: Appearance::new(strings),
            skins: Skins::new(strings),
            gains: Gains::default(),
            equalizer: Equalizer::new(strings),
            leveling: true,
            meter: Meter::default(),
            saver: Screensaver::default(),
            touched_at: 0,
            waking: false,
            dragging: false,
            timers: Timers::new(strings),
            sleep: None,
            alarm: Alarm::default(),
            alarm_due: false,
            ringing: None,
            rang: false,
            alarm_over: None,
            on_air: false,
            cover: None,
            logo: None,
            logos: Logos::default(),
            artwork: None,
            podcasts: Vec::new(),
            shelf: Shelf::new(strings),
            places: Places::default(),
            places_saved_at: 0,
            places_changed: false,
            track: None,
        };
        app.select(current);
        app
    }

    pub const fn screen(&self) -> Screen {
        self.screen
    }

    /// 1 is the first station.
    pub fn station(&self, number: u16) -> Option<&Station> {
        self.stations.get(usize::from(number).checked_sub(1)?)
    }

    pub fn stations(&self) -> &[Station] {
        &self.stations
    }

    /// Different after every change of the stations.
    pub const fn revision(&self) -> u32 {
        self.revision
    }

    /// Changes to another list. The station that plays goes on, also when it is not in there.
    pub fn set_stations(&mut self, stations: Vec<Station>) {
        let current = self.last_station().and_then(|number| self.station(number));
        let url = current.map(|station| station.url.clone());
        self.stations = stations;
        self.revision = self.revision.wrapping_add(1);
        let index = url.and_then(|url| self.stations.iter().position(|s| s.url == url));
        let number = index.and_then(|index| u16::try_from(index + 1).ok());
        if let Some(track) = &mut self.track {
            track.station = number;
            return;
        }
        self.view.station = number;
        self.view.favorite = false;
        if let Some(station) = index.map(|index| &self.stations[index]) {
            station.name.clone_into(&mut self.view.station_name);
            self.view.favorite = station.favorite;
        }
    }

    /// Goes on with the track, or plays the station.
    pub fn resume(&mut self) -> Option<Command> {
        if let Some(track) = &self.track {
            let at = track.at;
            self.ringing = None;
            return self.play_track_from(at);
        }
        self.play(self.view.station.or_else(|| self.neighbour(1)))
    }

    /// The station or the track `step` places away.
    pub fn skip(&mut self, step: i32) -> Option<Command> {
        let Some(track) = &self.track else { return self.play(self.neighbour(step)) };
        let (index, at) = (track.index, track.at);
        self.ringing = None;
        self.keep_place();
        if step < 0 && (at >= BEGINNING || index == 0) {
            return self.play_track_from(0);
        }
        self.start_track(if step < 0 { index - 1 } else { index + 1 })
    }

    fn change_favorite(&mut self) -> Option<Command> {
        let index = usize::from(self.view.station?).checked_sub(1)?;
        let station = self.stations.get_mut(index)?;
        station.favorite = !station.favorite;
        self.view.favorite = station.favorite;
        self.revision = self.revision.wrapping_add(1);
        Some(Command::SaveStations)
    }

    pub const fn view(&self) -> &View {
        &self.view
    }

    pub const fn language(&self) -> Language {
        self.locale.language
    }

    /// The texts in the language of the user.
    pub const fn strings(&self) -> &'static Strings {
        self.locale.language.strings()
    }

    /// Sets the clock; `utc` counts the seconds since 1970. To be called regularly.
    pub fn set_time(&mut self, utc: u32) {
        // After a restart an alarm that is not over yet rings again, or for the first time.
        let last = self.utc.unwrap_or_else(|| {
            let over = self.alarm_over.filter(|&over| over <= utc);
            over.unwrap_or(0).max(utc.saturating_sub(alarm::LATEST))
        });
        if self.utc != Some(utc) {
            self.alarm_due |= self.alarm.rings(self.locale.zone, last, utc);
            self.utc = Some(utc);
            self.update_clock();
        }
    }

    fn update_clock(&mut self) {
        let clock = self.utc.map(|utc| self.locale.zone.local(utc));
        self.view.date = clock.map(|(date, _)| date);
        self.view.time = clock.map(|(_, time)| time);
    }

    fn set_locale(&mut self, locale: Locale) -> Option<Command> {
        if locale == self.locale {
            return None;
        }
        let old = self.strings();
        self.locale = locale;
        let strings = self.strings();
        // A message in place of the song stays there until something happens to the station.
        if let Some(index) = old.messages().iter().position(|&text| text == self.view.artist) {
            strings.messages()[index].clone_into(&mut self.view.artist);
        }
        self.player = Player::new(strings);
        self.list = Stations::new(strings);
        self.shelf.set_strings(strings);
        self.appearance = Appearance::new(strings);
        self.skins = Skins::new(strings);
        self.equalizer = Equalizer::new(strings);
        self.timers = Timers::new(strings);
        self.speakers = Speakers::new(strings);
        self.update_clock();
        Some(Command::SetLocale(locale))
    }

    fn set_look(&mut self, look: Look) -> Option<Command> {
        if look == self.look {
            return None;
        }
        self.look = look;
        self.view.clock = look.clock;
        Some(Command::SetLook(look))
    }

    /// The equalizer of the last run.
    pub fn set_equalizer(&mut self, gains: Gains) {
        self.gains = gains;
    }

    /// Whether all stations are equally loud, as in the last run.
    pub const fn set_leveling(&mut self, on: bool) {
        self.leveling = on;
    }

    /// Whether all stations are equally loud; the corrections by hand do not count then.
    pub const fn leveling(&self) -> bool {
        self.leveling
    }

    fn change_equalizer(&mut self, gains: Gains) -> Option<Command> {
        let changed = gains != self.gains;
        self.gains = gains;
        changed.then_some(Command::SetEqualizer(gains))
    }

    /// The loudness of the sound that is played right now.
    pub fn set_levels(&mut self, levels: &Levels) {
        self.meter.set(levels);
    }

    /// Whether the interface shows the loudness, so that it is worth measuring.
    pub fn needs_levels(&self) -> bool {
        match self.screen {
            Screen::Player => self.look.meter != MeterStyle::Off,
            Screen::Saver => self.look.saver == Saver::Spectrum,
            _ => false,
        }
    }

    /// Whether the display does not need its light.
    pub fn is_dark(&self) -> bool {
        self.screen == Screen::Saver && self.look.saver == Saver::Dark
    }

    /// The alarm of the last run.
    pub fn set_alarm(&mut self, alarm: Alarm) {
        self.alarm = alarm;
        self.view.alarm = alarm.on;
    }

    /// `minutes` 0 ends the timer.
    fn set_sleep(&mut self, minutes: u8, now: u64) {
        self.sleep = (minutes > 0).then(|| (minutes, now + u64::from(minutes) * MINUTE_MS));
        self.view.sleep = self.sleep.map(|(minutes, _)| minutes);
    }

    /// To be kept for the next start, together with the alarm: one that is over does not ring again.
    pub const fn alarm_over(&self) -> Option<u32> {
        self.alarm_over
    }

    /// The one of the last run. To be called before the first `set_time`.
    pub const fn set_alarm_over(&mut self, utc: Option<u32>) {
        self.alarm_over = utc;
    }

    /// What the sleep timer and the alarm want. To be called regularly after `set_time`.
    pub fn tick(&mut self, now: u64) -> Option<Command> {
        if core::mem::replace(&mut self.rang, self.ringing.is_some()) && self.ringing.is_none() {
            self.alarm_over = self.utc;
        }
        if let Some((_, at)) = self.sleep {
            let left = at.saturating_sub(now).div_ceil(MINUTE_MS);
            self.view.sleep = u8::try_from(left).ok();
            if left == 0 {
                self.set_sleep(0, now);
                if self.view.playing {
                    return Some(self.stop());
                }
            }
        }
        // At once when nothing plays, otherwise from time to time.
        if self.view.playing
            && self.track.is_some()
            && now.saturating_sub(self.places_saved_at) >= PLACE_MS
        {
            self.keep_place();
        }
        let due = !self.view.playing || now.saturating_sub(self.places_saved_at) >= PLACE_MS;
        if self.places_changed && due {
            self.places_changed = false;
            self.places_saved_at = now;
            return Some(Command::SavePlaces);
        }
        if core::mem::take(&mut self.alarm_due) {
            // Also ends the screensaver.
            self.open(Screen::Player, now);
            // A finger that is there has touched another screen.
            self.waking |= self.tracker.is_pressed();
            self.touched_at = now;
            self.set_sleep(0, now);
            self.ringing = Some(Ringing { since: now, heard_at: now, starting: true, tone: false });
            if let Some(command) = self.set_volume(self.alarm.volume) {
                return Some(command);
            }
        }
        let (playing, on_air) = (self.view.playing, self.on_air);
        let ringing = self.ringing.as_mut()?;
        if core::mem::take(&mut ringing.starting) && !playing {
            return self.start(self.alarm_station());
        }
        if now.saturating_sub(ringing.since) >= RINGING_MS {
            let tone = ringing.tone;
            self.ringing = None;
            // A station goes on: somebody may be listening.
            return tone.then(|| self.stop());
        }
        if on_air {
            ringing.heard_at = now;
        } else if !ringing.tone && now.saturating_sub(ringing.heard_at) >= SILENCE_MS {
            ringing.tone = true;
            return Some(Command::Ring);
        }
        None
    }

    /// The user does not want to hear anything.
    pub fn stop(&mut self) -> Command {
        self.keep_place();
        self.ringing = None;
        Command::Stop
    }

    /// The station can be heard, until the next call of `set_playing`.
    pub fn set_on_air(&mut self) {
        self.on_air = true;
    }

    /// The format is known only while something is playing.
    pub fn set_playing(&mut self, playing: bool, format: Option<(u16, Codec)>) {
        self.on_air = false;
        self.view.playing = playing;
        self.view.kbps = format;
    }

    /// Whether to warn that the connection to the station is not protected.
    pub fn set_unprotected(&mut self, unprotected: bool) {
        self.view.unprotected = unprotected;
    }

    pub fn set_song(&mut self, artist: &str, title: &str) {
        artist.clone_into(&mut self.view.artist);
        title.clone_into(&mut self.view.title);
    }

    pub fn set_weather(&mut self, weather: Option<Weather>) {
        self.view.weather = weather;
    }

    /// The album cover of the song.
    pub fn set_cover(&mut self, cover: Option<Art>) {
        self.cover = cover;
        self.view.art = self.cover.clone().or_else(|| self.logo.clone());
    }

    /// The picture behind the address `logo`.
    pub fn set_logo(&mut self, logo: Option<Art>) {
        self.logo = logo;
        self.view.art = self.cover.clone().or_else(|| self.logo.clone());
    }

    /// The address of the picture of the current station or track, or an empty text.
    pub fn logo(&self) -> &str {
        if let Some(track) = &self.track {
            return &track.picture;
        }
        let station = self.view.station.and_then(|number| self.station(number));
        station.map_or("", |station| &station.logo)
    }

    /// The address of a logo that the open station list lacks.
    pub fn missing_logo(&self) -> Option<&str> {
        let is_missing = |logo: &&str| !logo.is_empty() && !self.logos.knows(logo);
        match self.screen {
            Screen::Stations => {
                let mut stations = self.list.visible(&self.stations);
                stations.find_map(|station| Some(&station.logo[..]).filter(is_missing))
            }
            Screen::Shelf => {
                self.shelf.visible().find_map(|entry| Some(&entry.picture[..]).filter(is_missing))
            }
            _ => None,
        }
    }

    /// A logo for the station list, `None` when it cannot be loaded.
    pub fn add_logo(&mut self, address: &str, logo: Option<Picture>) {
        self.logos.add(address, logo);
    }

    pub fn podcasts(&self) -> &[Podcast] {
        &self.podcasts
    }

    pub fn set_podcasts(&mut self, podcasts: Vec<Podcast>) {
        self.podcasts = podcasts;
        self.shelf.set_podcasts(self.podcast_list());
    }

    /// The podcasts as entries of a list.
    fn podcast_list(&self) -> Listing {
        let entry = |Podcast { name, feed, picture }: &Podcast| Entry {
            name: name.clone(),
            address: feed.clone(),
            folder: true,
            picture: picture.clone(),
            ..Entry::default()
        };
        Listing { entries: self.podcasts.iter().map(entry).collect(), picture: String::new() }
    }

    /// The address of a folder or of a list of episodes that the open screen waits for.
    pub fn missing_listing(&self) -> Option<&str> {
        if self.screen == Screen::Shelf { self.shelf.wanted() } else { None }
    }

    /// What `missing_listing` asked for, `None` when it cannot be loaded.
    pub fn set_listing(&mut self, address: &str, listing: Option<Listing>) {
        self.shelf.set(address, listing, self.places.last(address));
    }

    /// What was heard of the files.
    pub const fn places(&self) -> &Places {
        &self.places
    }

    /// The places of the last run.
    pub fn set_places(&mut self, places: Places) {
        self.places = places;
    }

    /// The address of the file on the player and the second to start at.
    pub fn track(&self) -> Option<(&str, u32)> {
        self.track.as_ref().map(|track| (track.entry().address.as_str(), track.begin))
    }

    /// The track plays from this second on.
    pub fn set_timeline(&mut self, begin: u32, length: Option<u32>) {
        if let Some(track) = &mut self.track {
            // After an interruption the seconds are counted on.
            if !core::mem::replace(&mut track.started, true) {
                (track.begin, track.at) = (begin, begin);
            }
            track.length = length.or(track.entry().seconds);
            self.view.timeline = Some(Timeline { at: track.at, length: track.length });
        }
    }

    /// Seconds of the track that were heard since it was started. To be called regularly.
    pub fn set_elapsed(&mut self, seconds: u32) {
        let Some(track) = self.track.as_mut().filter(|_| self.on_air) else { return };
        track.at = track.begin.saturating_add(seconds);
        self.view.timeline = Some(Timeline { at: track.at, length: track.length });
    }

    /// The last sound of the track was heard. Files of the card follow each other; podcasts don't.
    pub fn end_track(&mut self) -> Option<Command> {
        let track = self.track.as_ref()?;
        let (address, length) = (track.entry().address.clone(), track.length);
        let next = track.index + 1;
        let goes_on = !track.podcast && next < track.queue.len();
        self.places_changed |= self.places.set_heard(&address, Heard::All, length);
        self.shelf.refresh();
        if goes_on {
            return self.start_track(next);
        }
        if let Some(track) = &mut self.track {
            // The play button starts it again.
            (track.begin, track.at) = (0, 0);
        }
        Some(Command::Stop)
    }

    /// Artist and title from the sound itself.
    pub fn set_tags(&mut self, artist: &str, title: &str) {
        match &mut self.track {
            None => self.set_song(artist, title),
            // The list of the episodes knows them better.
            Some(track) if track.podcast => {}
            Some(track) => {
                track.song = Some((artist.into(), title.into()));
                if self.on_air {
                    self.show_song();
                }
            }
        }
    }

    /// Shows what plays in place of a message.
    pub fn show_song(&mut self) {
        let (artist, title) = match &self.track {
            None => Default::default(),
            Some(Track { song: Some(song), .. }) => song.clone(),
            Some(track) => (String::new(), track.entry().name.clone()),
        };
        self.set_song(&artist, &title);
    }

    pub const fn plays_track(&self) -> bool {
        self.track.is_some()
    }

    fn start_track(&mut self, index: usize) -> Option<Command> {
        let track = self.track.as_mut()?;
        let entry = track.queue.get(index)?;
        let begin = self.places.start(&entry.address);
        track.index = index;
        track.length = entry.seconds;
        track.song = None;
        self.places.set_last(&track.folder, &entry.address);
        self.places_changed = true;
        self.shelf.refresh();
        self.play_track_from(begin)
    }

    fn play_track_from(&mut self, begin: u32) -> Option<Command> {
        let track = self.track.as_mut()?;
        (track.begin, track.at, track.started) = (begin, begin, false);
        self.view.timeline = Some(Timeline { at: begin, length: track.length });
        Some(Command::PlayTrack)
    }

    /// Plays an entry of the open list.
    pub fn choose_track(&mut self, index: usize) -> Option<Command> {
        self.keep_place();
        let podcast = self.shelf.tab() == Tab::Podcasts;
        let (name, folder, listing) = self.shelf.listing()?;
        let address = &listing.entries.get(index)?.address;
        let queue: Vec<Entry> =
            listing.entries.iter().filter(|entry| !entry.folder).cloned().collect();
        let index = queue.iter().position(|entry| entry.address == *address)?;
        let picture = if podcast {
            let of = |podcast: &&Podcast| podcast.feed == folder;
            self.podcasts.iter().find(of).map(|p| p.picture.clone()).unwrap_or_default()
        } else {
            listing.picture.clone()
        };
        let name =
            if name.is_empty() { self.strings().tab(Tab::Card).to_owned() } else { name.into() };
        let folder = folder.to_owned();
        let station = self.last_station();
        self.ringing = None;
        self.select(None);
        self.view.station_name = name;
        self.track = Some(Track {
            queue,
            index,
            folder,
            picture,
            podcast,
            station,
            started: false,
            begin: 0,
            at: 0,
            length: None,
            song: None,
        });
        self.start_track(index)
    }

    /// Remembers how much of the track was heard.
    fn keep_place(&mut self) {
        let Some(track) = &self.track else { return };
        // Nothing was heard yet.
        if track.at == track.begin {
            return;
        }
        let address = &track.entry().address;
        self.places_changed |= self.places.set_heard(address, Heard::Until(track.at), track.length);
        self.shelf.refresh();
    }

    /// The network of the radio itself while it is there.
    pub fn set_setup(&mut self, setup: Option<Setup>) {
        self.view.setup = setup;
    }

    pub fn set_network(&mut self, ip: Option<String>, signal_dbm: Option<i8>) {
        self.view.ip = ip;
        self.view.signal_dbm = signal_dbm;
    }

    pub fn set_bluetooth(&mut self, bluetooth: Bluetooth) {
        self.view.speaker = bluetooth.speaker.is_some().then_some(bluetooth.connected);
        self.bluetooth = bluetooth;
    }

    /// Whether the user looks for a Bluetooth speaker.
    pub fn wants_speakers(&self) -> bool {
        self.screen == Screen::Bluetooth
    }

    fn select(&mut self, number: Option<u16>) {
        self.keep_place();
        self.track = None;
        self.view.timeline = None;
        let station = number.and_then(|n| self.station(n)).cloned();
        self.view.station = station.as_ref().and(number);
        self.view.favorite = station.as_ref().is_some_and(|s| s.favorite);
        self.view.station_name = station.map(|s| s.name).unwrap_or_default();
        self.set_song("", "");
    }

    /// The station on the player, or the one before the track that is there; the one to begin with
    /// after a restart. `None` also when it is not in the list any more.
    pub fn last_station(&self) -> Option<u16> {
        self.track.as_ref().map_or(self.view.station, |track| track.station)
    }

    fn alarm_station(&self) -> Option<u16> {
        self.last_station().or_else(|| self.neighbour(1))
    }

    /// The station `step` places away; the list goes round. `None` when it is empty.
    fn neighbour(&self, step: i32) -> Option<u16> {
        let count = i32::try_from(self.stations.len()).ok().filter(|&n| n > 0)?;
        let index = match self.view.station {
            Some(number) => (i32::from(number) - 1 + step).rem_euclid(count),
            None if step < 0 => count - 1,
            None => 0,
        };
        u16::try_from(index + 1).ok()
    }

    /// Starts a station; 1 is the first one. `None` when there is no such station.
    pub fn play(&mut self, number: Option<u16>) -> Option<Command> {
        self.ringing = None;
        self.start(number)
    }

    fn start(&mut self, number: Option<u16>) -> Option<Command> {
        let number = number.filter(|&number| self.station(number).is_some())?;
        self.select(Some(number));
        Some(Command::Play(number))
    }

    fn open(&mut self, screen: Screen, now: u64) {
        self.screen = screen;
        self.closes_at = match screen {
            Screen::Player | Screen::Artwork | Screen::Saver => u64::MAX,
            Screen::Volume => now + VOLUME_MS,
            Screen::Bluetooth => now + SPEAKERS_MS,
            _ => now + LIST_MS,
        };
    }

    /// Takes the position of the finger, `None` when there is none. To be called regularly.
    pub fn touch(&mut self, finger: Option<Point>, now: u64) -> Option<Command> {
        if finger.is_some() {
            self.touched_at = now;
        }
        if self.screen == Screen::Saver && finger.is_some() {
            self.open(Screen::Player, now);
            self.waking = true;
        }
        // Whoever touches the radio is awake; a tone ends at once.
        if finger.is_some() && self.ringing.take().is_some_and(|ringing| ringing.tone) {
            self.waking = true;
            return Some(Command::Stop);
        }
        if self.waking {
            self.waking = finger.is_some();
            self.tracker.reset();
            return None;
        }
        if self.screen == Screen::Equalizer
            && let Some(gains) = finger.and_then(|finger| Equalizer::drag(finger, self.gains))
        {
            self.open(Screen::Equalizer, now);
            self.dragging = true;
            self.tracker.reset();
            return self.change_equalizer(gains);
        }
        if self.dragging {
            self.dragging = finger.is_some();
            return None;
        }
        let swipe = if self.screen.is_list() { Swipe::Pages } else { Swipe::Volume };
        let gesture = self.tracker.update(finger, swipe, now)?;
        if self.screen.is_list() {
            self.open(self.screen, now);
        }
        match gesture {
            Gesture::Tap(point) => self.tap(point, now),
            Gesture::VolumeOpen => {
                self.open(Screen::Volume, now);
                None
            }
            Gesture::VolumeUp => self.change_volume(1, now),
            Gesture::VolumeDown => self.change_volume(-1, now),
            Gesture::NextPage => {
                match self.screen {
                    Screen::Zones => self.zones.next_page(),
                    Screen::Bluetooth => self.speakers.next_page(&self.bluetooth),
                    Screen::Skins => self.skins.next_page(),
                    Screen::Stations => self.list.next_page(&self.stations),
                    Screen::Shelf => self.shelf.next_page(),
                    // Without pages.
                    _ => {}
                }
                None
            }
            Gesture::PreviousPage => {
                match self.screen {
                    Screen::Zones => self.zones.previous_page(),
                    Screen::Bluetooth => self.speakers.previous_page(&self.bluetooth),
                    Screen::Skins => self.skins.previous_page(),
                    Screen::Stations => self.list.previous_page(&self.stations),
                    Screen::Shelf => self.shelf.previous_page(),
                    _ => {}
                }
                None
            }
        }
    }

    fn change_volume(&mut self, by: i8, now: u64) -> Option<Command> {
        self.open(Screen::Volume, now);
        self.set_volume(self.view.volume.saturating_add_signed(by))
    }

    /// `None` when it is the same as before.
    pub fn set_volume(&mut self, volume: u8) -> Option<Command> {
        let volume = volume.min(MAX_VOLUME);
        if volume == self.view.volume {
            return None;
        }
        self.view.volume = volume;
        Some(Command::SetVolume(volume))
    }

    fn tap(&mut self, point: Point, now: u64) -> Option<Command> {
        match self.screen {
            Screen::Volume | Screen::Artwork => {
                self.open(Screen::Player, now);
                None
            }
            Screen::Stations => match self.list.tap(point, &self.stations, self.view.station) {
                Tap::Nothing => None,
                Tap::Back => {
                    self.open(Screen::Player, now);
                    None
                }
                Tap::Tab(tab) => {
                    self.open_tab(tab, now);
                    None
                }
                Tap::Station(number) => {
                    self.open(Screen::Player, now);
                    if self.view.playing && self.view.station == Some(number) {
                        return None;
                    }
                    self.play(Some(number))
                }
            },
            Screen::Shelf => match self.shelf.tap(point) {
                shelf::Tap::Nothing => None,
                shelf::Tap::Close => {
                    self.open(Screen::Player, now);
                    None
                }
                shelf::Tap::Tab(tab) => {
                    self.open_tab(tab, now);
                    None
                }
                shelf::Tap::Play(index) => {
                    self.open(Screen::Player, now);
                    self.choose_track(index)
                }
            },
            Screen::Settings => match Settings::tap(point) {
                settings::Choice::Nothing => None,
                settings::Choice::Back => {
                    self.open(Screen::Player, now);
                    None
                }
                settings::Choice::Appearance => {
                    self.appearance.open();
                    self.open(Screen::Appearance, now);
                    None
                }
                settings::Choice::Timers => {
                    self.timers.open();
                    self.open(Screen::Timers, now);
                    None
                }
                settings::Choice::Equalizer => {
                    self.equalizer.open();
                    self.open(Screen::Equalizer, now);
                    None
                }
                settings::Choice::Leveling => {
                    self.leveling = !self.leveling;
                    Some(Command::SetLeveling(self.leveling))
                }
                settings::Choice::Zones => {
                    self.zones.open(self.locale.zone);
                    self.open(Screen::Zones, now);
                    None
                }
                settings::Choice::Language(language) => {
                    self.set_locale(Locale { language, ..self.locale })
                }
            },
            Screen::Zones => match self.zones.tap(point) {
                zones::Choice::Nothing => None,
                zones::Choice::Back => {
                    self.settings.open();
                    self.open(Screen::Settings, now);
                    None
                }
                zones::Choice::Zone(zone) => self.set_locale(Locale { zone, ..self.locale }),
            },
            Screen::Bluetooth => match self.speakers.tap(point, &self.bluetooth) {
                bluetooth::Choice::Nothing => None,
                bluetooth::Choice::Back => {
                    self.open(Screen::Player, now);
                    None
                }
                bluetooth::Choice::Speaker(index) => Some(Command::ChooseSpeaker(index)),
                bluetooth::Choice::Forget => Some(Command::ForgetSpeaker),
            },
            Screen::Equalizer => match Equalizer::tap(point) {
                equalizer::Choice::Nothing => None,
                equalizer::Choice::Back => {
                    self.settings.open();
                    self.open(Screen::Settings, now);
                    None
                }
                equalizer::Choice::Gains(gains) => self.change_equalizer(gains),
            },
            Screen::Timers => match Timers::tap(point, self.alarm) {
                timers::Choice::Nothing => None,
                timers::Choice::Back => {
                    self.settings.open();
                    self.open(Screen::Settings, now);
                    None
                }
                timers::Choice::Sleep(minutes) => {
                    self.set_sleep(minutes, now);
                    None
                }
                timers::Choice::Alarm(alarm) => {
                    self.set_alarm(alarm);
                    self.alarm_over = self.utc;
                    Some(Command::SetAlarm(alarm))
                }
            },
            // The finger has ended it.
            Screen::Saver => None,
            Screen::Appearance => match Appearance::tap(point, self.look) {
                appearance::Choice::Nothing => None,
                appearance::Choice::Back => {
                    self.settings.open();
                    self.open(Screen::Settings, now);
                    None
                }
                appearance::Choice::Skins => {
                    self.skins.open(self.look.skin);
                    self.open(Screen::Skins, now);
                    None
                }
                appearance::Choice::Look(look) => self.set_look(look),
            },
            Screen::Skins => match self.skins.tap(point) {
                skins::Choice::Nothing => None,
                skins::Choice::Back => {
                    self.appearance.open();
                    self.open(Screen::Appearance, now);
                    None
                }
                skins::Choice::Skin(skin) => self.set_look(Look { skin, ..self.look }),
            },
            Screen::Player => match player::hit(point) {
                Some(Target::Settings) => {
                    self.settings.open();
                    self.open(Screen::Settings, now);
                    None
                }
                Some(Target::Bluetooth) => {
                    self.speakers.open();
                    self.open(Screen::Bluetooth, now);
                    None
                }
                Some(Target::Favorite) if self.track.is_some() => {
                    self.open_tab(self.shelf.tab(), now);
                    None
                }
                Some(Target::Favorite) if self.view.station.is_some() => self.change_favorite(),
                Some(Target::StationNumber | Target::Button(Button::List)) => {
                    let tab = if self.track.is_some() { self.shelf.tab() } else { Tab::Stations };
                    self.open_tab(tab, now);
                    None
                }
                Some(Target::Button(Button::Previous)) => self.skip(-1),
                Some(Target::Button(Button::Next)) => self.skip(1),
                Some(Target::Art) if self.view.art.is_some() => {
                    self.open(Screen::Artwork, now);
                    None
                }
                Some(Target::Rewind) if self.track.is_some() => {
                    self.seek(|at| at.saturating_sub(REWIND_SECONDS))
                }
                Some(Target::Forward) if self.track.is_some() => {
                    self.seek(|at| at.saturating_add(FORWARD_SECONDS))
                }
                // Like a press of the main button.
                Some(
                    Target::Button(Button::Play)
                    | Target::Favorite
                    | Target::Art
                    | Target::Rewind
                    | Target::Forward,
                )
                | None => {
                    if self.view.playing {
                        Some(self.stop())
                    } else {
                        self.resume()
                    }
                }
            },
        }
    }

    /// Shows the stations, the podcasts or the card.
    pub fn open_tab(&mut self, tab: Tab, now: u64) {
        if tab == Tab::Stations {
            self.list.open(&self.stations, self.last_station());
            self.open(Screen::Stations, now);
        } else {
            self.shelf.open(tab, self.podcast_list());
            self.open(Screen::Shelf, now);
        }
    }

    fn seek(&mut self, change: impl Fn(u32) -> u32) -> Option<Command> {
        let track = self.track.as_ref()?;
        let to = change(track.at);
        // Not behind the end.
        if track.length.is_some_and(|length| to >= length) {
            return None;
        }
        self.ringing = None;
        self.play_track_from(to)
    }

    /// Brings the display up to date.
    pub fn render<P: Panel>(&mut self, painter: &mut Painter<P>, now: u64) -> Result<(), P::Error> {
        painter.set_look(self.look);
        self.render_screen(painter, now)
    }

    fn render_screen<P: Panel>(
        &mut self,
        painter: &mut Painter<P>,
        now: u64,
    ) -> Result<(), P::Error> {
        // The finger still means what is on the display.
        if now >= self.closes_at && !self.tracker.is_pressed() {
            self.open(Screen::Player, now);
        }
        // The song is over and the next one has no picture.
        if self.screen == Screen::Artwork && self.view.art.is_none() {
            self.open(Screen::Player, now);
        }
        // Whoever sets up the Wi-Fi reads what is on the player.
        if matches!(self.screen, Screen::Player | Screen::Artwork)
            && self.look.saver != Saver::Off
            && self.view.setup.is_none()
            && self.ringing.is_none()
            && now.saturating_sub(self.touched_at) >= self.look.delay.milliseconds()
        {
            self.saver.open();
            self.open(Screen::Saver, now);
        }
        if self.screen != Screen::Artwork {
            // It takes a lot of memory.
            self.artwork = None;
        }
        let next = (self.screen, self.view.volume);
        let last = self.shown.replace(next);
        let first = last.is_none_or(|(screen, _)| screen != self.screen);
        let minute = self.view.time.map(|time| (time.hour, time.minute));
        match self.screen {
            Screen::Player => {
                painter.set_layer(Layer::Player);
                if first {
                    self.player.invalidate();
                }
                self.player.render(painter, &self.view, now)?;
                let style = self.look.meter;
                if style != MeterStyle::Off && (self.meter.advance(now) || first) {
                    painter.paint(meter::STRIP, |c| self.meter.draw(c, meter::STRIP, style))?;
                }
                Ok(())
            }
            Screen::Artwork => {
                painter.set_layer(Layer::Plain);
                let last = core::mem::replace(&mut self.artwork, self.view.art.clone());
                match &self.artwork {
                    Some(art) if first || last != self.artwork => artwork::render(painter, art),
                    _ => Ok(()),
                }
            }
            Screen::Saver => {
                painter.set_layer(Layer::Plain);
                let what = (self.look.saver, &self.view, self.locale.language.strings());
                self.saver.render(painter, what, &mut self.meter, now)
            }
            Screen::Timers => {
                painter.set_layer(Layer::Plain);
                let station = self.alarm_station().and_then(|number| self.station(number));
                let shown = timers::Shown {
                    sleep: self.sleep.map(|(minutes, _)| minutes).zip(self.view.sleep),
                    alarm: self.alarm,
                    station: station.map(|station| station.name.clone()).unwrap_or_default(),
                    minute,
                };
                self.timers.render(painter, shown)
            }
            Screen::Equalizer => {
                painter.set_layer(Layer::Plain);
                self.equalizer.render(painter, self.gains, minute)
            }
            Screen::Volume => {
                painter.set_layer(Layer::Plain);
                if last == Some(next) {
                    return Ok(());
                }
                volume::render(painter, &self.view, self.strings(), first)
            }
            Screen::Stations => {
                painter.set_layer(Layer::Plain);
                let current = self.view.station;
                let what = (&self.stations[..], self.revision, &self.logos);
                self.list.render(painter, what, current, minute)
            }
            Screen::Shelf => {
                painter.set_layer(Layer::Plain);
                let playing = self.track.as_ref().map(|track| track.entry().address.as_str());
                let memory = (&self.logos, &self.places);
                self.shelf.render(painter, memory, (playing, self.view.ip.as_deref()), minute)
            }
            Screen::Settings => {
                painter.set_layer(Layer::Plain);
                self.settings.render(painter, self.locale, self.leveling, minute)
            }
            Screen::Zones => {
                painter.set_layer(Layer::Plain);
                self.zones.render(painter, self.locale, minute)
            }
            Screen::Bluetooth => {
                painter.set_layer(Layer::Plain);
                self.speakers.render(painter, &self.bluetooth, minute)
            }
            Screen::Appearance => {
                painter.set_layer(Layer::Plain);
                self.appearance.render(painter, self.look, minute)
            }
            Screen::Skins => {
                painter.set_layer(Layer::Plain);
                self.skins.render(painter, self.look.skin, minute)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::{format, vec};

    use super::*;
    use crate::{
        backdrop::Backdrop,
        clock::Zone,
        color::Color,
        geometry::Rect,
        l10n::RU,
        painter::testing,
        picture::Artwork,
        playlist,
        screens::{pager, player::Time},
        skin::Skin,
    };

    struct Nowhere;

    impl Panel for Nowhere {
        type Error = core::convert::Infallible;

        fn show(&mut self, _: Rect, _: &[Color]) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    fn app(current: Option<u16>) -> App {
        App::new(
            Locale::default(),
            Look::default(),
            playlist::parse(playlist::DEFAULT),
            current,
            12,
        )
    }

    fn tap(app: &mut App, x: i32, y: i32, now: u64) -> Option<Command> {
        assert_eq!(app.touch(Some(Point { x, y }), now), None);
        app.touch(None, now + 100)
    }

    /// 2026-12-07 in Greenwich.
    const MIDNIGHT: u32 = 1_796_601_600;

    fn with_alarm() -> App {
        let mut app = app(Some(2));
        app.set_alarm(Alarm { on: true, hour: 7, minute: 30, ..Alarm::default() });
        app.set_time(MIDNIGHT + 7 * 3600 + 29 * 60 + 59);
        assert_eq!(app.tick(0), None);
        app.set_time(MIDNIGHT + 7 * 3600 + 30 * 60);
        assert_eq!(app.tick(1000), Some(Command::SetVolume(30)));
        assert_eq!(app.tick(1010), Some(Command::Play(2)));
        app.set_playing(true, None);
        app
    }

    #[test]
    fn a_bluetooth_speaker_is_chosen() {
        let mut app = app(Some(1));
        assert_eq!(tap(&mut app, 758, 30, 0), None);
        assert!(app.wants_speakers());
        let (first, second) = (pager::wide_cell(0).center(), pager::wide_cell(1).center());
        assert_eq!(tap(&mut app, first.x, first.y, 200), None, "nothing was found yet");
        app.set_bluetooth(Bluetooth {
            found: vec!["JBL".into(), "Sony".into()],
            ..Bluetooth::default()
        });
        assert_eq!(tap(&mut app, second.x, second.y, 400), Some(Command::ChooseSpeaker(1)));
        let (speaker, found) = (Some("Sony".into()), vec!["JBL".into()]);
        app.set_bluetooth(Bluetooth { speaker, found, ..Bluetooth::default() });
        assert_eq!(app.view().speaker, Some(false));
        assert_eq!(tap(&mut app, second.x, second.y, 600), Some(Command::ChooseSpeaker(0)));
        assert_eq!(tap(&mut app, first.x, first.y, 800), Some(Command::ForgetSpeaker));
        assert_eq!(tap(&mut app, pager::BACK.x + 9, pager::BACK.y + 9, 1000), None);
        assert!(!app.wants_speakers());
    }

    #[test]
    fn the_alarm_plays_the_station() {
        let mut app = with_alarm();
        app.set_on_air();
        assert_eq!(app.tick(60_000), None);
        // The connection is lost, then a touch says that the user is awake.
        app.set_playing(true, None);
        assert_eq!(app.tick(89_000), None);
        assert_eq!(app.touch(Some(Point { x: 400, y: 300 }), 89_500), None);
        assert_eq!(app.tick(200_000), None);
    }

    /// Whether the alarm rings when the clock is set to `seconds` after half past seven.
    fn rings_after_a_restart(over: Option<u32>, seconds: u32) -> bool {
        let mut app = app(Some(2));
        app.set_alarm(Alarm { on: true, hour: 7, minute: 30, ..Alarm::default() });
        app.set_alarm_over(over);
        app.set_time(MIDNIGHT + 7 * 3600 + 30 * 60 + seconds);
        app.tick(0).is_some()
    }

    #[test]
    fn a_restart_does_not_lose_the_alarm() {
        let mut app = with_alarm();
        assert_eq!(app.tick(2000), None);
        assert_eq!(app.alarm_over(), None, "still ringing");
        assert!(rings_after_a_restart(app.alarm_over(), 20));
        app.stop();
        assert_eq!(app.tick(3000), None);
        assert!(app.alarm_over().is_some());
        assert!(!rings_after_a_restart(app.alarm_over(), 20));
        // The day before.
        let yesterday = app.alarm_over().map(|over| over - 24 * 3600);
        assert!(rings_after_a_restart(yesterday, 299));
        assert!(!rings_after_a_restart(yesterday, 400), "too late");
    }

    #[test]
    fn an_alarm_set_for_tomorrow_waits_after_a_restart() {
        let mut app = app(Some(2));
        app.set_time(MIDNIGHT + 7 * 3600 + 31 * 60);
        app.open(Screen::Timers, 0);
        let taps = (0..crate::geometry::WIDTH)
            .step_by(20)
            .flat_map(|x| (60..crate::geometry::HEIGHT).step_by(20).map(move |y| (x, y)));
        let on = taps.map(|(x, y)| Point { x, y }).find(
            |&point| matches!(Timers::tap(point, app.alarm), timers::Choice::Alarm(a) if a.on),
        );
        let Point { x, y } = on.expect("a switch");
        assert!(matches!(tap(&mut app, x, y, 1000), Some(Command::SetAlarm(_))));
        assert!(!rings_after_a_restart(app.alarm_over(), 120));
    }

    #[test]
    fn the_alarm_sounds_without_the_internet() {
        let mut app = with_alarm();
        assert_eq!(app.tick(30_999), None);
        assert_eq!(app.tick(31_000), Some(Command::Ring));
        app.set_playing(true, None);
        assert_eq!(app.tick(100_000), None);
        assert_eq!(app.touch(Some(Point { x: 700, y: 440 }), 101_000), Some(Command::Stop));
        assert_eq!(app.touch(None, 101_100), None, "the button was not meant");
        assert_eq!(app.tick(200_000), None);

        let mut app = with_alarm();
        assert_eq!(app.tick(31_000), Some(Command::Ring));
        assert_eq!(app.tick(1000 + RINGING_MS), Some(Command::Stop));
    }

    #[test]
    fn the_sleep_timer_stops_the_radio() {
        let mut app = app(Some(1));
        app.set_playing(true, None);
        app.set_sleep(15, 1000);
        assert_eq!(app.view().sleep, Some(15));
        assert_eq!(app.tick(1000 + 14 * MINUTE_MS), None);
        assert_eq!(app.view().sleep, Some(1));
        assert_eq!(app.tick(1000 + 15 * MINUTE_MS), Some(Command::Stop));
        assert_eq!(app.view().sleep, None);
        assert_eq!(app.tick(1000 + 16 * MINUTE_MS), None);
    }

    /// A folder with three files is open and the second one was chosen.
    fn with_track() -> App {
        let mut app = app(Some(2));
        app.open_tab(Tab::Card, 1100);
        assert_eq!(app.missing_listing(), Some("card:/"));
        let entry = |name: &str| Entry {
            name: name.to_owned(),
            address: format!("card:/{name}"),
            seconds: None,
            ..Entry::default()
        };
        let mut entries: Vec<_> = ["a", "b", "c"].map(entry).into();
        entries.insert(0, Entry { folder: true, ..entry("z") });
        app.set_listing("card:/", Some(Listing { entries, picture: String::new() }));
        assert_eq!(app.choose_track(2), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/b", 0)));
        app.open(Screen::Player, 1200);
        app.set_playing(true, None);
        app.set_timeline(0, Some(3000));
        app.set_on_air();
        app.show_song();
        app
    }

    #[test]
    fn tracks_follow_each_other() {
        let mut app = with_track();
        assert_eq!((app.view().title.as_str(), app.view().station), ("b", None));
        assert_eq!(app.end_track(), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/c", 0)));
        assert_eq!(app.end_track(), Some(Command::Stop));
        assert_eq!(app.places().heard("card:/b"), Some(Heard::All));
        // The previous button starts the same one again, then goes back.
        app.set_timeline(0, Some(3000));
        app.set_on_air();
        app.set_elapsed(20);
        assert_eq!(app.skip(-1), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/c", 0)));
        assert_eq!(app.skip(-1), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/b", 0)));
        assert_eq!(app.skip(1), Some(Command::PlayTrack));
        assert_eq!(app.skip(1), None);
    }

    #[test]
    fn a_track_goes_on_where_it_was_stopped() {
        let mut app = with_track();
        app.set_elapsed(100);
        assert_eq!(app.view().timeline, Some(Timeline { at: 100, length: Some(3000) }));
        // The connection was lost and is there again.
        app.set_timeline(99, Some(3000));
        app.set_on_air();
        app.set_elapsed(101);
        app.set_elapsed(100);
        assert_eq!(app.track(), Some(("card:/b", 0)));
        // The buttons on both sides of the time.
        assert_eq!(tap(&mut app, 736, 308, 2000), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/b", 130)));
        assert_eq!(tap(&mut app, 60, 308, 3000), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/b", 115)));
        app.set_timeline(115, Some(3000));
        app.set_elapsed(5);
        assert_eq!(app.stop(), Command::Stop);
        app.set_playing(false, None);
        assert_eq!(app.tick(4000), Some(Command::SavePlaces));
        assert_eq!(app.tick(4010), None);
        assert_eq!(app.resume(), Some(Command::PlayTrack));
        assert_eq!(app.track(), Some(("card:/b", 120)));
        // A station takes its place.
        assert_eq!(app.play(Some(1)), Some(Command::Play(1)));
        assert_eq!((app.track(), app.view().timeline), (None, None));
        assert_eq!(app.places().start("card:/b"), 117);
    }

    #[test]
    fn the_place_is_saved_from_time_to_time() {
        let mut app = with_track();
        app.set_elapsed(100);
        // Which file it is counts too.
        assert_eq!(app.tick(PLACE_MS), Some(Command::SavePlaces));
        app.set_elapsed(150);
        assert_eq!(app.tick(PLACE_MS + 50_000), None);
        assert_eq!(app.tick(2 * PLACE_MS), Some(Command::SavePlaces));
        assert_eq!(app.places().heard("card:/b"), Some(Heard::Until(150)));
    }

    #[test]
    fn the_alarm_plays_the_station_and_not_the_track() {
        let mut app = with_track();
        app.set_alarm(Alarm { on: true, hour: 7, minute: 30, ..Alarm::default() });
        assert_eq!(app.stop(), Command::Stop);
        app.set_playing(false, None);
        app.set_time(MIDNIGHT + 7 * 3600 + 29 * 60 + 59);
        assert_eq!(app.tick(2000), Some(Command::SavePlaces));
        app.set_time(MIDNIGHT + 7 * 3600 + 30 * 60);
        assert_eq!(app.tick(3000), Some(Command::SetVolume(30)));
        assert_eq!(app.tick(3010), Some(Command::Play(2)));
    }

    #[test]
    fn the_alarm_sounds_when_the_next_file_does_not_play() {
        let mut app = with_track();
        app.set_alarm(Alarm { on: true, hour: 7, minute: 30, volume: 12, ..Alarm::default() });
        app.set_time(MIDNIGHT + 7 * 3600 + 29 * 60 + 59);
        app.set_time(MIDNIGHT + 7 * 3600 + 30 * 60);
        assert_eq!(app.tick(3000), None, "the track goes on");
        app.set_playing(true, None);
        assert_eq!(app.end_track(), Some(Command::PlayTrack));
        app.set_playing(false, None);
        assert_eq!(app.tick(4000), Some(Command::SavePlaces));
        assert_eq!(app.tick(33_000), Some(Command::Ring));
        // A choice of the user ends it, also from the web interface.
        assert_eq!(app.skip(-1), Some(Command::PlayTrack));
        app.set_playing(false, None);
        app.set_time(MIDNIGHT + 8 * 3600);
        assert!((34_000..90_000).step_by(1000).all(|now| app.tick(now) != Some(Command::Ring)));
    }

    #[test]
    fn the_timers_name_the_station_of_the_alarm() {
        let shows = |mut app: App| {
            let mut painter = testing::painter();
            app.open(Screen::Timers, 0);
            assert!(app.render(&mut painter, 100).is_ok());
            painter
        };
        let with_track = shows(with_track());
        assert!(with_track.panel() == shows(app(Some(2))).panel());
        assert!(with_track.panel() != shows(app(Some(1))).panel());
    }

    #[test]
    fn the_last_station_is_known_behind_a_track() {
        let mut app = with_track();
        let mut stations = app.stations().to_vec();
        stations.remove(0);
        app.set_stations(stations.clone());
        assert_eq!((app.view().station, app.last_station()), (None, Some(1)));
        stations.remove(0);
        app.set_stations(stations);
        assert_eq!(app.last_station(), None);
    }

    #[test]
    fn other_podcasts_are_shown_behind_the_open_one() {
        let podcast = |name: &str| Podcast {
            name: name.to_owned(),
            feed: format!("https://{name}"),
            picture: String::new(),
        };
        let mut app = app(None);
        app.set_podcasts([podcast("old"), podcast("other")].into());
        app.open_tab(Tab::Podcasts, 0);
        assert_eq!(tap(&mut app, 100, 90, 100), None);
        assert_eq!(app.missing_listing(), Some("https://old"));
        app.set_listing("https://old", Some(Listing::default()));
        app.set_podcasts([podcast("new")].into());
        assert_eq!(tap(&mut app, 735, 100, 1000), None);
        assert_eq!(tap(&mut app, 100, 90, 2000), None);
        assert_eq!(app.missing_listing(), Some("https://new"));
    }

    #[test]
    fn a_finger_that_slides_onto_the_equalizer_is_forgotten() {
        let mut app = app(Some(1));
        app.open(Screen::Equalizer, 0);
        assert_eq!(app.touch(Some(Point { x: 560, y: 440 }), 100), None);
        let slider = app.touch(Some(Point { x: 455, y: 440 }), 200);
        assert!(matches!(slider, Some(Command::SetEqualizer(_))));
        assert_eq!(app.touch(None, 300), None);
        assert_eq!(tap(&mut app, 730, 100, 3000), None);
        assert_eq!(app.screen(), Screen::Settings);
    }

    #[test]
    fn a_list_stays_open_under_the_finger() {
        let mut painter = testing::painter();
        let mut app = app(None);
        app.open_tab(Tab::Stations, 0);
        let mut renders = |app: &mut App, now| assert!(app.render(&mut painter, now).is_ok());
        assert_eq!(app.touch(Some(Point { x: 100, y: 140 }), LIST_MS - 10), None);
        renders(&mut app, LIST_MS + 10);
        assert_eq!(app.touch(None, LIST_MS + 100), Some(Command::Play(2)));
        app.open_tab(Tab::Stations, 40_000);
        renders(&mut app, 40_000 + LIST_MS);
        assert_eq!(app.screen(), Screen::Player);
    }

    #[test]
    fn a_closed_cover_is_not_kept() {
        let mut painter = testing::painter();
        let mut app = app(Some(1));
        let picture = || Picture::from_rgb(1, &[255; 3]);
        let (Some(small), Some(large)) = (picture(), picture()) else { panic!("no picture") };
        app.set_cover(Some(Art::new(Artwork { small, large })));
        app.open(Screen::Artwork, 0);
        assert!(app.render(&mut painter, 0).is_ok());
        assert!(app.artwork.is_some());
        app.set_cover(None);
        assert!(app.render(&mut painter, 10).is_ok());
        assert!(app.artwork.is_none());
    }

    #[test]
    fn the_star_needs_a_station() {
        let mut app = app(None);
        assert_eq!(
            tap(&mut app, 42, 260, 0),
            Some(Command::Play(1)),
            "like the rest of the screen"
        );
        assert_eq!(tap(&mut app, 42, 260, 1000), Some(Command::SaveStations));
        assert!(app.view().favorite);
    }

    #[test]
    fn the_equalizer_follows_the_finger() {
        let mut app = app(Some(1));
        assert_eq!(tap(&mut app, 42, 196, 0), None);
        assert_eq!(tap(&mut app, 100, 148, 1000), None);
        assert_eq!(app.screen(), Screen::Equalizer);
        let loud = Gains::default().with(0, 12);
        let finger = Some(Point { x: 50, y: 100 });
        assert_eq!(app.touch(finger, 2000), Some(Command::SetEqualizer(loud)));
        assert_eq!(app.touch(finger, 2010), None, "nothing new");
        assert_eq!(app.touch(Some(Point { x: 560, y: 150 }), 2015), None, "on a button");
        assert_eq!(app.touch(None, 2090), None);
        assert_eq!(tap(&mut app, 730, 100, 3000), None);
        assert_eq!(app.screen(), Screen::Settings);
    }

    #[test]
    fn stations_are_equally_loud_unless_it_is_turned_off() {
        let mut app = app(Some(1));
        app.open(Screen::Settings, 0);
        let Point { x, y } = settings::LEVELING.center();
        assert_eq!(tap(&mut app, x, y, 1000), Some(Command::SetLeveling(false)));
        assert_eq!(tap(&mut app, x, y, 2000), Some(Command::SetLeveling(true)));
        assert_eq!(app.screen(), Screen::Settings);
    }

    #[test]
    fn the_first_touch_only_ends_the_screensaver() {
        let backdrop = Backdrop::new(Look::default());
        let mut painter = Painter::new(Nowhere, backdrop);
        let mut app = app(Some(1));
        app.set_look(Look { saver: Saver::Dark, ..Look::default() });
        let mut shows = |app: &mut App, now| {
            assert!(app.render(&mut painter, now).is_ok());
            app.is_dark()
        };
        assert!(!shows(&mut app, 299_999));
        assert!(shows(&mut app, 300_000));
        assert_eq!(tap(&mut app, 500, 440, 400_000), None);
        assert_eq!(app.screen(), Screen::Player);
        assert!(!shows(&mut app, 400_200));
        assert_eq!(tap(&mut app, 500, 440, 401_000), Some(Command::Play(1)));
    }

    #[test]
    fn buttons() {
        let mut app = app(Some(1));
        let last = u16::try_from(app.stations.len()).ok();
        assert_eq!(tap(&mut app, 300, 440, 0), last.map(Command::Play));
        assert_eq!(tap(&mut app, 700, 440, 1000), Some(Command::Play(1)));
        assert_eq!(tap(&mut app, 500, 440, 2000), Some(Command::Play(1)));
        app.set_playing(true, None);
        assert_eq!(tap(&mut app, 500, 440, 3000), Some(Command::Stop));
    }

    #[test]
    fn a_station_is_chosen_in_the_list() {
        let mut app = app(None);
        assert_eq!(tap(&mut app, 100, 440, 0), None);
        assert_eq!(app.screen(), Screen::Stations);
        assert_eq!(tap(&mut app, 100, 140, 1000), Some(Command::Play(2)));
        assert_eq!(app.screen(), Screen::Player);
        assert_eq!(app.view().station_name, "Brian FM");
    }

    #[test]
    fn the_star_marks_the_station() {
        let mut app = app(Some(3));
        assert_eq!(tap(&mut app, 42, 260, 0), Some(Command::SaveStations));
        assert!(app.view().favorite && app.stations()[2].favorite);
        assert_eq!(tap(&mut app, 700, 440, 1000), Some(Command::Play(4)));
        assert!(!app.view().favorite);
    }

    #[test]
    fn the_current_station_is_found_in_a_new_list() {
        let mut app = app(Some(3));
        let mut stations = app.stations().to_vec();
        stations.remove(0);
        app.set_stations(stations.clone());
        assert_eq!(app.view().station, Some(2));
        stations.remove(1);
        app.set_stations(stations);
        assert_eq!(app.view().station, None);
        assert_eq!(app.view().station_name, "RdMix Classic Rock", "it still plays");
        assert_eq!(app.play(Some(500)), None);
    }

    #[test]
    fn an_empty_list_plays_nothing() {
        let mut app = App::new(Locale::default(), Look::default(), Vec::new(), Some(3), 200);
        assert_eq!(app.view().station, None);
        assert_eq!(app.view().volume, 100);
        assert_eq!(tap(&mut app, 500, 440, 0), None);
        assert_eq!(tap(&mut app, 700, 440, 1000), None);
    }

    #[test]
    fn settings_change_language_and_time() {
        let mut app = app(Some(1));
        app.set_time(12 * 60 * 60);
        app.set_song(app.strings().connecting, "");
        assert_eq!(tap(&mut app, 42, 206, 0), None);
        assert_eq!(app.screen(), Screen::Settings);

        let locale = Locale { language: Language::Russian, zone: Zone::Utc };
        assert_eq!(tap(&mut app, 500, 90, 1000), Some(Command::SetLocale(locale)));
        assert_eq!(app.view().artist, RU.connecting);
        assert_eq!(tap(&mut app, 500, 90, 2000), None, "nothing new to save");

        assert_eq!(tap(&mut app, 340, 262, 3000), None);
        assert_eq!(app.screen(), Screen::Zones);
        let locale = Locale { zone: Zone::Moscow, ..locale };
        assert_eq!(tap(&mut app, 500, 376, 4000), Some(Command::SetLocale(locale)));
        assert_eq!(app.view().time, Some(Time { hour: 15, minute: 0, second: 0 }));

        assert_eq!(tap(&mut app, 735, 100, 5000), None);
        assert_eq!(app.screen(), Screen::Settings);
        assert_eq!(tap(&mut app, 735, 100, 6000), None);
        assert_eq!(app.screen(), Screen::Player);
    }

    #[test]
    fn the_look_is_chosen_behind_the_settings() {
        let mut app = app(Some(1));
        assert_eq!(tap(&mut app, 42, 206, 0), None);
        assert_eq!(tap(&mut app, 500, 148, 1000), None);
        assert_eq!(app.screen(), Screen::Appearance);
        let look = Look { crt: true, ..Look::default() };
        assert_eq!(tap(&mut app, 340, 148, 2000), Some(Command::SetLook(look)));
        let look = Look { skin: Skin::Matrix, ..look };
        assert_eq!(tap(&mut app, 340, 91, 3000), None);
        assert_eq!(app.screen(), Screen::Skins);
        assert_eq!(tap(&mut app, 100, 148, 4000), Some(Command::SetLook(look)));
        assert_eq!(tap(&mut app, 100, 148, 5000), None, "nothing new to save");
        assert_eq!(tap(&mut app, 735, 100, 6000), None);
        assert_eq!(app.screen(), Screen::Appearance);
        assert_eq!(tap(&mut app, 735, 100, 7000), None);
        assert_eq!(app.screen(), Screen::Settings);
    }

    #[test]
    fn a_swipe_changes_the_volume() {
        let mut app = app(Some(1));
        let at = |x| Some(Point { x, y: 200 });
        assert_eq!(app.touch(at(100), 0), None);
        assert_eq!(app.touch(at(130), 20), None);
        assert_eq!(app.screen(), Screen::Volume);
        assert_eq!(app.touch(at(150), 40), Some(Command::SetVolume(13)));
        assert_eq!(app.touch(at(100), 60), None, "back at the start: no direction");
        assert_eq!(app.touch(None, 80), None);
    }
}
