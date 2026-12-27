//! Local time: the time zones to choose from and their daylight saving rules.

use crate::screens::player::{Date, Time};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// When clocks are set forward by an hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Summer {
    Never,
    /// From the last Sunday of March to the last one of October, everywhere at 1:00 UTC.
    Europe,
    /// From the second Sunday of March to the first one of November, at 2:00 local time.
    America,
    /// From the first Sunday of October to the first one of April, at 2:00 standard time.
    Australia,
}

/// Named after a city; the names are in `l10n`. The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Zone {
    #[default]
    Utc = 0,
    LosAngeles = 1,
    Denver = 2,
    Chicago = 3,
    NewYork = 4,
    SaoPaulo = 5,
    London = 6,
    Berlin = 7,
    Budapest = 8,
    Kyiv = 9,
    Kaliningrad = 10,
    Moscow = 11,
    Minsk = 12,
    Istanbul = 13,
    Samara = 14,
    Tbilisi = 15,
    Yerevan = 16,
    Baku = 17,
    Dubai = 18,
    Yekaterinburg = 19,
    Almaty = 20,
    Tashkent = 21,
    Delhi = 22,
    Omsk = 23,
    Bishkek = 24,
    Novosibirsk = 25,
    Krasnoyarsk = 26,
    Bangkok = 27,
    Irkutsk = 28,
    Beijing = 29,
    Yakutsk = 30,
    Tokyo = 31,
    Vladivostok = 32,
    Sydney = 33,
    Magadan = 34,
    Kamchatka = 35,
}

impl Zone {
    /// From west to east, as the settings show them.
    pub const ALL: [Self; 36] = [
        Self::LosAngeles,
        Self::Denver,
        Self::Chicago,
        Self::NewYork,
        Self::SaoPaulo,
        Self::Utc,
        Self::London,
        Self::Berlin,
        Self::Budapest,
        Self::Kaliningrad,
        Self::Kyiv,
        Self::Minsk,
        Self::Moscow,
        Self::Istanbul,
        Self::Samara,
        Self::Tbilisi,
        Self::Yerevan,
        Self::Baku,
        Self::Dubai,
        Self::Yekaterinburg,
        Self::Almaty,
        Self::Tashkent,
        Self::Delhi,
        Self::Omsk,
        Self::Bishkek,
        Self::Novosibirsk,
        Self::Krasnoyarsk,
        Self::Bangkok,
        Self::Irkutsk,
        Self::Beijing,
        Self::Yakutsk,
        Self::Tokyo,
        Self::Vladivostok,
        Self::Sydney,
        Self::Magadan,
        Self::Kamchatka,
    ];

    /// The number the zone is stored as.
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|zone| zone.code() == code)
    }

    /// Minutes ahead of UTC in winter, and the rule for the summer.
    const fn rule(self) -> (i16, Summer) {
        match self {
            Self::LosAngeles => (-8 * 60, Summer::America),
            Self::Denver => (-7 * 60, Summer::America),
            Self::Chicago => (-6 * 60, Summer::America),
            Self::NewYork => (-5 * 60, Summer::America),
            Self::SaoPaulo => (-3 * 60, Summer::Never),
            Self::Utc => (0, Summer::Never),
            Self::London => (0, Summer::Europe),
            Self::Berlin | Self::Budapest => (60, Summer::Europe),
            Self::Kyiv => (2 * 60, Summer::Europe),
            Self::Kaliningrad => (2 * 60, Summer::Never),
            Self::Moscow | Self::Minsk | Self::Istanbul => (3 * 60, Summer::Never),
            Self::Samara | Self::Tbilisi | Self::Yerevan | Self::Baku | Self::Dubai => {
                (4 * 60, Summer::Never)
            }
            Self::Yekaterinburg | Self::Almaty | Self::Tashkent => (5 * 60, Summer::Never),
            Self::Delhi => (5 * 60 + 30, Summer::Never),
            Self::Omsk | Self::Bishkek => (6 * 60, Summer::Never),
            Self::Novosibirsk | Self::Krasnoyarsk | Self::Bangkok => (7 * 60, Summer::Never),
            Self::Irkutsk | Self::Beijing => (8 * 60, Summer::Never),
            Self::Yakutsk | Self::Tokyo => (9 * 60, Summer::Never),
            Self::Vladivostok => (10 * 60, Summer::Never),
            Self::Sydney => (10 * 60, Summer::Australia),
            Self::Magadan => (11 * 60, Summer::Never),
            Self::Kamchatka => (12 * 60, Summer::Never),
        }
    }

    /// Minutes ahead of UTC without daylight saving.
    pub const fn offset(self) -> i16 {
        self.rule().0
    }

    /// The local date and time; `utc` counts the seconds since 1970.
    pub fn local(self, utc: u32) -> (Date, Time) {
        let (minutes, summer) = self.rule();
        let (utc, winter) = (i64::from(utc), i64::from(minutes) * MINUTE);
        let year = date((utc + winter).div_euclid(DAY)).year;
        let forward = match summer {
            Summer::Never => false,
            Summer::Europe => {
                let start = last_sunday(year, 3) * DAY + HOUR;
                let end = last_sunday(year, 10) * DAY + HOUR;
                (start..end).contains(&utc)
            }
            Summer::America => {
                let start = (first_sunday(year, 3) + 7) * DAY + 2 * HOUR;
                // 2:00 in summer is 1:00 in winter.
                let end = first_sunday(year, 11) * DAY + HOUR;
                (start..end).contains(&(utc + winter))
            }
            Summer::Australia => {
                let end = first_sunday(year, 4) * DAY + 2 * HOUR;
                let start = first_sunday(year, 10) * DAY + 2 * HOUR;
                !(end..start).contains(&(utc + winter))
            }
        };
        let local = utc + winter + if forward { HOUR } else { 0 };
        let second = local.rem_euclid(DAY);
        let time = Time {
            hour: (second / HOUR) as u8,
            minute: (second % HOUR / MINUTE) as u8,
            second: (second % MINUTE) as u8,
        };
        (date(local.div_euclid(DAY)), time)
    }
}

/// Days from 1970-01-01 to a date. Years begin in March here, so that a leap day is the last one.
fn days(year: u16, month: u8, day: u8) -> i64 {
    let year = i64::from(year) - i64::from(month < 3);
    let month = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * month + 2) / 5 + i64::from(day) - 1;
    365 * year + year / 4 - year / 100 + year / 400 + day_of_year - 719_468
}

/// The reverse of `days`.
fn date(days: i64) -> Date {
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    Date { year: (era * 400 + year + next) as u16, month: month as u8, day: day as u8 }
}

/// 0 is Monday.
pub fn weekday(date: Date) -> u8 {
    // 1970-01-01 was a Thursday.
    (days(date.year, date.month, date.day) + 3).rem_euclid(7) as u8
}

/// Days from 1970-01-01, a Thursday, to the first Sunday of the month.
fn first_sunday(year: u16, month: u8) -> i64 {
    sunday_from(days(year, month, 1))
}

/// Of a month with 31 days.
fn last_sunday(year: u16, month: u8) -> i64 {
    sunday_from(days(year, month, 25))
}

fn sunday_from(day: i64) -> i64 {
    day + (3 - day).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(year: u16, month: u8, day: u8, hour: i64, minute: i64) -> u32 {
        (days(year, month, day) * DAY + hour * HOUR + minute * MINUTE) as u32
    }

    /// Month, day, hour and minute.
    fn local(zone: Zone, utc: u32) -> (u8, u8, u8, u8) {
        let (date, time) = zone.local(utc);
        (date.month, date.day, time.hour, time.minute)
    }

    #[test]
    fn dates() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2000, 3, 1), 11_017);
        assert_eq!(utc(2026, 12, 7, 20, 31), 1_796_675_460);
        for day in 0..50_000 {
            let Date { year, month, day: number } = date(day);
            assert_eq!(days(year, month, number), day);
        }
        assert_eq!(date(days(2028, 2, 28) + 1), Date { year: 2028, month: 2, day: 29 });
    }

    #[test]
    fn zones_without_summer_time() {
        assert_eq!(local(Zone::Moscow, utc(2026, 12, 31, 21, 0)), (1, 1, 0, 0));
        assert_eq!(local(Zone::Moscow, utc(2026, 7, 1, 12, 0)), (7, 1, 15, 0));
        assert_eq!(local(Zone::Delhi, utc(2026, 7, 1, 12, 0)), (7, 1, 17, 30));
        assert_eq!(local(Zone::SaoPaulo, utc(2027, 1, 1, 1, 0)), (12, 31, 22, 0));
    }

    #[test]
    fn summer_in_europe() {
        assert_eq!(local(Zone::Berlin, utc(2026, 3, 29, 0, 59)), (3, 29, 1, 59));
        assert_eq!(local(Zone::Berlin, utc(2026, 3, 29, 1, 0)), (3, 29, 3, 0));
        assert_eq!(local(Zone::Berlin, utc(2026, 10, 25, 0, 59)), (10, 25, 2, 59));
        assert_eq!(local(Zone::Berlin, utc(2026, 10, 25, 1, 0)), (10, 25, 2, 0));
    }

    #[test]
    fn summer_in_america() {
        assert_eq!(local(Zone::NewYork, utc(2026, 3, 8, 6, 59)), (3, 8, 1, 59));
        assert_eq!(local(Zone::NewYork, utc(2026, 3, 8, 7, 0)), (3, 8, 3, 0));
        assert_eq!(local(Zone::NewYork, utc(2026, 11, 1, 5, 59)), (11, 1, 1, 59));
        assert_eq!(local(Zone::NewYork, utc(2026, 11, 1, 6, 0)), (11, 1, 1, 0));
    }

    #[test]
    fn summer_in_australia() {
        assert_eq!(local(Zone::Sydney, utc(2026, 4, 4, 15, 59)), (4, 5, 2, 59));
        assert_eq!(local(Zone::Sydney, utc(2026, 4, 4, 16, 0)), (4, 5, 2, 0));
        assert_eq!(local(Zone::Sydney, utc(2026, 10, 3, 15, 59)), (10, 4, 1, 59));
        assert_eq!(local(Zone::Sydney, utc(2026, 10, 3, 16, 0)), (10, 4, 3, 0));
        assert_eq!(local(Zone::Sydney, utc(2026, 12, 31, 13, 0)), (1, 1, 0, 0));
    }

    #[test]
    fn the_list_is_complete_and_in_order() {
        assert!(Zone::ALL.is_sorted_by_key(|zone| zone.offset()));
        for code in 0..Zone::ALL.len() as u8 {
            assert_eq!(Zone::from_code(code).map(Zone::code), Some(code));
        }
        assert_eq!(Zone::from_code(200), None);
    }
}
