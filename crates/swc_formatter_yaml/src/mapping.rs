//! Layout of block and flow mapping pairs, including explicit keys.

use swc_next_formatter_core::{ConditionTarget, GroupId, GroupRequest, Writer};
use swc_next_yaml_parser::{CollectionKind, CollectionStyle, EventKind as Kind, span_text};

use crate::{
    Error, Formatter, Node, ProseWrap, ResultDoc, collection::ValuePosition, starts_document_marker,
};

#[derive(Clone, Copy)]
pub(super) enum PairContext {
    Block { root: bool, set: bool },
    Flow(CollectionKind),
}

struct PairLayout<'n> {
    colon: &'n Node,
    value: &'n [Node],
    separator: &'static str,
    explicit: bool,
    trailing: bool,
}

impl<'a> Formatter<'a> {
    pub(super) fn pair(
        &self,
        w: &mut Writer<'a>,
        nodes: &[Node],
        context: PairContext,
    ) -> ResultDoc {
        let flow = matches!(context, PairContext::Flow(_));
        let explicit = nodes[0].kind == Kind::MappingKey;
        let parts = &nodes[usize::from(explicit)..];
        let (key, value) = if let Some(i) = parts
            .iter()
            .position(|node| node.kind == Kind::MappingValue)
        {
            (&parts[..i], &parts[i + 1..])
        } else if explicit || flow {
            (parts, &[][..])
        } else {
            return Err(nodes[0].error("Missing mapping separator"));
        };
        if key.is_empty() {
            // Preserve an explicit "? :" pair for readers that reject a bare
            // colon. A lone "?" has no separator and denotes an empty entry.
            if !flow && value.is_empty() {
                w.text(":");
                return Ok(());
            }
            if flow && explicit && !parts.is_empty() {
                w.text("? ");
            }
            w.text(": ");
            return self.indicator_value(w, value);
        }
        // An explicit key or an indented mapping can move to column zero.
        if matches!(context, PairContext::Block { root: true, .. })
            && key[0].column != 0
            && starts_document_marker(self.text(&key[0]))
        {
            if value.is_empty() {
                w.text("? ");
                return self.indicator_value(w, key);
            }
            return self.explicit_pair(w, key, value, nodes[0].column, false, false);
        }
        // Borrow a canonical plain pair as one token. Neither scalar needs
        // quote normalization, reflow, or its own layout instructions.
        if let ([k], [v]) = (key, value)
            && self.options.prose_wrap != ProseWrap::Always
            && k.plain_line()
            && v.plain_line()
            && span_text(self.source, k.span.end..v.span.start) == ": "
        {
            w.text(span_text(self.source, k.span.start..v.span.end));
            return Ok(());
        }
        let alias = key
            .last()
            .is_some_and(|n| n.kind == Kind::Alias || n.property());
        let separator = if alias { " :" } else { ":" };
        let short_key = key.iter().all(|n| self.single_line(n));
        if value.is_empty() {
            if matches!(context, PairContext::Flow(CollectionKind::Mapping)) {
                return self.value(w, key);
            }
            if short_key && matches!(context, PairContext::Block { set: false, .. }) {
                self.value(w, key)?;
                w.text(separator);
                return Ok(());
            }
            w.text("? ");
            return self.indicator_value(w, key);
        }
        let colon = &parts[key.len()];
        // When the ':' starts its own line its comment belongs to the
        // value. A comment on the key line belongs to the key, even when
        // it follows the ':' in a flow collection.
        let leading_comment = flow
            && value[0].kind == Kind::Comment
            && self.same_line(colon, &value[0])
            && self.same_line(key.last().unwrap(), colon);
        if leading_comment
            || !short_key
                && key
                    .iter()
                    .any(|n| n.block() || matches!(n.kind, Kind::Comment | Kind::BlockHeader))
        {
            return self.explicit_pair(w, key, value, nodes[0].column, flow, leading_comment);
        }

        let trailing = matches!(value, [.., prev, last] if last.kind == Kind::Comment && self.same_line(prev, last));
        let content = &value[..value.len() - usize::from(trailing)];
        if short_key && content.iter().all(|n| self.single_line(n)) {
            self.value(w, key)?;
            w.text(if alias { " : " } else { ": " });
            self.value(w, content)?;
            if trailing {
                self.trailing_comment(w, value.last().unwrap());
            }
            return Ok(());
        }
        let layout = PairLayout {
            colon,
            value,
            separator,
            explicit,
            trailing,
        };
        // With a simple block key, these values already determine the gap
        // after the colon. Write them directly, including any leading comments.
        let first = &value[0];
        if short_key
            && !flow
            && (first.block()
                || first.kind == Kind::Comment
                || first.kind == Kind::BlockHeader && value.len() == 1)
        {
            self.value(w, key)?;
            w.text(separator);
            return w.align(self.width, |w| {
                if first.kind == Kind::BlockHeader {
                    self.block_scalar(w, first, ValuePosition::AfterColon);
                    return Ok(());
                }
                self.value_gap(w, &layout);
                self.value_inner(w, value, ValuePosition::Aligned(self.width))
            });
        }

        let (pair, ()) = w.record_with_value(|w| {
            let key_group = self.mapping_key(w, key, short_key)?;
            self.mapping_value(w, layout, key_group)
        })?;
        // A conditional group keeps a block value's internal hard lines from
        // forcing the preceding ':' and its first token onto separate lines.
        w.write_alternatives(&[], pair);
        Ok(())
    }

    fn explicit_pair(
        &self,
        w: &mut Writer<'a>,
        key: &[Node],
        value: &[Node],
        column: u32,
        flow: bool,
        leading_comment: bool,
    ) -> ResultDoc {
        if !flow
            && let [content @ .., last, comment] = key
            && comment.kind == Kind::Comment
            && self.same_line(last, comment)
            && self.single_line(last)
            && content.iter().all(Node::property)
            && !starts_document_marker(self.text(last))
            && value[0].kind != Kind::BlockHeader
        {
            self.value(w, &key[..key.len() - 1])?;
            w.text(if last.kind == Kind::Alias {
                " : "
            } else {
                ": "
            });
            self.comment(w, comment);
            return w.align(self.width, |w| {
                w.hard_line();
                self.value_inner(w, value, ValuePosition::Aligned(self.width))
            });
        }
        // An own-line comment between an explicit key and its separator
        // belongs to the value. Comments inside the key retain its indent.
        let split = key
            .iter()
            .enumerate()
            .position(|(i, n)| i != 0 && n.kind == Kind::Comment && (flow || n.column <= column))
            .unwrap_or(key.len());
        w.text("? ");
        self.indicator_value(w, &key[..split])?;
        let mut inline = false;
        for i in split..key.len() {
            inline = self.same_line(&key[i - 1], &key[i]);
            if inline {
                w.space();
            } else {
                self.newline(w, &key[i - 1]);
                if self.blank_line(&key[i - 1], &key[i]) {
                    w.hard_line();
                }
            }
            w.text(self.text(&key[i]));
        }
        if leading_comment {
            w.space();
            self.comment(w, &value[0]);
            inline = true;
        }
        if flow && inline {
            w.hard_line_without_break_parent();
        } else {
            self.newline(w, key.last().unwrap());
        }
        w.text(": ");
        let value = &value[usize::from(leading_comment)..];
        if flow && inline && value.first().is_some_and(|node| node.kind == Kind::Comment) {
            let (contents, ()) = w.record_with_value(|w| self.indicator_value(w, value))?;
            w.write_alternatives(&[], contents);
            return Ok(());
        }
        self.indicator_value(w, value)
    }

    fn mapping_key(
        &self,
        w: &mut Writer<'a>,
        key: &[Node],
        short_key: bool,
    ) -> Result<Option<GroupId>, Error> {
        let key_group = if short_key {
            self.value(w, key)?;
            None
        } else {
            let group = w.next_group_id();
            w.group_with_id(GroupRequest::Auto, Some(group), |w| {
                w.if_break("? ");
                self.indicator_value(w, key)
            })?;
            Some(group)
        };
        Ok(key_group)
    }

    fn value_gap(&self, w: &mut Writer<'a>, layout: &PairLayout<'_>) {
        let first = &layout.value[0];
        let colon = layout.colon;
        if first.kind == Kind::Comment {
            if !layout.explicit && self.same_line(colon, first) {
                w.space();
                return;
            }
            w.hard_line();
            // Empty values own their comments. Otherwise the comments lead
            // the content and the gap before the first one is discarded.
            if self.blank_line(colon, first) && layout.value.iter().all(|n| n.kind == Kind::Comment)
            {
                w.hard_line();
            }
        } else if first.block() {
            w.hard_line();
        } else if layout.trailing {
            w.space();
        } else if layout.value.last().unwrap().kind == Kind::Comment {
            // End comments force the value onto its own line, except when
            // they follow an empty pair of flow delimiters.
            if matches!(first.kind, Kind::CollectionStart { .. })
                && self.tree.children(first).is_empty()
            {
                w.space();
            } else {
                w.hard_line();
            }
        } else {
            w.line();
        }
    }

    fn mapping_value(
        &self,
        w: &mut Writer<'a>,
        layout: PairLayout<'_>,
        key_group: Option<GroupId>,
    ) -> ResultDoc {
        let value = layout.value;
        let first = &value[0];
        let opening_comment = if matches!(
            first.kind,
            Kind::CollectionStart {
                style: CollectionStyle::Flow,
                ..
            }
        ) {
            self.tree.children(first).first().filter(|c| {
                c.kind == Kind::Comment
                    && !span_text(self.source, first.span.start..c.span.start)
                        .contains(['\r', '\n'])
            })
        } else {
            None
        };
        let (contents, ()) = w.record_with_value(|w| {
            if let Some(comment) = opening_comment {
                w.space();
                self.comment(w, comment);
                w.hard_line();
                self.value_inner(w, value, ValuePosition::AfterOpeningComment)
            } else {
                self.value(w, value)
            }
        })?;
        let implicit = |w: &mut Writer<'a>| {
            w.text(layout.separator);
            w.align(self.width, |w| {
                if opening_comment.is_none() {
                    self.value_gap(w, &layout);
                }
                w.write_fragment(contents);
            });
            Ok::<_, crate::Error>(())
        };
        if let Some(id) = key_group {
            let (flat, ()) = w.record_with_value(implicit)?;
            let (broken, ()) = w.record_with_value(|w| {
                w.hard_line();
                w.text(": ");
                w.align(2, |w| w.write_fragment(contents));
                Ok::<_, crate::Error>(())
            })?;
            w.if_break_doc(ConditionTarget::Group(id), broken, flat);
            Ok(())
        } else {
            implicit(w)
        }
    }
}
