//! Texts of the interface. The fonts cover Latin (U+0020..U+017E) and Cyrillic (U+0400..U+0491).

use alloc::{format, string::String};

use crate::{
    alarm::Days,
    clock::Zone,
    screens::{pager::Tab, player::Date},
    skin::{ClockFace, Delay, MeterStyle, Saver, Skin},
    sound::Preset,
    weather::Weather,
};

/// The name of the project, the same in every language.
pub const PROJECT: &str = "yoradio-rs";
/// A name too.
pub const BLUETOOTH: &str = "Bluetooth";

/// The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    #[default]
    English = 0,
    Russian = 1,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Russian];

    /// The number the language is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.code() == code)
    }

    pub const fn strings(self) -> &'static Strings {
        match self {
            Self::English => &EN,
            Self::Russian => &RU,
        }
    }
}

/// The Wi-Fi network of the radio itself, for entering the networks to join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub network: String,
    pub password: String,
    /// Of the web interface.
    pub address: String,
}

/// What the user chooses in the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Locale {
    pub language: Language,
    pub zone: Zone,
}

pub struct Strings {
    /// The name of the language in itself.
    pub language: &'static str,
    pub volume: &'static str,
    tabs: [&'static str; 3],
    pub loading: &'static str,
    pub no_card: &'static str,
    pub not_loaded: &'static str,
    /// An empty folder.
    pub nothing_here: &'static str,
    /// In front of the address of the web interface, and without one.
    no_podcasts: [&'static str; 2],
    /// Hours and minutes.
    length: [&'static str; 2],
    /// Before and after the time that is left.
    left: [&'static str; 2],
    seconds: &'static str,
    pub settings: &'static str,
    pub time_zone: &'static str,
    pub appearance: &'static str,
    /// The screen with the skins.
    pub skins: &'static str,
    /// In front of the name of the chosen one.
    skin: &'static str,
    pub crt: &'static str,
    pub equalizer: &'static str,
    /// Whether all stations are equally loud.
    pub leveling: &'static str,
    /// The screen with the sleep timer and the alarm.
    pub timers: &'static str,
    pub alarm: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub back: &'static str,
    pub no_favorites: &'static str,
    pub no_bluetooth: &'static str,
    /// While the radio looks for Bluetooth speakers.
    pub searching: &'static str,
    /// What to do so that it finds them.
    pub pairing: &'static str,
    /// About a Bluetooth speaker.
    pub connected: &'static str,
    pub no_answer: &'static str,
    /// Shown in place of the song.
    pub connecting: &'static str,
    pub no_connection: &'static str,
    pub cannot_play: &'static str,
    pub cannot_play_file: &'static str,
    /// In front of the name, the password and the address of `Setup`.
    setup: [&'static str; 3],
    short_volume: &'static str,
    decibels: &'static str,
    months: [&'static str; 12],
    city: fn(Zone) -> &'static str,
    skin_name: fn(Skin) -> &'static str,
    clock_face: fn(ClockFace) -> &'static str,
    meter: fn(MeterStyle) -> &'static str,
    saver: fn(Saver) -> &'static str,
    /// Around the minutes.
    delay: [&'static str; 2],
    preset: fn(Preset) -> &'static str,
    /// Hz and kHz.
    hertz: [&'static str; 2],
    /// Before and after the minutes, and without a timer.
    sleep: [&'static str; 3],
    minutes: &'static str,
    days: fn(Days) -> &'static str,
    /// By the numbers of the World Meteorological Organization.
    sky: fn(u8) -> &'static str,
    wind: [&'static str; 2],
}

impl Strings {
    pub fn volume_percent(&self, volume: u8) -> String {
        format!("{}: {volume}%", self.short_volume)
    }

    pub fn setup(&self, setup: &Setup) -> String {
        let [network, password, address] = self.setup;
        let Setup { network: name, password: key, address: ip } = setup;
        format!("{network} {name}, {password} {key}, {address} {ip}")
    }

    pub fn ip_address(&self, address: &str) -> String {
        format!("IP: {address}")
    }

    pub fn signal(&self, dbm: i8) -> String {
        format!("{dbm} {}", self.decibels)
    }

    /// Such as `December 2026`. `None` when there is no such month.
    pub fn month(&self, date: Date) -> Option<String> {
        let month = self.months.get(usize::from(date.month).checked_sub(1)?)?;
        Some(format!("{month} {}", date.year))
    }

    /// `None` when there is no such month.
    pub fn date(&self, date: Date) -> Option<String> {
        Some(format!("{} {}", date.day, self.month(date)?))
    }

    pub fn city(&self, zone: Zone) -> &'static str {
        (self.city)(zone)
    }

    pub fn skin_name(&self, skin: Skin) -> &'static str {
        (self.skin_name)(skin)
    }

    pub fn current_skin(&self, skin: Skin) -> String {
        format!("{}: {}", self.skin, self.skin_name(skin))
    }

    pub fn clock_face(&self, face: ClockFace) -> &'static str {
        (self.clock_face)(face)
    }

    pub fn meter(&self, style: MeterStyle) -> &'static str {
        (self.meter)(style)
    }

    pub fn saver(&self, saver: Saver) -> &'static str {
        (self.saver)(saver)
    }

    pub fn delay(&self, delay: Delay) -> String {
        let [before, after] = self.delay;
        format!("{before} {} {after}", delay.code())
    }

    pub fn preset(&self, preset: Preset) -> &'static str {
        (self.preset)(preset)
    }

    pub fn frequency(&self, hertz: u16) -> String {
        let [small, large] = self.hertz;
        if hertz < 1000 { format!("{hertz} {small}") } else { format!("{} {large}", hertz / 1000) }
    }

    /// `left` is the number of minutes until the radio turns itself off.
    pub fn sleep(&self, left: Option<u8>) -> String {
        let [before, after, without] = self.sleep;
        left.map_or_else(|| without.into(), |left| format!("{before} {left} {after}"))
    }

    /// A choice of the sleep timer.
    pub fn minutes(&self, minutes: u8) -> String {
        if minutes == 0 { self.off.into() } else { format!("{minutes} {}", self.minutes) }
    }

    pub fn days(&self, days: Days) -> &'static str {
        (self.days)(days)
    }

    pub fn weather(&self, weather: &Weather) -> String {
        let Weather { place, celsius, code, wind } = weather;
        let sign = if *celsius > 0 { "+" } else { "" };
        let ([before, after], sky) = (self.wind, (self.sky)(*code));
        format!("{place}: {sign}{celsius}°, {sky}, {before} {wind} {after}")
    }

    pub const fn tab(&self, tab: Tab) -> &'static str {
        self.tabs[tab as usize]
    }

    pub fn no_podcasts(&self, ip: Option<&str>) -> String {
        let [before, without] = self.no_podcasts;
        ip.map_or_else(|| without.into(), |ip| format!("{before} http://{ip}"))
    }

    /// Such as `1 h 5 min`.
    pub fn length(&self, seconds: u32) -> String {
        let [hours, minutes] = self.length;
        let all = seconds.div_ceil(60);
        match (all / 60, all % 60) {
            (0, n) => format!("{n} {minutes}"),
            (h, 0) => format!("{h} {hours}"),
            (h, n) => format!("{h} {hours} {n} {minutes}"),
        }
    }

    pub fn left(&self, seconds: u32) -> String {
        let [before, after] = self.left;
        format!("{before}{}{after}", self.length(seconds))
    }

    pub fn seconds(&self, seconds: u32) -> String {
        format!("{seconds} {}", self.seconds)
    }

    /// The messages that take the place of the song.
    pub const fn messages(&self) -> [&'static str; 6] {
        [
            self.connecting,
            self.loading,
            self.no_connection,
            self.cannot_play,
            self.cannot_play_file,
            self.alarm,
        ]
    }
}

/// Such as `UTC+5:30`.
pub fn offset(zone: Zone) -> String {
    let minutes = zone.offset();
    let sign = if minutes < 0 { '-' } else { '+' };
    let (hours, minutes) = (minutes.unsigned_abs() / 60, minutes.unsigned_abs() % 60);
    match (hours, minutes) {
        (0, 0) => "UTC".into(),
        (_, 0) => format!("UTC{sign}{hours}"),
        _ => format!("UTC{sign}{hours}:{minutes:02}"),
    }
}

pub static EN: Strings = Strings {
    language: "English",
    volume: "VOLUME",
    tabs: ["Stations", "Podcasts", "SD card"],
    loading: "Loading...",
    no_card: "No SD card, or it is not formatted as FAT32",
    not_loaded: "Could not be loaded",
    nothing_here: "Nothing to play here",
    no_podcasts: ["Add podcasts on the page", "Add podcasts in the web interface"],
    length: ["h", "min"],
    left: ["", " left"],
    seconds: "s",
    settings: "Settings",
    time_zone: "Time zone",
    appearance: "Appearance",
    skins: "Skins",
    skin: "Skin",
    crt: "Old monitor",
    equalizer: "Equalizer",
    leveling: "Same volume for all stations",
    timers: "Sleep and alarm",
    alarm: "Alarm",
    on: "On",
    off: "Off",
    back: "BACK",
    no_favorites: "No favorites yet: tap the star on the player",
    no_bluetooth: "Bluetooth does not work",
    searching: "Looking for speakers...",
    pairing: "Turn on pairing mode on the speaker",
    connected: "Connected",
    no_answer: "The speaker is not there",
    connecting: "Connecting...",
    no_connection: "No connection, trying again",
    cannot_play: "Cannot play this station",
    cannot_play_file: "Cannot play this file",
    setup: ["Join Wi-Fi", "password", "open"],
    short_volume: "Vol",
    decibels: "dBm",
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    city: |zone| match zone {
        Zone::Utc => "Universal time",
        Zone::LosAngeles => "Los Angeles",
        Zone::Denver => "Denver",
        Zone::Chicago => "Chicago",
        Zone::NewYork => "New York",
        Zone::SaoPaulo => "São Paulo",
        Zone::London => "London",
        Zone::Berlin => "Berlin",
        Zone::Budapest => "Budapest",
        Zone::Kyiv => "Kyiv",
        Zone::Kaliningrad => "Kaliningrad",
        Zone::Moscow => "Moscow",
        Zone::Minsk => "Minsk",
        Zone::Istanbul => "Istanbul",
        Zone::Samara => "Samara",
        Zone::Tbilisi => "Tbilisi",
        Zone::Yerevan => "Yerevan",
        Zone::Baku => "Baku",
        Zone::Dubai => "Dubai",
        Zone::Yekaterinburg => "Yekaterinburg",
        Zone::Almaty => "Almaty",
        Zone::Tashkent => "Tashkent",
        Zone::Delhi => "Delhi",
        Zone::Omsk => "Omsk",
        Zone::Bishkek => "Bishkek",
        Zone::Novosibirsk => "Novosibirsk",
        Zone::Krasnoyarsk => "Krasnoyarsk",
        Zone::Bangkok => "Bangkok",
        Zone::Irkutsk => "Irkutsk",
        Zone::Beijing => "Beijing",
        Zone::Yakutsk => "Yakutsk",
        Zone::Tokyo => "Tokyo",
        Zone::Vladivostok => "Vladivostok",
        Zone::Sydney => "Sydney",
        Zone::Magadan => "Magadan",
        Zone::Kamchatka => "Kamchatka",
    },
    skin_name: |skin| match skin {
        Skin::Classic => "Classic",
        Skin::Matrix => "Matrix",
        Skin::Synthpop => "Synthpop",
        Skin::Amber => "Amber",
        Skin::Aurora => "Aurora",
        Skin::Blueprint => "Blueprint",
        Skin::Paper => "Paper",
        Skin::Rust => "Rust",
        Skin::NewYear => "New Year",
        Skin::Space => "Space",
        Skin::Sunset => "Sunset",
        Skin::NightCity => "Night city",
        Skin::Vinyl => "Vinyl",
        Skin::Sakura => "Sakura",
    },
    clock_face: |face| match face {
        ClockFace::Digital => "Clock: digital",
        ClockFace::Analog => "Clock: analog",
        ClockFace::Flip => "Clock: flip",
        ClockFace::Nixie => "Clock: nixie tubes",
    },
    meter: |style| match style {
        MeterStyle::Spectrum => "Meter: spectrum",
        MeterStyle::Levels => "Meter: levels",
        MeterStyle::Off => "Meter: off",
    },
    saver: |saver| match saver {
        Saver::Off => "Saver: off",
        Saver::Clock => "Saver: clock",
        Saver::Spectrum => "Saver: spectrum",
        Saver::Dark => "Saver: dark",
    },
    delay: ["After", "min"],
    preset: |preset| match preset {
        Preset::Flat => "Flat",
        Preset::Rock => "Rock",
        Preset::Pop => "Pop",
        Preset::Jazz => "Jazz",
        Preset::Classical => "Classical",
        Preset::Bass => "Bass",
        Preset::Voice => "Voice",
    },
    hertz: ["Hz", "kHz"],
    sleep: ["Turns off in", "min", "Turn off in"],
    minutes: "min",
    days: |days| match days {
        Days::All => "Every day",
        Days::Work => "Monday to Friday",
        Days::Weekend => "On weekends",
    },
    sky: |code| match code {
        0 | 1 => "clear",
        2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=65 => "rain",
        66 | 67 => "freezing rain",
        71..=77 => "snow",
        80..=82 => "showers",
        85 | 86 => "snow showers",
        95 => "thunderstorm",
        96..=99 => "thunderstorm, hail",
        _ => "-",
    },
    wind: ["wind", "m/s"],
};

pub static RU: Strings = Strings {
    language: "Русский",
    volume: "ГРОМКОСТЬ",
    tabs: ["Станции", "Подкасты", "SD-карта"],
    loading: "Загрузка...",
    no_card: "Нет SD-карты, или она не в формате FAT32",
    not_loaded: "Не удалось загрузить",
    nothing_here: "Здесь нечего слушать",
    no_podcasts: ["Добавьте подкасты на странице", "Добавьте подкасты в веб-интерфейсе"],
    length: ["ч", "мин"],
    left: ["ещё ", ""],
    seconds: "с",
    settings: "Настройки",
    time_zone: "Часовой пояс",
    appearance: "Оформление",
    skins: "Темы",
    skin: "Тема",
    crt: "ЭЛТ-монитор",
    equalizer: "Эквалайзер",
    leveling: "Одинаковая громкость станций",
    timers: "Сон и будильник",
    alarm: "Будильник",
    on: "Включён",
    off: "Нет",
    back: "НАЗАД",
    no_favorites: "Пока пусто: нажмите звезду на экране плеера",
    no_bluetooth: "Bluetooth не работает",
    searching: "Поиск колонок...",
    pairing: "Включите на колонке режим сопряжения",
    connected: "Подключена",
    no_answer: "Колонка не отвечает",
    connecting: "Подключение...",
    no_connection: "Нет связи, пробуем снова",
    cannot_play: "Станция не играет",
    cannot_play_file: "Файл не играет",
    setup: ["Wi-Fi", "пароль", "откройте"],
    short_volume: "Звук",
    decibels: "дБм",
    months: [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ],
    city: |zone| match zone {
        Zone::Utc => "Гринвич",
        Zone::LosAngeles => "Лос-Анджелес",
        Zone::Denver => "Денвер",
        Zone::Chicago => "Чикаго",
        Zone::NewYork => "Нью-Йорк",
        Zone::SaoPaulo => "Сан-Паулу",
        Zone::London => "Лондон",
        Zone::Berlin => "Берлин",
        Zone::Budapest => "Будапешт",
        Zone::Kyiv => "Киев",
        Zone::Kaliningrad => "Калининград",
        Zone::Moscow => "Москва",
        Zone::Minsk => "Минск",
        Zone::Istanbul => "Стамбул",
        Zone::Samara => "Самара",
        Zone::Tbilisi => "Тбилиси",
        Zone::Yerevan => "Ереван",
        Zone::Baku => "Баку",
        Zone::Dubai => "Дубай",
        Zone::Yekaterinburg => "Екатеринбург",
        Zone::Almaty => "Алматы",
        Zone::Tashkent => "Ташкент",
        Zone::Delhi => "Дели",
        Zone::Omsk => "Омск",
        Zone::Bishkek => "Бишкек",
        Zone::Novosibirsk => "Новосибирск",
        Zone::Krasnoyarsk => "Красноярск",
        Zone::Bangkok => "Бангкок",
        Zone::Irkutsk => "Иркутск",
        Zone::Beijing => "Пекин",
        Zone::Yakutsk => "Якутск",
        Zone::Tokyo => "Токио",
        Zone::Vladivostok => "Владивосток",
        Zone::Sydney => "Сидней",
        Zone::Magadan => "Магадан",
        Zone::Kamchatka => "Камчатка",
    },
    skin_name: |skin| match skin {
        Skin::Classic => "Классика",
        Skin::Matrix => "Матрица",
        Skin::Synthpop => "Синтипоп",
        Skin::Amber => "Янтарь",
        Skin::Aurora => "Сияние",
        Skin::Blueprint => "Чертёж",
        Skin::Paper => "Бумага",
        Skin::Rust => "Ржавчина",
        Skin::NewYear => "Новый год",
        Skin::Space => "Космос",
        Skin::Sunset => "Закат",
        Skin::NightCity => "Ночной город",
        Skin::Vinyl => "Винил",
        Skin::Sakura => "Сакура",
    },
    clock_face: |face| match face {
        ClockFace::Digital => "Часы: цифровые",
        ClockFace::Analog => "Часы: стрелочные",
        ClockFace::Flip => "Часы: перекидные",
        ClockFace::Nixie => "Часы: ламповые",
    },
    meter: |style| match style {
        MeterStyle::Spectrum => "Индикатор: спектр",
        MeterStyle::Levels => "Индикатор: уровни",
        MeterStyle::Off => "Индикатор: нет",
    },
    saver: |saver| match saver {
        Saver::Off => "Заставка: нет",
        Saver::Clock => "Заставка: часы",
        Saver::Spectrum => "Заставка: спектр",
        Saver::Dark => "Заставка: тёмная",
    },
    delay: ["Через", "мин"],
    preset: |preset| match preset {
        Preset::Flat => "Ровно",
        Preset::Rock => "Рок",
        Preset::Pop => "Поп",
        Preset::Jazz => "Джаз",
        Preset::Classical => "Классика",
        Preset::Bass => "Бас",
        Preset::Voice => "Голос",
    },
    hertz: ["Гц", "кГц"],
    sleep: ["Выключится через", "мин", "Выключить через"],
    minutes: "мин",
    days: |days| match days {
        Days::All => "Каждый день",
        Days::Work => "По будням",
        Days::Weekend => "По выходным",
    },
    sky: |code| match code {
        0 | 1 => "ясно",
        2 => "переменная облачность",
        3 => "пасмурно",
        45 | 48 => "туман",
        51..=57 => "морось",
        61..=65 => "дождь",
        66 | 67 => "ледяной дождь",
        71..=77 => "снег",
        80..=82 => "ливень",
        85 | 86 => "снегопад",
        95 => "гроза",
        96..=99 => "гроза с градом",
        _ => "-",
    },
    wind: ["ветер", "м/с"],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_offsets() {
        let date = Date { year: 2026, month: 12, day: 7 };
        assert_eq!(EN.date(date).as_deref(), Some("7 December 2026"));
        assert_eq!(RU.date(date).as_deref(), Some("7 декабря 2026"));
        assert_eq!(RU.date(Date { month: 0, ..date }), None);
        assert_eq!(offset(Zone::Utc), "UTC");
        assert_eq!(offset(Zone::NewYork), "UTC-5");
        assert_eq!(offset(Zone::Delhi), "UTC+5:30");
    }

    #[test]
    fn lengths() {
        assert_eq!(EN.length(3600), "1 h");
        assert_eq!(EN.left(3601), "1 h 1 min left");
        assert_eq!(RU.left(59), "ещё 1 мин");
        assert!(RU.no_podcasts(Some("192.168.1.2")).ends_with("http://192.168.1.2"));
    }

    #[test]
    fn the_weather() {
        let weather = Weather { place: "Казань".into(), celsius: 5, code: 61, wind: 3 };
        assert_eq!(RU.weather(&weather), "Казань: +5°, дождь, ветер 3 м/с");
        let cold = Weather { celsius: -5, code: 40, ..weather };
        assert_eq!(EN.weather(&cold), "Казань: -5°, -, wind 3 m/s");
    }

    #[test]
    fn languages_are_stored_as_numbers() {
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
        assert_eq!(Language::from_code(200), None);
    }
}
