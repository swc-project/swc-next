//! Break opportunities for SCSS control flow, mixins and stylesheet imports.

use super::{
    CSS_SPACE, Entry, Formatter, K, Mode, Region, S, Token, Writer, preprocessor::comment,
    siblings, span_text, value::groups,
};
use crate::Dialect;

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    // A space between a mixin name and its arguments gives the lexer two
    // components instead of one function. Only join the leading pair. A
    // following using clause or another comma item has its own grammar.
    pub(super) fn signature(&self, w: &mut Writer<'a>, parts: &[Entry]) {
        let mut nodes = siblings(parts);
        let (args, rest) = match (nodes.next(), nodes.next()) {
            (Some(name), Some(args))
                if name.kind == Token(K::Ident) && args.kind == Region(S::Parentheses) =>
            {
                w.text(self.text(name.span));
                (args, &parts[2 + args.children.len()..])
            }
            (Some(call), _) if call.kind == Region(S::Function) => {
                (call, &parts[1 + call.children.len()..])
            }
            _ => return self.list(w, parts, Mode::Directive),
        };
        self.grouped(w, args, Mode::Arguments);
        if let Some(next) = rest.first() {
            if next.kind != Token(K::Comma) && args.span.end < next.span.start {
                w.space();
            }
            self.list(w, rest, Mode::Directive);
        }
    }

    // Operators stay with the left operand at a break. Comparisons in
    // logical chains are kept intact; comma-separated iterations use fill.
    pub(super) fn expression(&self, w: &mut Writer<'a>, parts: &[Entry], mode: Mode) {
        let logical = siblings(parts)
            .any(|n| n.kind == Token(K::Ident) && matches!(self.text(n.span), "and" | "or"));
        let mut end = 0;
        let mut begin = 0;
        let mut nodes = siblings(parts).peekable();
        while let Some(n) = nodes.next() {
            end += n.children.len() + 1;
            let Some(next) = nodes.peek() else {
                break;
            };
            let split = match n.kind {
                Token(K::Ident) => {
                    matches!(self.text(n.span), "and" | "or" | "not")
                        || begin == 0 && self.text(n.span) == "if" && self.text(next.span) != "not"
                }
                Token(K::Delim('=' | '>' | '<')) => !logical && next.kind != Token(K::Delim('=')),
                Token(K::Delim('+' | '-' | '*' | '/')) => end > begin + 1,
                _ => false,
            };
            if split && (n.span.end < next.span.start || n.kind == Token(K::Delim('*'))) {
                self.sequence(w, &parts[begin..end], mode);
                w.line();
                begin = end;
            }
        }
        self.sequence(w, &parts[begin..], mode);
    }

    pub(super) fn control(&self, w: &mut Writer<'a>, name: &str, parts: &[Entry]) {
        if self.fits_flat(name.len(), parts) {
            Self {
                flat: true,
                ..*self
            }
            .dialect_sequence(w, parts, Mode::Directive);
            w.space();
            return;
        }
        let enclosed = parts[0].kind == Region(S::Parentheses) && siblings(parts).nth(1).is_none();
        if enclosed {
            self.sequence(w, parts, Mode::Control);
            w.space();
            return;
        }
        w.group(false, |w| {
            w.indent(|w| match name {
                "@for" => {
                    let mut start = 0;
                    let mut index = 0;
                    for n in siblings(parts) {
                        if index > 0
                            && n.kind == Token(K::Ident)
                            && matches!(self.text(n.span), "from" | "to" | "through" | "end")
                        {
                            self.sequence(w, &parts[start..index], Mode::Control);
                            w.line();
                            start = index;
                        }
                        index += 1 + n.children.len();
                    }
                    self.sequence(w, &parts[start..], Mode::Control);
                }
                "@each" => w.fill(|w| {
                    for (i, (group, more)) in groups(parts).enumerate() {
                        if i > 0 {
                            w.fill_entry(|w| {
                                if group
                                    .first()
                                    .is_some_and(|n| n.kind == Token(K::LineComment))
                                {
                                    w.hard_line();
                                } else {
                                    w.line();
                                }
                            });
                        }
                        w.fill_entry(|w| {
                            if let [var, keyword, ..] = group
                                && var.kind == Token(K::Variable)
                                && keyword.kind == Token(K::Ident)
                                && self.text(keyword.span) == "in"
                            {
                                w.group(false, |w| {
                                    w.text(self.text(var.span));
                                    w.indent(|w| {
                                        w.line();
                                        self.sequence(w, &group[1..], Mode::Directive);
                                    });
                                });
                            } else {
                                self.sequence(w, group, Mode::Directive);
                            }
                            if more {
                                w.text(",");
                            }
                        });
                    }
                }),
                _ => self.expression(w, parts, Mode::Control),
            });
            w.line();
        });
    }

    pub(super) fn directive(
        &self,
        w: &mut Writer<'a>,
        name: &str,
        nodes: &[Entry],
        block: bool,
        terminated: bool,
    ) {
        if name == "@import"
            && !terminated
            && let Some((comment, head)) = nodes.split_last()
            && comment.kind == Token(K::LineComment)
        {
            let text = span_text(self.source, nodes[0].span.start..comment.span.start);
            if self.options.dialect == Dialect::Scss {
                w.literal_text(text.trim_end_matches(CSS_SPACE));
                if head.last().is_none_or(|e| e.kind != Token(K::Semicolon)) {
                    w.text(";");
                }
                w.space();
            } else {
                w.literal_text(text);
            }
            w.text(self.text(comment.span));
            return;
        }
        let mut parts = nodes;
        if !terminated && !block {
            while let Some((last, before)) = parts.split_last()
                && comment(last)
            {
                parts = before;
            }
        }
        let mut iter = siblings(parts);
        if name == "@import" {
            if parts.iter().any(|n| n.kind == Token(K::LineComment)) {
                w.indent(|w| {
                    w.fill(|w| {
                        let mut prior_comment = false;
                        for (index, (group, more)) in groups(parts).enumerate() {
                            let comment = group
                                .first()
                                .is_some_and(|n| n.kind == Token(K::LineComment));
                            if index > 0 {
                                w.fill_entry(|w| {
                                    if prior_comment || comment {
                                        w.hard_line();
                                    } else {
                                        w.line();
                                    }
                                });
                            }
                            prior_comment = comment;
                            w.fill_entry(|w| {
                                self.sequence(w, group, Mode::Import);
                                if more {
                                    w.text(",");
                                }
                            });
                        }
                    });
                });
            } else {
                self.css_list(w, parts, Mode::Import);
            }
        } else if matches!(name, "@use" | "@forward")
            && (nodes.last().unwrap().span.end - nodes[0].span.start) as usize
                + name.len()
                + parts.len() * 2
                + 2
                > self.width
            && siblings(parts).any(|n| {
                n.kind == Token(K::Comma)
                    || n.kind == Token(K::Ident)
                        && matches!(self.text(n.span), "as" | "show" | "hide")
            })
            && !parts.iter().any(|n| n.kind == Token(K::LineComment))
        {
            self.css_list(w, parts, Mode::Directive);
        } else if matches!(
            name,
            "@include" | "@function" | "@mixin" | "@return" | "@debug"
        ) && parts.first().is_some_and(|e| e.kind == Region(S::Function))
            && iter.clone().nth(1).is_none()
            && self.fits_flat(name.len(), parts)
            && !self.source[parts.last().unwrap().span.end as usize..]
                .trim_start_matches([';', ' ', '\t'])
                .starts_with('/')
        {
            Self {
                flat: true,
                ..*self
            }
            .component(w, iter.next().unwrap(), None, Mode::Directive);
        } else if matches!(name, "@include" | "@function" | "@mixin") {
            self.signature(w, parts);
        } else if name == "@extend" {
            self.list(w, parts, Mode::Selector);
        } else {
            self.list(w, parts, Mode::Directive);
        }
        if !block {
            w.text(";");
            if parts.len() < nodes.len() {
                w.space();
                self.sequence(w, &nodes[parts.len()..], Mode::Directive);
            }
        }
    }
}
