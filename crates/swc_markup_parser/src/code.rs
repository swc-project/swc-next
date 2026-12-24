//! Locate the boundary between a template and the code inside it. Headers
//! can contain framework syntax (pipes, patterns, `track` clauses, etc.).
//! Only delimiters have meaning here. The guest owns the code's grammar.

#[derive(Default)]
pub(super) struct Code {
    groups: Vec<u8>,
    previous: Previous,
}

#[derive(Default, PartialEq, Eq)]
enum Previous {
    #[default]
    Operator,
    // A property name after `.` or `?.` is a value even if it spells a keyword.
    Dot,
    Value,
    // Astro permits consecutive siblings. An element still acts as a value
    // for the purpose of distinguishing division from a regular expression.
    Markup,
}

pub(super) enum Boundary {
    End(usize),
    /// An Astro element interrupts the expression. Resume after its end tag.
    Markup(usize),
    Missing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Expression,
    AngularInterpolation,
    AstroChildren,
}

pub(super) fn end(text: &str, delimiter: &str, mode: Mode) -> Option<usize> {
    match Code::default().scan(text, delimiter, mode) {
        Boundary::End(i) => Some(i),
        _ => None,
    }
}

impl Code {
    pub(super) fn astro(&mut self, text: &str) -> Boundary {
        self.scan(text, "}", Mode::AstroChildren)
    }

    /// The caller consumes the delimiter. All returned indices are at ASCII
    /// boundaries, even when a non-ASCII identifier precedes the delimiter.
    fn scan(&mut self, text: &str, delimiter: &str, mode: Mode) -> Boundary {
        let bytes = text.as_bytes();
        let mut i = 0;
        while let Some(&b) = bytes.get(i) {
            let next = bytes.get(i + 1).copied();
            if self.groups.is_empty()
                && (b == delimiter.as_bytes()[0] && text[i..].starts_with(delimiter)
                    || delimiter == " " && b.is_ascii_whitespace())
            {
                if delimiter == "|" && matches!(next, Some(b'|' | b'=')) {
                    self.previous = Previous::Operator;
                    i += 2;
                    continue;
                }
                return Boundary::End(i);
            }
            match b {
                b' ' | b'\t' | b'\n' | b'\r' | 0x0c => i += 1,
                b'/' if next == Some(b'/') => {
                    // A trailing Angular comment can share its line with
                    // the interpolation terminator.
                    i += 2;
                    for c in text[i..].chars() {
                        if matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
                            break;
                        }
                        if mode == Mode::AngularInterpolation
                            && c == '}'
                            && self.groups.is_empty()
                            && bytes.get(i + 1) == Some(&b'}')
                        {
                            return Boundary::End(i);
                        }
                        i += c.len_utf8();
                    }
                }
                b'/' if next == Some(b'*') => {
                    let Some(n) = text[i + 2..].find("*/") else {
                        return Boundary::Missing;
                    };
                    i += n + 4;
                }
                b'/' if self.previous == Previous::Operator => {
                    let Some(n) = regex(bytes, i + 1) else {
                        return Boundary::Missing;
                    };
                    i = n;
                    self.previous = Previous::Value;
                }
                b'\'' | b'"' | b'`' => {
                    let Some(n) = self.string(bytes, i + 1, b) else {
                        return Boundary::Missing;
                    };
                    i = n;
                }
                b'(' | b'[' | b'{' => {
                    self.groups.push(match b {
                        b'(' => b')',
                        b'[' => b']',
                        _ => b'}',
                    });
                    self.previous = Previous::Operator;
                    i += 1;
                }
                b')' | b']' | b'}' => match self.groups.pop() {
                    Some(b'`') if b == b'}' => {
                        let Some(n) = self.string(bytes, i + 1, b'`') else {
                            return Boundary::Missing;
                        };
                        i = n;
                    }
                    Some(close) if close == b => {
                        i += 1;
                        self.previous = Previous::Value;
                    }
                    _ => return Boundary::Missing,
                },
                b'<' if mode == Mode::AstroChildren
                    && self.previous != Previous::Value
                    && next.is_some_and(tag_start) =>
                {
                    self.previous = Previous::Markup;
                    return Boundary::Markup(i);
                }
                // A postfix TypeScript non-null assertion preserves the operand.
                b'!' if self.previous != Previous::Operator && next != Some(b'=') => {
                    self.previous = Previous::Value;
                    i += 1;
                }
                b'+' | b'-' if next == Some(b) => i += 2,
                b'.' if next == Some(b'.') && bytes.get(i + 2) == Some(&b'.') => {
                    self.previous = Previous::Operator;
                    i += 3;
                }
                b'.' => {
                    self.previous = Previous::Dot;
                    i += 1;
                }
                _ if word(b) => {
                    let start = i;
                    i += 1;
                    while bytes.get(i).is_some_and(|&b| word(b)) {
                        i += 1;
                    }
                    self.previous = match &text[start..i] {
                        _ if self.previous == Previous::Dot => Previous::Value,
                        "return" | "throw" | "case" | "typeof" | "void" | "delete" | "new"
                        | "in" | "of" | "instanceof" | "yield" | "await" => Previous::Operator,
                        _ => Previous::Value,
                    };
                }
                _ => {
                    self.previous = Previous::Operator;
                    i += 1;
                }
            }
        }
        Boundary::Missing
    }

    fn string(&mut self, bytes: &[u8], mut i: usize, quote: u8) -> Option<usize> {
        while let Some(&b) = bytes.get(i) {
            if b == quote {
                self.previous = Previous::Value;
                return Some(i + 1);
            }
            if b == b'$' && quote == b'`' && bytes.get(i + 1) == Some(&b'{') {
                self.groups.push(b'`');
                self.previous = Previous::Operator;
                return Some(i + 2);
            }
            i += if b == b'\\' { 2 } else { 1 };
        }
        None
    }
}

fn tag_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || matches!(b, b'>' | b'_' | b'$')
}

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$') || !b.is_ascii()
}

fn regex(bytes: &[u8], mut i: usize) -> Option<usize> {
    let mut class = false;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\n' | b'\r' => return None,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(i + 1),
            b'\\' => i += 1,
            _ => {}
        }
        i += 1;
    }
    None
}
