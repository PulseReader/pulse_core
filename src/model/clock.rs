pub type Millis = i64;

pub const SECOND: Millis = 1_000;
pub const MINUTE: Millis = 60 * SECOND;
pub const HOUR: Millis = 60 * MINUTE;
pub const DAY: Millis = 24 * HOUR;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub offset: Millis,
}

impl Clock {
    pub const UTC: Self = Self { offset: 0 };

    pub const fn minutes(minutes: i64) -> Self {
        Self {
            offset: minutes * MINUTE,
        }
    }

    pub fn day_number(self, at: Millis) -> i64 {
        (at + self.offset).div_euclid(DAY)
    }

    pub fn start_of(self, day: i64) -> Millis {
        day * DAY - self.offset
    }

    pub fn day_start(self, at: Millis) -> Millis {
        (at + self.offset).div_euclid(DAY) * DAY - self.offset
    }

    pub fn time(self, at: Millis) -> String {
        let s = (at + self.offset).rem_euclid(DAY) / SECOND;
        format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }

    pub fn hour_minute(self, at: Millis) -> String {
        self.time(at)[..5].to_string()
    }

    pub fn day(self, at: Millis) -> String {
        let (_, month, day) = civil((at + self.offset).div_euclid(DAY));
        format!("{day} {}", MONTHS[month as usize - 1])
    }

    pub fn date_time(self, at: Millis) -> String {
        let (year, month, day) = civil((at + self.offset).div_euclid(DAY));
        format!("{year:04}-{month:02}-{day:02} {}", self.time(at))
    }

    pub fn short(self, at: Millis, near: Millis) -> String {
        if self.day_start(at) == self.day_start(near) {
            self.time(at)
        } else {
            self.date_time(at)
        }
    }

    pub fn parse(self, text: &str, near: Millis) -> Option<Millis> {
        let text = text.trim();
        let (date, time) = match text.split_once([' ', 'T']) {
            Some((date, time)) => (Some(date), time.trim()),
            None => (None, text),
        };
        let day = match date {
            None => self.day_start(near),
            Some(date) => {
                let mut parts = date.split('-').map(digits);
                let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
                if parts.next().is_some() || year > 9999 {
                    return None;
                }
                let days = days_from_civil(year, month, day);
                if civil(days) != (year, month, day) {
                    return None;
                }
                days * DAY - self.offset
            }
        };
        let mut parts = time.split(':').map(digits);
        let (hour, minute) = (parts.next()??, parts.next()??);
        let second = match parts.next() {
            None => 0,
            Some(second) => second?,
        };
        (parts.next().is_none() && hour < 24 && minute < 60 && second < 60)
            .then_some(day + hour * HOUR + minute * MINUTE + second * SECOND)
    }
}

fn digits(text: &str) -> Option<i64> {
    (!text.is_empty() && text.len() <= 4 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())?
}

pub(super) fn date(day: i64) -> (i64, i64, i64) {
    civil(day)
}

pub(super) fn month_name(month: i64) -> &'static str {
    [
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
    ][month as usize - 1]
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(month <= 2),
        month,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_reads_back() {
        let at = 1_797_948_545_000;
        assert_eq!(Clock::UTC.date_time(at), "2026-12-22 14:09:05");
        assert_eq!(Clock::UTC.parse("2026-12-22 14:09:05", 0), Some(at));
        assert_eq!(Clock::UTC.parse("14:09:05", at), Some(at));
        assert_eq!(Clock::UTC.day(at), "22 Dec");
        let india = Clock::minutes(330);
        assert_eq!(india.time(at), "19:39:05");
        assert_eq!(india.parse("19:39:05", at), Some(at));
    }

    #[test]
    fn adds_the_date_only_when_needed() {
        let at = 1_797_948_545_000;
        assert_eq!(Clock::UTC.short(at, at + HOUR), "14:09:05");
        assert_eq!(Clock::UTC.short(at - DAY, at), "2026-12-21 14:09:05");
    }

    #[test]
    fn refuses_impossible_times() {
        for text in [
            "",
            "14",
            "25:00",
            "14:60",
            "1:2:3:4",
            "2026-02-30 10:00",
            "2026-13-01 10:00",
            "now",
            "-1:00",
        ] {
            assert_eq!(Clock::UTC.parse(text, 0), None, "{text}");
        }
        assert!(Clock::UTC.parse("2028-02-29 10:00", 0).is_some());
    }
}
