use crate::AstUtf8;
use crate::Span;

#[repr(u16)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CommentKind {
    Line = 0,
    Block = 1,
}

/// Bitflags classifying optimizer annotations and parse-time binding metadata on
/// a [`Comment`].
#[repr(transparent)]
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct CommentFlags(u16);

impl CommentFlags {
    pub const EMPTY: Self = Self(0);
    /// `#__PURE__` or `@__PURE__`.
    pub const PURE: Self = Self(1 << 0);
    /// `#__NOINLINE__` or `@__NOINLINE__`.
    pub const NOINLINE: Self = Self(1 << 1);
    /// `#__NO_SIDE_EFFECTS__` or `@__NO_SIDE_EFFECTS__`.
    pub const NO_SIDE_EFFECTS: Self = Self(1 << 2);
    /// Bound by the parser onto a target `CallExpression`, `NewExpression`, or
    /// `TaggedTemplateExpression`. Only pure annotations use a bound marker
    /// because codegen emits `/* #__PURE__ */` from the AST flag and skips the
    /// original bound comment, while `NOINLINE` and `NO_SIDE_EFFECTS` are still
    /// emitted from `ast.comments()`.
    pub const PURE_BOUND: Self = Self(1 << 3);
    /// Internal marker indicating annotation classification has already run on
    /// this comment so negative `is_*` checks short-circuit in O(1).
    pub(crate) const CLASSIFIED: Self = Self(1 << 4);

    pub const ANNOTATIONS: Self = Self(Self::PURE.0 | Self::NOINLINE.0 | Self::NO_SIDE_EFFECTS.0);

    #[inline]
    pub const fn empty() -> Self {
        Self::EMPTY
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    #[inline]
    pub const fn is_annotation(self) -> bool {
        self.intersects(Self::ANNOTATIONS)
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Eq)]
pub struct Comment {
    pub span: Span,
    pub attached_to: u32,
    pub kind: CommentKind,
    pub(crate) flags: CommentFlags,
}

impl PartialEq for Comment {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.span == other.span && self.attached_to == other.attached_to && self.kind == other.kind
    }
}

impl Comment {
    #[inline]
    pub const fn new(span: Span, kind: CommentKind) -> Self {
        Self {
            span,
            attached_to: 0,
            kind,
            flags: CommentFlags::EMPTY,
        }
    }

    #[inline]
    pub const fn with_attached_to(span: Span, kind: CommentKind, attached_to: u32) -> Self {
        Self {
            span,
            attached_to,
            kind,
            flags: CommentFlags::EMPTY,
        }
    }

    #[doc(hidden)]
    #[inline]
    pub const fn with_flags(span: Span, kind: CommentKind, flags: CommentFlags) -> Self {
        Self {
            span,
            attached_to: 0,
            kind,
            flags: flags.union(CommentFlags::CLASSIFIED),
        }
    }

    #[doc(hidden)]
    #[inline]
    pub const fn flags(&self) -> CommentFlags {
        self.flags
    }

    #[doc(hidden)]
    #[inline]
    pub fn mark_pure_bound(&mut self) {
        self.flags.insert(CommentFlags::PURE_BOUND);
    }

    /// Returns whether this pure annotation was bound onto its target AST node
    /// during parsing. Code generation emits `/* #__PURE__ */` from the node
    /// flag and skips the original bound comment.
    #[inline]
    pub const fn is_pure_bound(&self) -> bool {
        self.flags.contains(CommentFlags::PURE_BOUND)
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

    /// Returns the comment body bytes when this comment can carry a compiler
    /// optimizer annotation (`/* ... */` or `// ...`).
    #[inline]
    fn annotation_body<'a>(&self, source: &'a str) -> Option<&'a [u8]> {
        let raw = source
            .as_bytes()
            .get(self.span.start as usize..self.span.end as usize)?;
        match self.kind {
            CommentKind::Block => raw.strip_prefix(b"/*")?.strip_suffix(b"*/"),
            CommentKind::Line => raw.strip_prefix(b"//"),
        }
    }

    /// Classifies `body` (the text inside a `/* ... */` or `// ...` comment)
    /// into [`CommentFlags::PURE`], [`CommentFlags::NOINLINE`], or
    /// [`CommentFlags::NO_SIDE_EFFECTS`], or [`CommentFlags::EMPTY`] when `body`
    /// does not start with a compiler optimizer annotation.
    #[inline]
    pub fn classify_annotation_body(mut rest: &[u8]) -> CommentFlags {
        if rest.len() < 9 {
            return CommentFlags::EMPTY;
        }
        while let Some((&b, tail)) = rest.split_first() {
            if b.is_ascii_whitespace() || b == b'*' {
                rest = tail;
            } else {
                break;
            }
        }
        let Some((&sigil, rest)) = rest.split_first() else {
            return CommentFlags::EMPTY;
        };
        if sigil != b'#' && sigil != b'@' {
            return CommentFlags::EMPTY;
        }
        let (flag, marker): (_, &[u8]) = match rest.get(2) {
            Some(b'P') => (CommentFlags::PURE, b"__PURE__"),
            Some(b'N') if rest.get(4) == Some(&b'I') => (CommentFlags::NOINLINE, b"__NOINLINE__"),
            Some(b'N') => (CommentFlags::NO_SIDE_EFFECTS, b"__NO_SIDE_EFFECTS__"),
            _ => return CommentFlags::EMPTY,
        };
        let Some(tail) = rest.strip_prefix(marker) else {
            return CommentFlags::EMPTY;
        };
        if tail
            .first()
            .is_none_or(|&b| !b.is_ascii_alphanumeric() && b != b'_' && b != b'$')
        {
            flag
        } else {
            CommentFlags::EMPTY
        }
    }

    /// Returns whether this comment is a pure call annotation (`/* #__PURE__ */`,
    /// `/* @__PURE__ */`, `/** @__PURE__ */`, `// #__PURE__`, etc.).
    #[inline]
    pub fn is_pure(&self, source: &str) -> bool {
        if self.flags.contains(CommentFlags::PURE) {
            return true;
        }
        if self.flags.contains(CommentFlags::CLASSIFIED) {
            return false;
        }
        self.annotation_body(source)
            .is_some_and(|body| Self::classify_annotation_body(body) == CommentFlags::PURE)
    }

    /// Returns whether this comment is a no-inline annotation
    /// (`#__NOINLINE__` or `@__NOINLINE__`).
    #[inline]
    pub fn is_noinline(&self, source: &str) -> bool {
        if self.flags.contains(CommentFlags::NOINLINE) {
            return true;
        }
        if self.flags.contains(CommentFlags::CLASSIFIED) {
            return false;
        }
        self.annotation_body(source)
            .is_some_and(|body| Self::classify_annotation_body(body) == CommentFlags::NOINLINE)
    }

    /// Returns whether this comment is a no-side-effects annotation
    /// (`#__NO_SIDE_EFFECTS__` or `@__NO_SIDE_EFFECTS__`).
    #[inline]
    pub fn is_no_side_effects(&self, source: &str) -> bool {
        if self.flags.contains(CommentFlags::NO_SIDE_EFFECTS) {
            return true;
        }
        if self.flags.contains(CommentFlags::CLASSIFIED) {
            return false;
        }
        self.annotation_body(source).is_some_and(|body| {
            Self::classify_annotation_body(body) == CommentFlags::NO_SIDE_EFFECTS
        })
    }

    /// Returns whether `body` (the text inside a `/* ... */` or `// ...`
    /// comment) starts with a compiler optimizer annotation:
    /// `#__PURE__`, `@__PURE__`, `#__NO_SIDE_EFFECTS__`, `@__NO_SIDE_EFFECTS__`,
    /// `#__NOINLINE__`, or `@__NOINLINE__`.
    #[doc(hidden)]
    #[inline]
    pub fn is_annotation_body(body: &[u8]) -> bool {
        Self::classify_annotation_body(body).is_annotation()
    }

    /// Returns whether this comment is a compiler optimizer annotation
    /// (`#__PURE__`, `@__PURE__`, `#__NO_SIDE_EFFECTS__`, `@__NO_SIDE_EFFECTS__`,
    /// `#__NOINLINE__`, or `@__NOINLINE__`).
    #[inline]
    pub fn is_annotation(&self, source: &str) -> bool {
        if self.flags.is_annotation() {
            return true;
        }
        if self.flags.contains(CommentFlags::CLASSIFIED) {
            return false;
        }
        self.annotation_body(source)
            .is_some_and(|body| Self::classify_annotation_body(body).is_annotation())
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
        let comment =
            |source: &str, kind: CommentKind| Comment::new(Span::new(0, source.len() as u32), kind);

        for (source, kind) in [
            ("/*#__PURE__*/", CommentKind::Block),
            ("/* @__PURE__ */", CommentKind::Block),
            ("// #__PURE__", CommentKind::Line),
            ("// @__PURE__ note", CommentKind::Line),
            ("/* #__PURE__ extra */", CommentKind::Block),
            ("/** @__PURE__ */", CommentKind::Block),
            ("/**\n * @__PURE__\n */", CommentKind::Block),
            ("/*#__PURE__ @__NO_SIDE_EFFECTS__*/", CommentKind::Block),
        ] {
            let c = comment(source, kind);
            assert!(c.is_pure(source));
            assert!(c.is_annotation(source));
            assert!(!c.is_noinline(source));
            assert!(!c.is_no_side_effects(source));
        }

        for (source, kind) in [
            ("/*#__NO_SIDE_EFFECTS__*/", CommentKind::Block),
            ("/* @__NO_SIDE_EFFECTS__ */", CommentKind::Block),
            ("// @__NO_SIDE_EFFECTS__ note", CommentKind::Line),
        ] {
            let c = comment(source, kind);
            assert!(c.is_no_side_effects(source));
            assert!(c.is_annotation(source));
            assert!(!c.is_pure(source));
            assert!(!c.is_noinline(source));
        }

        for (source, kind) in [
            ("/*#__NOINLINE__*/", CommentKind::Block),
            ("/* @__NOINLINE__ */", CommentKind::Block),
            ("// @__NOINLINE__", CommentKind::Line),
        ] {
            let c = comment(source, kind);
            assert!(c.is_noinline(source));
            assert!(c.is_annotation(source));
            assert!(!c.is_pure(source));
            assert!(!c.is_no_side_effects(source));
        }

        for (source, kind) in [
            ("/*#__INLINE__*/", CommentKind::Block),
            ("/* @__INLINE__ */", CommentKind::Block),
            ("/* __PURE__ */", CommentKind::Block),
            ("/* #__PURE__FOO */", CommentKind::Block),
            ("/* example: #__PURE__ */", CommentKind::Block),
            ("<!-- #__PURE__ -->", CommentKind::Line),
            ("/*! license */", CommentKind::Block),
        ] {
            let c = comment(source, kind);
            assert!(!c.is_annotation(source));
            assert!(!c.is_pure(source));
            assert!(!c.is_noinline(source));
            assert!(!c.is_no_side_effects(source));
        }

        let classified_non_annot =
            Comment::with_flags(Span::new(0, 13), CommentKind::Block, CommentFlags::EMPTY);
        assert!(!classified_non_annot.is_pure("/*#__PURE__*/"));
        assert!(!classified_non_annot.is_annotation("/*#__PURE__*/"));

        let mut bound =
            Comment::with_flags(Span::new(0, 13), CommentKind::Block, CommentFlags::PURE);
        assert!(!bound.is_pure_bound());
        bound.mark_pure_bound();
        assert!(bound.is_pure_bound());
        assert_eq!(bound, Comment::new(Span::new(0, 13), CommentKind::Block));
    }
}
