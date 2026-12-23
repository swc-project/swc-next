use crate::AstUtf8;
use crate::Span;

#[repr(u16)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CommentKind {
    Line = 0,
    Block = 1,
}

#[repr(u16)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CommentPosition {
    Leading = 0,
    Trailing = 1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comment {
    pub span: Span,
    pub attached_to: u32,
    pub kind: CommentKind,
    pub position: CommentPosition,
}

impl Comment {
    pub fn new(span: Span, kind: CommentKind) -> Self {
        Self {
            span,
            kind,
            attached_to: 0,
            position: CommentPosition::Trailing,
        }
    }

    pub fn value(&self, source: &[u8]) -> AstUtf8 {
        let head = match source[self.span.start as usize] {
            b'<' => 4,
            b'-' => 3,
            _ => 2,
        };
        let tail = if self.kind == CommentKind::Block {
            2
        } else {
            0
        };
        AstUtf8::new(self.span.start + head, self.span.end - tail)
    }

    /// Returns the comment's text inside `source` if `self.span` identifies a
    /// valid UTF-8 comment range in `source`.
    #[inline]
    pub fn text<'a>(&self, source: &'a str) -> Option<&'a str> {
        let raw = source.get(self.span.start as usize..self.span.end as usize)?;
        match self.kind {
            CommentKind::Block => raw.strip_prefix("/*")?.strip_suffix("*/"),
            CommentKind::Line => raw
                .strip_prefix("//")
                .or_else(|| raw.strip_prefix("<!--"))
                .or_else(|| raw.strip_prefix("-->"))
                .or_else(|| raw.strip_prefix("#!")),
        }
    }

    /// Returns whether this comment is a legal notice (`/*!`, `/**!`, `//!`,
    /// `@lic`, `@preserve`, `@copyright`, or `@cc_on`, matched ASCII
    /// case-insensitively).
    #[inline]
    pub fn is_legal(&self, source: &str) -> bool {
        let Some(text) = self.text(source) else {
            return false;
        };
        let bytes = text.as_bytes();
        match self.kind {
            CommentKind::Block => {
                // Match `/*!`, `/**!`, etc. (`^\**!`).
                let mut i = 0;
                while i < bytes.len() && bytes[i] == b'*' {
                    i += 1;
                }
                if bytes.get(i) == Some(&b'!') {
                    return true;
                }
            }
            CommentKind::Line => {
                // Match `//!` (only `//`, not `<!--`, `-->`, or `#!`).
                if source
                    .as_bytes()
                    .get(self.span.start as usize..self.span.start as usize + 3)
                    == Some(b"//!")
                {
                    return true;
                }
            }
        }
        // Shortest tag is `@lic` (4 bytes).
        if bytes.len() < 4 {
            return false;
        }
        let mut offset = 0;
        let limit = bytes.len() - 3;
        while offset < limit {
            let Some(pos) = bytes[offset..limit].iter().position(|&b| b == b'@') else {
                break;
            };
            let rest = &bytes[offset + pos + 1..];
            if starts_with_ignore_ascii_case(rest, b"lic")
                || starts_with_ignore_ascii_case(rest, b"preserve")
                || starts_with_ignore_ascii_case(rest, b"copyright")
                || starts_with_ignore_ascii_case(rest, b"cc_on")
            {
                return true;
            }
            offset += pos + 1;
        }
        false
    }
}

#[inline]
fn starts_with_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .get(..needle.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_legal(source: &str, kind: CommentKind) -> bool {
        let comment = Comment::new(Span::new(0, source.len() as u32), kind);
        comment.is_legal(source)
    }

    #[test]
    fn legal_comments() {
        assert!(is_legal("/*! license */", CommentKind::Block));
        assert!(is_legal("/**! license */", CommentKind::Block));
        assert!(is_legal("//! license", CommentKind::Line));
        assert!(is_legal("/* @license MIT */", CommentKind::Block));
        assert!(is_legal("/* @LICENCE MIT */", CommentKind::Block));
        assert!(is_legal("/* @preserve */", CommentKind::Block));
        assert!(is_legal("// @Copyright 2026", CommentKind::Line));
        assert!(is_legal("/* @cc_on */", CommentKind::Block));

        assert!(!is_legal("/* normal */", CommentKind::Block));
        assert!(!is_legal("/* #__PURE__ */", CommentKind::Block));
        assert!(!is_legal("// normal", CommentKind::Line));
        assert!(!is_legal("<!--! html -->", CommentKind::Line));
    }
}
