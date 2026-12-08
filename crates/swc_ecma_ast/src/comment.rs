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
}
