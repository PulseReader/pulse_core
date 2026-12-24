#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonPart {
    pub text: String,
    pub is_key: bool,
}

const MAX_DEPTH: usize = 64;

pub fn format_json(input: &str) -> Option<Vec<JsonPart>> {
    let input = input.trim();
    if !input.starts_with(['{', '[']) {
        return None;
    }
    let mut parts: Vec<JsonPart> = Vec::new();
    let mut plain = String::new();
    let mut open = Vec::new();
    let mut rest = input;
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    };
    while let Some(c) = rest.chars().next() {
        match c {
            '"' => {
                let end = string_end(rest)?;
                let (string, after) = rest.split_at(end);
                rest = after;
                if open.last() == Some(&'{') && after.trim_start().starts_with(':') {
                    if !plain.is_empty() {
                        parts.push(JsonPart {
                            text: std::mem::take(&mut plain),
                            is_key: false,
                        });
                    }
                    parts.push(JsonPart {
                        text: string.to_string(),
                        is_key: true,
                    });
                } else {
                    plain.push_str(string);
                }
                continue;
            }
            '{' | '[' => {
                plain.push(c);
                let after = rest[1..].trim_start();
                if let Some(end) = after.strip_prefix(if c == '{' { '}' } else { ']' }) {
                    plain.push(if c == '{' { '}' } else { ']' });
                    rest = end;
                    if open.is_empty() && !rest.trim().is_empty() {
                        return None;
                    }
                    continue;
                }
                if open.len() == MAX_DEPTH {
                    return None;
                }
                open.push(c);
                newline(&mut plain, open.len());
            }
            '}' | ']' => {
                if open.pop() != Some(if c == '}' { '{' } else { '[' }) {
                    return None;
                }
                newline(&mut plain, open.len());
                plain.push(c);
                if open.is_empty() && !rest[1..].trim().is_empty() {
                    return None;
                }
            }
            ',' => {
                plain.push(c);
                newline(&mut plain, open.len());
            }
            ':' => plain.push_str(": "),
            c if c.is_whitespace() => {}
            c => plain.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    if !open.is_empty() {
        return None;
    }
    parts.push(JsonPart {
        text: plain,
        is_key: false,
    });
    Some(parts)
}

fn string_end(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (ix, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(ix + 1),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(input: &str) -> Option<String> {
        Some(format_json(input)?.into_iter().map(|p| p.text).collect())
    }

    #[test]
    fn indents_without_touching_values() {
        assert_eq!(
            text(r#"{"ms":1.50,"msg":"a, {b}: \"c\"","tags":["x"],"none":{}}"#).unwrap(),
            "{\n  \"ms\": 1.50,\n  \"msg\": \"a, {b}: \\\"c\\\"\",\n  \"tags\": [\n    \"x\"\n  ],\n  \"none\": {}\n}"
        );
        let keys: Vec<_> = format_json(r#"{"a":"b"}"#)
            .unwrap()
            .into_iter()
            .filter(|p| p.is_key)
            .map(|p| p.text)
            .collect();
        assert_eq!(keys, ["\"a\""]);
    }

    #[test]
    fn refuses_nesting_that_would_fill_memory() {
        let nested = |depth: usize| "[".repeat(depth) + &"]".repeat(depth);
        assert!(text(&nested(MAX_DEPTH)).is_some());
        assert_eq!(text(&nested(MAX_DEPTH + 2)), None);
        assert_eq!(text(&"[".repeat(100_000)), None);
    }

    #[test]
    fn refuses_what_is_not_json() {
        for bad in ["", "hello", "{\"a\":1", "{\"a", "{]}", "{} x", "{\"a\":1}}"] {
            assert_eq!(text(bad), None, "{bad}");
        }
    }
}
