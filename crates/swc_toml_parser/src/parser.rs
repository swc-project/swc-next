use smallvec::SmallVec;

use crate::{
    ErrorKind as Error, Event, EventKind, KeyRole, Response, Sink, Span, SyntaxKind as S,
    TokenKind as K, Version,
    lexer::{assignment_ahead, key_start},
};

pub(super) struct Parser<'src, T, R> {
    pub source: &'src str,
    pub pos: usize,
    pub version: Version,
    pub sink: T,
    response: std::marker::PhantomData<fn() -> R>,
}

#[derive(Clone, Copy)]
enum Next {
    First,
    Member(Span),
    Separator,
}

struct Frame {
    kind: S,
    next: Next,
    // With two delimiters this one bit answers whether a mismatched closer
    // belongs to an ancestor, without searching the stack on every error.
    has_other: bool,
}

impl Frame {
    fn new(kind: S, parent: Option<&Self>) -> Self {
        Self {
            kind,
            next: Next::First,
            has_other: parent.is_some_and(|frame| frame.kind != kind || frame.has_other),
        }
    }
}

impl<'src, R: Response, T: Sink<R>> Parser<'src, T, R> {
    pub fn new(source: &'src str, version: Version, sink: T) -> Self {
        Self {
            source,
            pos: 0,
            version,
            sink,
            response: std::marker::PhantomData,
        }
    }

    #[inline]
    pub fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.pos).copied()
    }

    #[inline]
    pub fn span(&self, start: usize) -> Span {
        (start as u32..self.pos as u32).into()
    }

    #[inline(always)]
    fn emit(&mut self, kind: EventKind, span: Span) -> Result<(), R::Break> {
        self.sink.event(Event { kind, span }).into_result()
    }

    #[inline]
    pub fn token(&mut self, kind: K, start: usize) -> Result<(), R::Break> {
        self.emit(EventKind::Token(kind), self.span(start))
    }

    #[inline]
    pub fn take(&mut self, kind: K, len: usize) -> Result<(), R::Break> {
        let start = self.pos;
        self.pos += len;
        self.token(kind, start)
    }

    #[inline]
    fn start(&mut self, kind: S) -> Result<(), R::Break> {
        self.emit(EventKind::Start(kind), self.span(self.pos))
    }

    #[inline]
    fn end(&mut self, kind: S) -> Result<(), R::Break> {
        self.emit(EventKind::End(kind), self.span(self.pos))
    }

    #[cold]
    pub fn error(&mut self, kind: Error, span: Span) -> Result<(), R::Break> {
        self.emit(EventKind::Error(kind), span)
    }

    #[cold]
    pub fn missing(&mut self, kind: Error) -> Result<(), R::Break> {
        self.error(kind, self.span(self.pos))
    }

    pub fn run(mut self) -> Result<(), R::Break> {
        self.start(S::Document)?;
        if self.source.starts_with('\u{feff}') {
            self.take(K::Bom, 3)?;
        }
        let mut line_start = true;
        loop {
            self.space()?;
            match self.peek() {
                None => return self.end(S::Document),
                Some(b'\r' | b'\n') => {
                    self.newline()?;
                    line_start = true;
                }
                Some(b'#') => self.comment()?,
                Some(byte) if byte == b'[' || byte == b'=' || key_start(byte) => {
                    if !line_start {
                        self.missing(Error::ExpectedNewline)?;
                    }
                    line_start = false;
                    if byte == b'[' {
                        self.header()?;
                    } else {
                        if self.assignment(KeyRole::Property)?
                            && let Some(kind) = self.value()?
                        {
                            self.collection(kind)?;
                        }
                        self.end(S::KeyValue)?;
                    }
                }
                Some(_) => self.unexpected()?,
            }
        }
    }

    fn header(&mut self) -> Result<(), R::Break> {
        let (kind, role, width) = if self.source[self.pos..].starts_with("[[") {
            (S::ArrayTableHeader, KeyRole::ArrayTable, 2)
        } else {
            (S::TableHeader, KeyRole::Table, 1)
        };
        self.start(kind)?;
        self.take(K::HeaderOpen, width)?;
        self.space()?;
        self.key(role)?;
        let rest = &self.source.as_bytes()[self.pos..];
        if rest.starts_with(&b"]]"[..width]) {
            self.take(K::HeaderClose, width)?;
        } else {
            self.missing(Error::ExpectedHeaderEnd)?;
            if rest.first() == Some(&b']') {
                self.take(K::Invalid, 1)?;
            }
        }
        self.end(kind)
    }

    fn key(&mut self, role: KeyRole) -> Result<(), R::Break> {
        loop {
            if self.peek().is_some_and(key_start) {
                self.key_segment(role)?;
                self.space()?;
            } else {
                self.missing(Error::ExpectedKey)?;
            }
            if self.peek() != Some(b'.') {
                return Ok(());
            }
            self.take(K::Dot, 1)?;
            self.space()?;
        }
    }

    // The caller ends KeyValue when its scalar or nested collection finishes.
    fn assignment(&mut self, role: KeyRole) -> Result<bool, R::Break> {
        self.start(S::KeyValue)?;
        self.key(role)?;
        if self.peek() != Some(b'=') {
            self.missing(Error::ExpectedEquals)?;
            return Ok(false);
        }
        self.take(K::Equals, 1)?;
        self.space()?;
        Ok(true)
    }

    fn value(&mut self) -> Result<Option<S>, R::Break> {
        match self.peek() {
            Some(b'[') => {
                self.start(S::Array)?;
                self.take(K::LBracket, 1)?;
                return Ok(Some(S::Array));
            }
            Some(b'{') => {
                self.start(S::InlineTable)?;
                self.take(K::LBrace, 1)?;
                return Ok(Some(S::InlineTable));
            }
            Some(b'"' | b'\'') => self.string()?,
            None | Some(b'\n' | b'\r' | b'#' | b',' | b']' | b'}') => {
                self.missing(Error::ExpectedValue)?;
            }
            Some(b'=') => self.unexpected()?,
            Some(_) => self.scalar()?,
        }
        Ok(None)
    }

    // Each pass consumes input or returns a delimiter to an enclosing frame.
    // Dotted paths and nested values both use a bounded call stack.
    fn collection(&mut self, kind: S) -> Result<(), R::Break> {
        let mut stack = SmallVec::<[Frame; 8]>::new();
        stack.push(Frame::new(kind, None));
        while let Some(frame) = stack.last_mut() {
            self.space()?;
            let inline = frame.kind == S::InlineTable;
            let restricted = inline && self.version == Version::V1_0;
            match self.peek() {
                Some(b'\r' | b'\n') if !inline && assignment_ahead(&self.source[self.pos..]) => {
                    // A key followed by '=' cannot continue an array. Leave
                    // the newline for the document or enclosing inline table.
                    while stack.last().is_some_and(|f| f.kind == S::Array) {
                        self.missing(Error::ExpectedArrayEnd)?;
                        self.finish_collection(&mut stack)?;
                    }
                }
                Some(b'\r' | b'\n' | b'#') => {
                    if restricted {
                        self.error(
                            Error::MultilineInlineTable,
                            (self.pos as u32..self.pos as u32 + 1).into(),
                        )?;
                    }
                    if self.peek() == Some(b'#') {
                        self.comment()?;
                    } else {
                        self.newline()?;
                    }
                }
                None | Some(b']' | b'}') => {
                    let close = if inline { b'}' } else { b']' };
                    if self.peek() == Some(close) {
                        if restricted && let Next::Member(comma) = frame.next {
                            self.error(Error::TrailingComma, comma)?;
                        }
                        self.take(if inline { K::RBrace } else { K::RBracket }, 1)?;
                    } else if self.peek().is_some() && !frame.has_other {
                        self.unexpected()?;
                        continue;
                    } else {
                        self.missing(if inline {
                            Error::ExpectedInlineTableEnd
                        } else {
                            Error::ExpectedArrayEnd
                        })?;
                    }
                    self.finish_collection(&mut stack)?;
                }
                Some(b',') => {
                    if !matches!(frame.next, Next::Separator) {
                        self.missing(if inline {
                            Error::ExpectedKey
                        } else {
                            Error::ExpectedValue
                        })?;
                    }
                    let start = self.pos;
                    self.take(K::Comma, 1)?;
                    frame.next = Next::Member(self.span(start));
                }
                Some(b) if inline && !key_start(b) && b != b'=' => self.unexpected()?,
                Some(_) => {
                    if matches!(frame.next, Next::Separator) {
                        self.missing(Error::ExpectedComma)?;
                    }
                    frame.next = Next::Separator;
                    if inline && !self.assignment(KeyRole::InlineProperty)? {
                        self.end(S::KeyValue)?;
                        continue;
                    }
                    if let Some(kind) = self.value()? {
                        let child = Frame::new(kind, Some(frame));
                        stack.push(child);
                    } else if inline {
                        self.end(S::KeyValue)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn finish_collection(&mut self, stack: &mut SmallVec<[Frame; 8]>) -> Result<(), R::Break> {
        self.end(stack.pop().unwrap().kind)?;
        if stack
            .last()
            .is_some_and(|parent| parent.kind == S::InlineTable)
        {
            self.end(S::KeyValue)?;
        }
        Ok(())
    }
}
