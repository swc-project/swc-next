//! Print string values from their original spelling. Escapes are validated
//! by the lexer before any document is constructed.

use memchr::memchr2;
use swc_next_formatter_core::Writer;
use swc_next_graphql_parser::decode_escape;

pub(super) fn write<'a>(w: &mut Writer<'a>, raw: &'a str) {
    if raw.starts_with("\"\"\"") {
        block(w, raw);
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

fn block<'a>(w: &mut Writer<'a>, raw: &'a str) {
    let body = &raw[3..raw.len() - 3];
    // Most descriptions start on the line after the delimiter.
    let (first, lines) = if let Some(rest) = body.strip_prefix('\n') {
        ("", block_lines(rest))
    } else {
        let mut lines = block_lines(body);
        (lines.next().unwrap_or_default(), lines)
    };
    let has_first = !first.trim_start_matches([' ', '\t']).is_empty();

    // Keep significant padding inside the delimiters on a single line.
    if has_first
        && first.len() == body.len()
        && (first.starts_with([' ', '\t']) || first.ends_with([' ', '\t']))
    {
        w.text(raw);
        return;
    }

    // GraphQL removes the common margin from every line except the first.
    // Ignore blank lines when measuring it, but retain interior blank lines.
    let mut margin = usize::MAX;
    let mut start = 0;
    let mut last = None;
    for (i, line) in lines.clone().enumerate() {
        let text = line.trim_start_matches([' ', '\t']);
        if !text.is_empty() {
            margin = margin.min(line.len() - text.len());
            if !has_first && last.is_none() {
                start = i;
            }
            last = Some((i, line));
        }
    }

    w.text("\"\"\"");
    if has_first {
        // An indented first line can move below the delimiter only if
        // another nonblank line still determines the common margin.
        if last.is_some() || !first.starts_with([' ', '\t']) {
            w.hard_line();
        }
        w.text(first);
    }
    // Trailing whitespace belongs to the value, including on blank lines
    // wider than the common margin.
    if let Some((end, last)) = last {
        // A single content line needs no second scan.
        for line in lines.take(end).skip(start).chain([last]) {
            w.literal_line_with_indent();
            w.text(&line[margin.min(line.len())..]);
        }
    }
    w.literal_line_with_indent();
    w.text("\"\"\"");
}

fn block_lines(mut body: &str) -> impl Iterator<Item = &str> + Clone {
    std::iter::from_fn(move || {
        if body.is_empty() {
            return None;
        }
        let Some(i) = memchr2(b'\n', b'\r', body.as_bytes()) else {
            return Some(std::mem::take(&mut body));
        };
        let line = &body[..i];
        body = if body[i..].starts_with("\r\n") {
            &body[i + 2..]
        } else {
            &body[i + 1..]
        };
        Some(line)
    })
}
