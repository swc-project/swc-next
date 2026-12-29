use super::{
    AttributeSyntax, Attributes, ChildNamespace, Content, Element, Error, Grammar, Interpolation,
    K, Namespace, Open, Parser, S, TrailingSlash, html,
};
use crate::BlockKind as Block;

pub(super) struct Svelte;

impl Grammar for Svelte {
    const INTERPOLATION: Option<Interpolation> = Some(Interpolation::Braces);
    const ATTRIBUTES: AttributeSyntax = AttributeSyntax {
        trailing_slash: TrailingSlash::AfterValue,
        adjacent_after_value: true,
        comments: true,
        braced: true,
        interpolation: Self::INTERPOLATION,
        ..AttributeSyntax::PLAIN
    };

    fn attribute_syntax(tag: &str, at_root: bool) -> AttributeSyntax {
        // Component scripts and styles have static attributes. Braces in
        // e.g. the script's generic type parameters belong to the value.
        if at_root && matches!(tag, "script" | "style") {
            AttributeSyntax {
                braced: false,
                interpolation: None,
                ..Self::ATTRIBUTES
            }
        } else {
            Self::ATTRIBUTES
        }
    }

    fn element<'a>(&mut self, name: &'a str, parent: ChildNamespace) -> Element<'a> {
        let mut element = html::element(name, parent, self.tag_syntax());
        if element.namespace == Namespace::Html {
            element.content = match name {
                "keygen" => Content::Void,
                // Svelte parses titles as template children. Only textarea
                // uses its restricted sequence of text and expressions.
                "title" => Content::Normal,
                _ => element.content,
            };
        }
        element
    }

    fn closes(&self, open: &str, next: &str) -> bool {
        (open == "tfoot" && next == "tbody") || html::closes(open, next)
    }

    fn template<E, T: FnMut(crate::Event) -> Result<(), E>>(
        &mut self,
        p: &mut Parser<'_, T>,
    ) -> Result<bool, E> {
        if !p.rest().starts_with('{') {
            return Ok(false);
        }
        p.svelte_tag()?;
        Ok(true)
    }

    fn directive(_attrs: &mut Attributes, name: &str, _tail: &str) -> bool {
        matches!(
            name.split_once(':'),
            Some((
                "animate"
                    | "bind"
                    | "class"
                    | "in"
                    | "on"
                    | "out"
                    | "style"
                    | "transition"
                    | "use"
                    | "let",
                _
            ))
        )
    }
}

fn block(word: &str) -> Option<Block> {
    match word {
        "if" => Some(Block::If),
        "each" => Some(Block::Each),
        "await" => Some(Block::Await),
        "key" => Some(Block::Key),
        "snippet" => Some(Block::Snippet),
        _ => None,
    }
}

// Svelte permits JavaScript whitespace between marker tokens.
fn whitespace(c: char) -> bool {
    c == '\u{feff}' || c.is_whitespace() && c != '\u{85}'
}

fn spaces(text: &str) -> usize {
    if matches!(text.as_bytes().first(), Some(b'!'..=0x7f)) {
        return 0;
    }
    text.len() - text.trim_start_matches(whitespace).len()
}

impl<E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'_, T> {
    fn svelte_tag(&mut self) -> Result<(), E> {
        let rest = self.rest();
        // Legacy templates allow whitespace between the brace and marker.
        // Leave it in the expression for ordinary interpolations.
        let gap = spaces(&rest[1..]);
        let Some(&marker @ (b'#' | b':' | b'/' | b'@')) = rest.as_bytes().get(1 + gap) else {
            return self.interpolation(Interpolation::Braces);
        };
        let tail = &rest[2 + gap..];
        let len = tail.bytes().take_while(u8::is_ascii_alphabetic).count();
        let word = &tail[..len];
        match marker {
            b'#' if let Some(kind) = block(word) => {
                self.start(S::Block(kind))?;
                self.svelte_header(S::BlockHeader, gap, len)?;
                self.stack.push(Open::Block(kind));
            }
            b'/' if let Some(kind) = block(word)
                && tail[len + spaces(&tail[len..])..].starts_with('}') =>
            {
                let target = self
                    .stack
                    .iter()
                    .rposition(|f| matches!(*f, Open::Block(k) if k == kind));
                if let Some(i) = target {
                    self.unwind(i + 1)?;
                } else {
                    self.error(Error::UnexpectedBlock)?;
                }
                self.start(S::BlockEnd)?;
                self.svelte_marker(gap, len)?;
                self.take(K::Whitespace, spaces(self.rest()))?;
                self.take(K::Delimiter, 1)?;
                self.end(S::BlockEnd)?;
                if target.is_some() {
                    self.pop();
                    self.end(S::Block(kind))?;
                }
            }
            b':' => {
                let target = self.stack.iter().rposition(|f| matches!(f, Open::Block(_)));
                if let Some(i) = target
                    && matches!(
                        (&self.stack[i], word),
                        (Open::Block(Block::If | Block::Each), "else")
                            | (Open::Block(Block::Await), "then" | "catch")
                    )
                {
                    self.unwind(i + 1)?;
                } else {
                    self.error(Error::UnexpectedBlock)?;
                }
                // The condition starts after both keywords. Leaving `if` in
                // the expression would make a leading regexp look like division.
                let len = if word == "else"
                    && let Some(condition) = tail[len..]
                        .trim_start_matches(whitespace)
                        .strip_prefix("if")
                    && condition.starts_with(whitespace)
                {
                    tail.len() - condition.len()
                } else {
                    len
                };
                self.svelte_header(S::BlockHeader, gap, len)?;
            }
            b'@' => self.svelte_header(S::SpecialTag, gap, len)?,
            _ => self.interpolation(Interpolation::Braces)?,
        }
        Ok(())
    }

    fn svelte_marker(&mut self, gap: usize, len: usize) -> Result<(), E> {
        if gap == 0 {
            self.take(K::Delimiter, 2)?;
        } else {
            self.take(K::Delimiter, 1)?;
            self.take(K::Whitespace, gap)?;
            self.take(K::Delimiter, 1)?;
        }
        self.take(K::Keyword, len)
    }

    fn svelte_header(&mut self, kind: S, gap: usize, len: usize) -> Result<(), E> {
        self.start(kind)?;
        self.svelte_marker(gap, len)?;
        self.expression_after("}", spaces(self.rest()))?;
        self.end(kind)
    }
}
