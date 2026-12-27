//! What the radio shows besides the stations: the weather, album covers, logos, the episodes of
//! the podcasts and the folders of the card. Decides what to load next; loading takes long and is done by
//! `carry_out` in another task.

#![no_std]

extern crate alloc;

mod cover;
mod feed;
mod folder;
mod image;

use alloc::{string::String, vec::Vec};

use yoradio_net::{
    Download, Url, fetch,
    station::{self, Connection},
};
use yoradio_ui::{
    app::App,
    library::{CARD, Listing},
    picture::{Art, Artwork, Logos, Picture},
};
use yoradio_weather::{Place, Watch};

use crate::{cover::Song, feed::Feed, image::Image};

pub use crate::folder::{Files, Item, MAX_ITEMS};

/// Of a picture, in bytes.
const MAX_FILE: usize = 512 * 1024;
/// Of the list of a podcast, in bytes, as far as it is read.
const MAX_FEED: usize = 8 * 1024 * 1024;
/// More than the picture of a phone needs.
const MAX_PIXELS: usize = 1024 * 1024;
/// Skipping through the stations should not load all their pictures.
const SETTLE_MS: u64 = 1000;

/// Something to load.
#[derive(Debug)]
pub struct Order {
    address: String,
    max: usize,
    kind: Kind,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    File,
    Artwork,
    Logo,
    Episodes,
    Folder,
}

#[derive(Debug)]
pub enum Reply {
    File(Vec<u8>),
    Artwork(Artwork),
    Logo(Picture),
    Listing(Listing),
}

#[derive(Debug)]
pub enum Error<E> {
    Fetch(station::Error<E>),
    /// It is not on the card, or there is none.
    Card,
    /// Damaged, too large or of an unknown format.
    Picture,
}

/// Loads what was ordered; `free` is the number of bytes of memory it may use.
pub fn carry_out<C: Connection>(
    order: &Order,
    free: usize,
    files: &mut impl Files,
    connect: impl FnMut(&Url) -> Result<C, C::Error>,
) -> Result<Reply, Error<C::Error>> {
    let address = &order.address;
    let path = card_path(address);
    let file = match (order.kind, path) {
        (Kind::Folder, _) => {
            let items = files.list(path.unwrap_or_default()).ok_or(Error::Card)?;
            return Ok(Reply::Listing(folder::listing(address, items)));
        }
        (Kind::Episodes, _) => {
            let episodes = episodes(address, order.max, connect).map_err(Error::Fetch)?;
            return Ok(Reply::Listing(episodes));
        }
        (_, Some(path)) => files.read(path, order.max).ok_or(Error::Card)?,
        (_, None) => fetch(address, order.max, connect).map_err(Error::Fetch)?,
    };
    if let Kind::File = order.kind {
        return Ok(Reply::File(file));
    }
    let max_pixels = (free / image::BYTES_PER_PIXEL).min(MAX_PIXELS);
    let image = Image::decode(&file, max_pixels).ok_or(Error::Picture)?;
    drop(file);
    let reply = if let Kind::Logo = order.kind {
        image.scaled(Logos::SIZE).map(Reply::Logo)
    } else {
        let sizes = (image.scaled(Artwork::SMALL), image.scaled(Artwork::LARGE));
        let (Some(small), Some(large)) = sizes else { return Err(Error::Picture) };
        Some(Reply::Artwork(Artwork { small, large }))
    };
    reply.ok_or(Error::Picture)
}

/// The path of a file or a folder on the card, with a slash in front.
fn card_path(address: &str) -> Option<&str> {
    address.starts_with(CARD).then(|| &address[CARD.len() - 1..])
}

/// The first `max` bytes of the list are enough.
fn episodes<C: Connection>(
    address: &str,
    max: usize,
    connect: impl FnMut(&Url) -> Result<C, C::Error>,
) -> Result<Listing, station::Error<C::Error>> {
    let mut download = Download::open(address, 0, connect)?;
    let (mut feed, mut data, mut count) = (Feed::new(), Vec::new(), 0);
    while count < max && download.read(&mut data)? && feed.push(&data) {
        count += data.len();
        data.clear();
    }
    Ok(feed.listing())
}

/// Who waits for the reply.
enum Asked {
    Weather,
    Search,
    Cover,
    StationLogo,
    ListLogo(String),
    Listing(String),
}

/// A picture on the player.
enum Step {
    /// Look for it after this time.
    Search(u64),
    /// It is at this address.
    Load(String),
    /// It is there, on its way, or there is none.
    Done,
}

pub struct Extras {
    watch: Watch,
    /// One at a time.
    asked: Option<Asked>,
    /// The reply on its way is not needed any more.
    outdated: bool,
    song: Song,
    cover: Step,
    /// The address of the logo of the current station.
    logo: String,
    logo_step: Step,
}

impl Extras {
    pub const fn new(place: Option<Place>) -> Self {
        Self {
            watch: Watch::new(place),
            asked: None,
            outdated: false,
            song: Song { artist: String::new(), title: String::new() },
            cover: Step::Done,
            logo: String::new(),
            logo_step: Step::Done,
        }
    }

    /// Shows the weather of another place.
    pub fn set_place(&mut self, place: Option<Place>, app: &mut App) {
        self.watch.set_place(place);
        app.set_weather(None);
    }

    /// Follows what the radio shows. Every order needs a call of `take`. To be called regularly.
    pub fn update(&mut self, app: &mut App, online: bool, now: u64) -> Option<Order> {
        if self.watch.expires(now) {
            app.set_weather(None);
        }
        self.follow(app, now);
        if self.asked.is_some() {
            return None;
        }
        if !online && let Some(feed) = app.missing_listing().filter(|a| card_path(a).is_none()) {
            let feed = String::from(feed);
            app.set_listing(&feed, None);
        }
        let (asked, address, max, kind) = self.next(app, online, now)?;
        self.asked = Some(asked);
        self.outdated = false;
        Some(Order { address, max, kind })
    }

    fn follow(&mut self, app: &mut App, now: u64) {
        let view = app.view();
        if (&self.song.artist, &self.song.title) != (&view.artist, &view.title) {
            self.song = Song { artist: view.artist.clone(), title: view.title.clone() };
            self.cover = Step::Search(now + SETTLE_MS);
            self.outdated |= matches!(self.asked, Some(Asked::Search | Asked::Cover));
            app.set_cover(None);
        }
        let logo = app.logo();
        if self.logo != logo {
            self.logo = logo.into();
            self.logo_step = Step::Search(now + SETTLE_MS);
            self.outdated |= matches!(self.asked, Some(Asked::StationLogo));
            app.set_logo(None);
        }
    }

    /// Without the internet only what is on the card.
    fn next(&mut self, app: &App, online: bool, now: u64) -> Option<(Asked, String, usize, Kind)> {
        let is_there = |address: &str| online || card_path(address).is_some();
        // Somebody looks at an empty list.
        if let Some(address) = app.missing_listing().filter(|address| is_there(address)) {
            let kind = if card_path(address).is_some() { Kind::Folder } else { Kind::Episodes };
            return Some((Asked::Listing(address.into()), address.into(), MAX_FEED, kind));
        }
        if online && let Some(address) = self.watch.request(now) {
            return Some((Asked::Weather, address, yoradio_weather::MAX_ANSWER, Kind::File));
        }
        if let Step::Search(at) = self.logo_step
            && now >= at
            && is_there(&self.logo)
        {
            self.logo_step = Step::Done;
            if !self.logo.is_empty() {
                return Some((Asked::StationLogo, self.logo.clone(), MAX_FILE, Kind::Artwork));
            }
        }
        match &self.cover {
            Step::Search(at) if online && now >= *at => {
                self.cover = Step::Done;
                if let Some(address) = self.song.address() {
                    return Some((Asked::Search, address, cover::MAX_ANSWER, Kind::File));
                }
            }
            Step::Load(address) if online => {
                let address = address.clone();
                self.cover = Step::Done;
                return Some((Asked::Cover, address, MAX_FILE, Kind::Artwork));
            }
            _ => {}
        }
        let address: String = app.missing_logo().filter(|address| is_there(address))?.into();
        Some((Asked::ListLogo(address.clone()), address, MAX_FILE, Kind::Logo))
    }

    /// Takes the reply to the last order, `None` when it could not be carried out.
    pub fn take(&mut self, reply: Option<Reply>, app: &mut App, now: u64) {
        let Some(asked) = self.asked.take() else { return };
        let outdated = core::mem::take(&mut self.outdated);
        match (asked, reply) {
            (Asked::Weather, reply) => {
                let body =
                    if let Some(Reply::File(body)) = &reply { Some(&body[..]) } else { None };
                if let Some(weather) = self.watch.answer(body, now) {
                    app.set_weather(Some(weather));
                }
            }
            (Asked::ListLogo(address), reply) => {
                let logo = if let Some(Reply::Logo(logo)) = reply { Some(logo) } else { None };
                app.add_logo(&address, logo);
            }
            (Asked::Listing(address), reply) => {
                let listing =
                    if let Some(Reply::Listing(listing)) = reply { Some(listing) } else { None };
                app.set_listing(&address, listing);
            }
            (Asked::Search, Some(Reply::File(answer))) if !outdated => {
                self.cover = self.song.cover(&answer).map_or(Step::Done, Step::Load);
            }
            (Asked::Cover, Some(Reply::Artwork(cover))) if !outdated => {
                app.set_cover(Some(Art::new(cover)));
            }
            (Asked::StationLogo, Some(Reply::Artwork(logo))) if !outdated => {
                app.set_logo(Some(Art::new(logo)));
            }
            // Too late, or nothing was found.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use yoradio_ui::{
        app::Command, l10n::Locale, library::Podcast, playlist, screens::pager::Tab, skin::Look,
    };

    use super::*;

    const FOUND: &[u8] = br#"{"results":[{"artistName":"A","trackName":"B",
        "artworkUrl100":"https://a/1.jpg/100x100bb.jpg"}]}"#;

    fn app() -> App {
        let list = "One\thttp://one\t0\t\thttp://one/logo.png\nTwo\thttp://two\t0\n";
        App::new(Locale::default(), Look::default(), playlist::parse(list), Some(1), 50)
    }

    fn artwork() -> Option<Reply> {
        let picture = Picture::from_rgb(1, &[0; 3])?;
        Some(Reply::Artwork(Artwork { small: picture.clone(), large: picture }))
    }

    /// Holds one folder with a picture.
    struct Card;

    impl Files for Card {
        fn list(&mut self, path: &str) -> Option<Vec<Item>> {
            let item = |name: &str| Item { name: name.into(), folder: false };
            (path == "/").then(|| ["a.mp3", "cover.jpg"].map(item).into())
        }

        fn read(&mut self, path: &str, _: usize) -> Option<Vec<u8>> {
            (path == "/cover.jpg").then(|| PHOTO.to_vec())
        }
    }

    const PHOTO: &[u8] = include_bytes!("../tests/photo.jpg");

    fn address(order: Option<Order>) -> String {
        order.map(|order| order.address).unwrap_or_default()
    }

    #[test]
    fn a_cover_takes_the_place_of_the_logo() {
        let (mut app, mut extras) = (app(), Extras::new(None));
        assert_eq!(address(extras.update(&mut app, true, 0)), "", "not at once");
        assert_eq!(address(extras.update(&mut app, false, 5000)), "", "offline");
        assert_eq!(address(extras.update(&mut app, true, 5000)), "http://one/logo.png");
        assert_eq!(address(extras.update(&mut app, true, 5000)), "", "one at a time");
        extras.take(artwork(), &mut app, 5000);
        let logo = app.view().art.clone();
        assert!(logo.is_some());

        app.set_song("A", "B");
        assert_eq!(address(extras.update(&mut app, true, 6000)), "");
        assert!(address(extras.update(&mut app, true, 7000)).contains("term=A%20B"));
        extras.take(Some(Reply::File(FOUND.to_vec())), &mut app, 7000);
        assert_eq!(address(extras.update(&mut app, true, 7000)), "https://a/1.jpg/480x480bb.jpg");
        extras.take(artwork(), &mut app, 7000);
        assert!(app.view().art.is_some() && app.view().art != logo);

        app.set_song("", "");
        assert_eq!(address(extras.update(&mut app, true, 9000)), "");
        assert_eq!(app.view().art, logo);
    }

    #[test]
    fn the_cover_of_the_last_song_comes_too_late() {
        let (mut app, mut extras) = (app(), Extras::new(None));
        extras.logo = app.logo().into();
        app.set_song("A", "B");
        assert_eq!(address(extras.update(&mut app, true, 0)), "");
        assert_ne!(address(extras.update(&mut app, true, 1000)), "");
        app.set_song("C", "D");
        assert_eq!(address(extras.update(&mut app, true, 1100)), "");
        extras.take(Some(Reply::File(FOUND.to_vec())), &mut app, 1200);
        assert_eq!(address(extras.update(&mut app, true, 1300)), "");
        assert!(address(extras.update(&mut app, true, 2100)).contains("term=C%20D"));
        extras.take(None, &mut app, 2200);
        assert_eq!(address(extras.update(&mut app, true, 9000)), "", "no second try");
    }

    struct Wire(Vec<u8>);

    impl Connection for Wire {
        type Error = ();

        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ()> {
            let count = buffer.len().min(self.0.len());
            buffer[..count].copy_from_slice(&self.0[..count]);
            self.0.drain(..count);
            Ok(count)
        }

        fn write_all(&mut self, _: &[u8]) -> Result<(), ()> {
            Ok(())
        }

        fn protected(&self) -> bool {
            true
        }
    }

    #[test]
    fn orders_are_carried_out() {
        let file = PHOTO;
        let answer = |body: &[u8]| {
            let mut answer = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
            answer.extend_from_slice(body);
            answer
        };
        let load = |kind, body: &[u8], free| {
            let order = Order { address: "http://host/".into(), max: MAX_FILE, kind };
            carry_out(&order, free, &mut Card, |_| Ok(Wire(answer(body))))
        };
        let plenty = 800 * 480 * image::BYTES_PER_PIXEL;
        assert!(
            matches!(load(Kind::File, b"text", 0), Ok(Reply::File(t)) if t == vec![b't', b'e', b'x', b't'])
        );
        let logo = load(Kind::Logo, file, plenty);
        assert!(matches!(logo, Ok(Reply::Logo(p)) if p.width() == Logos::SIZE as i32));
        let artwork = load(Kind::Artwork, file, plenty);
        assert!(
            matches!(artwork, Ok(Reply::Artwork(a)) if (a.small.width(), a.large.width()) == (120, 480))
        );
        let episodes = b"<item><title>x</title><enclosure url='http://a/b'/></item>";
        let episodes = load(Kind::Episodes, episodes, 0);
        assert!(matches!(episodes, Ok(Reply::Listing(l)) if l.entries.len() == 1));
        assert!(matches!(load(Kind::Artwork, file, plenty - 1), Err(Error::Picture)));
        assert!(matches!(load(Kind::Logo, b"text", plenty), Err(Error::Picture)));
    }

    #[test]
    fn the_card_works_without_the_internet() {
        let load = |order: &Order| {
            let none = |_: &Url| Err::<Wire, ()>(());
            carry_out(order, usize::MAX, &mut Card, none).ok()
        };
        let (mut app, mut extras) = (app(), Extras::new(None));
        app.open_tab(Tab::Card, 0);
        let order = extras.update(&mut app, false, 0);
        extras.take(order.as_ref().and_then(load), &mut app, 0);
        assert_eq!(app.missing_listing(), None);
        assert_eq!(app.choose_track(0), Some(Command::PlayTrack));
        assert!(extras.update(&mut app, false, 0).is_none());
        let order = extras.update(&mut app, false, SETTLE_MS);
        extras.take(order.as_ref().and_then(load), &mut app, SETTLE_MS);
        assert!(app.view().art.is_some());
        // The list of a podcast cannot be loaded, and this is said at once.
        let feed = Podcast { name: "x".into(), feed: "https://x/".into(), picture: String::new() };
        app.set_podcasts([feed].into());
        app.open_tab(Tab::Podcasts, 0);
        assert_eq!(app.choose_track(0), None);
        assert!(extras.update(&mut app, false, 5000).is_none());
    }
}
