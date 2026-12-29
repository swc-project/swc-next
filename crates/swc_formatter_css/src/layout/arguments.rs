//! Preprocessor argument groups, SCSS lists and map entries.

use super::{
    Entry, Formatter, K, Mode, Node, Region, S, Token, Writer, blank_line, inside,
    preprocessor::{comment, strip_comma},
    siblings, span_text,
    value::{contains_comma, groups},
};
use crate::{
    Dialect,
    syntax::{has_multiple, single},
};

fn pair(parts: &[Entry]) -> bool {
    siblings(parts)
        .skip_while(|n| matches!(n.kind, Token(K::Comment | K::LineComment)))
        .nth(1)
        .is_some_and(|n| n.kind == Token(K::Colon))
}

// A top-level comma always separates arguments. In math mode a slash
// also allows expression wrapping around comments or a key separator.
fn is_expression(parts: &[Entry], math: bool) -> bool {
    let mut allow_operator = parts.len() > 2;
    let mut has_operator = false;
    let mut has_division = false;
    for node in siblings(parts) {
        match node.kind {
            Token(K::Comma) => return false,
            Token(K::Comment | K::LineComment | K::Colon) => {
                if !math {
                    return false;
                }
                allow_operator = false;
            }
            Token(K::Delim('/')) if math => has_division = true,
            Token(K::Delim('+' | '-' | '*' | '/')) => has_operator = true,
            _ => {}
        }
    }
    has_division || allow_operator && has_operator
}

fn argument_group<'a>(w: &mut Writer<'a>, write: impl FnOnce(&mut Writer<'a>)) {
    w.group(false, |w| {
        w.indent(|w| {
            w.soft_line();
            write(w);
        });
        w.soft_line();
    });
}

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    // A bracketed Sass list keeps its brackets and its source commas.
    // Only a standalone list can use fill. With comments or following
    // components the whole value shares one continuation indent.
    pub(super) fn bracket_value(&self, w: &mut Writer<'a>, list: Node<'_>, rest: &[Entry]) {
        let inner = inside(list);
        let split = !rest.is_empty() || inner.iter().any(comment);
        w.group(split, |w| {
            w.indent(|w| w.line());
            w.text("[");
            if split {
                if comment(&inner[0]) || list.span.start + 1 < inner[0].span.start {
                    w.space();
                }
                w.indent(|w| self.sequence(w, inner, Mode::Object));
            } else {
                self.css_list(w, inner, Mode::Object);
            }
            if inner.last().is_some_and(|e| e.kind == Token(K::Comma)) {
                w.space();
            }
            w.text("]");
            if let Some(next) = rest.first() {
                if list.span.end < next.span.start {
                    w.space();
                }
                self.sequence(w, rest, Mode::Value);
            }
        });
    }

    pub(super) fn preprocessor_group(
        &self,
        w: &mut Writer<'a>,
        opener: &str,
        inner: &[Entry],
        mode: Mode,
    ) {
        let scss = self.options.dialect == Dialect::Scss;
        // A silent comment can split a selector at any token. Keep the
        // selector text intact and put the delimiter beyond a final comment.
        if mode == Mode::Selector && inner.iter().any(|n| n.kind == Token(K::LineComment)) {
            let text = span_text(
                self.source,
                inner[0].span.start..inner.last().unwrap().span.end,
            );
            if inner.last().unwrap().kind == Token(K::LineComment) {
                w.indent(|w| {
                    w.hard_line();
                    w.literal_text(text);
                });
                w.hard_line();
            } else {
                w.literal_text(text);
            }
            return;
        }
        // URL contents are not an argument list. Keep comments and punctuation
        // inside the closing delimiter, including after a computed URL.
        if opener.eq_ignore_ascii_case("url(") {
            self.sequence(w, inner, Mode::Url);
            if inner
                .last()
                .is_some_and(|n| n.kind == Token(K::LineComment))
            {
                w.hard_line();
            }
            return;
        }
        let allows_expression = matches!(mode, Mode::Math | Mode::List | Mode::Arguments);
        if mode != Mode::Configuration
            && let Some(only) = single(inner)
            && (matches!(
                only.kind,
                Token(
                    K::Variable
                        | K::AtKeyword
                        | K::Ident
                        | K::Number
                        | K::Dimension
                        | K::Percentage
                        | K::String
                        | K::Hash
                )
            ) || allows_expression && matches!(only.kind, Region(S::Parentheses | S::Function)))
        {
            // A nested argument owns its own line breaks. An interpolated
            // scalar and any attached unit stay with the JS substitution.
            if self.flat
                || self.template
                    && only.children.is_empty()
                    && self.text(only.span).contains('\u{e000}')
            {
                self.single_value(w, only, mode, "");
            } else {
                argument_group(w, |w| self.single_value(w, only, mode, ""));
            }
            return;
        }
        // Parentheses can group a scalar, even as a map value. Only a
        // source comma makes a list, and only a key/value pair makes a map.
        // A call's optional trailing comma has neither meaning.
        let list = scss
            && opener == "("
            && !matches!(mode, Mode::Arguments | Mode::Configuration | Mode::Feature);
        if self.flat && mode != Mode::Configuration {
            let parts = if scss { strip_comma(inner) } else { inner };
            for (group, more) in groups(parts) {
                self.dialect_sequence(w, group, mode);
                if more {
                    w.text(", ");
                }
            }
            if list && inner.len() != parts.len() && !contains_comma(parts) {
                w.text(",");
            }
            return;
        }

        if allows_expression && let Some((left, right)) = self.binary_words(inner) {
            argument_group(w, |w| {
                w.group(false, |w| {
                    w.text(left);
                    w.indent(|w| {
                        w.line();
                        w.text(right);
                    });
                });
            });
            return;
        }
        let context = mode;
        let pair_list = list && pair(inner);
        let nested = mode == Mode::Map && has_multiple(strip_comma(inner)) && contains_comma(inner);
        let map =
            matches!(mode, Mode::Map | Mode::List | Mode::ArgumentList) && (pair_list || nested);
        let force = map || mode == Mode::Configuration;
        let named_args = mode != Mode::Arguments || scss && pair(inner);
        let mode = if map { Mode::Map } else { mode };
        // In long expressions a break belongs after an operator. Leave
        // commas, annotations and map keys to the argument printer below.
        if mode == Mode::Control || allows_expression && is_expression(inner, mode == Mode::Math) {
            argument_group(w, |w| {
                if mode == Mode::Control {
                    w.group(false, |w| w.indent(|w| self.expression(w, inner, mode)));
                } else {
                    self.dialect_words(w, inner, mode);
                }
            });
            return;
        }
        let mut data = inner;
        let mut annotations = &inner[inner.len()..];
        let mut own_line = false;
        if scss {
            while let Some((item, before)) = data.split_last()
                && comment(item)
            {
                data = before;
            }
            if data.is_empty() {
                annotations = inner;
            } else if let (Some(prev), Some(note)) = (data.last(), inner.get(data.len()))
                && context != Mode::ArgumentList
                && (!self.newline(prev.span.end, note.span.start)
                    // A lone annotation after an optional trailing comma
                    // belongs to the last argument, not to an empty item.
                    || (prev.kind == Token(K::Comma)
                        && !map
                        && (note.kind == Token(K::Comment) || inner.len() == data.len() + 1))
                    || (list
                        && !pair_list
                        && !contains_comma(strip_comma(data))))
            {
                annotations = &inner[data.len()..];
            } else if map
                && inner
                    .last()
                    .is_some_and(|n| n.kind == Token(K::LineComment))
            {
                // Finish the last entry (including its comma) before printing
                // standalone comments. A comma inside a line comment is lost.
                annotations = &inner[data.len()..];
                own_line = true;
            } else {
                data = inner;
            }
        }
        let has_comma = data.last().is_some_and(|n| n.kind == Token(K::Comma));
        let parts = if scss { strip_comma(data) } else { inner };
        let singleton = list && !pair_list && has_comma && !contains_comma(parts);
        w.group(force, |w| {
            w.indent(|w| {
                w.soft_line();
                let mut offset = 0;
                let mut preserve_blank = false;
                for (group, more) in groups(parts) {
                    if offset != 0 {
                        let end = parts[offset - 1].span.end;
                        if preserve_blank && self.blank_after_comma(end, group) {
                            w.hard_line();
                            w.hard_line();
                        } else {
                            w.line();
                        }
                    }
                    let first = offset == 0;
                    offset += group.len() + 1;
                    if let Some(only) = single(group)
                        && mode != Mode::MapKey
                        && !comment(&group[0])
                    {
                        let comma = more || singleton || map && self.options.trailing_commas;
                        self.single_value(w, only, mode, if comma { "," } else { "" });
                        preserve_blank = false;
                        continue;
                    }
                    preserve_blank = has_multiple(group);
                    if scss
                        && preserve_blank
                        && named_args
                        && matches!(
                            mode,
                            Mode::Map | Mode::Arguments | Mode::MapKey | Mode::Configuration
                        )
                        && pair(group)
                    {
                        self.map_entry(w, group, map && first && !more);
                    } else if preserve_blank && group[0].kind == Token(K::LineComment) {
                        w.text(self.text(group[0].span));
                        w.hard_line();
                        if scss {
                            w.indent(|w| self.sequence(w, &group[1..], mode));
                        } else {
                            self.sequence(w, &group[1..], mode);
                        }
                    } else {
                        self.sequence(w, group, mode);
                    }
                    if more || singleton {
                        w.text(",");
                    } else if self.options.trailing_commas
                        && (map || mode == Mode::MapKey)
                        && group.iter().any(|n| !comment(n))
                    {
                        if map {
                            w.text(",");
                        } else if !first || pair_list {
                            w.if_break(",");
                        }
                    }
                }
                if own_line {
                    w.hard_line();
                    self.sequence(w, annotations, mode);
                    return;
                }
                // A final silent comment is a line suffix, including when
                // the parentheses contain only comments and no values.
                let (notes, suffix) = match annotations.split_last() {
                    Some((last, notes))
                        if last.kind == Token(K::LineComment)
                            && (!parts.is_empty() || !notes.is_empty()) =>
                    {
                        (notes, Some(last))
                    }
                    _ => (annotations, None),
                };
                if !notes.is_empty() {
                    if !parts.is_empty() {
                        w.space();
                    }
                    self.sequence(w, notes, mode);
                }
                if let Some(last) = suffix {
                    if notes
                        .last()
                        .is_some_and(|n| n.kind == Token(K::LineComment))
                    {
                        w.hard_line();
                    }
                    let write = |w: &mut Writer<'a>| {
                        w.space();
                        w.text(self.text(last.span));
                    };
                    if parts.is_empty() {
                        // A comment-only group has no line to fit. The
                        // closing hard break already terminates its suffix.
                        write(w);
                    } else {
                        w.line_suffix(write);
                    }
                }
            });
            if inner
                .last()
                .is_some_and(|n| n.kind == Token(K::LineComment))
            {
                w.hard_line();
            } else {
                w.soft_line();
            }
        });
    }

    // With two fixed words, a single group can replace fill. The enclosing
    // soft line bounds the fit decision when the argument list breaks.
    // Borrow the left operand and operator together only if their spacing
    // is already canonical. Leave tight operators to the dialect rules.
    fn binary_words(&self, inner: &[Entry]) -> Option<(&'a str, &'a str)> {
        let [left, op, right] = inner else {
            return None;
        };
        let atom = |operand: &Entry| match operand.kind {
            Token(K::AtKeyword | K::Variable) => true,
            Token(K::Number) => self.text(operand.span).bytes().all(|b| b.is_ascii_digit()),
            _ => false,
        };
        if !matches!(op.kind, Token(K::Delim('+' | '-' | '*' | '/')))
            || !atom(left)
            || !atom(right)
            || span_text(self.source, left.span.end..op.span.start) != " "
            || op.span.end >= right.span.start
        {
            return None;
        }
        Some((
            span_text(self.source, left.span.start..op.span.end),
            self.text(right.span),
        ))
    }

    fn blank_after_comma(&self, end: u32, group: &[Entry]) -> bool {
        group
            .first()
            .is_some_and(|next| blank_line(span_text(self.source, end..next.span.start)))
            || matches!(group,[note,next,..] if note.kind==Token(K::LineComment)
                && !self.newline(end,note.span.start)
                && blank_line(span_text(self.source,note.span.end..next.span.start)))
    }

    fn map_entry(&self, w: &mut Writer<'a>, group: &[Entry], only: bool) {
        let lead = group.iter().take_while(|n| comment(n)).count();
        let mut entries = siblings(&group[lead..]);
        let Some(key) = entries.next() else {
            return;
        };
        let Some(colon) = entries.next() else {
            self.sequence(w, group, Mode::Map);
            return;
        };
        let value = &group[lead + key.children.len() + 2..];
        let nested = value
            .first()
            .is_some_and(|n| n.kind == Region(S::Parentheses));
        if lead > 0 {
            for note in &group[..lead] {
                w.literal_text(self.text(note.span));
                if nested || note.kind == Token(K::LineComment) {
                    w.hard_line();
                } else if lead > 1 {
                    w.group(false, |w| w.line());
                } else {
                    w.space();
                }
            }
        }
        self.component(w, key, None, Mode::MapKey);
        w.text(":");
        if !value.is_empty() {
            if nested {
                w.space();
                let write = |w: &mut Writer<'a>| {
                    if let Some(node) = entries.next() {
                        self.component(w, node, Some(colon), Mode::Map);
                        let rest = &value[1 + node.children.len()..];
                        if !rest.is_empty() {
                            w.space();
                            self.sequence(w, rest, Mode::Map);
                        }
                    }
                };
                if key.kind == Region(S::Parentheses)
                    || self.context == super::Context::Control
                        && only
                        && key.kind == Token(K::Variable)
                {
                    w.indent(write);
                } else {
                    let mut write = write;
                    write(w);
                }
            } else {
                w.group(false, |w| {
                    w.indent(|w| {
                        w.line();
                        self.sequence(w, value, Mode::Map);
                    })
                });
            }
        }
    }
}
