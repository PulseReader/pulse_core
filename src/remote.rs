use std::{collections::HashMap, fs::File, io, os::unix::fs::FileExt, sync::Arc};

use crate::{
    BlockAt, ERROR_SEVERITY, FieldRole, Filter, Level, LevelSet, Line, Matcher, Millis, Parent,
    Problem, Reading, Selection, Severity, Verdict, Writing,
};

pub const INDEX_VERSION: u32 = 1;
pub const INDEX_SERVICE: &str = "pulse-index";
pub const INDEX_OVER: u64 = 100 * 1024 * 1024;
pub const MOST_FRAME: usize = 64 * 1024 * 1024;
const LISTED_FROM: u16 = ERROR_SEVERITY - 10;

pub const PRESENT: u16 = 1;
pub const SHOWN: u16 = 2;
pub const HIT: u16 = 4;
pub const LEVEL_AT: u32 = 3;

pub fn marked(verdict: Verdict) -> u16 {
    let level = verdict.level.map_or(0, |level| level as u16 + 1);
    let shown = if verdict.shown { SHOWN } else { 0 };
    let hit = if verdict.hit { HIT } else { 0 };
    PRESENT | shown | hit | (level << LEVEL_AT)
}

pub fn judge_lines(matcher: &Matcher, levels: &LevelSet, lines: &[Arc<Line>]) -> Vec<u16> {
    lines
        .iter()
        .map(|line| matcher.judge(line, levels).map_or(0, marked))
        .collect()
}

pub trait Kept: Send + Sync {
    fn read_exact_at(&self, into: &mut [u8], at: u64) -> io::Result<()>;

    fn read_many(&self, wanted: &mut [(u64, Vec<u8>)]) -> io::Result<()> {
        wanted
            .iter_mut()
            .try_for_each(|(at, into)| self.read_exact_at(into, *at))
    }
}

impl Kept for File {
    fn read_exact_at(&self, into: &mut [u8], at: u64) -> io::Result<()> {
        FileExt::read_exact_at(self, into, at)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexRequest {
    pub format: String,
    pub pattern: String,
    pub zone: Millis,
    pub roles: HashMap<String, HashMap<String, FieldRole>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub filter: Filter,
    pub levels: LevelSet,
    pub fields: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    pub severity: u16,
    pub lines: u32,
    pub first: Millis,
    pub last: Millis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notable {
    pub position: u32,
    pub severity: u16,
    pub at: Millis,
    pub offset: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub block: BlockAt,
    pub first: (Millis, u64),
    pub last: (Millis, u64),
    pub severities: Vec<Severity>,
    pub held: Vec<Tally>,
    pub listed: Vec<Notable>,
    pub names: Vec<String>,
    pub after: Parent,
}

pub trait Index: Kept {
    fn pieces(&self) -> Result<Option<Vec<Piece>>, Problem>;
    fn end(&self) -> u64;
    fn marks(
        &self,
        query: &Asked,
        from: usize,
        stale: &dyn Fn() -> bool,
    ) -> Option<Vec<(usize, Vec<u16>)>>;
}

pub enum Offer {
    No,
    Busy(Problem),
    Index {
        modified: Option<Millis>,
        index: Arc<dyn Index>,
    },
}

pub fn describe(block: BlockAt, lines: &[Arc<Line>], after: Parent) -> Piece {
    let defaults = LevelSet::default();
    let mut severities: Vec<Severity> = Vec::new();
    let mut held: Vec<Tally> = Vec::new();
    let mut listed = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (position, line) in lines.iter().enumerate() {
        let severity = match &line.severity {
            Some(severity) => {
                let found = severities.iter().position(|held| held == severity);
                let at = found.unwrap_or_else(|| {
                    severities.push(severity.clone());
                    severities.len() - 1
                });
                u16::try_from(at + 1).unwrap_or(0)
            }
            None => 0,
        };
        let at = line.id.at;
        match held.iter_mut().find(|tally| tally.severity == severity) {
            Some(tally) => {
                tally.lines += 1;
                tally.first = tally.first.min(at);
                tally.last = tally.last.max(at);
            }
            None => held.push(Tally {
                severity,
                lines: 1,
                first: at,
                last: at,
            }),
        }
        let notable = line
            .severity
            .as_ref()
            .and_then(|severity| defaults.resolve(severity))
            .is_some_and(|level| level.severity >= LISTED_FROM);
        if notable {
            listed.push(Notable {
                position: position as u32,
                severity,
                at,
                offset: line.id.offset,
            });
        }
        for (name, _) in &line.fields {
            if !names.iter().any(|held| **held == **name) {
                names.push(name.to_string());
            }
        }
    }
    let end = |line: Option<&Arc<Line>>| line.map_or((0, 0), |line| (line.id.at, line.id.offset));
    Piece {
        first: end(lines.first()),
        last: end(lines.last()),
        block,
        severities,
        held,
        listed,
        names,
        after,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToServer {
    Open {
        version: u32,
        path: String,
        request: IndexRequest,
    },
    Query {
        id: u32,
        from: u32,
        query: Asked,
    },
    Cancel {
        id: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToApp {
    Opened {
        modified: Option<Millis>,
    },
    Refused {
        busy: bool,
        reason: String,
    },
    Piece(Piece),
    Built {
        end: u64,
    },
    Marks {
        id: u32,
        piece: u32,
        marks: Vec<u16>,
    },
    Answered {
        id: u32,
    },
    Failed {
        id: u32,
    },
}

fn role_code(role: FieldRole) -> u8 {
    match role {
        FieldRole::Time => 0,
        FieldRole::Level => 1,
        FieldRole::Message => 2,
        FieldRole::Extra => 3,
    }
}

fn role(code: u8) -> Option<FieldRole> {
    Some(match code {
        0 => FieldRole::Time,
        1 => FieldRole::Level,
        2 => FieldRole::Message,
        3 => FieldRole::Extra,
        _ => return None,
    })
}

fn put_time(into: &mut Writing, time: Option<Millis>) {
    into.flag(time.is_some());
    into.i64(time.unwrap_or(0));
}

fn time(from: &mut Reading) -> Option<Option<Millis>> {
    let held = from.flag()?;
    let time = from.i64()?;
    Some(held.then_some(time))
}

fn put_severity(into: &mut Writing, severity: &Severity) {
    match severity {
        Severity::Number(number) => {
            into.u8(0);
            into.u16(*number);
        }
        Severity::Name(name) => {
            into.u8(1);
            into.text(name);
        }
    }
}

fn severity(from: &mut Reading) -> Option<Severity> {
    Some(match from.u8()? {
        0 => Severity::Number(from.u16()?),
        1 => Severity::Name(from.text()?),
        _ => return None,
    })
}

fn put_request(into: &mut Writing, request: &IndexRequest) {
    into.text(&request.format);
    into.text(&request.pattern);
    into.i64(request.zone);
    let mut formats: Vec<_> = request.roles.iter().collect();
    formats.sort_by(|a, b| a.0.cmp(b.0));
    into.list(&formats, |into, (format, roles)| {
        into.text(format);
        let mut roles: Vec<_> = roles.iter().collect();
        roles.sort_by(|a, b| a.0.cmp(b.0));
        into.list(&roles, |into, (field, role)| {
            into.text(field);
            into.u8(role_code(**role));
        });
    });
}

fn request(from: &mut Reading) -> Option<IndexRequest> {
    Some(IndexRequest {
        format: from.text()?,
        pattern: from.text()?,
        zone: from.i64()?,
        roles: from
            .list(|from| {
                let format = from.text()?;
                let roles = from.list(|from| Some((from.text()?, role(from.u8()?)?)))?;
                Some((format, roles.into_iter().collect()))
            })?
            .into_iter()
            .collect(),
    })
}

fn put_query(into: &mut Writing, query: &Asked) {
    let filter = &query.filter;
    into.text(&filter.text);
    into.flag(filter.match_case);
    into.flag(filter.regex);
    into.flag(filter.only_matches);
    into.i64(filter.range.from);
    put_time(into, filter.range.to);
    let mut hidden: Vec<_> = filter.hidden_levels.iter().collect();
    hidden.sort();
    into.list(&hidden, |into, level| into.text(level));
    let levels: Vec<_> = query.levels.iter().collect();
    into.list(&levels, |into, level| {
        into.u16(level.severity);
        into.text(&level.name);
    });
    into.list(&query.fields, |into, field| into.text(field));
}

fn query(from: &mut Reading) -> Option<Asked> {
    let filter = Filter {
        text: from.text()?,
        match_case: from.flag()?,
        regex: from.flag()?,
        only_matches: from.flag()?,
        only_unfit: false,
        range: Selection {
            from: from.i64()?,
            to: time(from)?,
        },
        hidden_files: Default::default(),
        hidden_levels: from.list(Reading::text)?.into_iter().collect(),
    };
    let levels = from.list(|from| Some(Level::new(from.u16()?, from.text()?, 0, false)))?;
    Some(Asked {
        filter,
        levels: LevelSet::new(levels).ok()?,
        fields: from.list(Reading::text)?,
    })
}

fn put_parent(into: &mut Writing, parent: &Parent) {
    into.flag(parent.is_some());
    if let Some((at, held)) = parent {
        into.i64(*at);
        into.flag(held.is_some());
        if let Some(held) = held {
            put_severity(into, held);
        }
    }
}

fn parent(from: &mut Reading) -> Option<Parent> {
    if !from.flag()? {
        return Some(None);
    }
    let at = from.i64()?;
    let held = if from.flag()? {
        Some(severity(from)?)
    } else {
        None
    };
    Some(Some((at, held)))
}

fn put_piece(into: &mut Writing, piece: &Piece) {
    let block = &piece.block;
    into.u64(block.from);
    into.u64(block.to);
    into.u64(block.count as u64);
    into.u64(block.check);
    put_parent(into, &block.parent);
    put_parent(into, &piece.after);
    for (at, offset) in [piece.first, piece.last] {
        into.i64(at);
        into.u64(offset);
    }
    into.list(&piece.severities, put_severity);
    into.list(&piece.held, |into, tally| {
        into.u16(tally.severity);
        into.u32(tally.lines);
        into.i64(tally.first);
        into.i64(tally.last);
    });
    into.list(&piece.listed, |into, line| {
        into.u32(line.position);
        into.u16(line.severity);
        into.i64(line.at);
        into.u64(line.offset);
    });
    into.list(&piece.names, |into, name| into.text(name));
}

fn piece(from: &mut Reading) -> Option<Piece> {
    let (start, to) = (from.u64()?, from.u64()?);
    let count = usize::try_from(from.u64()?).ok()?;
    let check = from.u64()?;
    let before = parent(from)?;
    let after = parent(from)?;
    Some(Piece {
        after,
        block: BlockAt {
            from: start,
            to,
            parent: before,
            count,
            check,
        },
        first: (from.i64()?, from.u64()?),
        last: (from.i64()?, from.u64()?),
        severities: from.list(severity)?,
        held: from.list(|from| {
            Some(Tally {
                severity: from.u16()?,
                lines: from.u32()?,
                first: from.i64()?,
                last: from.i64()?,
            })
        })?,
        listed: from.list(|from| {
            Some(Notable {
                position: from.u32()?,
                severity: from.u16()?,
                at: from.i64()?,
                offset: from.u64()?,
            })
        })?,
        names: from.list(Reading::text)?,
    })
}

impl ToServer {
    pub fn frame(&self) -> Vec<u8> {
        let mut into;
        match self {
            Self::Open {
                version,
                path,
                request,
            } => {
                into = Writing::tagged(1);
                into.u32(*version);
                into.text(path);
                put_request(&mut into, request);
            }
            Self::Query { id, from, query } => {
                into = Writing::tagged(2);
                into.u32(*id);
                into.u32(*from);
                put_query(&mut into, query);
            }
            Self::Cancel { id } => {
                into = Writing::tagged(3);
                into.u32(*id);
            }
        }
        into.framed()
    }

    pub fn read(payload: &[u8]) -> Option<Self> {
        let mut from = Reading::new(payload);
        Some(match from.u8()? {
            1 => {
                let version = from.u32()?;
                if version != INDEX_VERSION {
                    return Some(Self::Open {
                        version,
                        path: String::new(),
                        request: IndexRequest {
                            format: String::new(),
                            pattern: String::new(),
                            zone: 0,
                            roles: HashMap::new(),
                        },
                    });
                }
                Self::Open {
                    version,
                    path: from.text()?,
                    request: request(&mut from)?,
                }
            }
            2 => Self::Query {
                id: from.u32()?,
                from: from.u32()?,
                query: query(&mut from)?,
            },
            3 => Self::Cancel { id: from.u32()? },
            _ => return None,
        })
    }
}

impl ToApp {
    pub fn frame(&self) -> Vec<u8> {
        let mut into;
        match self {
            Self::Opened { modified } => {
                into = Writing::tagged(1);
                put_time(&mut into, *modified);
            }
            Self::Refused { busy, reason } => {
                into = Writing::tagged(2);
                into.flag(*busy);
                into.text(reason);
            }
            Self::Piece(piece) => {
                into = Writing::tagged(3);
                put_piece(&mut into, piece);
            }
            Self::Built { end } => {
                into = Writing::tagged(4);
                into.u64(*end);
            }
            Self::Marks { id, piece, marks } => {
                into = Writing::tagged(5);
                into.u32(*id);
                into.u32(*piece);
                let mut runs: Vec<(u32, u16)> = Vec::new();
                for mark in marks {
                    match runs.last_mut() {
                        Some((count, held)) if held == mark => *count += 1,
                        _ => runs.push((1, *mark)),
                    }
                }
                into.list(&runs, |into, (count, mark)| {
                    into.u32(*count);
                    into.u16(*mark);
                });
            }
            Self::Answered { id } => {
                into = Writing::tagged(6);
                into.u32(*id);
            }
            Self::Failed { id } => {
                into = Writing::tagged(7);
                into.u32(*id);
            }
        }
        into.framed()
    }

    pub fn read(payload: &[u8]) -> Option<Self> {
        let mut from = Reading::new(payload);
        Some(match from.u8()? {
            1 => Self::Opened {
                modified: time(&mut from)?,
            },
            2 => Self::Refused {
                busy: from.flag()?,
                reason: from.text()?,
            },
            3 => Self::Piece(piece(&mut from)?),
            4 => Self::Built { end: from.u64()? },
            5 => {
                let (id, piece) = (from.u32()?, from.u32()?);
                let runs = from.list(|from| Some((from.u32()?, from.u16()?)))?;
                let total: u64 = runs.iter().map(|run| u64::from(run.0)).sum();
                if total > 1 << 22 {
                    return None;
                }
                let marks = runs
                    .into_iter()
                    .flat_map(|(count, mark)| std::iter::repeat_n(mark, count as usize))
                    .collect();
                Self::Marks { id, piece, marks }
            }
            6 => Self::Answered { id: from.u32()? },
            7 => Self::Failed { id: from.u32()? },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carried(payload: &[u8]) -> &[u8] {
        assert_eq!(payload[..4], (payload.len() as u32 - 4).to_le_bytes());
        &payload[4..]
    }

    #[test]
    fn messages_arrive_as_they_were_sent() {
        let piece = Piece {
            block: BlockAt {
                from: 5,
                to: 900,
                parent: Some((-3, Some(Severity::Name("warn".into())))),
                count: 3,
                check: u64::MAX,
            },
            first: (1, 5),
            last: (9, 700),
            severities: vec![Severity::Number(40)],
            held: vec![Tally {
                severity: 1,
                lines: 3,
                first: 1,
                last: 9,
            }],
            listed: vec![Notable {
                position: 2,
                severity: 1,
                at: 9,
                offset: 700,
            }],
            names: vec!["status".into()],
            after: Some((9, None)),
        };
        let marks = ToApp::Marks {
            id: 4,
            piece: 2,
            marks: vec![3, 3, 0, 7],
        };
        for message in [ToApp::Piece(piece), marks, ToApp::Built { end: 12 }] {
            assert_eq!(ToApp::read(carried(&message.frame())), Some(message));
        }
        let query = ToServer::Query {
            id: 1,
            from: 0,
            query: Asked {
                filter: Filter {
                    text: "status>=500".into(),
                    match_case: false,
                    regex: false,
                    only_matches: true,
                    only_unfit: false,
                    range: Selection {
                        from: -1,
                        to: Some(5),
                    },
                    hidden_files: Default::default(),
                    hidden_levels: ["Debug".to_string()].into(),
                },
                levels: LevelSet::new(vec![Level::new(10, "Debug", 0, false)]).unwrap(),
                fields: vec!["status".into()],
            },
        };
        assert_eq!(ToServer::read(carried(&query.frame())), Some(query));
    }

    #[test]
    fn a_cut_off_message_is_refused() {
        let whole = ToApp::Refused {
            busy: true,
            reason: "busy".into(),
        }
        .frame();
        for end in 4..whole.len() {
            assert_eq!(ToApp::read(&whole[4..end]), None);
        }
    }
}
