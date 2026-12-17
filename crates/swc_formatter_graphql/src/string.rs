//! Print string values from their original spelling. Escapes are validated
//! by the lexer before any document is constructed.

use memchr::memchr2;
use swc_next_formatter_core::Writer;
use swc_next_graphql_parser::decode_escape;

pub(super) fn write<'a>(w: &mut Writer<'a>, raw: &'a str) {
    if raw.starts_with("\"\"\"") {
        block(w, &raw[3..raw.len() - 3]);
    } else if raw.contains('\\') {
        w.text(quoted(raw));
    } else {
        w.text(raw);
    }
}

fn quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let (ch, tail) = decode_escape(&rest[at..]).expect("lexer validated string escape");
        rest = tail;
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out.push_str(rest);
    out
}

fn block<'a>(w: &mut Writer<'a>, body: &'a str) {
    // A description with just one nonblank line needs no margin calculation.
    // Only GraphQL whitespace can make an entire line blank.
    let content = body.trim_matches([' ', '\t', '\n', '\r']);
    w.text("\"\"\"");
    if memchr2(b'\n', b'\r', content.as_bytes()).is_some() {
        multiline_block(w, body);
    } else if !content.is_empty() {
        w.hard_line();
        w.text(content.trim());
    }
    w.hard_line();
    w.text("\"\"\"");
}

fn multiline_block<'a>(w: &mut Writer<'a>, body: &'a str) {
    // Compute the common margin on the original lines, excluding the first.
    let mut rest = body;
    let mut lines = Vec::new();
    while let Some(i) = memchr2(b'\n', b'\r', rest.as_bytes()) {
        lines.push(&rest[..i]);
        rest = if rest[i..].starts_with("\r\n") {
            &rest[i + 2..]
        } else {
            &rest[i + 1..]
        };
    }
    lines.push(rest);
    let indent = |s: &str| s.len() - s.trim_start_matches([' ', '\t']).len();
    let blank = |s: &&str| indent(s) == s.len();
    let margin = lines
        .iter()
        .skip(1)
        .filter(|s| !blank(s))
        .map(|s| indent(s))
        .min()
        .unwrap_or_default();
    let first = lines.iter().position(|s| !blank(s)).unwrap();
    let last = lines.iter().rposition(|s| !blank(s)).unwrap();
    for (i, &line) in lines[first..=last].iter().enumerate() {
        w.hard_line();
        if first + i == 0 {
            w.text(line);
        } else {
            w.text(&line[margin.min(line.len())..]);
        }
    }
}
