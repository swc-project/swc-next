//! Port of https://github.com/styled-components/babel-plugin-styled-components/blob/4e2eb388d9c90f2921c306c760657d059d01a518/src/minify/index.js

use std::borrow::Cow;

fn strip_multiline_comments(code: &str) -> Cow<'_, str> {
    let mut result = String::new();
    let mut last = 0;
    let mut cursor = 0;
    while let Some(start) = code[cursor..].find("/*") {
        let start = cursor + start;
        cursor = start + 2;
        let Some(first) = code[cursor..].chars().next() else {
            break;
        };
        if first == '!' {
            continue;
        }

        // Preserve /\*[^!].*?\*/ semantics, including the required first
        // character. In particular, /**/ alone is not a match.
        let body = cursor + first.len_utf8();
        let Some(end) = code[body..].find("*/") else {
            break;
        };
        cursor = body + end + 2;
        result.push_str(&code[last..start]);
        result.push('\n');
        last = cursor;
    }
    if last == 0 {
        return Cow::Borrowed(code);
    }
    result.push_str(&code[last..]);
    Cow::Owned(result)
}

/// Counts occurrences of a character inside string
fn count_occurrences(s: &str, c: char) -> usize {
    s.matches(c).count()
}

/// Ignore `//` inside strings, parentheses, and URL schemes.
fn strip_line_comment(line: &str) -> &str {
    for (i, _) in line.match_indices("//") {
        let head = &line[..i];
        if !head.ends_with(':')
            && count_occurrences(head, '\'').is_multiple_of(2)
            && count_occurrences(head, '"').is_multiple_of(2)
            && count_occurrences(head, '(') <= count_occurrences(head, ')')
        {
            return head;
        }
    }
    line
}

// These simple patterns are scanned directly: a fresh Wasm instance would
// otherwise compile Unicode-aware whitespace regexes for every input file.
// char::is_whitespace uses the same Unicode White_Space property as regex's \s.
fn split_lines(mut code: &str) -> impl Iterator<Item = &str> {
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        for (index, ch) in code.char_indices() {
            let len = match ch {
                '\r' | '\n' => 1,
                '\\' if matches!(code.as_bytes().get(index + 1), Some(b'r' | b'n')) => 2,
                _ => continue,
            };
            let line = &code[..index];
            code = code[index + len..].trim_start();
            return Some(line);
        }
        done = true;
        Some(code)
    })
}

fn compress_symbols(code: impl AsRef<str>) -> String {
    let code = code.as_ref();
    let mut result = String::with_capacity(code.len());
    let mut chars = code.char_indices().peekable();
    let mut whitespace_start = None;
    let mut last = 0;

    while let Some((index, ch)) = chars.next() {
        if ch.is_whitespace() {
            whitespace_start.get_or_insert(index);
            continue;
        }
        if !matches!(ch, ';' | ':' | '{' | '}' | ',') {
            whitespace_start = None;
            continue;
        }

        // Match the same non-overlapping fragments as \s*[;:{},]\s*.
        let start = whitespace_start.take().unwrap_or(index);
        let mut end = index + ch.len_utf8();
        while let Some(&(next, ch)) = chars.peek() {
            if !ch.is_whitespace() {
                break;
            }
            end = next + ch.len_utf8();
            chars.next();
        }
        result.push_str(&code[last..start]);

        // Preserve the existing quote and selector-colon rules.
        if !count_occurrences(&result, '\'').is_multiple_of(2)
            || !count_occurrences(&result, '"').is_multiple_of(2)
        {
            result.push_str(&code[start..end]);
        } else {
            if ch == ':' && start < index {
                result.push(' ');
            }
            result.push(ch);
        }
        last = end;
    }
    result.push_str(&code[last..]);
    result
}

/// Detects lines that are exclusively line comments
fn is_line_comment(s: impl AsRef<str>) -> bool {
    s.as_ref().trim_start().starts_with("//")
}

/// Minifies a string of CSS code
fn minify(code: impl AsRef<str>) -> String {
    // Remove multiline comments
    let code = strip_multiline_comments(code.as_ref());

    let code = split_lines(&code) // Split at newlines
        .filter(|line| !line.is_empty() && !is_line_comment(line)) // Removes lines containing only line comments
        .map(strip_line_comment) // Remove line comments inside text
        .collect::<Vec<_>>()
        .join(" "); // Rejoin all lines

    compress_symbols(code)
}

/// Keep interpolation positions across comment removal. Choose a delimiter that
/// cannot be confused with literal CSS (including user-written placeholders).
pub fn minify_quasis(values: &[&str]) -> (Vec<String>, Vec<usize>) {
    let mut marker = "@__SC_".to_owned();
    while values.iter().any(|s| s.contains(&marker)) {
        marker.push('_');
    }
    let mut css = String::from(values[0]);
    for (index, value) in values[1..].iter().enumerate() {
        use std::fmt::Write;
        write!(css, "{marker}{index}__{value}").unwrap();
    }
    let css = minify(css);
    let mut parts = css.split(&marker);
    let mut values = vec![parts.next().unwrap().to_owned()];
    let mut retained = Vec::new();
    for part in parts {
        let (index, value) = part.split_once("__").unwrap();
        retained.push(index.parse().unwrap());
        values.push(value.to_owned());
    }
    (values, retained)
}
