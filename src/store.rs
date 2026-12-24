use std::sync::Arc;

use crate::{Line, LineId};

#[derive(Debug, Default)]
pub struct LineStore {
    lines: Vec<Arc<Line>>,
}

impl LineStore {
    pub fn lines(&self) -> &[Arc<Line>] {
        &self.lines
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn position(&self, id: LineId) -> Result<usize, usize> {
        self.lines.binary_search_by_key(&id, |line| line.id)
    }

    pub fn add(&mut self, mut new: Vec<Arc<Line>>, mut added: impl FnMut(&Line)) -> Option<usize> {
        new.sort_by_key(|line| line.id);
        new.dedup_by_key(|line| line.id);
        if self
            .lines
            .last()
            .is_some_and(|last| new.first().is_some_and(|first| first.id <= last.id))
        {
            new.retain(|line| self.position(line.id).is_err());
        }
        let first = new.first()?.id;
        new.iter().for_each(|line| added(line));
        let from = self.lines.partition_point(|line| line.id < first);
        if from == self.lines.len() {
            self.lines.append(&mut new);
            return Some(from);
        }
        let mut old = self.lines.split_off(from).into_iter().peekable();
        self.lines.reserve(old.len() + new.len());
        for line in new {
            while let Some(earlier) = old.next_if(|held| held.id < line.id) {
                self.lines.push(earlier);
            }
            self.lines.push(line);
        }
        self.lines.extend(old);
        Some(from)
    }

    pub fn remove(&mut self, id: LineId) -> Option<usize> {
        let at = self.position(id).ok()?;
        self.lines.remove(at);
        Some(at)
    }

    pub fn retain(&mut self, keep: impl Fn(&Line) -> bool) {
        self.lines.retain(|line| keep(line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SourceId;

    fn line(at: i64, offset: u64) -> Arc<Line> {
        Arc::new(Line {
            id: LineId {
                at,
                source: SourceId(1),
                file: 1,
                offset,
            },
            severity: None,
            message: "".into(),
            fields: Vec::new(),
            raw: "".into(),
            fits: true,
        })
    }

    #[test]
    fn any_order_of_batches_gives_the_same_list() {
        let all: Vec<_> = (0..60).map(|n| line(n / 3, n as u64)).collect();
        let mut once = LineStore::default();
        once.add(all.clone(), |_| {});
        for step in [1, 7, 11, 13] {
            let mut store = LineStore::default();
            let mut added = 0;
            let mixed: Vec<_> = (0..60).map(|n| all[(n * step) % 60].clone()).collect();
            for batch in mixed.chunks(7) {
                store.add(batch.to_vec(), |_| added += 1);
                store.add(batch.to_vec(), |_| added += 1);
            }
            assert_eq!(store.lines(), once.lines(), "step {step}");
            assert_eq!(added, 60);
        }
    }
}
