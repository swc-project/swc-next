//! Locate the boundary between a template and the code inside it. Headers
//! can contain framework syntax (pipes, patterns, `track` clauses, etc.).
//! Only delimiters have meaning here. The guest owns the code's grammar.

use smallvec::SmallVec;

#[derive(Default)]
pub(super) struct Code {
    groups: SmallVec<[u8; 8]>,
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
    Interpolation,
    AngularInterpolation,
    AstroChildren,
}

#[derive(Default)]
pub(super) struct Boundaries {
    // Recovery can resume markup inside a previously scanned comment. No
    // closing marker starts in this range of the original document.
    comment_body: std::range::Range<usize>,
    line_body: std::range::Range<usize>,
    last_interpolation_close: Option<u32>,
    interpolation_brace_limit: Option<u32>,
}

impl Boundaries {
    /// Measure from `start` to the delimiter. Each scan receives a prefix of the same file.
    #[inline]
    pub(super) fn expression_len(
        &mut self,
        source: &str,
        start: usize,
        delimiter: &str,
        mode: Mode,
    ) -> Option<usize> {
        match Code::default().scan(source, start, delimiter, mode, self) {
            Boundary::End(i) => Some(i - start),
            _ => None,
        }
    }

    #[inline]
    pub(super) fn interpolation_len(
        &mut self,
        source: &str,
        start: usize,
        end: usize,
        delimiter: &str,
        mode: Mode,
    ) -> Option<usize> {
        if self
            .last_interpolation_close
            .is_some_and(|last| start > last as usize)
        {
            return None;
        }
        let mut code = Code::default();
        if let Boundary::End(i) = code.scan(&source[..end], start, delimiter, mode, self) {
            return Some(i - start);
        }
        self.limit_interpolation(source, start, delimiter, &code);
        None
    }

    // Recovery may resume inside a failed scan. Interpolations share a
    // closing delimiter, so find its last possible occurrence only once.
    #[cold]
    fn limit_interpolation(&mut self, source: &str, start: usize, delimiter: &str, code: &Code) {
        let last = *self.last_interpolation_close.get_or_insert_with(|| {
            source[start..]
                .rfind(delimiter)
                .map_or(0, |n| (start + n) as u32)
        }) as usize;
        // A deeply nested failure can repeatedly scan the same suffix
        // even when the file ends with a valid interpolation. Bound those
        // retries by the braces available before the last delimiter.
        if code.groups.spilled() && start < last {
            self.interpolation_brace_limit
                .get_or_insert_with(|| closing_brace_limit(&source.as_bytes()[start..last]));
        }
    }

    fn line_comment_end(&mut self, text: &str, body: usize, angular: bool) -> usize {
        let mut i = body;
        // A top-level Angular comment can end at "}}" before the next
        // newline, so it cannot use the ordinary line boundary.
        if !angular && self.line_body.contains(&body) {
            i = self.line_body.end.min(text.len());
        }
        for c in text[i..].chars() {
            if matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}')
                || angular && c == '}' && text.as_bytes().get(i + 1) == Some(&b'}')
            {
                break;
            }
            i += c.len_utf8();
        }
        if !angular {
            self.line_body = (body..i).into();
        }
        i
    }

    #[inline(never)]
    fn after_comment(&mut self, bytes: &[u8], body: usize) -> Option<usize> {
        let start = if self.comment_body.contains(&body) {
            self.comment_body.end
        } else {
            body
        };
        if start >= bytes.len() - 1 {
            return None;
        }
        let end = memchr::memmem::find(&bytes[start..], b"*/").map(|i| start + i);
        // Angular can limit the scan to an attribute or RCDATA. Leave the
        // last byte unchecked in case a later scan can see its neighbor.
        self.comment_body = (body..end.unwrap_or(bytes.len() - 1)).into();
        end.map(|i| i + 2)
    }
}

impl Code {
    pub(super) fn astro(&mut self, text: &str) -> Boundary {
        self.scan(
            text,
            0,
            "}",
            Mode::AstroChildren,
            &mut Boundaries::default(),
        )
    }

    /// The caller consumes the delimiter. All returned indices are at ASCII
    /// boundaries, even when a non-ASCII identifier precedes the delimiter.
    fn scan(
        &mut self,
        text: &str,
        mut i: usize,
        delimiter: &str,
        mode: Mode,
        boundaries: &mut Boundaries,
    ) -> Boundary {
        let delimiter = delimiter.as_bytes();
        let bytes = text.as_bytes();
        while let Some(&b) = bytes.get(i) {
            let next = bytes.get(i + 1).copied();
            if (b == delimiter[0] || delimiter == b" " && b.is_ascii_whitespace())
                && self.groups.is_empty()
                && (delimiter.len() == 1 || bytes[i..].starts_with(delimiter))
            {
                if delimiter == b"|" && matches!(next, Some(b'|' | b'=')) {
                    self.previous = Previous::Operator;
                    i += 2;
                    continue;
                }
                return Boundary::End(i);
            }
            match b {
                // Skip indentation as a run inside groups. At top level,
                // whitespace can start a separator such as " as ".
                b'\n' | b'\r' if !self.groups.is_empty() => {
                    i += 1;
                    while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                        i += 1;
                    }
                }
                b' ' | b'\t' | b'\n' | b'\r' | 0x0c => i += 1,
                b'/' if next == Some(b'/') => {
                    let angular = mode == Mode::AngularInterpolation && self.groups.is_empty();
                    i = boundaries.line_comment_end(text, i + 2, angular);
                }
                b'/' if next == Some(b'*') => {
                    let Some(end) = boundaries.after_comment(bytes, i + 2) else {
                        return Boundary::Missing;
                    };
                    i = end;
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
                    // Check only before growing the stack, so counting
                    // stays linear within a scan. Control headers share
                    // the scanner but not the interpolation bounds.
                    if let Some(available) = boundaries.interpolation_brace_limit
                        && matches!(mode, Mode::Interpolation | Mode::AngularInterpolation)
                        && self.groups.len() == self.groups.capacity()
                        && self.needs_more_braces(available as usize)
                    {
                        return Boundary::Missing;
                    }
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
                _ if WORD[usize::from(b)] => {
                    let start = i;
                    i += 1;
                    while bytes.get(i).is_some_and(|&b| WORD[usize::from(b)]) {
                        i += 1;
                    }
                    self.previous = match &bytes[start..i] {
                        _ if self.previous == Previous::Dot => Previous::Value,
                        b"return" | b"throw" | b"case" | b"typeof" | b"void" | b"delete"
                        | b"new" | b"in" | b"of" | b"instanceof" | b"yield" | b"await" => {
                            Previous::Operator
                        }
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

    #[cold]
    fn needs_more_braces(&self, available: usize) -> bool {
        self.groups.len() > available
            && self.groups.iter().filter(|&&close| close == b'}').count() > available
    }

    fn string(&mut self, bytes: &[u8], mut i: usize, quote: u8) -> Option<usize> {
        // Skip the ordinary prefix once. Adjacent escapes and template
        // substitutions can then use the scalar loop.
        let tail = &bytes[i..];
        i += if quote == b'`' {
            memchr::memchr3(quote, b'\\', b'$', tail)
        } else {
            memchr::memchr2(quote, b'\\', tail)
        }?;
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

// Split at every possible exit from a comment, string or regex, including
// `${` and the first byte of Unicode line separators. Within a complete
// run, skipping a matched opener also skips its closer. Only the run at
// the cursor may be partial, so include all pairs in the largest run in
// addition to unmatched closers.
fn closing_brace_limit(bytes: &[u8]) -> u32 {
    let mut unmatched = 0;
    let mut max_pairs = 0;
    let mut open = 0u32;
    let mut paired = 0;
    for &b in bytes {
        match b {
            b'{' => open += 1,
            b'}' if open != 0 => {
                open -= 1;
                paired += 1;
                max_pairs = max_pairs.max(paired);
            }
            b'}' => unmatched += 1,
            b'\'' | b'"' | b'`' | b'/' | b'$' | b'\r' | b'\n' | 0xe2 => {
                paired = 0;
                open = 0;
            }
            _ => {}
        }
    }
    unmatched + max_pairs
}

fn tag_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || matches!(b, b'>' | b'_' | b'$')
}

// Identifiers include every non-ASCII byte so a scan always consumes
// complete UTF-8 characters.
const WORD: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < table.len() {
        let b = i as u8;
        table[i] = b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$') || !b.is_ascii();
        i += 1;
    }
    table
};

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
