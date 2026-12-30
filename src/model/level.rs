pub const PALETTE: [(&str, u32, u32); 9] = [
    ("Gray", 0x4A5F54, 0xA3B8AB),
    ("Blue", 0x1D4DB8, 0xA3BCFF),
    ("Teal", 0x0B6670, 0x7FD0D8),
    ("Green", 0x1E6B34, 0x8FD6A0),
    ("Amber", 0x7A4F00, 0xF0C46C),
    ("Orange", 0xA04200, 0xFFB080),
    ("Red", 0xA8201A, 0xFF9E91),
    ("Purple", 0x6B3FA0, 0xCDB0FA),
    ("Pink", 0x9C2160, 0xFF9FCB),
];

pub const ERROR_SEVERITY: u16 = 40;
const MAX_SEVERITY: u16 = 999;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub severity: u16,
    pub name: String,
    pub color: u32,
    pub filled: bool,
}

impl Level {
    pub fn new(severity: u16, name: impl Into<String>, color: u32, filled: bool) -> Self {
        Self {
            severity,
            name: name.into(),
            color,
            filled,
        }
    }

    pub fn is_built_in(&self) -> bool {
        LevelSet::default()
            .0
            .iter()
            .any(|l| l.name.eq_ignore_ascii_case(&self.name))
    }

    pub fn color_name(&self) -> &'static str {
        PALETTE
            .iter()
            .find(|p| p.1 == self.color)
            .map_or("Custom", |p| p.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Number(u16),
    Name(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LevelSet(Vec<Level>);

impl Default for LevelSet {
    fn default() -> Self {
        Self(vec![
            Level::new(10, "Debug", 0x4A5F54, false),
            Level::new(20, "Info", 0x4A5F54, false),
            Level::new(30, "Warn", 0x7A4F00, false),
            Level::new(40, "Error", 0xA8201A, true),
            Level::new(50, "Fatal", 0x6B3FA0, true),
        ])
    }
}

impl LevelSet {
    pub fn new(mut levels: Vec<Level>) -> Result<Self, String> {
        if levels.is_empty() {
            return Err("Keep at least one level.".into());
        }
        for (ix, level) in levels.iter().enumerate() {
            if level.name.trim().is_empty() {
                return Err(format!("Give the level at {} a name.", level.severity));
            }
            if level.severity > MAX_SEVERITY {
                return Err(format!(
                    "{} needs a whole number from 0 to 999.",
                    level.name
                ));
            }
            for other in &levels[ix + 1..] {
                if other.severity == level.severity {
                    return Err(format!(
                        "{} and {} both use {}. Give one a different number.",
                        level.name, other.name, level.severity
                    ));
                }
                if other.name.eq_ignore_ascii_case(&level.name) {
                    return Err(format!("Two levels are called {}. Rename one.", level.name));
                }
            }
        }
        levels.sort_by_key(|level| level.severity);
        Ok(Self(levels))
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Level> + ExactSizeIterator {
        self.0.iter()
    }

    pub fn resolve(&self, severity: &Severity) -> Option<&Level> {
        match severity {
            Severity::Number(n) => self.0.iter().rfind(|l| l.severity <= *n).or(self.0.first()),
            Severity::Name(name) => {
                let by_name =
                    |wanted: &str| self.0.iter().find(|l| l.name.eq_ignore_ascii_case(wanted));
                by_name(name).or_else(|| by_name(standard_name(name)?))
            }
        }
    }

    pub fn free_severity(&self) -> u16 {
        (21..=MAX_SEVERITY)
            .find(|n| self.0.iter().all(|l| l.severity != *n))
            .unwrap_or(0)
    }

    pub fn describe_place(&self, severity: &str) -> Result<String, String> {
        let Some(n) = parse_severity(severity) else {
            return Err("Use a whole number from 0 to 999.".into());
        };
        if let Some(taken) = self.0.iter().find(|l| l.severity == n) {
            return Err(format!("{n} is already used by {}.", taken.name));
        }
        let under = self.0.iter().rfind(|l| l.severity < n);
        let over = self.0.iter().find(|l| l.severity > n);
        Ok(match (under, over) {
            (Some(u), Some(o)) => format!("{n} sits between {} and {}.", u.name, o.name),
            (Some(u), None) => format!("{n} sits above {}.", u.name),
            (None, Some(o)) => format!("{n} sits below {}.", o.name),
            (None, None) => String::new(),
        })
    }
}

const ALIASES: [(&str, &str); 11] = [
    ("trace", "debug"),
    ("dbg", "debug"),
    ("information", "info"),
    ("notice", "info"),
    ("warning", "warn"),
    ("err", "error"),
    ("critical", "fatal"),
    ("crit", "fatal"),
    ("emerg", "fatal"),
    ("alert", "fatal"),
    ("panic", "fatal"),
];

fn standard_name(name: &str) -> Option<&'static str> {
    ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(name))
        .map(|(_, standard)| *standard)
}

pub fn is_standard_level(name: &str) -> bool {
    let name = standard_name(name).unwrap_or(name);
    parse_severity(name).is_some()
        || ["debug", "info", "warn", "error", "fatal"]
            .iter()
            .any(|level| level.eq_ignore_ascii_case(name))
}

pub fn parse_severity(text: &str) -> Option<u16> {
    let text = text.trim();
    (!text.is_empty() && text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())?
}

pub fn parse_hex(text: &str) -> Option<u32> {
    let text = text.trim().trim_start_matches('#');
    (text.len() == 6 && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(text, 16).ok())?
}

fn channels(hex: u32) -> [f64; 3] {
    [16, 8, 0].map(|shift| f64::from((hex >> shift) & 0xFF))
}

fn luminance(hex: u32) -> f64 {
    let [r, g, b] = channels(hex).map(|c| {
        let c = c / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn paint(color: u32, dark: bool) -> u32 {
    if let Some(p) = PALETTE.iter().find(|p| p.1 == color) {
        return if dark { p.2 } else { p.1 };
    }
    let (selected, end) = if dark {
        (0x2A3C66, 255.0)
    } else {
        (0xD5E0FA, 0.0)
    };
    for step in 0..20 {
        let k = f64::from(step) * 0.05;
        let mixed = channels(color)
            .map(|c| (c + (end - c) * k).round() as u32)
            .into_iter()
            .fold(0, |hex, c| (hex << 8) | c);
        if contrast(mixed, selected) >= 4.5 {
            return mixed;
        }
    }
    if dark { 0xFFFFFF } else { 0x000000 }
}

pub fn is_preset(color: u32) -> bool {
    PALETTE.iter().any(|p| p.1 == color)
}

pub fn fill(color: u32, dark: bool) -> (u32, u32) {
    if is_preset(color) {
        return (paint(color, dark), if dark { 0x101D16 } else { 0xFFFFFF });
    }
    let text = if contrast(color, 0xFFFFFF) >= contrast(color, 0x000000) {
        0xFFFFFF
    } else {
        0x000000
    };
    (color, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(set: &LevelSet, severity: Severity) -> Option<&str> {
        set.resolve(&severity).map(|l| l.name.as_str())
    }

    #[test]
    fn numbers_take_the_level_below() {
        let set = LevelSet::default();
        assert_eq!(name(&set, Severity::Number(40)), Some("Error"));
        assert_eq!(name(&set, Severity::Number(39)), Some("Warn"));
        assert_eq!(name(&set, Severity::Number(3)), Some("Debug"));
        assert_eq!(name(&set, Severity::Number(900)), Some("Fatal"));
    }

    #[test]
    fn names_match_in_any_case_and_by_alias() {
        let set = LevelSet::default();
        assert_eq!(name(&set, Severity::Name("WARNING".into())), Some("Warn"));
        assert_eq!(name(&set, Severity::Name("notice".into())), Some("Info"));
        assert_eq!(name(&set, Severity::Name("banana".into())), None);
        let mut levels: Vec<_> = set.iter().cloned().collect();
        levels.push(Level::new(21, "Notice", 0x0B6670, false));
        let set = LevelSet::new(levels).unwrap();
        assert_eq!(name(&set, Severity::Name("notice".into())), Some("Notice"));
        assert_eq!(name(&set, Severity::Number(23)), Some("Notice"));
    }

    #[test]
    fn explains_problems() {
        let twin = vec![Level::new(10, "A", 0, false), Level::new(10, "B", 0, false)];
        assert_eq!(
            LevelSet::new(twin).unwrap_err(),
            "A and B both use 10. Give one a different number."
        );
        let same = vec![Level::new(10, "A", 0, false), Level::new(11, "a", 0, false)];
        assert_eq!(
            LevelSet::new(same).unwrap_err(),
            "Two levels are called A. Rename one."
        );
        let set = LevelSet::default();
        assert_eq!(
            set.describe_place("21").unwrap(),
            "21 sits between Info and Warn."
        );
        assert_eq!(
            set.describe_place("40").unwrap_err(),
            "40 is already used by Error."
        );
        assert!(set.describe_place("-1").is_err());
    }

    #[test]
    fn a_filled_level_keeps_the_exact_color() {
        for r in (0..=255u32).step_by(51) {
            for g in (0..=255u32).step_by(51) {
                for b in (0..=255u32).step_by(51) {
                    let color = (r << 16) | (g << 8) | b;
                    for dark in [false, true] {
                        let (back, text) = fill(color, dark);
                        assert_eq!(back, color);
                        assert!(contrast(back, text) >= 4.5, "{color:06X}");
                    }
                }
            }
        }
        for (_, light, dark) in PALETTE {
            for (is_dark, back) in [(false, light), (true, dark)] {
                let filled = fill(light, is_dark);
                assert_eq!(filled.0, back);
                assert!(contrast(filled.0, filled.1) >= 4.5, "{light:06X}");
            }
        }
    }

    #[test]
    fn every_level_color_is_readable() {
        for color in PALETTE
            .map(|p| p.1)
            .into_iter()
            .chain([0xFFFF00, 0x000000, 0xFFFFFF, 0x00FF88])
        {
            assert!(
                contrast(paint(color, false), 0xD5E0FA) >= 4.5,
                "{color:06X} light"
            );
            assert!(
                contrast(paint(color, true), 0x2A3C66) >= 4.5,
                "{color:06X} dark"
            );
        }
    }
}
