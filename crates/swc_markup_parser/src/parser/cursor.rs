use super::{Error, K, Parser, S};
use crate::{Event, EventKind};

impl<'a, E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'a, T> {
    pub(super) fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    pub(super) fn rest_bytes(&self) -> &'a [u8] {
        &self.source.as_bytes()[self.pos..]
    }

    fn boundary(&mut self, kind: EventKind) -> Result<(), E> {
        let at = self.pos as u32;
        (self.emit)(Event {
            kind,
            span: (at..at).into(),
        })
    }

    pub(super) fn start(&mut self, kind: S) -> Result<(), E> {
        self.boundary(EventKind::Start(kind))
    }

    pub(super) fn end(&mut self, kind: S) -> Result<(), E> {
        self.boundary(EventKind::End(kind))
    }

    #[cold]
    pub(super) fn error(&mut self, error: Error) -> Result<(), E> {
        self.boundary(EventKind::Error(error))
    }

    /// Consume a known byte prefix. Empty bodies have no token.
    pub(super) fn take(&mut self, kind: K, len: usize) -> Result<(), E> {
        if len == 0 {
            return Ok(());
        }
        let start = self.pos as u32;
        self.pos += len;
        debug_assert!(self.source.is_char_boundary(self.pos));
        (self.emit)(Event {
            kind: EventKind::Token(kind),
            span: (start..self.pos as u32).into(),
        })
    }

    pub(super) fn whitespace(&mut self) -> Result<(), E> {
        self.take(K::Whitespace, spaces(self.rest_bytes()))
    }
}

pub(super) fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0c)
}

pub(super) fn spaces(s: impl AsRef<[u8]>) -> usize {
    s.as_ref().iter().take_while(|&&b| space(b)).count()
}

/// Keep the spelling and leave name resolution to the consumer.
pub(super) fn entity(text: &[u8]) -> Option<usize> {
    let tail = text.strip_prefix(b"&")?;
    let len = tail
        .iter()
        .take_while(|&&b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'#' | b'.' | b':' | b'-' | b'_')
                || !b.is_ascii()
        })
        .count();
    (len != 0 && tail.get(len) == Some(&b';')).then_some(len + 2)
}

/// A tag or attribute name ends at the first delimiter.
pub(super) fn scan_name(text: &str) -> &str {
    let len = text
        .bytes()
        .take_while(|&b| !space(b) && !matches!(b, b'/' | b'>' | b'<' | b'=' | b'\'' | b'"'))
        .count();
    &text[..len]
}
