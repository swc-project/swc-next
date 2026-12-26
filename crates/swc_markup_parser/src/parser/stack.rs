use super::{ChildNamespace, Error, Grammar, Namespace, Parser, S, Sink};
use crate::{BlockKind, code::Code};

/// Restore the parent's content model by popping its child, including on
/// recovery. Control flow and embedded Astro markup share the element stack.
pub(super) struct Frame<'a> {
    pub(super) open: Open<'a>,
    pub(super) children: Context,
}

pub(super) enum Open<'a> {
    Element {
        name: &'a str,
        namespace: Namespace,
        optional: bool,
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

impl<'a, T: Sink + ?Sized> Parser<'a, '_, T> {
    pub(super) fn context<G: Grammar>(&self) -> Context {
        self.stack.last().map_or(G::ROOT, |frame| frame.children)
    }

    pub(super) fn push<G: Grammar>(&mut self, open: Open<'a>) {
        self.stack.push(Frame {
            open,
            children: self.context::<G>(),
        });
    }

    pub(super) fn unwind(&mut self, depth: usize) {
        while self.stack.len() > depth {
            let frame = self.stack.pop().unwrap();
            let kind = match frame.open {
                Open::Element {
                    namespace,
                    optional,
                    ..
                } => {
                    if !optional {
                        self.error(Error::UnclosedElement);
                    }
                    S::Element(namespace)
                }
                Open::Expression(_) => {
                    self.error(Error::UnterminatedExpression);
                    S::Interpolation
                }
                Open::Block(kind) => {
                    self.error(Error::UnclosedBlock);
                    S::Block(kind)
                }
                Open::Expansion | Open::Case => {
                    self.error(Error::UnclosedBlock);
                    if matches!(frame.open, Open::Case) {
                        S::ExpansionCase
                    } else {
                        S::Expansion
                    }
                }
            };
            self.end(kind);
        }
    }
}
