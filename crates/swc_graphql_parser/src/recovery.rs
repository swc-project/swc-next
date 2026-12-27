//! Recognize definition boundaries without treating keywords as reserved names.

use crate::{
    Span,
    lexer::{self, Delimiter},
};

// Look past at most a name and its trivia. In particular, a keyword followed
// by ':' can be an argument, object key, alias or field declaration.
pub(super) fn definition_header(bytes: &[u8], span: Span) -> bool {
    let next = || lexer::significant(bytes, span.end as usize);
    let after_name = |start| {
        matches!(bytes.get(start), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
            .then(|| lexer::significant(bytes, lexer::name_end(bytes, start)))
    };
    let name = || after_name(next());
    let word = |at| &bytes[at..lexer::name_end(bytes, at)];
    match &bytes[span.start as usize..span.end as usize] {
        b"query" | b"mutation" | b"subscription" => {
            let start = next();
            matches!(
                bytes.get(after_name(start).unwrap_or(start)),
                Some(b'{' | b'@' | b'(')
            )
        }
        b"schema" => matches!(bytes.get(next()), Some(b'{' | b'@')),
        b"directive" => bytes.get(next()) == Some(&b'@'),
        b"type" | b"interface" => name().is_some_and(|tail| {
            matches!(bytes.get(tail), Some(b'{' | b'@')) || word(tail) == b"implements"
        }),
        b"input" | b"enum" => {
            name().is_some_and(|tail| matches!(bytes.get(tail), Some(b'{' | b'@')))
        }
        b"fragment" => {
            name().is_some_and(|tail| word(tail) == b"on" || bytes.get(tail) == Some(&b'('))
        }
        b"union" => name().is_some_and(|tail| matches!(bytes.get(tail), Some(b'=' | b'@'))),
        b"extend" => {
            // In `mode: extend type: 1`, the second name starts another argument.
            let start = next();
            let end = lexer::name_end(bytes, start);
            matches!(
                &bytes[start..end],
                b"schema"
                    | b"directive"
                    | b"scalar"
                    | b"type"
                    | b"interface"
                    | b"union"
                    | b"enum"
                    | b"input"
            ) && bytes.get(lexer::significant(bytes, end)) != Some(&b':')
        }
        b"scalar" => {
            name().is_some_and(|tail| !matches!(bytes.get(tail), Some(b']' | b')' | b'}' | b':')))
        }
        _ => false,
    }
}

// A header in a balanced group can just be a sequence of fields. Once
// we have found its closer, all nested candidates before it are safe.
pub(super) enum Delimiters {
    BalancedUntil(u32),
    Unclosed { from: u32, later: Option<Vec<u32>> },
}

impl Delimiters {
    #[cold]
    pub(super) fn unclosed(&mut self, bytes: &[u8], open: u32, at: u32) -> bool {
        match self {
            Self::Unclosed { from, later } => {
                return open < *from
                    || later
                        .get_or_insert_with(|| unclosed_after(bytes, *from))
                        .binary_search(&open)
                        .is_ok();
            }
            Self::BalancedUntil(end) if at < *end => return false,
            _ => {}
        }

        // Count nesting without allocating on balanced input.
        let mut depth = 0u32;
        for delimiter in lexer::delimiters(bytes, at) {
            match delimiter {
                Delimiter::Open(_) => depth += 1,
                Delimiter::Close(end, expected) if depth == 0 => {
                    if bytes[open as usize] != expected {
                        // Leave this closer for the enclosing production.
                        return true;
                    }
                    *self = Self::BalancedUntil(end);
                    return false;
                }
                Delimiter::Close(..) => depth -= 1,
            }
        }

        // EOF proves every group enclosing this header is unclosed. A
        // balanced suffix has a known empty index. Otherwise build the
        // index once, only if a later group needs to check its opener.
        *self = Self::Unclosed {
            from: at,
            later: (depth == 0).then(Vec::new),
        };
        true
    }
}

fn unclosed_after(bytes: &[u8], from: u32) -> Vec<u32> {
    let mut opens = Vec::new();
    for delimiter in lexer::delimiters(bytes, from) {
        match delimiter {
            Delimiter::Open(start) => opens.push(start),
            Delimiter::Close(..) => {
                opens.pop();
            }
        }
    }
    opens
}
