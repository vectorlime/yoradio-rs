//! When the radio wakes the user.

use crate::{
    clock::{Zone, weekday},
    screens::player::{Date, Time},
};

const MINUTE: u32 = 60;
/// The minutes by which clocks are changed twice a year.
const CHANGE: u32 = 60;
const HOURS: u8 = 24;
const MINUTES: u8 = 60;
/// The minutes are chosen in steps.
const MINUTE_STEP: i8 = 5;
pub const VOLUME_STEP: i8 = 5;
const MAX_VOLUME: u8 = 100;
/// The clock may stand still for so long, for example while the memory is written.
pub const LATEST: u32 = 5 * MINUTE;

/// On which days. The numbers are stored on the board and must stay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Days {
    #[default]
    All = 0,
    /// Monday to Friday.
    Work = 1,
    /// Saturday and Sunday.
    Weekend = 2,
}

impl Days {
    pub const ALL: [Self; 3] = [Self::All, Self::Work, Self::Weekend];

    /// The first one follows the last one.
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Work,
            Self::Work => Self::Weekend,
            Self::Weekend => Self::All,
        }
    }

    /// 0 is Monday.
    const fn contains(self, weekday: u8) -> bool {
        match self {
            Self::All => true,
            Self::Work => weekday < 5,
            Self::Weekend => weekday >= 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alarm {
    pub on: bool,
    pub hour: u8,
    pub minute: u8,
    pub days: Days,
    pub volume: u8,
}

impl Default for Alarm {
    fn default() -> Self {
        Self { on: false, hour: 7, minute: 0, days: Days::All, volume: 30 }
    }
}

impl Alarm {
    /// The number it is stored as: a byte for each value.
    pub const fn code(self) -> u32 {
        let flags = self.days as u8 | (self.on as u8) << 7;
        u32::from_be_bytes([flags, self.hour, self.minute, self.volume])
    }

    /// `None` when that is not the code of an alarm.
    pub fn from_code(code: u32) -> Option<Self> {
        let [flags, hour, minute, volume] = code.to_be_bytes();
        let days = Days::ALL.into_iter().find(|&days| days as u8 == flags & 0x7F)?;
        let valid = hour < HOURS && minute < MINUTES && volume <= MAX_VOLUME;
        valid.then_some(Self { on: flags & 0x80 != 0, hour, minute, days, volume })
    }

    /// Goes round after the last hour.
    #[must_use]
    pub const fn with_hour(self, step: i8) -> Self {
        let hour = (self.hour as i8 + step).rem_euclid(HOURS as i8) as u8;
        Self { hour, ..self }
    }

    #[must_use]
    pub const fn with_minute(self, step: i8) -> Self {
        let minute = (self.minute as i8 + step * MINUTE_STEP).rem_euclid(MINUTES as i8) as u8;
        Self { minute, ..self }
    }

    /// Never silent.
    #[must_use]
    pub fn with_volume(self, step: i8) -> Self {
        let volume = self.volume.saturating_add_signed(step * VOLUME_STEP);
        Self { volume: volume.clamp(VOLUME_STEP.unsigned_abs(), MAX_VOLUME), ..self }
    }

    /// Whether it rings after `last` and not later than `now`, both in seconds since 1970. Once a
    /// day also when the clocks are changed: right after an hour that is left out, and in the first
    /// one of two that are the same.
    pub fn rings(&self, zone: Zone, last: u32, now: u32) -> bool {
        let first = last.max(now.saturating_sub(LATEST)) / MINUTE + 1;
        self.on
            && (first..=now / MINUTE).any(|minute| {
                let (date, at) = local_minute(zone, minute);
                let (_, before) = local_minute(zone, minute - 1);
                let alarm = u16::from(self.hour) * u16::from(MINUTES) + u16::from(self.minute);
                let left_out = before < alarm && alarm < at;
                let repeated = local_minute(zone, minute.saturating_sub(CHANGE)) == (date, at);
                (alarm == at || left_out) && !repeated && self.days.contains(weekday(date))
            })
    }
}

/// The local date and the minute of the day; `minute` counts from 1970.
fn local_minute(zone: Zone, minute: u32) -> (Date, u16) {
    let (date, Time { hour, minute, .. }) = zone.local(minute * MINUTE);
    (date, u16::from(hour) * u16::from(MINUTES) + u16::from(minute))
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    /// Monday 2026-12-07 07:00 in Moscow.
    const MONDAY: u32 = 1_796_616_000;

    #[test]
    fn alarms_are_stored_as_numbers() {
        let alarm = Alarm { on: true, hour: 23, minute: 55, days: Days::Weekend, volume: 100 };
        for alarm in [alarm, Alarm::default()] {
            assert_eq!(Alarm::from_code(alarm.code()), Some(alarm));
        }
        assert_eq!(Alarm::from_code(u32::MAX), None);
    }

    #[test]
    fn the_steps_stay_in_range() {
        let alarm = Alarm { hour: 0, minute: 0, volume: 5, ..Alarm::default() };
        assert_eq!(alarm.with_hour(-1).hour, 23);
        assert_eq!(alarm.with_minute(-1).minute, 55);
        assert_eq!(alarm.with_minute(1).minute, 5);
        assert_eq!(alarm.with_volume(-1).volume, 5);
        assert_eq!(Alarm { volume: 100, ..alarm }.with_volume(1).volume, 100);
    }

    #[test]
    fn it_rings_once_when_the_clocks_are_changed() {
        const DAY: u32 = 24 * 60 * MINUTE;
        // Sundays, 0:00 UTC.
        const MARCH_29: u32 = 1_774_742_400;
        const OCTOBER_25: u32 = 1_792_886_400;
        const MARCH_8: u32 = 1_772_928_000;
        const NOVEMBER_1: u32 = 1_793_491_200;
        let rings = |zone, hour, minute, day: u32| -> Vec<u32> {
            let alarm = Alarm { on: true, hour, minute, ..Alarm::default() };
            let times = (day..day + DAY).step_by(MINUTE as usize);
            let times = times.filter(|&at| alarm.rings(zone, at - 1, at));
            times.map(|at| (at - day) / MINUTE).collect()
        };
        // From 2:00 to 3:00 at 1:00 UTC, and back at 1:00 UTC.
        assert_eq!(rings(Zone::Berlin, 2, 30, MARCH_29), [60]);
        assert_eq!(rings(Zone::Berlin, 2, 0, MARCH_29), [60]);
        assert_eq!(rings(Zone::Berlin, 3, 0, MARCH_29), [60]);
        // The second one belongs to Monday.
        assert_eq!(rings(Zone::Berlin, 1, 59, MARCH_29), [59, 23 * 60 + 59]);
        assert_eq!(rings(Zone::Berlin, 2, 30, OCTOBER_25), [30]);
        assert_eq!(rings(Zone::Berlin, 3, 0, OCTOBER_25), [120]);
        // The same at 7:00 and 6:00 UTC.
        assert_eq!(rings(Zone::NewYork, 2, 30, MARCH_8), [7 * 60]);
        assert_eq!(rings(Zone::NewYork, 1, 30, NOVEMBER_1), [5 * 60 + 30]);
        for day in [MARCH_29, OCTOBER_25] {
            assert_eq!(rings(Zone::Moscow, 2, 30, day + DAY), [23 * 60 + 30]);
        }
    }

    #[test]
    fn it_rings_once_on_the_chosen_days() {
        let (_, time) = Zone::Moscow.local(MONDAY);
        let alarm = Alarm { on: true, hour: time.hour, minute: time.minute, ..Alarm::default() };
        let rings = |alarm: &Alarm, last, now| alarm.rings(Zone::Moscow, last, now);
        assert!(!rings(&alarm, MONDAY - 2, MONDAY - 1));
        assert!(rings(&alarm, MONDAY - 1, MONDAY));
        assert!(!rings(&alarm, MONDAY, MONDAY + 1));
        assert!(rings(&alarm, MONDAY - 1, MONDAY + 100), "the clock was late");
        assert!(!rings(&alarm, 0, MONDAY + 1000), "much too late");
        assert!(!rings(&Alarm { on: false, ..alarm }, MONDAY - 1, MONDAY));
        let weekend = Alarm { days: Days::Weekend, ..alarm };
        let work = Alarm { days: Days::Work, ..alarm };
        for day in 0..7 {
            let at = MONDAY + day * 24 * 60 * MINUTE;
            assert_eq!(rings(&work, at - 1, at), day < 5, "{day}");
            assert_eq!(rings(&weekend, at - 1, at), day >= 5, "{day}");
        }
    }
}
