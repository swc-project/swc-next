use crate::AstUtf8;
use crate::Span;

#[repr(u16)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CommentKind {
    Line = 0,
    Block = 1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comment {
    pub span: Span,
    pub attached_to: u32,
    pub kind: CommentKind,
}

impl Comment {
    pub fn new(span: Span, kind: CommentKind) -> Self {
        Self {
            span,
            kind,
            attached_to: 0,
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

    /// Returns whether `body` (the text inside a `/* ... */` block comment,
    /// excluding `/*` and `*/`) is a pure call annotation (`#__PURE__` or
    /// `@__PURE__`).
    #[inline]
    pub fn is_pure_body(body: &[u8]) -> bool {
        matches!(body.trim_ascii(), b"#__PURE__" | b"@__PURE__")
    }

    /// Returns whether this comment is a pure call annotation
    /// (`/* #__PURE__ */` or `/* @__PURE__ */`).
    #[inline]
    pub fn is_pure(&self, source: &str) -> bool {
        if self.kind != CommentKind::Block {
            return false;
        }
        let Some(raw) = source
            .as_bytes()
            .get(self.span.start as usize..self.span.end as usize)
        else {
            return false;
        };
        let Some(body) = raw.strip_prefix(b"/*").and_then(|s| s.strip_suffix(b"*/")) else {
            return false;
        };
        Self::is_pure_body(body)
    }

    /// Returns whether `body` (the text inside a `/* ... */` block comment,
    /// excluding `/*` and `*/`) is a compiler optimizer annotation:
    /// `#__PURE__`, `@__PURE__`, `#__NO_SIDE_EFFECTS__`, `@__NO_SIDE_EFFECTS__`,
    /// `#__NOINLINE__`, `@__NOINLINE__`, `#__INLINE__`, or `@__INLINE__`.
    #[inline]
    pub fn is_annotation_body(body: &[u8]) -> bool {
        let trimmed = body.trim_ascii();
        let Some((&first, rest)) = trimmed.split_first() else {
            return false;
        };
        if first != b'#' && first != b'@' {
            return false;
        }
        matches!(
            rest,
            b"__PURE__" | b"__NO_SIDE_EFFECTS__" | b"__NOINLINE__" | b"__INLINE__"
        )
    }

    /// Returns whether this comment is a compiler optimizer annotation
    /// (`/* #__PURE__ */`, `/* @__PURE__ */`, `/* #__NO_SIDE_EFFECTS__ */`,
    /// `/* @__NO_SIDE_EFFECTS__ */`, `/* #__NOINLINE__ */`, `/* @__NOINLINE__ */`,
    /// `/* #__INLINE__ */`, or `/* @__INLINE__ */`).
    #[inline]
    pub fn is_annotation(&self, source: &str) -> bool {
        if self.kind != CommentKind::Block {
            return false;
        }
        let Some(raw) = source
            .as_bytes()
            .get(self.span.start as usize..self.span.end as usize)
        else {
            return false;
        };
        let Some(body) = raw.strip_prefix(b"/*").and_then(|s| s.strip_suffix(b"*/")) else {
            return false;
        };
        Self::is_annotation_body(body)
    }

    /// Returns whether this comment is a legal notice (`/*!`, `/**!`, `//!`,
    /// `@lic`, `@preserve`, `@copyright`, or `@cc_on`, matched ASCII
    /// case-insensitively).
    #[inline]
    pub fn is_legal(&self, source: &str) -> bool {
        let Some(raw) = source
            .as_bytes()
            .get(self.span.start as usize..self.span.end as usize)
        else {
            return false;
        };
        let body = match self.kind {
            CommentKind::Block => {
                let Some(body) = raw.strip_prefix(b"/*").and_then(|s| s.strip_suffix(b"*/")) else {
                    return false;
                };
                match body.first() {
                    Some(&b'!') => return true,
                    Some(&b'*') if body.iter().find(|&&b| b != b'*') == Some(&b'!') => {
                        return true;
                    }
                    _ => body,
                }
            }
            CommentKind::Line => {
                if let Some(body) = raw.strip_prefix(b"//") {
                    if body.first() == Some(&b'!') {
                        return true;
                    }
                    body
                } else {
                    let head = match raw.first() {
                        Some(&b'<') => 4,
                        Some(&b'-') => 3,
                        Some(&b'#') => 2,
                        _ => return false,
                    };
                    let Some(body) = raw.get(head..) else {
                        return false;
                    };
                    body
                }
            }
        };

        // Shortest tag is `@lic` (4 bytes).
        if body.len() < 4 {
            return false;
        }
        let mut offset = 0;
        let limit = body.len() - 3;
        while let Some(pos) = memchr::memchr(b'@', &body[offset..limit]) {
            let rest = &body[offset + pos + 1..];
            // `offset + pos < body.len() - 3` guarantees `rest.len() >= 3`.
            let matched = match rest[0] | 0x20 {
                b'l' => eq_ascii_letters_2([rest[1], rest[2]], b"ic"),
                b'p' => rest
                    .get(..8)
                    .is_some_and(|s| eq_ascii_letters_8(s, b"preserve")),
                b'c' => {
                    rest.get(1..5).is_some_and(is_cc_on_tail)
                        || rest
                            .get(1..9)
                            .is_some_and(|s| eq_ascii_letters_8(s, b"opyright"))
                }
                _ => false,
            };
            if matched {
                return true;
            }
            offset += pos + 1;
        }
        false
    }
}

#[inline(always)]
fn eq_ascii_letters_2(bytes: [u8; 2], lower: &[u8; 2]) -> bool {
    (u16::from_ne_bytes(bytes) | u16::from_ne_bytes([0x20; 2])) == u16::from_ne_bytes(*lower)
}

#[inline(always)]
fn eq_ascii_letters_8(bytes: &[u8], lower: &[u8; 8]) -> bool {
    let Ok(chunk) = <[u8; 8]>::try_from(bytes) else {
        return false;
    };
    (u64::from_ne_bytes(chunk) | u64::from_ne_bytes([0x20; 8])) == u64::from_ne_bytes(*lower)
}

#[inline(always)]
fn is_cc_on_tail(bytes: &[u8]) -> bool {
    let Ok(chunk) = <[u8; 4]>::try_from(bytes) else {
        return false;
    };
    const MASK: u32 = u32::from_ne_bytes([0x20, 0x00, 0x20, 0x20]);
    const EXPECTED: u32 = u32::from_ne_bytes(*b"c_on");
    (u32::from_ne_bytes(chunk) | MASK) == EXPECTED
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
        assert!(is_legal("/***! license */", CommentKind::Block));
        assert!(is_legal("//! license", CommentKind::Line));
        assert!(is_legal("/* @license MIT */", CommentKind::Block));
        assert!(is_legal("/* @LICENCE MIT */", CommentKind::Block));
        assert!(is_legal("/* @lic */", CommentKind::Block));
        assert!(is_legal("/* @preserve */", CommentKind::Block));
        assert!(is_legal("/* @PrEsErVe */", CommentKind::Block));
        assert!(is_legal("// @Copyright 2026", CommentKind::Line));
        assert!(is_legal("/* @cc_on */", CommentKind::Block));
        assert!(is_legal("/* @CC_ON */", CommentKind::Block));
        assert!(is_legal("/* @param x @license MIT */", CommentKind::Block));

        assert!(!is_legal("/* normal */", CommentKind::Block));
        assert!(!is_legal("/* #__PURE__ */", CommentKind::Block));
        assert!(!is_legal("/* @param x */", CommentKind::Block));
        assert!(!is_legal("/* @cc\x7fon */", CommentKind::Block));
        assert!(!is_legal("/* @copy */", CommentKind::Block));
        assert!(!is_legal("// normal", CommentKind::Line));
        assert!(!is_legal("<!--! html -->", CommentKind::Line));
    }

    #[test]
    fn annotation_comments() {
        let is_annotation = |source: &str, kind: CommentKind| {
            let comment = Comment::new(Span::new(0, source.len() as u32), kind);
            comment.is_annotation(source)
        };

        assert!(is_annotation("/*#__PURE__*/", CommentKind::Block));
        assert!(is_annotation("/* @__PURE__ */", CommentKind::Block));
        assert!(is_annotation(
            "/*#__NO_SIDE_EFFECTS__*/",
            CommentKind::Block
        ));
        assert!(is_annotation(
            "/* @__NO_SIDE_EFFECTS__ */",
            CommentKind::Block
        ));
        assert!(is_annotation("/*#__NOINLINE__*/", CommentKind::Block));
        assert!(is_annotation("/* @__NOINLINE__ */", CommentKind::Block));
        assert!(is_annotation("/*#__INLINE__*/", CommentKind::Block));
        assert!(is_annotation("/* @__INLINE__ */", CommentKind::Block));

        assert!(!is_annotation("// #__PURE__", CommentKind::Line));
        assert!(!is_annotation("/* __PURE__ */", CommentKind::Block));
        assert!(!is_annotation("/* #__PURE__ extra */", CommentKind::Block));
        assert!(!is_annotation("/*! license */", CommentKind::Block));
    }

    #[test]
    fn pure_comments() {
        let is_pure = |source: &str, kind: CommentKind| {
            Comment::new(Span::new(0, source.len() as u32), kind).is_pure(source)
        };

        assert!(is_pure("/*#__PURE__*/", CommentKind::Block));
        assert!(is_pure("/* @__PURE__ */", CommentKind::Block));

        assert!(!is_pure("/*#__NO_SIDE_EFFECTS__*/", CommentKind::Block));
        assert!(!is_pure("/*#__NOINLINE__*/", CommentKind::Block));
        assert!(!is_pure("// #__PURE__", CommentKind::Line));
        assert!(!is_pure("/* #__PURE__ extra */", CommentKind::Block));
    }
}
