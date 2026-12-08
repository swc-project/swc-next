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

    #[inline]
    fn delimiter_lengths(&self, first_byte: u8) -> (usize, usize) {
        let head = match first_byte {
            b'<' => 4,
            b'-' => 3,
            _ => 2,
        };
        let tail = if self.kind == CommentKind::Block {
            2
        } else {
            0
        };
        (head, tail)
    }

    pub fn value(&self, source: &[u8]) -> AstUtf8 {
        let (head, tail) = self.delimiter_lengths(source[self.span.start as usize]);
        AstUtf8::new(self.span.start + head as u32, self.span.end - tail as u32)
    }

    /// Returns the comment's text inside `source` if `self.span` identifies a
    /// valid UTF-8 comment range in `source`.
    #[inline]
    pub fn text<'a>(&self, source: &'a str) -> Option<&'a str> {
        let start = self.span.start as usize;
        let end = self.span.end as usize;
        let first = *source.as_bytes().get(start)?;
        let (head, tail) = self.delimiter_lengths(first);
        let text_start = start.checked_add(head)?;
        let text_end = end.checked_sub(tail)?;
        source.get(text_start..text_end)
    }
}
