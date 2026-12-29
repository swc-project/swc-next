use super::{
    AttributeSyntax, Attributes, Error, Grammar, Interpolation, K, Open, Parser, S, scan_name,
    space, spaces,
};
use crate::BlockKind as Block;

pub(super) struct Angular;

impl Grammar for Angular {
    const INTERPOLATION: Option<Interpolation> = Some(Interpolation::Angular);
    const ATTRIBUTES: AttributeSyntax = AttributeSyntax {
        adjacent_after_value: true,
        comments: true,
        interpolation: Self::INTERPOLATION,
        ..AttributeSyntax::PLAIN
    };

    fn template<E, T: FnMut(crate::Event) -> Result<(), E>>(
        &mut self,
        p: &mut Parser<'_, T>,
    ) -> Result<bool, E> {
        if matches!(p.stack.last(), Some(Open::Expansion)) {
            p.expansion_case()?;
            return Ok(true);
        }
        let text = p.rest();
        Ok(match text.as_bytes()[0] {
            b'@' => p.control(&text[1..])?,
            b'{' if text.starts_with("{{") => {
                p.interpolation(Interpolation::Angular)?;
                true
            }
            b'{' => p.expansion(&text[1..])?,
            b'}' => p.close_brace()?,
            _ => false,
        })
    }

    fn next_delimiter(bytes: &[u8]) -> Option<usize> {
        const DELIMITERS: swc_next_simd::memchr::AsciiByteSet =
            swc_next_simd::memchr::AsciiByteSet::new(b"<&{@}");
        DELIMITERS.find(bytes)
    }

    fn attribute_name(text: &str) -> &str {
        if !text.starts_with('[') {
            return scan_name(text);
        }
        // Class bindings can contain slashes and arbitrary CSS selectors,
        // including nested attribute selectors with quoted values.
        let mut depth = 0usize;
        for (i, b) in text.bytes().enumerate() {
            match b {
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        let end = i + 1;
                        return &text[..end + scan_name(&text[end..]).len()];
                    }
                }
                b'\n' | b'\r' => return &text[..i],
                // Recover at the tag boundary if the outer bracket is
                // missing. Selectors inside nested brackets may contain >.
                b'<' | b'>' if depth == 1 => return &text[..i],
                _ => {}
            }
        }
        text
    }

    fn directive(_attrs: &mut Attributes, name: &str, _tail: &str) -> bool {
        name.starts_with(['[', '(', '*', '#', '@'])
            || name.starts_with("bind-")
            || name.starts_with("on-")
            || name.starts_with("let-")
            || name.starts_with("ref-")
            || name.starts_with("bindon-")
    }
}

impl<'a, E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'a, T> {
    /// Angular finds the HTML value boundary before interpreting the
    /// interpolation. A missing closing brace must not hide the next tag.
    pub(super) fn angular_attribute_value(&mut self, first: u8) -> Result<&'a [u8], E> {
        let quoted = matches!(first, b'"' | b'\'');
        if quoted {
            self.take(K::Quote, 1)?;
        }
        let bytes = self.rest_bytes();
        let start = self.pos;
        let len = if quoted {
            // Consume plain text up to the closing quote in one pass.
            // Only the remaining entities and interpolations need a limit.
            let prefix = memchr::memchr3(first, b'&', b'{', bytes).unwrap_or(bytes.len());
            self.take(K::AttributeText, prefix)?;
            if bytes.get(prefix) == Some(&first) {
                self.take(K::Quote, 1)?;
                return Ok(&bytes[..prefix]);
            }
            memchr::memchr(first, &bytes[prefix..]).map_or(bytes.len(), |n| prefix + n)
        } else {
            (0..bytes.len())
                .find(|&i| Angular::ATTRIBUTES.ends_unquoted(&bytes[i..], i != 0))
                .unwrap_or(bytes.len())
        };
        let end = start + len;
        while let Some(delimiter) = self.text_before_interpolation(
            K::AttributeText,
            end,
            Angular::INTERPOLATION,
            |bytes| memchr::memchr2(b'&', b'{', bytes),
        )? {
            let Some(n) = self.interpolation_len(delimiter, end) else {
                // Angular retains an incomplete attribute interpolation as text.
                self.take(K::AttributeText, end - self.pos)?;
                break;
            };
            self.emit_interpolation(delimiter, Some(n), end)?;
        }
        if quoted {
            if len == bytes.len() {
                self.error(Error::UnterminatedAttribute)?;
            } else {
                self.take(K::Quote, 1)?;
            }
        }
        Ok(&bytes[..len])
    }

    fn control(&mut self, tail: &str) -> Result<bool, E> {
        let mut len = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
        let word = &tail[..len];
        if tail
            .as_bytes()
            .get(len)
            .is_some_and(|&b| !matches!(b, b'(' | b'{') && !space(b))
        {
            return Ok(false);
        }
        let kind = match word {
            "if" => Block::If,
            "else" => {
                let after = len + spaces(&tail[len..]);
                let rest = &tail[after..];
                if rest
                    .strip_prefix("if")
                    .is_some_and(|s| s.trim_start().starts_with('('))
                {
                    len = after + 2;
                    Block::ElseIf
                } else {
                    Block::Else
                }
            }
            "for" => Block::For,
            "empty" => Block::Empty,
            "switch" => Block::Switch,
            "case" => Block::Case,
            "default" => Block::Default,
            "defer" => Block::Defer,
            "boundary" => Block::Boundary,
            "content" => Block::Content,
            "placeholder" => Block::Placeholder,
            "loading" => Block::Loading,
            "error" => Block::Error,
            "let" => {
                self.start(S::LetDeclaration)?;
                self.take(K::Keyword, len + 1)?;
                self.expression(";")?;
                self.end(S::LetDeclaration)?;
                return Ok(true);
            }
            _ => {
                let rest = &tail[len + spaces(&tail[len..])..];
                if !word.is_empty() && rest.starts_with(['(', '{']) {
                    self.error(Error::UnexpectedBlock)?;
                }
                return Ok(false);
            }
        };

        let after = len + spaces(&tail[len..]);
        let header = &tail[after..];
        let never = kind == Block::Default && header.starts_with("never");
        let case = matches!(kind, Block::Case | Block::Default);
        if !header.starts_with(['(', '{']) && !never && !(case && case_label(header)) {
            return Ok(false);
        }
        self.start(S::Block(kind))?;
        self.start(S::BlockHeader)?;
        self.take(K::Keyword, len + 1)?;
        self.whitespace()?;
        if never {
            self.expression(";")?;
            self.end(S::BlockHeader)?;
            self.end(S::Block(kind))?;
            return Ok(true);
        }
        if header.starts_with('(') {
            self.take(K::Delimiter, 1)?;
            self.expression(")")?;
            self.whitespace()?;
        }
        if self.rest().starts_with('{') {
            self.take(K::Delimiter, 1)?;
            self.end(S::BlockHeader)?;
            self.stack.push(Open::Block(kind));
        } else {
            // Consecutive switch labels share the body of the final label.
            if !case || !case_label(self.rest()) {
                self.error(Error::UnclosedBlock)?;
            }
            self.end(S::BlockHeader)?;
            self.end(S::Block(kind))?;
        }
        Ok(true)
    }

    fn close_brace(&mut self) -> Result<bool, E> {
        let Some(i) = self
            .stack
            .iter()
            .rposition(|f| matches!(f, Open::Block(_) | Open::Case))
        else {
            return Ok(false);
        };
        self.unwind(i + 1)?;
        match self.pop() {
            Open::Case => {
                self.take(K::Delimiter, 1)?;
                self.end(S::ExpansionCase)?;
            }
            Open::Block(kind) => {
                self.start(S::BlockEnd)?;
                self.take(K::Delimiter, 1)?;
                self.end(S::BlockEnd)?;
                self.end(S::Block(kind))?;
            }
            _ => unreachable!(),
        }
        Ok(true)
    }

    /// A message has two comma-separated header fields followed by cases.
    /// Nested messages and interpolation in case bodies use the ordinary
    /// template parser.
    fn expansion(&mut self, tail: &str) -> Result<bool, E> {
        let Some(first) = tail.find([',', '{', '}', '<']) else {
            return Ok(false);
        };
        if !tail[first..].starts_with(',') {
            return Ok(false);
        }
        let start = first + 1 + spaces(&tail[first + 1..]);
        let len = tail[start..]
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        if !matches!(
            &tail[start..start + len],
            "plural" | "select" | "selectordinal"
        ) {
            return Ok(false);
        }
        let end = start + len + spaces(&tail[start + len..]);
        if !tail[end..].starts_with(',') {
            return Ok(false);
        }
        self.start(S::Expansion)?;
        self.take(K::Delimiter, 1)?;
        self.take(K::Expression, first)?;
        self.take(K::Delimiter, 1)?;
        self.whitespace()?;
        self.take(K::Keyword, len)?;
        self.whitespace()?;
        self.take(K::Delimiter, 1)?;
        self.stack.push(Open::Expansion);
        Ok(true)
    }

    fn expansion_case(&mut self) -> Result<(), E> {
        let text = self.rest();
        let gap = spaces(text);
        if gap > 0 {
            return self.take(K::Whitespace, gap);
        }
        if text.starts_with('}') {
            self.take(K::Delimiter, 1)?;
            self.pop();
            return self.end(S::Expansion);
        }
        let n = text.find(['{', '}']).unwrap_or(text.len());
        if !text[n..].starts_with('{') || n == 0 {
            self.error(Error::UnexpectedBlock)?;
            return self.take(K::Invalid, n.max(1));
        }
        self.start(S::ExpansionCase)?;
        self.take(
            K::Keyword,
            text[..n]
                .trim_end_matches([' ', '\t', '\r', '\n', '\x0c'])
                .len(),
        )?;
        self.whitespace()?;
        self.take(K::Delimiter, 1)?;
        self.stack.push(Open::Case);
        Ok(())
    }
}

fn case_label(text: &str) -> bool {
    text.starts_with("@case") || text.starts_with("@default")
}
