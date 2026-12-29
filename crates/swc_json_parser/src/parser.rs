use smallvec::SmallVec;

use crate::{ErrorKind, Event, EventKind, ParseOptions, Response, Sink, Span};

/// The parent only needs to remember where to resume after a nested value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Root,
    Done,
    ObjectFirst,
    Key,
    Colon,
    ObjectValue,
    ObjectNext,
    ArrayFirst,
    ArrayValue,
    ArrayNext,
}

impl State {
    fn expected(self) -> ErrorKind {
        match self {
            Self::Root | Self::ArrayFirst | Self::ArrayValue | Self::ObjectValue => {
                ErrorKind::ExpectedValue
            }
            Self::Done => ErrorKind::TrailingContent,
            Self::ObjectFirst | Self::Key => ErrorKind::ExpectedKey,
            Self::Colon => ErrorKind::ExpectedColon,
            Self::ObjectNext | Self::ArrayNext => ErrorKind::ExpectedCommaOrEnd,
        }
    }
}

pub(super) struct Parser<'src, S, R> {
    pub source: &'src str,
    pub pos: usize,
    pub options: ParseOptions,
    pub sink: S,
    response: std::marker::PhantomData<fn() -> R>,
}

impl<'src, R: Response, S: Sink<R>> Parser<'src, S, R> {
    pub fn new(source: &'src str, options: ParseOptions, sink: S) -> Self {
        Self {
            source,
            pos: if source.starts_with('\u{feff}') { 3 } else { 0 },
            options,
            sink,
            response: std::marker::PhantomData,
        }
    }

    pub fn run(mut self) -> Result<(), R::Break> {
        use EventKind::*;
        use State as St;

        let mut parents = SmallVec::<[State; 32]>::new();
        let mut state = St::Root;
        let mut comma = Span::default();
        while let Some(mut event) = self.scan()? {
            let span = event.span;
            match event.kind {
                LineComment | BlockComment => {
                    if !self.options.allow_comments {
                        self.error(ErrorKind::CommentNotAllowed, span)?;
                    }
                }
                Colon if state == St::Colon => state = St::ObjectValue,
                Colon => {
                    self.error(ErrorKind::UnexpectedToken, span)?;
                    state = match state {
                        St::ObjectFirst | St::Key | St::ObjectNext => St::ObjectValue,
                        // Accept another value or ']' without inventing a trailing comma.
                        St::ArrayNext => St::ArrayFirst,
                        _ => state,
                    };
                }
                Comma => {
                    comma = span;
                    state = match state {
                        St::ObjectNext => St::Key,
                        St::ArrayNext => St::ArrayValue,
                        _ => {
                            self.error(state.expected(), span)?;
                            match state {
                                St::ObjectFirst | St::Colon | St::ObjectValue => St::Key,
                                St::ArrayFirst => St::ArrayValue,
                                _ => state,
                            }
                        }
                    };
                }
                ObjectEnd | ArrayEnd => {
                    match (event.kind, state) {
                        (ObjectEnd, St::ObjectFirst | St::ObjectNext)
                        | (ArrayEnd, St::ArrayFirst | St::ArrayNext) => {}
                        (ObjectEnd, St::Key) | (ArrayEnd, St::ArrayValue) => {
                            if !self.options.allow_trailing_commas {
                                self.error(ErrorKind::TrailingComma, comma)?;
                            }
                        }
                        _ => self.error(state.expected(), span)?,
                    }
                    state = parents.pop().unwrap_or(St::Done);
                }
                String if matches!(state, St::ObjectFirst | St::Key | St::ObjectNext) => {
                    if state == St::ObjectNext {
                        self.error(ErrorKind::ExpectedCommaOrEnd, span)?;
                    }
                    event.kind = Key;
                    state = St::Colon;
                }
                _ => {
                    state = match state {
                        St::Root => St::Done,
                        St::ObjectValue => St::ObjectNext,
                        St::ArrayFirst | St::ArrayValue => St::ArrayNext,
                        St::ObjectFirst | St::Key => {
                            self.error(ErrorKind::ExpectedKey, span)?;
                            St::Colon
                        }
                        St::Colon => {
                            self.error(ErrorKind::ExpectedColon, span)?;
                            St::ObjectNext
                        }
                        _ => {
                            self.error(state.expected(), span)?;
                            state
                        }
                    };
                    if matches!(event.kind, ObjectStart | ArrayStart) {
                        parents.push(state);
                        state = if event.kind == ObjectStart {
                            St::ObjectFirst
                        } else {
                            St::ArrayFirst
                        };
                    }
                }
            }
            self.sink.event(event).into_result()?;

            // The state determines which separator can follow immediately. Leave
            // whitespace, comments and unexpected punctuation to the scanner.
            match state {
                St::Colon if self.source.as_bytes().get(self.pos) == Some(&b':') => {
                    self.emit_separator(Colon)?;
                    state = St::ObjectValue;
                }
                St::ArrayNext | St::ObjectNext
                    if self.source.as_bytes().get(self.pos) == Some(&b',') =>
                {
                    comma = self.emit_separator(Comma)?;
                    state = if state == St::ArrayNext {
                        St::ArrayValue
                    } else {
                        St::Key
                    };
                }
                _ => {}
            }
        }

        if state != St::Done {
            self.error(state.expected(), self.span_from(self.pos))?;
        }
        Ok(())
    }

    // The caller has already recognized a one-byte separator.
    fn emit_separator(&mut self, kind: EventKind) -> Result<Span, R::Break> {
        self.pos += 1;
        let span = self.span_from(self.pos - 1);
        self.sink.event(Event { kind, span }).into_result()?;
        Ok(span)
    }

    #[cold]
    pub fn error(&mut self, kind: ErrorKind, span: Span) -> Result<(), R::Break> {
        self.sink
            .event(Event {
                kind: EventKind::Error(kind),
                span,
            })
            .into_result()
    }
}
