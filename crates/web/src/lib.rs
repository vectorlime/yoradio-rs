//! The web interface: answers the requests of a browser. The firmware and the simulator bring
//! their own servers.
//!
//! There is no password, so anyone in the home network can use it. Pages of other sites cannot: a
//! request with JSON from them needs a permission that is never given, and `Request::host` shows
//! names that only pretend to belong to the radio.

#![no_std]

extern crate alloc;

use alloc::{borrow::Cow, string::String, vec::Vec};
use core::net::Ipv4Addr;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use yoradio_net::{
    Url,
    wifi::{MAX_NAME, MAX_NETWORKS, MAX_PASSWORD, Network},
};
use yoradio_ui::{
    app::{App, Command},
    l10n::Language,
    library::Podcast,
    playlist::Station,
};
use yoradio_weather::Place;

/// The longest body of a request, in bytes.
pub const MAX_BODY: usize = 1536 * 1024;
const MAX_STATIONS: usize = 1000;
const MAX_PODCASTS: usize = 200;
/// Of a name or an address, also that of a logo, in bytes. A full list still fits into `MAX_BODY`.
const MAX_TEXT: usize = 400;
const MAX_CORRECTION: i8 = 64;
/// Of WPA2.
const MIN_PASSWORD: usize = 8;

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const SCRIPT: &str = "text/javascript; charset=utf-8";
const JSON: &str = "application/json";

/// What the page may load; the search asks the catalogue from the browser.
pub const POLICY: &str = "default-src 'self'; connect-src 'self' \
    https://*.api.radio-browser.info https://geocoding-api.open-meteo.com https://itunes.apple.com; media-src http: https:; img-src data: http: https:; frame-ancestors 'none'";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

pub struct Request {
    pub method: Method,
    pub path: String,
    /// The headers of these names; empty when they are missing.
    pub host: String,
    pub content_type: String,
    pub body: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    BadRequest,
    Forbidden,
    NotFound,
    /// Someone else has changed the list in the meantime.
    Conflict,
    /// The changes could not be saved.
    Failed,
}

impl Status {
    /// As in the first line of a response.
    pub const fn line(self) -> &'static str {
        match self {
            Self::Ok => "200 OK",
            Self::BadRequest => "400 Bad Request",
            Self::Forbidden => "403 Forbidden",
            Self::NotFound => "404 Not Found",
            Self::Conflict => "409 Conflict",
            Self::Failed => "500 Internal Server Error",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub status: Status,
    pub content_type: &'static str,
    pub body: Cow<'static, [u8]>,
}

impl Response {
    const fn file(content_type: &'static str, body: &'static str) -> Self {
        Self { status: Status::Ok, content_type, body: Cow::Borrowed(body.as_bytes()) }
    }

    const fn empty(status: Status) -> Self {
        Self { status, content_type: JSON, body: Cow::Borrowed(b"{}") }
    }

    fn json(value: &impl Serialize) -> Self {
        serde_json::to_vec(value).map_or(Self::empty(Status::Failed), |body| Self {
            status: Status::Ok,
            content_type: JSON,
            body: Cow::Owned(body),
        })
    }
}

/// What the radio keeps for the next start.
pub trait Host {
    /// Returns whether the stations are saved.
    fn save_stations(&mut self, stations: &[Station]) -> bool;
    /// Returns whether the podcasts are saved.
    fn save_podcasts(&mut self, podcasts: &[Podcast]) -> bool;
    fn networks(&self) -> Vec<Network>;
    /// Returns whether they are saved; the radio joins one of them.
    fn save_networks(&mut self, networks: Vec<Network>) -> bool;
    /// Where the weather is shown for.
    fn place(&self) -> Option<Place>;
    /// Returns whether it is saved; the radio then shows the weather there.
    fn save_place(&mut self, place: Option<Place>) -> bool;
}

#[derive(Serialize, Deserialize)]
struct StationData {
    name: String,
    url: String,
    #[serde(default)]
    volume: i8,
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    logo: String,
}

#[derive(Serialize, Deserialize)]
struct PodcastData {
    name: String,
    feed: String,
    #[serde(default)]
    picture: String,
}

#[derive(Serialize)]
struct State {
    language: &'static str,
    revision: u32,
    stations: Vec<StationData>,
    podcasts: Vec<PodcastData>,
    /// Only the names: the passwords never leave the radio.
    networks: Vec<String>,
    /// The name.
    place: Option<String>,
    max_text: usize,
}

#[derive(Serialize)]
struct Playing<'a> {
    revision: u32,
    station: Option<u16>,
    name: &'a str,
    artist: &'a str,
    title: &'a str,
    playing: bool,
    volume: u8,
    /// All stations are equally loud, and their corrections do not count.
    leveling: bool,
    /// In the home network; `None` without a connection.
    address: Option<&'a str>,
}

#[derive(Deserialize)]
struct NewStations {
    /// The one of the list that was changed.
    revision: u32,
    stations: Vec<StationData>,
}

#[derive(Deserialize)]
struct NewNetwork {
    name: String,
    /// `None` keeps the one the radio has.
    password: Option<String>,
}

#[derive(Deserialize)]
struct NewPlace {
    name: String,
    latitude: f32,
    longitude: f32,
}

#[derive(Deserialize)]
struct Play {
    station: u16,
}

#[derive(Deserialize)]
struct Volume {
    volume: u8,
}

type Answer = Result<(Response, Option<Command>), Status>;

/// Answers a request. The command is what the interface would give after a touch.
pub fn answer(
    request: &Request,
    app: &mut App,
    host: &mut impl Host,
) -> (Response, Option<Command>) {
    let answer = if !is_own_name(&request.host) {
        Err(Status::Forbidden)
    } else if request.method == Method::Get {
        get(&request.path, app, host)
    } else if !request.content_type.starts_with(JSON) {
        Err(Status::Forbidden)
    } else {
        post(request, app, host)
    };
    answer.unwrap_or_else(|status| (Response::empty(status), None))
}

/// The radio has only an address; the simulator is on the same computer as the browser.
fn is_own_name(host: &str) -> bool {
    let name = host.split(':').next().unwrap_or_default();
    name == "localhost" || name.parse::<Ipv4Addr>().is_ok()
}

fn get(path: &str, app: &App, host: &impl Host) -> Answer {
    let response = match path {
        "/" => Response::file(HTML, include_str!("../page/index.html")),
        "/style.css" => Response::file(CSS, include_str!("../page/style.css")),
        "/texts.js" => Response::file(SCRIPT, include_str!("../page/texts.js")),
        "/app.js" => Response::file(SCRIPT, include_str!("../page/app.js")),
        "/api/state" => Response::json(&state(app, host)),
        "/api/playing" => {
            let view = app.view();
            Response::json(&Playing {
                revision: app.revision(),
                station: view.station,
                name: &view.station_name,
                artist: &view.artist,
                title: &view.title,
                playing: view.playing,
                volume: view.volume,
                leveling: app.leveling(),
                address: view.ip.as_deref(),
            })
        }
        _ => return Err(Status::NotFound),
    };
    Ok((response, None))
}

fn state(app: &App, host: &impl Host) -> State {
    let stations = app.stations().iter().map(|station| StationData {
        name: station.name.clone(),
        url: station.url.clone(),
        volume: station.volume_correction,
        favorite: station.favorite,
        logo: station.logo.clone(),
    });
    let podcasts = app.podcasts().iter().map(|podcast| PodcastData {
        name: podcast.name.clone(),
        feed: podcast.feed.clone(),
        picture: podcast.picture.clone(),
    });
    State {
        language: match app.language() {
            Language::English => "en",
            Language::Russian => "ru",
        },
        revision: app.revision(),
        stations: stations.collect(),
        podcasts: podcasts.collect(),
        networks: host.networks().into_iter().map(|network| network.name).collect(),
        place: host.place().map(|place| place.name().into()),
        max_text: MAX_TEXT,
    }
}

fn post(request: &Request, app: &mut App, host: &mut impl Host) -> Answer {
    let body = &request.body;
    let command = match request.path.as_str() {
        "/api/stations" => {
            let new: NewStations = read(body)?;
            if new.revision != app.revision() {
                return Err(Status::Conflict);
            }
            let stations = stations(new.stations).ok_or(Status::BadRequest)?;
            if !host.save_stations(&stations) {
                return Err(Status::Failed);
            }
            app.set_stations(stations);
            return Ok((Response::json(&state(app, host)), None));
        }
        "/api/podcasts" => {
            let podcasts = podcasts(read(body)?).ok_or(Status::BadRequest)?;
            if !host.save_podcasts(&podcasts) {
                return Err(Status::Failed);
            }
            app.set_podcasts(podcasts);
            return Ok((Response::json(&state(app, host)), None));
        }
        "/api/networks" => {
            let networks = networks(read(body)?, &host.networks()).ok_or(Status::BadRequest)?;
            if !host.save_networks(networks) {
                return Err(Status::Failed);
            }
            return Ok((Response::json(&state(app, host)), None));
        }
        "/api/place" => {
            // `null` ends the weather.
            let place = match read::<Option<NewPlace>>(body)? {
                Some(NewPlace { name, latitude, longitude }) => {
                    Some(Place::new(&name, latitude, longitude).ok_or(Status::BadRequest)?)
                }
                None => None,
            };
            if !host.save_place(place) {
                return Err(Status::Failed);
            }
            return Ok((Response::json(&state(app, host)), None));
        }
        "/api/play" => {
            let Play { station } = read(body)?;
            Some(app.play(Some(station)).ok_or(Status::BadRequest)?)
        }
        "/api/resume" => Some(app.resume().ok_or(Status::BadRequest)?),
        "/api/stop" => Some(app.stop()),
        // Nothing happens after the last track.
        "/api/previous" => app.skip(-1),
        "/api/next" => app.skip(1),
        "/api/volume" => {
            let Volume { volume } = read(body)?;
            app.set_volume(volume)
        }
        _ => return Err(Status::NotFound),
    };
    Ok((Response::empty(Status::Ok), command))
}

fn read<T: DeserializeOwned>(body: &[u8]) -> Result<T, Status> {
    serde_json::from_slice(body).map_err(|_| Status::BadRequest)
}

/// An address that fits into the lists.
fn is_address(text: &str) -> bool {
    is_text(text, MAX_TEXT) && Url::parse(text).is_ok()
}

/// `None` when one of them does not fit into the list.
fn podcasts(new: Vec<PodcastData>) -> Option<Vec<Podcast>> {
    if new.len() > MAX_PODCASTS {
        return None;
    }
    let podcasts = new.into_iter().map(|PodcastData { name, feed, picture }| {
        let valid = is_text(&name, MAX_TEXT)
            && is_address(&feed)
            && (picture.is_empty() || is_address(&picture));
        valid.then_some(Podcast { name, feed, picture })
    });
    podcasts.collect()
}

/// `None` when one of them does not fit into the list.
fn stations(new: Vec<StationData>) -> Option<Vec<Station>> {
    if new.len() > MAX_STATIONS {
        return None;
    }
    let stations = new.into_iter().map(|station| {
        let StationData { name, url, volume, favorite, logo } = station;
        let valid = is_text(&name, MAX_TEXT)
            && is_address(&url)
            && (logo.is_empty() || is_address(&logo))
            && (-MAX_CORRECTION..=MAX_CORRECTION).contains(&volume);
        valid.then_some(Station { name, url, volume_correction: volume, favorite, logo })
    });
    stations.collect()
}

/// `None` when one of them is not valid. Without a password it must be one of the `known` ones.
fn networks(new: Vec<NewNetwork>, known: &[Network]) -> Option<Vec<Network>> {
    if new.len() > MAX_NETWORKS {
        return None;
    }
    let networks = new.into_iter().map(|NewNetwork { name, password }| {
        let Some(password) = password else {
            return known.iter().find(|network| network.name == name).cloned();
        };
        let valid = is_text(&name, MAX_NAME)
            && (password.is_empty()
                || password.len() >= MIN_PASSWORD && is_text(&password, MAX_PASSWORD));
        valid.then_some(Network { name, password })
    });
    networks.collect()
}

/// Neither empty nor too long, and without the characters that separate the fields of a file.
fn is_text(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len()) && !text.trim().is_empty() && !text.contains(char::is_control)
}

#[cfg(test)]
mod tests {
    use alloc::{borrow::ToOwned, format};

    use yoradio_ui::{l10n::Locale, playlist, skin::Look};
    use yoradio_weather::Place;

    use super::*;

    struct Fake {
        stations: Vec<Station>,
        networks: Vec<Network>,
        place: Option<Place>,
        works: bool,
    }

    impl Host for Fake {
        fn save_stations(&mut self, stations: &[Station]) -> bool {
            self.stations = stations.to_vec();
            self.works
        }

        fn save_podcasts(&mut self, _: &[Podcast]) -> bool {
            self.works
        }

        fn networks(&self) -> Vec<Network> {
            self.networks.clone()
        }

        fn save_networks(&mut self, networks: Vec<Network>) -> bool {
            self.networks = networks;
            self.works
        }

        fn place(&self) -> Option<Place> {
            self.place.clone()
        }

        fn save_place(&mut self, place: Option<Place>) -> bool {
            self.place = place;
            self.works
        }
    }

    fn radio() -> (App, Fake) {
        let stations = playlist::parse("One\thttp://one/\t0\nTwo\thttp://two/\t-3\n");
        let app = App::new(Locale::default(), Look::default(), stations, Some(2), 50);
        let home = Network { name: "Home".to_owned(), password: "secret password".to_owned() };
        (app, Fake { stations: Vec::new(), networks: [home].into(), place: None, works: true })
    }

    fn request(method: Method, path: &str, body: &str) -> Request {
        Request {
            method,
            path: path.to_owned(),
            host: "192.168.1.5".to_owned(),
            content_type: JSON.to_owned(),
            body: body.as_bytes().to_vec(),
        }
    }

    fn send((app, host): &mut (App, Fake), path: &str, body: &str) -> (Status, Option<Command>) {
        let (response, command) = answer(&request(Method::Post, path, body), app, host);
        (response.status, command)
    }

    fn load((app, host): &mut (App, Fake), path: &str) -> String {
        let (response, command) = answer(&request(Method::Get, path, ""), app, host);
        assert_eq!((response.status, command), (Status::Ok, None), "{path}");
        String::from_utf8_lossy(&response.body).into_owned()
    }

    #[test]
    fn passwords_are_never_shown() {
        let mut radio = radio();
        let state = load(&mut radio, "/api/state");
        assert!(state.contains(r#""networks":["Home"]"#) && !state.contains("secret"));
        for path in ["/", "/style.css", "/texts.js", "/app.js", "/api/playing"] {
            assert!(!load(&mut radio, path).is_empty());
        }
    }

    #[test]
    fn other_sites_are_refused() {
        let (mut app, mut host) = radio();
        let mut ask = |request: &Request| answer(request, &mut app, &mut host).0.status;
        let good = request(Method::Post, "/api/stop", "");
        assert_eq!(ask(&good), Status::Ok);
        assert_eq!(
            ask(&Request { content_type: "text/plain".to_owned(), ..good }),
            Status::Forbidden
        );
        let good = request(Method::Get, "/api/state", "");
        assert_eq!(ask(&Request { host: "evil.example".to_owned(), ..good }), Status::Forbidden);
        let good = request(Method::Get, "/api/state", "");
        assert_eq!(ask(&Request { host: "localhost:8080".to_owned(), ..good }), Status::Ok);
    }

    #[test]
    fn a_new_list_replaces_the_old_one() {
        let mut radio = radio();
        let list = |revision, stations: &str| {
            format!(r#"{{"revision":{revision},"stations":[{stations}]}}"#)
        };
        let two = r#"{"name":"Two!","url":"http://two/","volume":5,"favorite":true}"#;
        assert_eq!(send(&mut radio, "/api/stations", &list(0, two)), (Status::Ok, None));
        assert_eq!(radio.0.view().station, Some(1), "the current one has moved");
        assert_eq!(radio.0.view().station_name, "Two!");
        assert_eq!(radio.1.stations, radio.0.stations());
        assert_eq!(send(&mut radio, "/api/stations", &list(0, two)).0, Status::Conflict);

        let long = format!(r#"{{"name":"A","url":"http://{}"}}"#, "a".repeat(MAX_TEXT));
        for bad in [
            long.as_str(),
            r#"{"name":"","url":"http://a/"}"#,
            r#"{"name":"A\tB","url":"http://a/"}"#,
            r#"{"name":"A","url":"ftp://a/"}"#,
            r#"{"name":"A","url":"http://a/","volume":100}"#,
            "7",
        ] {
            assert_eq!(send(&mut radio, "/api/stations", &list(1, bad)).0, Status::BadRequest);
        }
        assert_eq!(radio.0.stations().len(), 1);

        radio.1.works = false;
        assert_eq!(send(&mut radio, "/api/stations", &list(1, "")).0, Status::Failed);
        assert_eq!(radio.0.stations().len(), 1, "what is not saved is not shown either");
    }

    #[test]
    fn networks_keep_their_passwords() {
        let mut radio = radio();
        let new = r#"[{"name":"Cafe","password":""},{"name":"Home","password":null}]"#;
        assert_eq!(send(&mut radio, "/api/networks", new).0, Status::Ok);
        let saved: Vec<_> =
            radio.1.networks.iter().map(|n| (n.name.as_str(), n.password.as_str())).collect();
        assert_eq!(saved, [("Cafe", ""), ("Home", "secret password")]);
        for bad in [r#"[{"name":"New","password":null}]"#, r#"[{"name":"New","password":"short"}]"#]
        {
            assert_eq!(send(&mut radio, "/api/networks", bad).0, Status::BadRequest);
        }
    }

    #[test]
    fn logos_need_an_address() {
        let mut radio = radio();
        let list = |logo: &str| {
            let station = format!(r#"{{"name":"A","url":"http://a/","logo":"{logo}"}}"#);
            format!(r#"{{"revision":0,"stations":[{station}]}}"#)
        };
        assert_eq!(send(&mut radio, "/api/stations", &list("a.png")).0, Status::BadRequest);
        assert_eq!(send(&mut radio, "/api/stations", &list("http://a/a.png")).0, Status::Ok);
        assert_eq!(radio.0.stations()[0].logo, "http://a/a.png");
    }

    #[test]
    fn the_place_of_the_weather() {
        let mut radio = radio();
        let kazan = r#"{"name":"Казань","latitude":55.79,"longitude":49.12}"#;
        assert_eq!(send(&mut radio, "/api/place", kazan).0, Status::Ok);
        assert!(load(&mut radio, "/api/state").contains(r#""place":"Казань""#));
        let nowhere = r#"{"name":"A","latitude":155.79,"longitude":49.12}"#;
        assert_eq!(send(&mut radio, "/api/place", nowhere).0, Status::BadRequest);
        assert_eq!(send(&mut radio, "/api/place", "null").0, Status::Ok);
        assert_eq!(radio.1.place, None);
    }

    #[test]
    fn the_player_can_be_controlled() {
        let mut radio = radio();
        let play = send(&mut radio, "/api/play", r#"{"station":1}"#);
        assert_eq!(play, (Status::Ok, Some(Command::Play(1))));
        assert_eq!(send(&mut radio, "/api/play", r#"{"station":9}"#).0, Status::BadRequest);
        let volume = send(&mut radio, "/api/volume", r#"{"volume":70}"#);
        assert_eq!(volume, (Status::Ok, Some(Command::SetVolume(70))));
        for path in ["/api/next", "/api/previous"] {
            let skip = send(&mut radio, path, "{}");
            assert!(matches!(skip, (Status::Ok, Some(Command::Play(_)))), "{path}");
        }
        assert_eq!(send(&mut radio, "/api/stop", ""), (Status::Ok, Some(Command::Stop)));
        assert_eq!(send(&mut radio, "/api/nothing", "").0, Status::NotFound);
    }

    #[test]
    fn the_page_knows_whether_corrections_count() {
        let mut radio = radio();
        assert!(load(&mut radio, "/api/playing").contains(r#""leveling":true"#));
        radio.0.set_leveling(false);
        assert!(load(&mut radio, "/api/playing").contains(r#""leveling":false"#));
    }

    #[test]
    fn podcasts_are_replaced() {
        let mut radio = radio();
        let new = r#"[{"name":"A","feed":"https://a/feed","picture":"https://a/a.jpg"},
            {"name":"B","feed":"https://b/"}]"#;
        assert_eq!(send(&mut radio, "/api/podcasts", new), (Status::Ok, None));
        assert_eq!(radio.0.podcasts().len(), 2);
        for bad in [r#"[{"name":"","feed":"https://a/"}]"#, r#"[{"name":"A","feed":"feed"}]"#] {
            assert_eq!(send(&mut radio, "/api/podcasts", bad).0, Status::BadRequest);
        }
        radio.1.works = false;
        assert_eq!(send(&mut radio, "/api/podcasts", "[]").0, Status::Failed);
        assert_eq!(radio.0.podcasts().len(), 2);
        // The button on the page goes on with whatever is on the player.
        assert_eq!(send(&mut radio, "/api/resume", "{}").1, Some(Command::Play(2)));
    }
}
