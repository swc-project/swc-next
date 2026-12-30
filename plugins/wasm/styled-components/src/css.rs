//! Port of https://github.com/styled-components/babel-plugin-styled-components/blob/4e2eb388d9c90f2921c306c760657d059d01a518/src/minify/index.js

// Walk the raw template once. Quoted strings and escapes are opaque to
// comment removal and whitespace compression alike.
fn minify(code: &str) -> String {
    let mut result = String::with_capacity(code.len());
    let mut chars = code.char_indices().peekable();
    let mut parens = 0usize;
    let mut url_depth = None;
    let mut line_comment = false;
    let mut line_break = false;
    let mut after_symbol = false;
    let mut quote = None;
    let mut escaped = false;

    while let Some((index, mut ch)) = chars.next() {
        // The input is raw JS. A pair of backslashes represents one CSS
        // escape, whereas a JS-escaped quote is a CSS delimiter.
        let raw = if ch == '\\'
            && let Some((_, next)) =
                chars.next_if(|(_, c)| matches!(c, '\\' | '"' | '\'' | 'n' | 'r'))
        {
            ch = match next {
                'n' | 'r' => '\n',
                _ => next,
            };
            &code[index..index + 2]
        } else {
            &code[index..index + ch.len_utf8()]
        };
        if escaped {
            escaped = false;
            result.push_str(raw);
            continue;
        }
        if let Some(delimiter) = quote {
            result.push_str(raw);
            escaped = ch == '\\';
            if ch == delimiter {
                quote = None;
            }
            continue;
        }
        if matches!(ch, '\n' | '\r') {
            line_comment = false;
            line_break = true;
            continue;
        }
        if line_comment {
            continue;
        }
        if code[index..].starts_with("//") && url_depth.is_none() && !code[..index].ends_with(':') {
            line_comment = true;
            continue;
        }
        if code[index..].starts_with("/*") {
            let Some(len) = code[index + 2..].find("*/") else {
                result.push_str(&code[index..]);
                break;
            };
            let end = index + 2 + len + 2;
            while chars.next_if(|(i, _)| *i < end).is_some() {}
            if !code[index..].starts_with("/*!") {
                line_break = true;
                continue;
            }
            result.push_str(&code[index..end]);
            continue;
        }
        if ch.is_whitespace() && (line_break || after_symbol) {
            continue;
        }
        if line_break && !after_symbol && !result.is_empty() {
            result.push(' ');
        }
        line_break = false;
        after_symbol = matches!(ch, ';' | ':' | '{' | '}' | ',');
        if after_symbol {
            let trimmed = result.trim_end().len();
            let selector_space = ch == ':' && trimmed < result.len();
            result.truncate(trimmed);
            if selector_space {
                result.push(' ');
            }
        }
        result.push_str(raw);
        match ch {
            '(' => {
                parens += 1;
                if code.as_bytes()[..index]
                    .last_chunk::<3>()
                    .is_some_and(|s| s.eq_ignore_ascii_case(b"url"))
                {
                    url_depth = Some(parens);
                }
            }
            ')' => {
                if url_depth == Some(parens) {
                    url_depth = None;
                }
                parens = parens.saturating_sub(1);
            }
            '\\' => escaped = true,
            '\'' | '"' => quote = Some(ch),
            _ => {}
        }
    }
    result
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
    let css = minify(&css);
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
