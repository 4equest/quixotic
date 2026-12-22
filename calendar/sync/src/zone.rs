//! Conversions between UTC and the time zone configured in Windows.
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Timelike, Utc};
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::Time::{
        DYNAMIC_TIME_ZONE_INFORMATION, SystemTimeToTzSpecificLocalTimeEx,
        TzSpecificLocalTimeToSystemTimeEx,
    },
};

type Zone = DYNAMIC_TIME_ZONE_INFORMATION;

fn pack(t: NaiveDateTime) -> Option<SYSTEMTIME> {
    Some(SYSTEMTIME {
        wYear: t.year().try_into().ok()?,
        wMonth: t.month() as u16,
        wDay: t.day() as u16,
        wHour: t.hour() as u16,
        wMinute: t.minute() as u16,
        wSecond: t.second() as u16,
        ..Default::default()
    })
}
fn unpack(t: &SYSTEMTIME) -> Option<NaiveDateTime> {
    NaiveDate::from_ymd_opt(t.wYear.into(), t.wMonth.into(), t.wDay.into())?.and_hms_opt(
        t.wHour.into(),
        t.wMinute.into(),
        t.wSecond.into(),
    )
}

fn local_in(zone: *const Zone, t: DateTime<Utc>) -> Option<NaiveDateTime> {
    let (input, mut out) = (pack(t.naive_utc())?, SYSTEMTIME::default());
    let ok = unsafe { SystemTimeToTzSpecificLocalTimeEx(zone, &input, &mut out) };
    (ok != 0).then(|| unpack(&out))?
}
fn utc_in(zone: *const Zone, t: NaiveDateTime) -> Option<DateTime<Utc>> {
    let (input, mut out) = (pack(t)?, SYSTEMTIME::default());
    let ok = unsafe { TzSpecificLocalTimeToSystemTimeEx(zone, &input, &mut out) };
    (ok != 0).then(|| unpack(&out).map(|t| t.and_utc()))?
}

pub fn to_local(t: DateTime<Utc>) -> Option<NaiveDateTime> {
    with_zone(|zone| local_in(zone, t))
}
pub fn to_utc(t: NaiveDateTime) -> Option<DateTime<Utc>> {
    with_zone(|zone| utc_in(zone, t))
}

#[cfg(not(test))]
fn with_zone<T>(f: impl FnOnce(*const Zone) -> T) -> T {
    f(null())
}

/// Tests use a fixed UTC+9 zone so that they do not depend on the machine.
#[cfg(test)]
fn with_zone<T>(f: impl FnOnce(*const Zone) -> T) -> T {
    f(&Zone {
        Bias: -540,
        TimeZoneKeyName: key("Tokyo Standard Time"),
        ..Default::default()
    })
}

/// Windows looks the rules up by this registry key name.
#[cfg(test)]
fn key(name: &str) -> [u16; 128] {
    let mut out = [0; 128];
    for (to, from) in out.iter_mut().zip(name.encode_utf16()) {
        *to = from;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn daylight_saving_round_trips() {
        let rule = |month, day| SYSTEMTIME {
            wMonth: month,
            wDay: day,
            wHour: 2,
            ..Default::default()
        };
        let eastern = Zone {
            Bias: 300,
            TimeZoneKeyName: key("Eastern Standard Time"),
            StandardDate: rule(11, 1),
            DaylightDate: rule(3, 2),
            DaylightBias: -60,
            ..Default::default()
        };
        for (seconds, hour) in [(1_797_865_200, 10), (1_782_054_000, 11)] {
            let utc = DateTime::from_timestamp(seconds, 0).unwrap();
            let local = local_in(&eastern, utc).unwrap();
            assert_eq!(local.hour(), hour);
            assert_eq!(utc_in(&eastern, local), Some(utc));
        }
        // The machine's own zone must at least convert.
        assert!(local_in(null(), DateTime::from_timestamp(0, 0).unwrap()).is_some());
    }
}
