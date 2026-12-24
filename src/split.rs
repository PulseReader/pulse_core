use std::borrow::Cow;

use memchr::memchr;

pub const LONGEST_LINE: usize = 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Splitter {
    held: Vec<u8>,
    start: u64,
    position: u64,
}

impl Splitter {
    pub fn at(offset: u64) -> Self {
        Self {
            held: Vec::new(),
            start: offset,
            position: offset,
        }
    }

    pub fn position(&self) -> u64 {
        self.position
    }

    pub fn pending(&self) -> bool {
        self.position > self.start
    }

    pub fn push(&mut self, mut bytes: &[u8], mut line: impl FnMut(u64, Cow<'_, str>)) {
        while let Some(end) = memchr(b'\n', bytes) {
            let part = &bytes[..end];
            self.position += end as u64 + 1;
            if self.held.is_empty() && part.len() <= LONGEST_LINE {
                line(self.start, text(part));
            } else {
                self.hold(part);
                line(self.start, text(&self.held));
                self.held.clear();
            }
            self.start = self.position;
            bytes = &bytes[end + 1..];
        }
        self.position += bytes.len() as u64;
        self.hold(bytes);
    }

    pub fn finish(&mut self, mut line: impl FnMut(u64, Cow<'_, str>)) {
        if self.position > self.start {
            line(self.start, text(&self.held));
            self.held.clear();
            self.start = self.position;
        }
    }

    fn hold(&mut self, bytes: &[u8]) {
        let room = LONGEST_LINE.saturating_sub(self.held.len());
        self.held.extend_from_slice(&bytes[..bytes.len().min(room)]);
    }
}

fn text(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes.strip_suffix(b"\r").unwrap_or(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(chunks: &[&[u8]]) -> Vec<(u64, String)> {
        let mut splitter = Splitter::default();
        let mut lines = Vec::new();
        for chunk in chunks {
            splitter.push(chunk, |at, text| lines.push((at, text.into_owned())));
        }
        splitter.finish(|at, text| lines.push((at, text.into_owned())));
        lines
    }

    #[test]
    fn cutting_anywhere_gives_the_same_lines() {
        let file = b"one\r\n\ntw\xffo\nlast";
        let whole = read(&[file]);
        assert_eq!(
            whole,
            [
                (0, "one".into()),
                (5, String::new()),
                (6, "tw\u{fffd}o".into()),
                (11, "last".into())
            ]
        );
        for cut in 0..=file.len() {
            assert_eq!(read(&[&file[..cut], &file[cut..]]), whole, "cut at {cut}");
        }
    }

    #[test]
    fn a_very_long_line_is_cut_and_the_next_one_survives() {
        let long = vec![b'x'; LONGEST_LINE + 10];
        let lines = read(&[&long, b"\nnext\n"]);
        assert_eq!(lines[0].1.len(), LONGEST_LINE);
        assert_eq!(lines[1], (LONGEST_LINE as u64 + 11, "next".into()));
    }
}
