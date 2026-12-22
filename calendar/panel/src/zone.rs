//! Wall-clock time in the time zone configured in Windows.
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time};
use windows::Win32::{Foundation::SYSTEMTIME, System::Time::*};

fn convert(
    seconds: i64,
    zone: Option<&DYNAMIC_TIME_ZONE_INFORMATION>,
) -> Option<PrimitiveDateTime> {
    let utc = OffsetDateTime::from_unix_timestamp(seconds).ok()?;
    let input = SYSTEMTIME {
        wYear: utc.year().try_into().ok()?,
        wMonth: u8::from(utc.month()).into(),
        wDay: utc.day().into(),
        wHour: utc.hour().into(),
        wMinute: utc.minute().into(),
        wSecond: utc.second().into(),
        ..Default::default()
    };
    let mut local = SYSTEMTIME::default();
    unsafe {
        SystemTimeToTzSpecificLocalTimeEx(zone.map(|z| z as *const _), &input, &mut local).ok()?;
    }
    let date = Date::from_calendar_date(
        local.wYear.into(),
        Month::try_from(local.wMonth as u8).ok()?,
        local.wDay as u8,
    )
    .ok()?;
    let time = Time::from_hms(local.wHour as u8, local.wMinute as u8, local.wSecond as u8).ok()?;
    Some(PrimitiveDateTime::new(date, time))
}

#[cfg(not(test))]
pub fn local(seconds: i64) -> Option<PrimitiveDateTime> {
    convert(seconds, None)
}

/// Tests use a fixed UTC+9 zone so that they do not depend on the machine.
#[cfg(test)]
pub fn local(seconds: i64) -> Option<PrimitiveDateTime> {
    convert(
        seconds,
        Some(&DYNAMIC_TIME_ZONE_INFORMATION {
            Bias: -540,
            TimeZoneKeyName: key("Tokyo Standard Time"),
            ..Default::default()
        }),
    )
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
    fn daylight_saving_follows_the_zone_rules() {
        let rule = |month, day| SYSTEMTIME {
            wMonth: month,
            wDay: day,
            wHour: 2,
            ..Default::default()
        };
        let eastern = DYNAMIC_TIME_ZONE_INFORMATION {
            Bias: 300,
            TimeZoneKeyName: key("Eastern Standard Time"),
            StandardDate: rule(11, 1),
            DaylightDate: rule(3, 2),
            DaylightBias: -60,
            ..Default::default()
        };
        let hour = |seconds| convert(seconds, Some(&eastern)).unwrap().hour();
        assert_eq!(hour(1_797_865_200), 10); // 2026-12-21 15:00 UTC
        assert_eq!(hour(1_782_054_000), 11); // 2026-06-21 15:00 UTC
        assert_eq!(
            local(1_797_865_200).unwrap().to_string(),
            "2026-12-22 0:00:00.0"
        );
        assert!(convert(i64::MAX, None).is_none());
    }
}
