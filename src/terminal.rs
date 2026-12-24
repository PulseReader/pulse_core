use std::borrow::Cow;

const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;

pub fn without_codes(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    if !bytes.contains(&ESCAPE) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let (mut kept, mut at) = (0, 0);
    while at < bytes.len() {
        if bytes[at] != ESCAPE {
            at += 1;
            continue;
        }
        out.push_str(&text[kept..at]);
        at = after_code(bytes, at + 1);
        kept = at;
    }
    out.push_str(&text[kept..]);
    Cow::Owned(out)
}

fn after_code(bytes: &[u8], at: usize) -> usize {
    let end = |found: Option<usize>| found.map_or(bytes.len(), |found| at + found + 1);
    match bytes.get(at) {
        Some(b'[') => end(bytes[at + 1..]
            .iter()
            .position(|b| (0x40..=0x7e).contains(b))
            .map(|found| found + 1)),
        Some(b']') => end(bytes[at..].iter().position(|b| matches!(*b, BELL | b'\\'))),
        Some(b'(' | b')') => (at + 2).min(bytes.len()),
        Some(byte) if byte.is_ascii() => at + 1,
        _ => at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes_are_removed() {
        let line = "\x1b[2m09:12:28\x1b[0m [\x1b[38;5;244mINFRA\x1b[0m] \x1b[1;32mINFO\x1b[0m ❯ é";
        assert_eq!(without_codes(line), "09:12:28 [INFRA] INFO ❯ é");
        assert_eq!(without_codes("\x1b]0;title\x07done"), "done");
        assert_eq!(without_codes("cut short \x1b[3"), "cut short ");
        assert_eq!(without_codes("lone \x1b"), "lone ");
        assert!(matches!(without_codes("plain"), Cow::Borrowed("plain")));
    }
}
