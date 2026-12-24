#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dated {
    pub base: String,
    pub order: Vec<u64>,
    pub before_extension: bool,
}

pub fn unpacked_name(name: &str) -> &str {
    [".gz", ".bz2", ".xz", ".zst", ".lz4"]
        .iter()
        .find_map(|extension| name.strip_suffix(extension))
        .unwrap_or(name)
}

pub fn dated(name: &str) -> Option<Dated> {
    let bare = unpacked_name(name);
    let (stem, extension) = match bare.strip_suffix(".log") {
        Some(stem) => (stem, ".log"),
        None => (bare, ""),
    };
    let (at, order) = stem
        .match_indices(['-', '.', '_'])
        .filter(|(at, _)| *at > 0)
        .find_map(|(at, _)| Some((at, stamp(&stem[at + 1..])?)))?;
    Some(Dated {
        base: format!("{}{extension}", &stem[..at]),
        order,
        before_extension: !extension.is_empty(),
    })
}

fn stamp(text: &str) -> Option<Vec<u64>> {
    let mut parts = text.split(['-', '.', '_', 'T', ':']);
    let first = parts.next()?;
    let (date, time) = match first.len() {
        4 => {
            let (month, day) = (parts.next()?, parts.next()?);
            if month.len() != 2 || day.len() != 2 {
                return None;
            }
            let date = number(first)? * 10_000 + number(month)? * 100 + number(day)?;
            (date, None)
        }
        8 => (number(first)?, None),
        10 | 12 | 14 => {
            let all = number(first)?;
            let scale = 10u64.pow(first.len() as u32 - 8);
            (all / scale, Some(all % scale))
        }
        _ => return None,
    };
    let (year, month, day) = (date / 10_000, date / 100 % 100, date % 100);
    let real =
        (1970..=2099).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    if !real {
        return None;
    }
    let mut order = vec![date];
    order.extend(time);
    for part in parts {
        order.push(number(part)?);
    }
    Some(order)
}

fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.len() <= 14 && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dated_names_give_their_log_and_their_order() {
        let cases: [(&str, &str, &[u64]); 11] = [
            ("app.log-20261224", "app.log", &[20261224]),
            ("app.log-20261224.gz", "app.log", &[20261224]),
            ("app.log-2026122413", "app.log", &[20261224, 13]),
            (
                "app.log-20261224-1798100000",
                "app.log",
                &[20261224, 1798100000],
            ),
            ("app.log.2026-12-24", "app.log", &[20261224]),
            (
                "app.log.2026-12-24_13-05.zst",
                "app.log",
                &[20261224, 13, 5],
            ),
            ("app.log.20261224.2", "app.log", &[20261224, 2]),
            ("syslog-20261224.xz", "syslog", &[20261224]),
            ("my-app.log-20261224", "my-app.log", &[20261224]),
            ("app-2026-12-24.log", "app.log", &[20261224]),
            ("app.2026-12-24.3.log.lz4", "app.log", &[20261224, 3]),
        ];
        for (name, base, order) in cases {
            let found = dated(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!((found.base.as_str(), &found.order[..]), (base, order));
            assert_eq!(
                found.before_extension,
                unpacked_name(name).ends_with(".log")
            );
        }
    }

    #[test]
    fn other_names_are_not_dated() {
        for name in [
            "app.log",
            "app.log.1",
            "app.log.2026",
            "app.log.0001.gz",
            "2026-12-24.log",
            "build-12345678",
            "app.log-20261324",
            "app.log-20261200",
            "app-20261224.log.bak",
            "host-10.0.0.1.log",
            "-20261224",
        ] {
            assert_eq!(dated(name), None, "{name}");
        }
    }
}
