use std::sync::Arc;

use crate::{Assembler, FileInfo, Line, Millis, Severity, Splitter};

pub const BLOCK_LINES: usize = 4096;
const EDGE: usize = 32;

pub type Parent = Option<(Millis, Option<Severity>)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockAt {
    pub from: u64,
    pub to: u64,
    pub parent: Parent,
    pub count: usize,
    pub check: u64,
}

pub fn check_lines(lines: &[Arc<Line>]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut take = |bytes: &[u8]| {
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for line in lines {
        let raw = line.raw.as_bytes();
        take(&line.id.at.to_le_bytes());
        take(&line.id.offset.to_le_bytes());
        take(&(raw.len() as u64).to_le_bytes());
        take(&raw[..raw.len().min(EDGE)]);
        take(&raw[raw.len().saturating_sub(EDGE)..]);
    }
    hash
}

fn parsed(
    assembler: &Assembler,
    file: &FileInfo,
    number: u32,
    from: u64,
    parent: Parent,
    bytes: &[u8],
) -> Vec<Arc<Line>> {
    let mut assembler = assembler.fork();
    assembler.resume(parent);
    let mut lines = Vec::new();
    let mut splitter = Splitter::at(from);
    splitter.push(bytes, |offset, text| {
        assembler.push(file, number, offset, &text, &mut lines);
    });
    splitter.finish(|offset, text| assembler.push(file, number, offset, &text, &mut lines));
    assembler.end(file, &mut lines);
    lines
}

pub fn read_block(
    assembler: &Assembler,
    file: &FileInfo,
    number: u32,
    block: &BlockAt,
    bytes: &[u8],
) -> Option<Vec<Arc<Line>>> {
    let parent = block.parent.clone();
    let mut lines = parsed(assembler, file, number, block.from, parent, bytes);
    lines.sort_by_key(|line| line.id);
    (lines.len() == block.count && check_lines(&lines) == block.check).then_some(lines)
}

pub fn read_line(
    assembler: &Assembler,
    file: &FileInfo,
    number: u32,
    offset: u64,
    at: Millis,
    severity: Option<Severity>,
    bytes: &[u8],
) -> Option<Arc<Line>> {
    parsed(assembler, file, number, offset, Some((at, severity)), bytes)
        .into_iter()
        .find(|line| line.id.offset == offset && line.id.at == at)
}

pub struct Cutter {
    lines: Vec<Arc<Line>>,
    parent: Parent,
    size: usize,
}

impl Cutter {
    pub fn new(parent: Parent, size: usize) -> Self {
        Self {
            lines: Vec::new(),
            parent,
            size: size.max(1),
        }
    }

    pub fn parent(&self) -> Parent {
        self.parent.clone()
    }

    pub fn push(&mut self, lines: impl IntoIterator<Item = Arc<Line>>) {
        self.lines.extend(lines);
    }

    pub fn cut(&mut self) -> Option<(BlockAt, Vec<Arc<Line>>)> {
        let size = self.size;
        let seen = size + size.div_ceil(4);
        if self.lines.len() <= seen {
            return None;
        }
        let mut lowest = vec![Millis::MAX; seen + 1];
        for index in (size..seen).rev() {
            lowest[index] = lowest[index + 1].min(self.lines[index].id.at);
        }
        let mut highest = self.lines[..size]
            .iter()
            .map(|line| line.id.at)
            .max()
            .unwrap_or(Millis::MIN);
        let mut count = size;
        for (index, &low) in lowest.iter().enumerate().take(seen).skip(size) {
            if highest <= low {
                count = index;
                break;
            }
            highest = highest.max(self.lines[index].id.at);
        }
        let to = self.lines[count].id.offset;
        Some(self.take(count, to))
    }

    pub fn last(&mut self, end: u64) -> Option<(BlockAt, Vec<Arc<Line>>)> {
        (!self.lines.is_empty()).then(|| self.take(self.lines.len(), end))
    }

    fn take(&mut self, count: usize, to: u64) -> (BlockAt, Vec<Arc<Line>>) {
        let mut lines: Vec<_> = self.lines.drain(..count).collect();
        let from = lines.iter().map(|line| line.id.offset).min().unwrap_or(to);
        let mut parent = self.parent.clone();
        if parent.is_none() && lines.iter().all(|line| !line.fits) {
            parent = lines.first().map(|line| (line.id.at, None));
        }
        if let Some(last) = lines.last() {
            self.parent = Some((last.id.at, last.severity.clone()));
        }
        lines.sort_by_key(|line| line.id);
        let block = BlockAt {
            from,
            to,
            parent,
            count: lines.len(),
            check: check_lines(&lines),
        };
        (block, lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Format, Formats, PatternFormat, SourceId};

    #[test]
    fn every_block_reads_back_when_a_log_opens_with_untimed_lines() {
        let pattern = PatternFormat::new(r"^(?<time>\S+Z) (?<message>.*)$").unwrap();
        let formats = Formats::new(Some(Arc::new(pattern) as Arc<dyn Format>), Vec::new());
        let assembler = Assembler::new(SourceId(0), formats, Default::default());
        let file = FileInfo {
            name: "app.log".into(),
            path: "/app.log".into(),
            size: 0,
            modified: Some(1),
            identity: None,
            can_read: true,
        };
        let untimed = (0..20).map(|n| format!("starting part {n}\n"));
        let timed = (0..10).map(|n| format!("2026-12-22T00:00:{n:02}Z ready {n}\n"));
        let text: String = untimed.chain(timed).collect();

        let mut building = assembler.fork();
        let mut splitter = Splitter::at(0);
        let mut lines = Vec::new();
        splitter.push(text.as_bytes(), |offset, line| {
            building.push(&file, 0, offset, &line, &mut lines);
        });
        building.end(&file, &mut lines);
        let mut cutter = Cutter::new(None, 4);
        cutter.push(lines);
        let mut blocks: Vec<_> = std::iter::from_fn(|| cutter.cut()).collect();
        blocks.extend(cutter.last(text.len() as u64));

        assert!(blocks.len() > 5);
        for (block, lines) in blocks {
            let bytes = &text.as_bytes()[block.from as usize..block.to as usize];
            let again = read_block(&assembler, &file, 0, &block, bytes);
            assert_eq!(again, Some(lines), "block from {}", block.from);
        }
    }
}
