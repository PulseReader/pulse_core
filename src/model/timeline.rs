use super::clock::*;
use super::dated::{dated, unpacked_name};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bin {
    pub total: u32,
    pub errors: u32,
}

pub fn bin_lines(
    start: Millis,
    end: Millis,
    width: Millis,
    lines: impl IntoIterator<Item = (Millis, bool)>,
) -> Vec<Bin> {
    let width = width.max(1);
    let count = ((end - start).max(1) as u64).div_ceil(width as u64) as usize;
    let mut bins = vec![Bin::default(); count];
    for (at, error) in lines {
        if at < start || at >= end {
            continue;
        }
        let bin = &mut bins[((at - start) / width) as usize];
        bin.total += 1;
        bin.errors += u32::from(error);
    }
    bins
}

const STEPS: [Millis; 15] = [
    SECOND,
    5 * SECOND,
    15 * SECOND,
    30 * SECOND,
    MINUTE,
    5 * MINUTE,
    15 * MINUTE,
    30 * MINUTE,
    HOUR,
    2 * HOUR,
    4 * HOUR,
    12 * HOUR,
    DAY,
    7 * DAY,
    30 * DAY,
];

pub fn ticks(start: Millis, end: Millis, most: usize, clock: Clock) -> Vec<(Millis, String)> {
    let most = most.max(1) as i64;
    let step = STEPS
        .into_iter()
        .find(|s| (end - start) / s < most)
        .unwrap_or(((end - start) / most).max(1));
    let first = (start + clock.offset).div_euclid(step) * step - clock.offset;
    (0..)
        .map(|n| first + n * step)
        .skip_while(|t| *t < start)
        .take_while(|t| *t < end)
        .map(|t| {
            let text = if step >= DAY {
                clock.day(t)
            } else if step < MINUTE {
                clock.time(t)
            } else {
                clock.hour_minute(t)
            };
            (t, text)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub from: Millis,
    pub to: Option<Millis>,
}

impl Selection {
    pub fn everything(start: Millis) -> Self {
        Self {
            from: start,
            to: None,
        }
    }

    pub fn last(length: Millis, now: Millis) -> Self {
        Self {
            from: now - length,
            to: None,
        }
    }

    pub fn around(at: Millis, margin: Millis) -> Self {
        Self {
            from: at - margin,
            to: Some(at + margin),
        }
    }

    pub fn from_drag(a: Millis, b: Millis, start: Millis, end: Millis) -> Self {
        let inside = |at: Millis| at.max(start).min(end);
        let (from, to) = (inside(a.min(b)), inside(a.max(b)));
        Self {
            from,
            to: (end - to > (end - start) / 200).then_some(to),
        }
    }

    pub fn contains(&self, at: Millis) -> bool {
        at >= self.from && self.to.is_none_or(|to| at <= to)
    }
}

pub fn file_label(name: &str) -> &str {
    if let Some(found) = dated(name).filter(|found| found.before_extension) {
        return &name[found.base.len() - ".log".len()..];
    }
    let extension = name
        .match_indices(".log")
        .map(|(at, hit)| (at, at + hit.len()))
        .find(|&(_, end)| !name[end..].starts_with(char::is_alphabetic));
    match extension {
        Some((at, end)) if end == name.len() => &name[at..],
        Some((_, end)) => &name[end..],
        None => name
            .char_indices()
            .find(|(ix, c)| *c == '.' && name[ix + 1..].starts_with(|c: char| c.is_ascii_digit()))
            .map_or(name, |(ix, _)| &name[ix..]),
    }
}

pub fn rotation(name: &str) -> (&str, Option<u32>) {
    let bare = unpacked_name(name);
    if dated(name).is_some() {
        return (bare, None);
    }
    match bare.rsplit_once('.') {
        Some((stem, n))
            if !stem.is_empty()
                && n.len() <= 4
                && n.bytes().all(|b| b.is_ascii_digit())
                && !n.is_empty() =>
        {
            (stem, n.parse().ok())
        }
        _ => (bare, None),
    }
}

pub fn base_name(name: &str) -> String {
    dated(name).map_or_else(|| rotation(name).0.to_string(), |found| found.base)
}

pub fn first_number<'a>(names: impl IntoIterator<Item = &'a str>) -> u32 {
    let from_zero = names.into_iter().any(|name| rotation(name).1 == Some(0));
    u32::from(!from_zero)
}

pub fn age(name: &str, first: u32) -> u32 {
    rotation(name)
        .1
        .map_or(0, |number| (number + 1).saturating_sub(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bins_count_and_ignore_strays() {
        let bins = bin_lines(
            100,
            200,
            40,
            [
                (100, false),
                (139, true),
                (140, false),
                (199, true),
                (200, true),
                (5, true),
            ],
        );
        assert_eq!(
            bins,
            [
                Bin {
                    total: 2,
                    errors: 1
                },
                Bin {
                    total: 1,
                    errors: 0
                },
                Bin {
                    total: 1,
                    errors: 1
                }
            ]
        );
    }

    #[test]
    fn ticks_are_round_and_few() {
        let start = 1_797_933_600_000;
        let labels: Vec<_> = ticks(start, start + 4 * HOUR + 32 * MINUTE, 6, Clock::UTC)
            .into_iter()
            .map(|t| t.1)
            .collect();
        assert_eq!(labels, ["10:00", "11:00", "12:00", "13:00", "14:00"]);
        assert_eq!(ticks(start, start + 2 * DAY, 6, Clock::UTC)[0].1, "12:00");
        assert_eq!(ticks(start, start + 5 * DAY, 6, Clock::UTC)[0].1, "23 Dec");
        assert!(ticks(start, start + 400 * DAY, 6, Clock::UTC).len() <= 7);
        assert!(
            ticks(start, start + 4 * HOUR, 6, Clock::minutes(330))
                .iter()
                .all(|t| t.1.ends_with(":00"))
        );
    }

    #[test]
    fn drags_work_both_ways_and_snap_to_live() {
        assert_eq!(
            Selection::from_drag(800, 300, 0, 1000),
            Selection {
                from: 300,
                to: Some(800)
            }
        );
        assert_eq!(Selection::from_drag(300, 999, 0, 1000).to, None);
        assert_eq!(Selection::from_drag(1500, 2000, 0, 1000).from, 1000);
        assert!(
            Selection {
                from: 300,
                to: None
            }
            .contains(5000)
        );
    }

    #[test]
    fn reads_rotated_names() {
        assert_eq!(rotation("checkout-api.log"), ("checkout-api.log", None));
        assert_eq!(
            rotation("checkout-api.log.1"),
            ("checkout-api.log", Some(1))
        );
        assert_eq!(rotation("payments.log.2.gz"), ("payments.log", Some(2)));
        assert_eq!(rotation("system.log.0.bz2"), ("system.log", Some(0)));
        for extension in ["gz", "bz2", "xz", "zst", "lz4"] {
            let name = format!("a.log.3.{extension}");
            assert_eq!(rotation(&name), ("a.log", Some(3)));
        }
        assert_eq!(rotation("syslog.1"), ("syslog", Some(1)));
        assert_eq!(rotation("1"), ("1", None));
        assert_eq!(rotation("app.log.20261224.2"), ("app.log.20261224.2", None));
        assert_eq!(base_name("app.log.20261224.2"), "app.log");
        assert_eq!(base_name("app.log.2.gz"), "app.log");
        assert_eq!(file_label("app-2026-12-24.log.gz"), "-2026-12-24.log.gz");
        assert_eq!(file_label("app.log-20261224"), "-20261224");
        assert_eq!(first_number(["a.log", "a.log.1"]), 1);
        assert_eq!(first_number(["a.log", "a.log.0.gz", "a.log.1.gz"]), 0);
        assert_eq!((age("a.log", 1), age("a.log.1", 1)), (0, 1));
        assert_eq!((age("a.log", 0), age("a.log.0", 0)), (0, 1));
        assert_eq!(file_label("checkout-api.log"), ".log");
        assert_eq!(file_label("payments.log.2.gz"), ".2.gz");
        assert_eq!(file_label("syslog.1"), ".1");
        assert_eq!(file_label("syslog"), "syslog");
        assert_eq!(file_label("auth.login.log"), ".log");
        assert_eq!(file_label("auth.login.log.3"), ".3");
    }
}
