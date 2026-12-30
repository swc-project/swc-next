//! Borrow front matter from source text or match its delimiters on lines
//! a parser has already indexed. The caller decides where a header is legal.
//!
//! ```
//! use swc_next_front_matter::FrontMatter;
//!
//! let (header, body) = FrontMatter::split("+++\ntitle = 'Home'\n+++\n<h1>Home</h1>");
//! let header = header.unwrap();
//! assert_eq!(header.language(), "toml");
//! assert_eq!(header.body, "title = 'Home'\n");
//! assert_eq!(body, "<h1>Home</h1>");
//! ```

use std::borrow::Cow;

use memchr::{memchr, memchr2};

/// A complete header. Line-based parsers can supply the parts directly.
/// The producer owns the whitespace between the header and the document.
#[derive(Clone, Copy)]
pub struct FrontMatter<'a> {
    /// Original header through the closing marker, excluding following whitespace.
    pub raw: &'a str,
    /// The first three characters of the opening line.
    pub delimiter: &'a str,
    /// Trimmed explicit language tag, or the empty string.
    pub tag: &'a str,
    /// Source between the delimiter lines, including its last line ending.
    pub body: &'a str,
    /// Closing marker without trailing whitespace.
    pub closing: &'a str,
}

fn line(source: &str) -> (&str, &str) {
    let Some(end) = memchr2(b'\r', b'\n', source.as_bytes()) else {
        return (source, "");
    };
    let tail = &source[end..];
    (
        &source[..end],
        tail.strip_prefix("\r\n").unwrap_or(&tail[1..]),
    )
}

impl<'a> FrontMatter<'a> {
    /// Check the prefix before preparing an embedded host or removing a margin.
    #[inline]
    pub fn has_prefix(source: &str) -> bool {
        source.starts_with("---") || source.starts_with("+++")
    }

    /// Split a complete header at byte zero, after the caller strips any BOM.
    /// An absent or unterminated header leaves the entire input in the remainder.
    pub fn split(source: &'a str) -> (Option<Self>, &'a str) {
        if !Self::has_prefix(source) {
            return (None, source);
        }
        let (opening, content) = line(source);
        let Some((delimiter, tag)) = opener(opening) else {
            return (None, source);
        };
        let mut remaining = content;
        while !remaining.is_empty() {
            let (current, rest) = line(remaining);
            if is_closing_line(current, delimiter, tag) {
                let header = Self {
                    raw: &source[..source.len() - remaining.len() + delimiter.len()],
                    delimiter,
                    tag,
                    body: &content[..content.len() - remaining.len()],
                    closing: &current[..delimiter.len()],
                };
                return (Some(header), rest);
            }
            remaining = rest;
        }
        (None, source)
    }

    /// Resolve an explicit language tag or the default implied by the delimiter.
    pub fn language(&self) -> &'a str {
        language(self.delimiter, self.tag)
    }

    /// Test one physical line, without its line ending.
    pub fn closes(&self, line: &str) -> bool {
        is_closing_line(line, self.delimiter, self.tag)
    }

    /// Normalize the body to LF for the embedded parser, borrowing it when
    /// no carriage returns need conversion.
    pub fn document(&self) -> Cow<'a, str> {
        if memchr(b'\r', self.body.as_bytes()).is_none() {
            return Cow::Borrowed(self.body);
        }
        let mut body = String::with_capacity(self.body.len());
        let mut remaining = self.body;
        while !remaining.is_empty() {
            let (current, rest) = line(remaining);
            body.push_str(current);
            if current.len() != remaining.len() {
                body.push('\n');
            }
            remaining = rest;
        }
        Cow::Owned(body)
    }
}

/// Return the delimiter and the explicit tag, which is empty for a bare opener.
pub fn opener(line: &str) -> Option<(&str, &str)> {
    if !FrontMatter::has_prefix(line) {
        return None;
    }
    let (delimiter, remainder) = line.split_at(3);
    let tag = remainder.trim();
    tag.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        .then_some((delimiter, tag))
}

/// An explicit language takes precedence over the delimiter's default.
#[inline]
fn language<'a>(delimiter: &str, tag: &'a str) -> &'a str {
    match (delimiter, tag) {
        ("---", "") | (_, "yml") => "yaml",
        ("+++", "") => "toml",
        _ => tag,
    }
}

/// Only a YAML header opened with dashes accepts a document end marker.
/// The marker must occupy its own line starting at column zero.
#[inline]
pub fn is_closing_line(line: &str, delimiter: &str, tag: &str) -> bool {
    let line = line.trim_end_matches([' ', '\t']);
    line == delimiter || line == "..." && delimiter == "---" && language(delimiter, tag) == "yaml"
}
