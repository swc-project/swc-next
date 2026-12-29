use super::{Error, K, Parser};

impl<'a, E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'a, T> {
    pub(super) fn delimited(
        &mut self,
        kind: K,
        prefix: usize,
        delimiter: &str,
        error: Error,
    ) -> Result<(), E> {
        let rest = self.rest();
        if let Some(n) = rest[prefix..].find(delimiter) {
            self.take(kind, prefix + n + delimiter.len())?;
        } else {
            self.error(error)?;
            self.take(kind, rest.len())?;
        }
        Ok(())
    }

    /// Return the body of a complete doctype so a file grammar can use it.
    pub(super) fn declaration(&mut self) -> Result<Option<&'a str>, E> {
        let rest = self.rest();
        let kind = if rest
            .as_bytes()
            .get(2..9)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"doctype"))
        {
            K::Doctype
        } else {
            K::Declaration
        };
        // A DOCTYPE internal subset can contain declarations, comments
        // and quoted entity values containing both ']' and '>'.
        let bytes = rest.as_bytes();
        let mut brackets = 0usize;
        let mut i = 2;
        while let Some(&b) = bytes.get(i) {
            match b {
                b'>' if brackets == 0 => {
                    self.take(kind, i + 1)?;
                    return Ok((kind == K::Doctype).then(|| rest[9..i].trim()));
                }
                b'[' => brackets += 1,
                b']' => brackets = brackets.saturating_sub(1),
                b'\'' | b'"' => {
                    let Some(n) = memchr::memchr(b, &bytes[i + 1..]) else {
                        break;
                    };
                    i += n + 1;
                }
                b'<' if rest[i..].starts_with("<!--") => {
                    let Some(n) = rest[i + 4..].find("-->") else {
                        break;
                    };
                    i += n + 6;
                }
                _ => {}
            }
            i += 1;
        }
        self.error(Error::UnterminatedDeclaration)?;
        self.take(kind, rest.len())?;
        Ok(None)
    }
}
