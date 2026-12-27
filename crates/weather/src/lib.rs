//! The weather of a place the user has chosen, from open-meteo.com. The requests are sent by the
//! user of the crate: the firmware or the simulator.

#![no_std]

extern crate alloc;

use alloc::{borrow::ToOwned, format, string::String};

use libm::roundf;
use serde::Deserialize;
use yoradio_ui::weather::Weather;

/// Of the name of a place, in bytes.
pub const MAX_NAME: usize = 64;
/// The longest text of a place, in bytes.
pub const MAX_TEXT: usize = MAX_NAME + 2 * "-179.99\t".len();
/// The largest answer that makes sense, in bytes.
pub const MAX_ANSWER: usize = 4096;

const MINUTE_MS: u64 = 60_000;
/// The service has something new every 15 minutes.
const PERIOD_MS: u64 = 30 * MINUTE_MS;
const RETRY_MS: u64 = 2 * MINUTE_MS;
/// Older weather is not shown any more.
const STALE_MS: u64 = 3 * 60 * MINUTE_MS;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    name: String,
    latitude: f32,
    longitude: f32,
}

impl Place {
    /// `None` when there is no such place.
    pub fn new(name: &str, latitude: f32, longitude: f32) -> Option<Self> {
        let valid = (1..=MAX_NAME).contains(&name.len())
            && !name.contains(char::is_control)
            && (-90.0..=90.0).contains(&latitude)
            && (-180.0..=180.0).contains(&longitude);
        valid.then(|| Self { name: name.to_owned(), latitude, longitude })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Reads what `text` has written.
    pub fn parse(text: &[u8]) -> Option<Self> {
        let mut fields = core::str::from_utf8(text).ok()?.splitn(3, '\t');
        let mut number = || fields.next()?.parse().ok();
        let (latitude, longitude) = (number()?, number()?);
        Self::new(fields.next()?, latitude, longitude)
    }

    /// The service does not need to know the place better than to a kilometre.
    pub fn text(&self) -> String {
        format!("{:.2}\t{:.2}\t{}", self.latitude, self.longitude, self.name)
    }

    fn address(&self) -> String {
        format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}\
             &current=temperature_2m,weather_code,wind_speed_10m&wind_speed_unit=ms",
            self.latitude, self.longitude
        )
    }
}

#[derive(Deserialize)]
struct Answer {
    current: Current,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f32,
    weather_code: u8,
    wind_speed_10m: f32,
}

/// Decides when to ask and how long an answer is good.
pub struct Watch {
    place: Option<Place>,
    /// When to ask next; `None` while an answer is on its way.
    due: Option<u64>,
    /// The answer on its way is for another place.
    outdated: bool,
    /// When the last weather arrived.
    known_at: Option<u64>,
}

impl Watch {
    pub const fn new(place: Option<Place>) -> Self {
        Self { place, due: Some(0), outdated: false, known_at: None }
    }

    /// Changes to another place. The last weather is not valid any more.
    pub fn set_place(&mut self, place: Option<Place>) {
        self.place = place;
        self.known_at = None;
        if self.due.is_some() {
            self.due = Some(0);
        } else {
            self.outdated = true;
        }
    }

    /// The address to ask now, if any. Every address needs a call of `answer`. To be called
    /// regularly while there is a network.
    pub fn request(&mut self, now: u64) -> Option<String> {
        let place = self.place.as_ref()?;
        self.due.filter(|&due| now >= due)?;
        self.due = None;
        Some(place.address())
    }

    /// Takes the body of the answer, `None` when there is none. Returns the weather if it is one.
    pub fn answer(&mut self, body: Option<&[u8]>, now: u64) -> Option<Weather> {
        if core::mem::take(&mut self.outdated) {
            self.due = Some(now);
            return None;
        }
        let answer = body.and_then(|body| serde_json::from_slice::<Answer>(body).ok());
        self.due = Some(now + if answer.is_some() { PERIOD_MS } else { RETRY_MS });
        let Current { temperature_2m, weather_code, wind_speed_10m } = answer?.current;
        let place = self.place.as_ref()?;
        self.known_at = Some(now);
        Some(Weather {
            place: place.name.clone(),
            celsius: roundf(temperature_2m) as i16,
            code: weather_code,
            wind: roundf(wind_speed_10m) as u16,
        })
    }

    /// Whether the last weather is too old; true once.
    pub fn expires(&mut self, now: u64) -> bool {
        self.known_at.take_if(|at| now.saturating_sub(*at) >= STALE_MS).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &[u8] = br#"{"latitude":55.75,"current_units":{"temperature_2m":"C"},
        "current":{"time":"2026-12-27T12:15","interval":900,"temperature_2m":-1.2,
        "weather_code":73,"wind_speed_10m":4.70}}"#;

    fn kazan() -> Option<Place> {
        Place::new("Казань", 55.788_74, 49.122_14)
    }

    #[test]
    fn places_are_stored_as_text() {
        let text = kazan().map(|place| place.text()).unwrap_or_default();
        assert_eq!(text, "55.79\t49.12\tКазань");
        assert_eq!(Place::parse(text.as_bytes()).map(|place| place.text()), Some(text));
        for bad in ["", "1\t2", "1\t2\t", "91\t0\tA", "NaN\t0\tA", "0\t181\tA", "1\t2\tA\tB"] {
            assert_eq!(Place::parse(bad.as_bytes()), None, "{bad}");
        }
        let longest = "a".repeat(MAX_NAME);
        let text = Place::new(&longest, -89.99, -179.99).map(|place| place.text().len());
        assert!(text.is_some_and(|length| length <= MAX_TEXT));
    }

    #[test]
    fn the_weather_is_asked_regularly() {
        let mut watch = Watch::new(kazan());
        let address = watch.request(5).unwrap_or_default();
        assert!(address.contains("latitude=55.79&longitude=49.12&"), "{address}");
        assert_eq!(watch.request(5), None, "one at a time");
        let weather = watch.answer(Some(ANSWER), 10);
        let expected = Weather { place: "Казань".to_owned(), celsius: -1, code: 73, wind: 5 };
        assert_eq!(weather, Some(expected));
        assert_eq!(watch.request(PERIOD_MS), None);
        assert!(watch.request(PERIOD_MS + 10).is_some());

        assert_eq!(watch.answer(Some(b"{}"), PERIOD_MS + 20), None);
        assert!(watch.request(PERIOD_MS + 20 + RETRY_MS).is_some());
        assert!(!watch.expires(STALE_MS));
        assert!(watch.expires(STALE_MS + 10));
        assert!(!watch.expires(STALE_MS + 20), "once");
        assert_eq!(Watch::new(None).request(100), None);
    }

    #[test]
    fn an_answer_for_the_last_place_is_ignored() {
        let mut watch = Watch::new(kazan());
        assert!(watch.request(0).is_some());
        watch.set_place(Place::new("London", 51.5, -0.13));
        assert_eq!(watch.request(10), None);
        assert_eq!(watch.answer(Some(ANSWER), 20), None);
        assert!(watch.request(20).is_some_and(|address| address.contains("51.50")));
        assert!(watch.answer(Some(ANSWER), 30).is_some_and(|weather| weather.place == "London"));
        watch.set_place(None);
        assert_eq!(watch.request(40), None);
    }
}
