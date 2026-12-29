use super::{ChildNamespace, Error, Namespace, Parser, S};
use crate::{BlockKind, code::Code};

/// Elements change the content model. Non-element frames (including
/// embedded Astro code) inherit it without saving another copy.
pub(super) enum Open<'a> {
    Element {
        name: &'a str,
        namespace: Namespace,
        optional: bool,
        parent: Context,
    },
    Expression(Code),
    Block(BlockKind),
    Expansion,
    Case,
}

#[derive(Clone, Copy)]
pub(super) struct Context {
    pub(super) namespace: ChildNamespace,
    pub(super) literal: bool,
}

impl Context {
    pub(super) const TEMPLATE: Self = Self {
        namespace: ChildNamespace::Inherit(Namespace::Html),
        literal: false,
    };
}

impl<'a, E, T: FnMut(crate::Event) -> Result<(), E>> Parser<'a, T> {
    /// All exits, including implicit end tags and recovery, restore the
    /// parent context before parsing the next child.
    pub(super) fn pop(&mut self) -> Open<'a> {
        let frame = self.stack.pop().unwrap();
        if let Open::Element { parent, .. } = frame {
            self.context = parent;
        }
        frame
    }

    pub(super) fn unwind(&mut self, depth: usize) -> Result<(), E> {
        while self.stack.len() > depth {
            let frame = self.pop();
            let kind = match frame {
                Open::Element {
                    namespace,
                    optional,
                    ..
                } => {
                    if !optional {
                        self.error(Error::UnclosedElement)?;
                    }
                    S::Element(namespace)
                }
                Open::Expression(_) => {
                    self.error(Error::UnterminatedExpression)?;
                    S::Interpolation
                }
                Open::Block(kind) => {
                    self.error(Error::UnclosedBlock)?;
                    S::Block(kind)
                }
                Open::Expansion | Open::Case => {
                    self.error(Error::UnclosedBlock)?;
                    if matches!(frame, Open::Case) {
                        S::ExpansionCase
                    } else {
                        S::Expansion
                    }
                }
            };
            self.end(kind)?;
        }
        Ok(())
    }
}
