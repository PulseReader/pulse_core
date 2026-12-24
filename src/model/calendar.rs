use super::clock::*;
use super::timeline::Selection;

pub type Day = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    first: Day,
}

impl Month {
    pub fn of(day: Day) -> Self {
        let (_, _, of_month) = date(day);
        Self {
            first: day - (of_month - 1),
        }
    }

    pub fn previous(self) -> Self {
        Self::of(self.first - 1)
    }

    pub fn next(self) -> Self {
        Self::of(self.first + 31)
    }

    pub fn name(self) -> String {
        let (year, month, _) = date(self.first);
        format!("{} {year}", month_name(month))
    }

    pub fn contains(self, day: Day) -> bool {
        Self::of(day) == self
    }

    pub fn grid(self) -> impl Iterator<Item = Day> {
        let weekday = (self.first + 3).rem_euclid(7);
        let start = self.first - weekday;
        start..start + 42
    }
}

pub fn day_of_month(day: Day) -> i64 {
    date(day).2
}

pub fn long_date(day: Day) -> String {
    let (year, month, day) = date(day);
    format!("{day} {} {year}", month_name(month))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangeDraft {
    pub from: Millis,
    pub to: Option<Millis>,
    pub picking: bool,
}

impl RangeDraft {
    pub fn new(selection: Selection) -> Self {
        Self {
            from: selection.from,
            to: selection.to,
            picking: false,
        }
    }

    pub fn pick(&mut self, day: Day, now: Millis, clock: Clock) {
        let end_of =
            |day: Day| (day < clock.day_number(now)).then(|| clock.start_of(day) + DAY - SECOND);
        let first = clock.day_number(self.from);
        if !self.picking {
            self.from = clock.start_of(day);
            self.to = end_of(day);
        } else if day >= first {
            self.to = end_of(day);
        } else {
            self.from = clock.start_of(day);
            self.to = end_of(first);
        }
        self.picking = !self.picking;
    }

    pub fn days(&self, now: Millis, clock: Clock) -> (Day, Day) {
        (
            clock.day_number(self.from),
            clock.day_number(self.to.unwrap_or(now)),
        )
    }

    pub fn selection(&self, now: Millis) -> Option<Selection> {
        (self.to.unwrap_or(now) > self.from).then_some(Selection {
            from: self.from,
            to: self.to.filter(|to| *to < now),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Millis = 1_797_949_920_000;

    fn day(text: &str) -> Day {
        let at = Clock::UTC.parse(&format!("{text} 00:00"), 0).unwrap();
        Clock::UTC.day_number(at)
    }

    #[test]
    fn months_start_on_the_right_weekday() {
        let december = Month::of(day("2026-12-22"));
        assert_eq!(december.name(), "December 2026");
        let grid: Vec<_> = december.grid().collect();
        assert_eq!(day_of_month(grid[0]), 30);
        assert_eq!(long_date(grid[1]), "1 December 2026");
        assert!(!december.contains(grid[0]) && december.contains(grid[1]));
        assert_eq!(december.next().name(), "January 2027");
        assert_eq!(december.next().next().name(), "February 2027");
        assert_eq!(december.next().next().next().name(), "March 2027");
        assert_eq!(december.previous().name(), "November 2026");
        for month in std::iter::successors(Some(december), |m| Some(m.next())).take(60) {
            assert_eq!(month.next().previous(), month);
        }
    }

    #[test]
    fn two_picks_make_a_range_in_either_order() {
        let (early, late) = (day("2026-12-19"), day("2026-12-20"));
        let text = |at| Clock::UTC.date_time(at);
        for picks in [[early, late], [late, early]] {
            let mut draft = RangeDraft::new(Selection::everything(0));
            draft.pick(picks[0], NOW, Clock::UTC);
            assert_eq!(draft.days(NOW, Clock::UTC), (picks[0], picks[0]));
            draft.pick(picks[1], NOW, Clock::UTC);
            assert_eq!(text(draft.from), "2026-12-19 00:00:00");
            assert_eq!(text(draft.to.unwrap()), "2026-12-20 23:59:59");
            assert!(!draft.picking);
        }
    }

    #[test]
    fn reaching_today_stays_live() {
        let mut draft = RangeDraft::new(Selection::everything(0));
        draft.pick(day("2026-12-21"), NOW, Clock::UTC);
        draft.pick(day("2026-12-22"), NOW, Clock::UTC);
        assert_eq!(draft.selection(NOW).unwrap().to, None);
        draft.to = Some(draft.from);
        assert_eq!(draft.selection(NOW), None);
    }

    #[test]
    fn days_follow_the_time_zone() {
        let at = Clock::UTC.parse("2026-12-21 20:00", 0).unwrap();
        let india = Clock::minutes(330);
        assert_eq!(india.day_number(at), day("2026-12-22"));
        assert_eq!(india.time(india.start_of(day("2026-12-22"))), "00:00:00");
    }
}
