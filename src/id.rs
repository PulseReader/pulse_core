use crate::Millis;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProjectId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId {
    pub source: SourceId,
    pub file: u32,
}

impl FileId {
    pub const NEWEST: u32 = 10_000;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineId {
    pub at: Millis,
    pub source: SourceId,
    pub file: u32,
    pub offset: u64,
}

impl LineId {
    pub fn file_id(self) -> FileId {
        FileId {
            source: self.source,
            file: self.file,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorting_ids_gives_the_order_shown() {
        let id = |at, source, file, offset| LineId {
            at,
            source: SourceId(source),
            file,
            offset,
        };
        let newest = FileId::NEWEST;
        let shown = [
            id(-5, 9, newest, 900),
            id(10, 1, newest - 1, 800),
            id(10, 1, newest, 0),
            id(10, 1, newest, 40),
            id(10, 2, newest - 1, 0),
            id(11, 1, newest - 1, 0),
        ];
        let mut sorted = shown;
        sorted.reverse();
        sorted.sort();
        assert_eq!(sorted, shown);
        let (_, oldest) = crate::rotation("app.log.9999");
        assert!(newest.checked_sub(oldest.unwrap_or(0) + 1).is_some());
    }
}
