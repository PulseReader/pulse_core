use crate::{DAY, MINUTE, Millis, SECOND};

const SLACK: Millis = 10 * MINUTE;

pub fn leading_clock(line: &str) -> Option<Millis> {
    let line = line.strip_prefix('[').unwrap_or(line).as_bytes();
    let &[h, i, b':', m, n, b':', s, t, ..] = line else {
        return None;
    };
    let two = |tens: u8, ones: u8| {
        (tens.is_ascii_digit() && ones.is_ascii_digit())
            .then(|| Millis::from(tens - b'0') * 10 + Millis::from(ones - b'0'))
    };
    Some(((two(h, i)? * 60 + two(m, n)?) * 60 + two(s, t)?) * SECOND)
}

#[derive(Clone, Debug, Default)]
pub struct Days {
    from: u64,
    breaks: Vec<u64>,
    first: Option<(u64, Millis)>,
    last: Option<(u64, Millis, Millis)>,
}

impl Days {
    pub fn starting(from: u64) -> Self {
        Self {
            from,
            ..Self::default()
        }
    }

    pub fn from(&self) -> u64 {
        self.from
    }

    pub fn until(&self) -> Option<u64> {
        self.last.map(|(offset, ..)| offset)
    }

    pub fn earliest(&self) -> Option<Millis> {
        let (_, clock) = self.first?;
        let (_, newest, anchor) = self.last?;
        Some(anchor - self.breaks.len() as Millis * DAY + clock - newest)
    }

    pub fn note(&mut self, offset: u64, clock: Millis, at: Millis) {
        if let Some((seen, before, _)) = self.last {
            if offset <= seen || clock - before > DAY - SLACK {
                return;
            }
            if clock + SLACK < before {
                self.breaks.push(offset);
            }
        }
        self.first.get_or_insert((offset, clock));
        self.last = Some((offset, clock, at));
    }

    pub fn prepend(&mut self, mut earlier: Days) {
        if let (Some((_, before, _)), Some((offset, clock))) = (earlier.last, self.first)
            && clock + SLACK < before
        {
            earlier.breaks.push(offset);
        }
        earlier.breaks.append(&mut self.breaks);
        self.breaks = earlier.breaks;
        self.first = earlier.first.or(self.first);
        self.last = self.last.or(earlier.last);
        self.from = earlier.from;
    }

    pub fn date(&self, offset: u64, clock: Millis, at: Millis) -> Millis {
        let Some((_, newest, anchor)) = self.last else {
            return at;
        };
        let back = self.breaks.len() - self.breaks.partition_point(|day| *day <= offset);
        let near = anchor - back as Millis * DAY + clock - newest;
        at + (near - at + DAY / 2).div_euclid(DAY) * DAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HOUR;

    fn clock(text: &str) -> Millis {
        leading_clock(text).unwrap()
    }

    #[test]
    fn reads_a_leading_time() {
        assert_eq!(leading_clock("00:00:05 x"), Some(5 * SECOND));
        assert_eq!(leading_clock("[01:00:00] x"), Some(HOUR));
        assert_eq!(leading_clock("2026-12-22 01:00:00"), None);
        assert_eq!(leading_clock("SELECT 1"), None);
    }

    #[test]
    fn days_are_counted_back_from_the_last_line() {
        let today = 100 * DAY;
        let lines = ["23:00:00", "01:00:00", "09:00:00", "08:00:00"];
        let mut all = Days::starting(0);
        for (offset, line) in lines.iter().enumerate() {
            all.note(offset as u64, clock(line), today + clock(line));
        }
        let dated = |days: &Days, offset: usize| {
            let at = today + clock(lines[offset]);
            days.date(offset as u64, clock(lines[offset]), at)
        };
        let expected = [
            today - 2 * DAY + 23 * HOUR,
            today - DAY + HOUR,
            today - DAY + 9 * HOUR,
            today + 8 * HOUR,
        ];
        for (offset, want) in expected.iter().enumerate() {
            assert_eq!(dated(&all, offset), *want, "{offset}");
        }

        let mut split = Days::starting(2);
        for (offset, line) in lines.iter().enumerate().skip(2) {
            split.note(offset as u64, clock(line), today + clock(line));
        }
        let mut earlier = Days::starting(0);
        for (offset, line) in lines.iter().enumerate().take(2) {
            earlier.note(offset as u64, clock(line), today + clock(line));
        }
        split.prepend(earlier);
        assert_eq!(split.from(), 0);
        for (offset, want) in expected.iter().enumerate() {
            assert_eq!(dated(&split, offset), *want, "{offset}");
        }
    }

    #[test]
    fn a_line_written_late_around_midnight_does_not_add_a_day() {
        let mut days = Days::starting(0);
        for (offset, line) in ["23:59:59", "00:00:00", "23:59:59", "00:00:01"]
            .iter()
            .enumerate()
        {
            days.note(offset as u64, clock(line), clock(line));
        }
        assert_eq!(days.breaks, [1]);
    }
}
