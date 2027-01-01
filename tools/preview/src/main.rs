//! Draws the screens of the radio into PNG files, with the same code the firmware runs.
//!
//! usage: preview <directory> <readme directory>            writes the pictures
//!        preview --check <directory> <readme directory>    compares them with what the code draws now
//!
//! The second directory is for the pictures of the readmes, with a folder for each language.

use std::{convert::Infallible, env, fs, fs::File, io::BufReader, path::Path};

use anyhow::{Context, Result, bail, ensure};
use yoradio_ui::{
    alarm::Alarm,
    app::{App, Command, Screen},
    backdrop::Backdrop,
    bluetooth::{Bluetooth, Status},
    color::Color,
    geometry::{HEIGHT, PIXELS, Point, Rect, WIDTH},
    l10n::{Language, Locale, Setup},
    library::{Entry, Heard, Listing, Places, Podcast},
    painter::{Painter, Panel},
    picture::{Art, Artwork, Logos, Picture},
    playlist,
    screens::{
        appearance::{CLOCK_FACE, CRT, METER, SAVER, SKINS},
        pager::{BACK, DOWN, Pager, Tab, UP},
        player::{Codec, Date},
    },
    skin::{Look, Skin},
    sound::{BARS, Levels},
    weather::Weather,
};

struct Display(Vec<Color>);

impl Panel for Display {
    type Error = Infallible;

    fn show(&mut self, area: Rect, pixels: &[Color]) -> Result<(), Infallible> {
        for (row, line) in pixels.chunks_exact(area.w as usize).enumerate() {
            let start = (area.y as usize + row) * WIDTH as usize + area.x as usize;
            self.0[start..start + line.len()].copy_from_slice(line);
        }
        Ok(())
    }
}

impl Display {
    fn rgb(&self) -> Vec<u8> {
        self.0
            .iter()
            .flat_map(|&p| {
                let (r, g, b) = ((p >> 11) as u8, (p >> 5 & 0x3F) as u8, (p & 0x1F) as u8);
                [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
            })
            .collect()
    }
}

/// The radio with a finger on it.
struct Session {
    app: App,
    painter: Painter<Display>,
    now: u64,
    /// The chosen one.
    skin: Skin,
}

impl Session {
    fn new(current: Option<u16>) -> Result<Self> {
        Self::speaking(Language::default(), current)
    }

    fn speaking(language: Language, current: Option<u16>) -> Result<Self> {
        let backdrop = Backdrop::new(Look::default());
        let app = App::new(
            Locale { language, ..Locale::default() },
            Look::default(),
            playlist::parse(playlist::DEFAULT),
            current,
            21,
        );
        let painter = Painter::new(Display(vec![0; PIXELS]), backdrop);
        let mut session = Self { app, painter, now: 0, skin: Skin::default() };
        session.render()?;
        Ok(session)
    }

    fn render(&mut self) -> Result<()> {
        self.app.render(&mut self.painter, self.now)?;
        Ok(())
    }

    fn touch(&mut self, finger: Option<(i32, i32)>) -> Result<Option<Command>> {
        self.now += 100;
        let command = self.app.touch(finger.map(|(x, y)| Point { x, y }), self.now);
        self.render()?;
        Ok(command)
    }

    fn tap(&mut self, x: i32, y: i32) -> Result<Option<Command>> {
        self.touch(Some((x, y)))?;
        self.touch(None)
    }

    /// Taps on the middle of something.
    fn press(&mut self, place: Rect) -> Result<Option<Command>> {
        let Point { x, y } = place.center();
        self.tap(x, y)
    }
}

/// A record on a sleeve, in place of a real cover.
fn record(size: usize, [r, g, b]: [u8; 3]) -> Result<Picture> {
    let middle = size as f32 / 2.0;
    let pixel = |index: usize| {
        let (x, y) = ((index % size) as f32 + 0.5 - middle, (index / size) as f32 + 0.5 - middle);
        let distance = x.hypot(y) / middle;
        let shade = 1.0 - (index / size) as f32 / size as f32 / 2.0;
        match distance {
            0.0..0.06 => [250; 3],
            0.06..0.3 => [r, g, b],
            0.3..0.85 => [20 + ((distance * 40.0) as u8 % 2) * 14; 3],
            _ => [r, g, b].map(|c| (f32::from(c) * shade) as u8),
        }
    };
    let rgb: Vec<u8> = (0..size * size).flat_map(pixel).collect();
    Picture::from_rgb(size, &rgb).context("the record has no shape")
}

/// Shows music like that of the sample song.
fn play_levels(session: &mut Session) -> Result<()> {
    const SPECTRUM: [u8; BARS] = [
        150, 205, 235, 220, 190, 170, 182, 160, 140, 155, 172, 150, 128, 135, 118, 125, 104, 110,
        92, 84, 90, 70, 52, 30,
    ];
    session.render()?;
    session.app.set_levels(&Levels { spectrum: SPECTRUM, left: 226, right: 190 });
    // Long enough for the marks to be above the bars.
    session.now += 80;
    session.render()
}

/// 2026-12-07 20:31:48
const TIME: u32 = 1_796_675_508;

/// What a readme shows, in its language.
struct Sample {
    /// The folder with the pictures.
    folder: &'static str,
    language: Language,
    song: (&'static str, &'static str),
    city: &'static str,
    podcasts: [&'static str; 2],
    episodes: [&'static str; 8],
}

const ENGLISH: Sample = Sample {
    folder: "en",
    language: Language::English,
    song: ("The Motels", "Total Control"),
    city: "Budapest",
    podcasts: ["The Rest Is History", "Наука для всех"],
    episodes: [
        "734. Dickens: The Story That Made Christmas (Part 2)",
        "733. Dickens: The Story That Made Christmas (Part 1)",
        "732. The Fall of Rome",
        "731. Napoleon in Egypt: The Battle of the Pyramids",
        "730. The First World War",
        "729. Mozart",
        "728. The Vikings",
        "727. Troy",
    ],
};

const RUSSIAN: Sample = Sample {
    folder: "ru",
    language: Language::Russian,
    song: ("Кино", "Группа крови"),
    city: "Москва",
    podcasts: ["История для всех", "Наука для всех"],
    episodes: [
        "734. Диккенс и Рождество (часть 2)",
        "733. Диккенс и Рождество (часть 1)",
        "732. Падение Рима",
        "731. Наполеон в Египте: битва у пирамид",
        "730. Первая мировая война",
        "729. Моцарт",
        "728. Викинги",
        "727. Троя",
    ],
};

/// The pictures of the skins; the classic one has pictures already.
const SKIN_PICTURES: [(&str, Skin); 13] = [
    ("skin-matrix", Skin::Matrix),
    ("skin-amber", Skin::Amber),
    ("skin-aurora", Skin::Aurora),
    ("skin-blueprint", Skin::Blueprint),
    ("skin-paper", Skin::Paper),
    ("skin-rust", Skin::Rust),
    ("skin-new-year", Skin::NewYear),
    ("skin-space", Skin::Space),
    ("skin-sunset", Skin::Sunset),
    ("skin-night-city", Skin::NightCity),
    ("skin-vinyl", Skin::Vinyl),
    ("skin-sakura", Skin::Sakura),
    ("skin-synthpop", Skin::Synthpop),
];

/// Opens the skins from the player, turns to the page of the skin, chooses it and goes back to the
/// looks.
fn choose_skin(session: &mut Session, skin: Skin) -> Result<()> {
    let mut pager = Pager::two_columns();
    let index = |skin| Skin::ALL.into_iter().position(|other| other == skin);
    pager.open(index(session.skin));
    let shown = pager.page();
    pager.open(index(skin));
    let place = pager.place(index(skin).context("no such skin")? % pager.per_page());

    session.tap(42, 206)?;
    session.tap(500, 148)?;
    ensure!(session.app.screen() == Screen::Appearance, "the looks did not open");
    session.press(SKINS)?;
    ensure!(session.app.screen() == Screen::Skins, "the skins did not open");
    for _ in shown..pager.page() {
        session.press(DOWN)?;
    }
    for _ in pager.page()..shown {
        session.press(UP)?;
    }
    let command = session.press(place)?;
    ensure!(
        matches!(command, Some(Command::SetLook(look)) if look.skin == skin),
        "the skin did not change"
    );
    session.skin = skin;
    session.press(BACK)?;
    Ok(())
}

/// Opens the looks from the player and taps on one.
fn choose_look(session: &mut Session, place: Rect) -> Result<()> {
    session.tap(42, 206)?;
    session.tap(500, 148)?;
    ensure!(session.app.screen() == Screen::Appearance, "the looks did not open");
    let command = session.press(place)?;
    ensure!(matches!(command, Some(Command::SetLook(_))), "the look did not change");
    Ok(())
}

/// Leaves the looks for the player.
fn close_look(session: &mut Session) -> Result<()> {
    session.tap(735, 100)?;
    session.tap(735, 100)?;
    ensure!(session.app.screen() == Screen::Player, "the settings did not close");
    Ok(())
}

/// Goes two clocks further: from the digital one to the one with cards.
fn choose_flip_clock(session: &mut Session) -> Result<()> {
    choose_look(session, CLOCK_FACE)?;
    session.press(CLOCK_FACE)?;
    close_look(session)
}

/// The player with a song, the weather and an alarm.
fn play_sample(sample: &Sample) -> Result<Session> {
    let mut session = Session::speaking(sample.language, Some(2))?;
    let app = &mut session.app;
    app.set_time(TIME);
    app.set_playing(true, Some((128, Codec::Aac)));
    app.set_song(sample.song.0, sample.song.1);
    app.set_weather(Some(Weather { place: sample.city.to_owned(), celsius: 7, code: 3, wind: 5 }));
    app.set_alarm(Alarm { on: true, hour: 7, minute: 30, ..Alarm::default() });
    app.set_network(Some("192.168.1.23".to_owned()), Some(-61));
    session.render()?;
    Ok(session)
}

/// Moves to the next minute, with the cards of the flip clock on their way.
fn turn_cards(session: &mut Session) -> Result<()> {
    session.app.set_time(TIME + 11);
    session.render()?;
    session.now += 500;
    session.render()?;
    session.app.set_time(TIME + 12);
    session.render()?;
    session.now += 120;
    session.render()
}

/// A speaker that is connected or will be, and two others nearby.
fn speakers(connected: bool) -> Bluetooth {
    Bluetooth {
        speaker: Some("JBL Flip 6".to_owned()),
        connected,
        found: vec!["Sony SRS-XB13".to_owned(), "20:1A:06:C3:00:7F".to_owned()],
        status: Status::Searching,
    }
}

fn open_speakers(session: &mut Session) -> Result<()> {
    session.tap(758, 30)?;
    ensure!(session.app.screen() == Screen::Bluetooth, "the speakers did not open");
    Ok(())
}

/// The pictures of one readme.
fn readme_pictures(sample: &Sample) -> Result<Vec<(&'static str, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut keep = |name, session: &Session| out.push((name, session.painter.panel().rgb()));

    // The first picture with the digital clock, the skins with the flip clock.
    let mut session = play_sample(sample)?;
    play_levels(&mut session)?;
    keep("player", &session);
    choose_flip_clock(&mut session)?;

    let color = [226, 88, 34];
    let (small, large) = (record(Artwork::SMALL, color)?, record(Artwork::LARGE, color)?);
    session.app.set_cover(Some(Art::new(Artwork { small, large })));
    play_levels(&mut session)?;
    keep("cover", &session);
    session.app.set_cover(None);

    for (name, skin) in [
        ("aurora", Skin::Aurora),
        ("matrix", Skin::Matrix),
        ("rust", Skin::Rust),
        ("crt", Skin::Synthpop),
    ] {
        choose_skin(&mut session, skin)?;
        if name == "crt" {
            session.press(CRT)?;
        }
        close_look(&mut session)?;
        play_levels(&mut session)?;
        keep(name, &session);
    }

    // The clocks and the screensavers with the classic skin.
    let mut session = play_sample(sample)?;
    choose_flip_clock(&mut session)?;
    turn_cards(&mut session)?;
    keep("clock-flip-moving", &session);
    choose_look(&mut session, CLOCK_FACE)?;
    close_look(&mut session)?;
    session.app.set_time(TIME + 58);
    session.render()?;
    keep("clock-nixie", &session);
    for name in ["saver-clock", "saver-spectrum"] {
        choose_look(&mut session, SAVER)?;
        close_look(&mut session)?;
        session.now += 300_000;
        play_levels(&mut session)?;
        ensure!(session.app.screen() == Screen::Saver, "the screensaver did not come");
        keep(name, &session);
        session.tap(400, 240)?;
        ensure!(session.app.screen() == Screen::Player, "the screensaver did not end");
    }

    // A radio of its own: the clocks above are in the next minute.
    let mut session = play_sample(sample)?;
    session.tap(42, 206)?;
    session.tap(500, 205)?;
    session.tap(340, 148)?;
    ensure!(session.app.screen() == Screen::Timers, "the timers did not open");
    keep("timers", &session);

    let mut session = play_sample(sample)?;
    open_speakers(&mut session)?;
    session.app.set_bluetooth(speakers(true));
    session.render()?;
    keep("bluetooth", &session);

    let mut session = play_sample(sample)?;
    session.app.set_weather(None);
    choose_flip_clock(&mut session)?;
    session.tap(60, 30)?;
    session.press(Tab::Podcasts.place())?;
    add_podcasts(&mut session, sample)?;
    session.press(Pager::wide().place(0))?;
    add_episodes(&mut session, sample)?;
    keep("episodes", &session);
    play_episode(&mut session)?;
    keep("podcast", &session);
    Ok(out)
}

/// The screens in an order that also exercises the partial updates between them.
fn pictures() -> Result<Vec<(&'static str, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut session = Session::new(Some(2))?;
    let mut keep = |name, session: &Session| out.push((name, session.painter.panel().rgb()));
    keep("player-start", &session);

    let app = &mut session.app;
    app.set_time(TIME);
    app.set_playing(true, Some((128, Codec::Aac)));
    app.set_song("The Motels", "Total Control");
    app.set_weather(Some(Weather { place: "Budapest".to_owned(), celsius: 7, code: 3, wind: 5 }));
    app.set_alarm(Alarm { on: true, hour: 7, minute: 30, ..Alarm::default() });
    app.set_network(Some("192.168.1.23".to_owned()), Some(-61));
    play_levels(&mut session)?;
    keep("player-playing", &session);
    // The bars are gone when the next screens are drawn.
    session.now += 10_000;
    session.render()?;
    session.app.set_unprotected(true);
    session.render()?;
    keep("player-unprotected", &session);
    session.app.set_unprotected(false);
    session.render()?;

    open_speakers(&mut session)?;
    keep("bluetooth-unavailable", &session);
    session.app.set_bluetooth(Bluetooth { status: Status::Searching, ..Bluetooth::default() });
    session.render()?;
    keep("bluetooth-searching", &session);
    session.app.set_bluetooth(speakers(false));
    session.render()?;
    keep("bluetooth-connecting", &session);
    session.press(BACK)?;
    keep("player-bluetooth-connecting", &session);
    session.app.set_bluetooth(speakers(true));
    session.render()?;
    keep("player-bluetooth", &session);
    session.app.set_bluetooth(Bluetooth::default());
    session.render()?;

    session.tap(60, 30)?;
    ensure!(session.app.screen() == Screen::Stations, "the station list did not open");
    keep("stations", &session);
    for _ in 1..5 {
        session.tap(735, 350)?;
    }
    keep("stations-last-page", &session);
    session.tap(735, 100)?;
    ensure!(session.app.screen() == Screen::Player, "the station list did not close");

    for x in [300, 330, 345] {
        session.touch(Some((x, 200)))?;
    }
    ensure!(session.app.view().volume == 22, "the swipe did not change the volume");
    keep("volume", &session);
    session.touch(None)?;
    session.tap(400, 200)?;

    session.tap(42, 206)?;
    ensure!(session.app.screen() == Screen::Settings, "the settings did not open");
    keep("settings", &session);
    session.tap(500, 90)?;
    session.tap(340, 262)?;
    ensure!(session.app.screen() == Screen::Zones, "the time zones did not open");
    session.tap(500, 376)?;
    keep("zones-russian", &session);
    session.tap(735, 100)?;
    keep("settings-russian", &session);
    session.tap(100, 148)?;
    session.tap(560, 148)?;
    ensure!(session.app.screen() == Screen::Equalizer, "the equalizer did not open");
    keep("equalizer-russian", &session);
    session.tap(735, 100)?;
    session.tap(500, 205)?;
    session.tap(340, 148)?;
    ensure!(session.app.screen() == Screen::Timers, "the timers did not open");
    keep("timers-russian", &session);
    session.tap(735, 100)?;
    session.tap(735, 100)?;
    session.app.set_song("Кино", "Группа крови – «Звезда по имени Солнце»");
    session.render()?;
    keep("player-russian", &session);
    session.tap(60, 30)?;
    keep("stations-russian", &session);
    session.tap(735, 100)?;

    for (name, skin) in SKIN_PICTURES {
        choose_skin(&mut session, skin)?;
        session.tap(735, 100)?;
        session.tap(735, 100)?;
        ensure!(session.app.screen() == Screen::Player, "the settings did not close");
        keep(name, &session);
    }
    choose_look(&mut session, CRT)?;
    keep("appearance-crt", &session);
    session.tap(735, 100)?;
    session.tap(735, 100)?;
    keep("player-crt", &session);

    // Without the effect, with the classic skin and the next clock.
    choose_look(&mut session, CRT)?;
    close_look(&mut session)?;
    choose_skin(&mut session, Skin::Classic)?;
    session.press(CLOCK_FACE)?;
    close_look(&mut session)?;
    keep("clock-analog", &session);
    choose_look(&mut session, CLOCK_FACE)?;
    session.tap(735, 100)?;
    session.tap(735, 100)?;
    keep("clock-flip", &session);
    turn_cards(&mut session)?;
    keep("clock-flip-moving", &session);

    let color = [226, 88, 34];
    let (small, large) = (record(Artwork::SMALL, color)?, record(Artwork::LARGE, color)?);
    session.app.set_cover(Some(Art::new(Artwork { small, large })));
    session.render()?;
    keep("player-cover", &session);
    session.tap(150, 230)?;
    ensure!(session.app.screen() == Screen::Artwork, "the cover did not open");
    keep("cover", &session);
    session.tap(150, 230)?;
    ensure!(session.app.screen() == Screen::Player, "the cover did not close");
    session.tap(60, 30)?;
    let mut hue = 0u8;
    while let Some(address) = session.app.missing_logo().map(str::to_owned) {
        hue = hue.wrapping_add(50);
        session.app.add_logo(&address, Some(record(Logos::SIZE, [hue, 90, 255 - hue])?));
        session.render()?;
    }
    keep("stations-logos", &session);
    session.tap(735, 100)?;
    session.app.set_cover(None);

    choose_look(&mut session, CLOCK_FACE)?;
    close_look(&mut session)?;
    session.app.set_time(TIME + 58);
    session.render()?;
    keep("clock-nixie", &session);
    session.app.set_time(TIME + 12);
    // Through the other clocks back to the cards.
    choose_flip_clock(&mut session)?;
    choose_look(&mut session, CLOCK_FACE)?;
    close_look(&mut session)?;

    // The levels instead of the spectrum, then the screensavers.
    session.tap(42, 206)?;
    session.tap(500, 148)?;
    session.press(METER)?;
    session.tap(735, 100)?;
    session.tap(735, 100)?;
    play_levels(&mut session)?;
    keep("player-levels", &session);
    for name in ["saver-clock", "saver-spectrum"] {
        session.tap(42, 206)?;
        session.tap(500, 148)?;
        session.press(SAVER)?;
        if name == "saver-clock" {
            keep("appearance", &session);
            session.press(SKINS)?;
            keep("skins", &session);
            session.press(BACK)?;
        }
        session.tap(735, 100)?;
        session.tap(735, 100)?;
        session.now += 300_000;
        play_levels(&mut session)?;
        ensure!(session.app.screen() == Screen::Saver, "the screensaver did not come");
        keep(name, &session);
        session.tap(400, 240)?;
        ensure!(session.app.screen() == Screen::Player, "the screensaver did not end");
    }

    let mut session = Session::new(None)?;
    keep("player-no-station", &session);
    let command = session.tap(42, 260)?;
    ensure!(command == Some(Command::Play(1)), "there is a star without a station");
    keep("player-first-station", &session);

    let mut session = Session::new(Some(2))?;
    session.app.set_setup(Some(Setup {
        network: "yoRadio".to_owned(),
        password: "k7mw3xqd".to_owned(),
        address: "192.168.4.1".to_owned(),
    }));
    session.render()?;
    keep("player-setup", &session);
    for _ in 0..2 {
        let command = session.tap(42, 260)?;
        ensure!(command == Some(Command::SaveStations), "the star did not change");
    }
    session.tap(42, 260)?;
    session.tap(60, 30)?;
    session.tap(735, 437)?;
    keep("stations-favorites", &session);
    out.append(&mut shelf_pictures()?);
    Ok(out)
}

/// An entry of a list with the minutes it lasts.
fn entry(name: &str, address: String, minutes: Option<u32>) -> Entry {
    let seconds = minutes.map(|minutes| minutes * 60);
    Entry { name: name.to_owned(), address, seconds, ..Entry::default() }
}

/// Fills the list of podcasts, with pictures.
fn add_podcasts(session: &mut Session, sample: &Sample) -> Result<()> {
    let podcast = |(name, host): (&str, &str)| Podcast {
        name: name.to_owned(),
        feed: format!("https://{host}/feed"),
        picture: format!("https://{host}/picture.jpg"),
    };
    let [first, second] = sample.podcasts;
    let podcasts = [(first, "history"), (second, "science")];
    session.app.set_podcasts(podcasts.map(podcast).into());
    for color in [[200, 60, 50], [40, 120, 200]] {
        let address = session.app.missing_logo().context("no picture is missing")?.to_owned();
        session.app.add_logo(&address, Some(record(Logos::SIZE, color)?));
    }
    session.render()
}

/// Fills the opened podcast; one episode is heard in part and one to the end.
fn add_episodes(session: &mut Session, sample: &Sample) -> Result<()> {
    let mut entries: Vec<_> = (0u8..)
        .zip(sample.episodes)
        .map(|(index, title)| Entry {
            date: Some(Date { year: 2026, month: 12, day: 24 - index * 3 }),
            ..entry(title, format!("https://history/{index}.mp3"), Some(48 + 3 * u32::from(index)))
        })
        .collect();
    entries[3].seconds = None;
    let mut places = Places::default();
    places.set_heard("https://history/2.mp3", Heard::Until(1200), None);
    places.set_heard("https://history/4.mp3", Heard::All, None);
    session.app.set_places(places);
    let address = session.app.missing_listing().context("no list is missing")?.to_owned();
    session.app.set_listing(&address, Some(Listing { entries, picture: String::new() }));
    session.render()
}

/// Plays the second episode from the list.
fn play_episode(session: &mut Session) -> Result<()> {
    ensure!(
        session.press(Pager::wide().place(1))? == Some(Command::PlayTrack),
        "the episode does not play"
    );
    session.app.set_playing(true, Some((128, Codec::Mp3)));
    session.app.set_on_air();
    session.app.show_song();
    session.app.set_timeline(0, Some(3063));
    session.app.set_elapsed(1384);
    let color = [200, 60, 50];
    let (small, large) = (record(Artwork::SMALL, color)?, record(Artwork::LARGE, color)?);
    session.app.set_logo(Some(Art::new(Artwork { small, large })));
    play_levels(session)
}

/// Podcasts, the card and what plays from there.
fn shelf_pictures() -> Result<Vec<(&'static str, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut keep = |name, session: &Session| out.push((name, session.painter.panel().rgb()));
    let mut session = Session::new(Some(2))?;
    session.app.set_time(TIME);
    session.app.set_network(Some("192.168.1.23".to_owned()), Some(-61));
    let tab = |tab: Tab| tab.place().center();

    session.tap(60, 30)?;
    session.tap(tab(Tab::Podcasts).x, tab(Tab::Podcasts).y)?;
    keep("podcasts-none", &session);
    add_podcasts(&mut session, &ENGLISH)?;
    keep("podcasts", &session);

    let row = |index| Pager::wide().place(index).center();
    session.tap(row(0).x, row(0).y)?;
    keep("episodes-loading", &session);
    add_episodes(&mut session, &ENGLISH)?;
    keep("episodes", &session);
    play_episode(&mut session)?;
    keep("player-podcast", &session);
    session.now += 10_000;
    session.app.set_logo(None);

    session.tap(60, 30)?;
    keep("episodes-playing", &session);
    session.tap(735, 100)?;
    session.tap(tab(Tab::Card).x, tab(Tab::Card).y)?;
    let folder = |name: &str| Entry { folder: true, ..entry(name, format!("card:/{name}"), None) };
    let file = |name: &str| entry(name, format!("card:/{name}.mp3"), None);
    let entries = ["Audiobooks", "Queen – A Night at the Opera", "Кино – Группа крови"]
        .map(folder)
        .into_iter()
        .chain(["01 Overture", "02 Good Morning", "03 The Long Way Home"].map(file));
    let listing = Listing { entries: entries.collect(), picture: String::new() };
    session.app.set_listing("card:/", Some(listing));
    session.render()?;
    keep("card", &session);
    session.tap(row(4).x, row(4).y)?;
    session.app.set_playing(true, Some((900, Codec::Flac)));
    session.app.set_on_air();
    session.app.set_tags("Al Stewart", "Good Morning");
    session.app.set_timeline(0, Some(254));
    session.app.set_elapsed(37);
    session.render()?;
    choose_look(&mut session, CLOCK_FACE)?;
    session.tap(735, 100)?;
    session.tap(735, 100)?;
    keep("clock-analog-track", &session);
    Ok(out)
}

fn write(path: &Path, rgb: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(File::create(path)?, WIDTH as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgb)?;
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path).with_context(|| path.display().to_string())?;
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info()?;
    let mut rgb = vec![0; reader.output_buffer_size().context("picture too large")?];
    let info = reader.next_frame(&mut rgb)?;
    rgb.truncate(info.buffer_size());
    Ok(rgb)
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (check, directory, readme) = match args.as_slice() {
        [flag, directory, readme] if flag == "--check" => (true, directory, readme),
        [directory, readme] if directory != "--check" => (false, directory, readme),
        _ => bail!("usage: preview [--check] <directory> <readme directory>"),
    };
    let (directory, readme) = (Path::new(directory), Path::new(readme));
    let mut folders = vec![(directory.to_owned(), pictures()?)];
    for sample in [ENGLISH, RUSSIAN] {
        folders.push((readme.join(sample.folder), readme_pictures(&sample)?));
    }
    let mut changed = Vec::new();
    for (folder, pictures) in folders {
        if !check {
            fs::create_dir_all(&folder)?;
        }
        for (name, rgb) in pictures {
            let path = folder.join(format!("{name}.png"));
            if !check {
                write(&path, &rgb)?;
            } else if read(&path)? != rgb {
                changed.push(path.display().to_string());
            }
        }
    }
    ensure!(changed.is_empty(), "these screens look different now: {}", changed.join(", "));
    Ok(())
}
