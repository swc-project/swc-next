use super::{Error, K, Parser, S, entity, vue};
use crate::code::Mode;

#[derive(Clone, Copy)]
pub(super) enum Interpolation {
    Braces,
    Vue,
    Angular,
    Template,
}

impl Interpolation {
    pub(super) fn open(self) -> &'static str {
        match self {
            Self::Braces => "{",
            Self::Vue | Self::Angular => "{{",
            Self::Template => "${",
        }
    }

    fn close(self) -> &'static str {
        match self {
            Self::Braces | Self::Template => "}",
            Self::Vue | Self::Angular => "}}",
        }
    }
}

impl<E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'_, T> {
    pub(super) fn interpolation(&mut self, delimiter: Interpolation) -> Result<(), E> {
        let len = self.interpolation_len(delimiter, self.source.len());
        self.emit_interpolation(delimiter, len, self.source.len())
    }

    pub(super) fn interpolation_len(
        &mut self,
        delimiter: Interpolation,
        end: usize,
    ) -> Option<usize> {
        let start = self.pos + delimiter.open().len();
        // Angular fixes the HTML boundary before interpreting interpolations.
        // Elsewhere the host boundary is only a recovery point. Even a
        // comparison followed by a regexp can spell an RCDATA end tag.
        let (end, mode) = match delimiter {
            Interpolation::Angular => (end, Mode::AngularInterpolation),
            _ => (self.source.len(), Mode::Interpolation),
        };
        self.boundaries
            .interpolation_len(self.source, start, end, delimiter.close(), mode)
    }

    pub(super) fn emit_interpolation(
        &mut self,
        delimiter: Interpolation,
        len: Option<usize>,
        limit: usize,
    ) -> Result<(), E> {
        self.start(S::Interpolation)?;
        self.take(K::Delimiter, delimiter.open().len())?;
        self.emit_expression(delimiter.close(), len, limit)?;
        self.end(S::Interpolation)
    }

    pub(super) fn expression(&mut self, close: &str) -> Result<(), E> {
        self.expression_after(close, 0)
    }

    /// Skip grammar-specific leading trivia but retain it in the expression token.
    pub(super) fn expression_after(&mut self, close: &str, gap: usize) -> Result<(), E> {
        let len = self
            .boundaries
            .expression_len(self.source, self.pos + gap, close, Mode::Expression)
            .map(|n| gap + n);
        self.emit_expression(close, len, self.source.len())
    }

    fn emit_expression(&mut self, close: &str, len: Option<usize>, limit: usize) -> Result<(), E> {
        if let Some(n) = len {
            self.take(K::Expression, n)?;
            self.take(K::Delimiter, close.len())?;
        } else {
            self.recover_expression(limit)?;
        }
        Ok(())
    }

    #[cold]
    fn recover_expression(&mut self, limit: usize) -> Result<(), E> {
        self.error(Error::UnterminatedExpression)?;
        // Look for a host boundary only after the expression scan fails.
        // A complete string or regexp can legitimately contain an end tag.
        let tail = &self.source[self.pos..limit];
        self.take(K::Invalid, tail.find("</").unwrap_or(tail.len()))
    }

    /// Consume text and entities up to an interpolation. The host owns the
    /// boundary and decides how to recover an incomplete expression.
    pub(super) fn text_before_interpolation(
        &mut self,
        kind: K,
        end: usize,
        delimiter: Option<Interpolation>,
        find: impl Fn(&[u8]) -> Option<usize>,
    ) -> Result<Option<Interpolation>, E> {
        while self.pos < end {
            let text = &self.source.as_bytes()[self.pos..end];
            let Some(next) = find(text) else {
                self.take(kind, text.len())?;
                break;
            };
            self.take(kind, next)?;
            let tail = &text[next..];
            if let Some(n) = entity(tail) {
                self.take(K::Entity, n)?;
            } else if let Some(delimiter) = delimiter
                && tail.starts_with(delimiter.open().as_bytes())
            {
                return Ok(Some(delimiter));
            } else {
                self.take(kind, 1)?;
            }
        }
        Ok(None)
    }

    pub(super) fn rcdata(
        &mut self,
        name: &str,
        interpolation: Option<Interpolation>,
    ) -> Result<(), E> {
        let mut end = self.rcdata_end(self.pos, name);
        let find = |bytes: &[u8]| match interpolation {
            None => memchr::memchr(b'&', bytes),
            Some(Interpolation::Vue) => vue::rcdata_delimiter(bytes, name),
            _ => memchr::memchr2(b'&', b'{', bytes),
        };
        while let Some(delimiter) =
            self.text_before_interpolation(K::Rcdata, end, interpolation, find)?
        {
            let len = self.rcdata_interpolation_len(delimiter, name, &mut end);
            self.emit_interpolation(delimiter, len, end)?;
        }
        Ok(())
    }

    fn rcdata_interpolation_len(
        &mut self,
        delimiter: Interpolation,
        name: &str,
        end: &mut usize,
    ) -> Option<usize> {
        let len = self.interpolation_len(delimiter, *end)?;
        let after = self.pos + delimiter.open().len() + len + delimiter.close().len();
        if after > *end {
            // Resume after the expression. If it would swallow the only
            // closing tag, keep that tag as the recovery point instead.
            let next = self.rcdata_end(after, name);
            if next == self.source.len() {
                return None;
            }
            *end = next;
        }
        Some(len)
    }
}
