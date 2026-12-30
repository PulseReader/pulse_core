use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use rusqlite::{Connection, params};

use crate::{Line, Term};

pub type BlockLines = Arc<Vec<Arc<Line>>>;

const SHAPE: &str = "
    CREATE TABLE field(
        name TEXT NOT NULL,
        value TEXT NOT NULL,
        block INTEGER NOT NULL,
        line INTEGER NOT NULL,
        severity INTEGER NOT NULL
    );
    CREATE INDEX by_value ON field(name, value, block, line);
";

#[derive(Default)]
pub struct Matching {
    held: Vec<u64>,
    severities: Vec<u16>,
}

impl Matching {
    fn mark(&mut self, line: usize, severity: u16) {
        if line >= self.severities.len() {
            self.severities.resize(line + 1, 0);
            self.held.resize(line / 64 + 1, 0);
        }
        self.held[line / 64] |= 1 << (line % 64);
        self.severities[line] = severity;
    }

    fn keep(&mut self, other: &Matching) {
        for (at, bits) in self.held.iter_mut().enumerate() {
            *bits &= other.held.get(at).copied().unwrap_or(0);
        }
    }

    pub fn severity(&self, line: usize) -> Option<u16> {
        let bits = self.held.get(line / 64)?;
        (bits & (1 << (line % 64)) != 0).then(|| self.severities[line])
    }

    pub fn is_empty(&self) -> bool {
        self.held.iter().all(|bits| *bits == 0)
    }
}

pub struct Fields {
    db: Connection,
    done: HashSet<(u32, String)>,
}

impl Fields {
    pub fn new() -> rusqlite::Result<Self> {
        let db = Connection::open("")?;
        db.execute_batch(SHAPE)?;
        Ok(Self {
            db,
            done: HashSet::new(),
        })
    }

    pub fn missing(&self, blocks: &[u32], names: &[&str]) -> Vec<u32> {
        blocks
            .iter()
            .copied()
            .filter(|block| {
                names
                    .iter()
                    .any(|name| !self.done.contains(&(*block, name.to_string())))
            })
            .collect()
    }

    pub fn add(
        &mut self,
        blocks: &[(u32, BlockLines)],
        names: &[&str],
        severity: impl Fn(&Line) -> u16,
    ) -> rusqlite::Result<()> {
        let Self { db, done } = self;
        let writing = db.transaction()?;
        let mut added = Vec::new();
        {
            let mut insert = writing.prepare("INSERT INTO field VALUES (?1, ?2, ?3, ?4, ?5)")?;
            for (block, lines) in blocks {
                let fresh: Vec<&str> = names
                    .iter()
                    .copied()
                    .filter(|name| !done.contains(&(*block, name.to_string())))
                    .collect();
                for (number, line) in lines.iter().enumerate() {
                    for (name, value) in &line.fields {
                        if fresh.contains(&&**name) {
                            insert.execute(params![
                                &**name,
                                value,
                                block,
                                number as u32,
                                severity(line)
                            ])?;
                        }
                    }
                }
                added.extend(fresh.iter().map(|name| (*block, name.to_string())));
            }
        }
        writing.commit()?;
        done.extend(added);
        Ok(())
    }

    fn with_term(&self, term: &Term) -> rusqlite::Result<HashMap<u32, Matching>> {
        let mut values = self
            .db
            .prepare("SELECT DISTINCT value FROM field WHERE name = ?1")?;
        let mut listed = values.query([&term.field])?;
        let mut rows = self
            .db
            .prepare("SELECT block, line, severity FROM field WHERE name = ?1 AND value = ?2")?;
        let mut found: HashMap<u32, Matching> = HashMap::new();
        while let Some(row) = listed.next()? {
            let value = row.get_ref(0)?.as_str()?;
            if !term.fits(value) {
                continue;
            }
            let mut held = rows.query(params![&term.field, value])?;
            while let Some(row) = held.next()? {
                found
                    .entry(row.get(0)?)
                    .or_default()
                    .mark(row.get::<_, u32>(1)? as usize, row.get(2)?);
            }
        }
        Ok(found)
    }

    pub fn matching(&self, terms: &[Term]) -> rusqlite::Result<HashMap<u32, Matching>> {
        let mut terms = terms.iter();
        let Some(first) = terms.next() else {
            return Ok(HashMap::new());
        };
        let mut found = self.with_term(first)?;
        for term in terms {
            let next = self.with_term(term)?;
            let none = Matching::default();
            for (block, matching) in &mut found {
                matching.keep(next.get(block).unwrap_or(&none));
            }
        }
        Ok(found)
    }
}
