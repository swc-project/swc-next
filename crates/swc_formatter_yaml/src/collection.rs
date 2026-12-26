use swc_next_formatter_core::Writer;
use swc_next_yaml_parser::{CollectionKind, CollectionStyle, EventKind as Kind};

use crate::{
    Formatter, Node, ProseWrap, ResultDoc, lines::starts_with_blank_line, mapping::PairContext,
};

#[derive(Clone, Copy)]
pub(super) enum ValuePosition {
    Root,
    Nested,
    Indented,
    AfterColon,
    AfterIndicator,
    AfterOpeningComment,
}

enum FlowEnd {
    Value,
    Property,
    EmptyPair,
}

impl FlowEnd {
    fn of(parts: &[Node], verbatim: bool) -> Self {
        // A flow pair with an empty value drops its colon. Determine the
        // separator from what will actually precede the comma or bracket.
        let printed = match parts {
            [key @ .., last] if !verbatim && last.kind == Kind::MappingValue => key,
            _ => parts,
        };
        match printed {
            [] => Self::EmptyPair,
            [key] if key.kind == Kind::MappingKey => Self::EmptyPair,
            [.., last] if last.property() => Self::Property,
            _ => Self::Value,
        }
    }
}

impl<'a> Formatter<'a> {
    pub(super) fn set_tag(&self, node: &Node) -> bool {
        node.kind == Kind::Tag && matches!(self.text(node), "!!set" | "!<tag:yaml.org,2002:set>")
    }

    /// A value consists of tags and anchors, one content node, and the
    /// comments between them. Keep properties in their original order.
    pub(super) fn value(&self, w: &mut Writer<'a>, nodes: &[Node]) -> ResultDoc {
        if let [node] = nodes
            && let Kind::Scalar(scalar) = node.kind
        {
            self.scalar(w, node, scalar);
            return Ok(());
        }
        self.value_inner(w, nodes, ValuePosition::Nested)
    }

    // Indicators such as "- " and "? " take two columns regardless of the
    // configured indentation width.
    pub(super) fn indicator_value(&self, w: &mut Writer<'a>, nodes: &[Node]) -> ResultDoc {
        if let [node] = nodes {
            if node.kind == Kind::BlockHeader {
                self.block_scalar(w, node, ValuePosition::AfterIndicator);
                return Ok(());
            }
            if self.single_line(node) {
                return self.value(w, nodes);
            }
        }
        w.align_spaces(2, |w| self.value(w, nodes))
    }

    pub(super) fn value_inner(
        &self,
        w: &mut Writer<'a>,
        nodes: &[Node],
        position: ValuePosition,
    ) -> ResultDoc {
        let mut content = false;
        let mut ignore = false;
        let mut set = false;
        for (i, node) in nodes.iter().enumerate() {
            if i > 0 {
                let prev = &nodes[i - 1];
                if content && node.kind == Kind::Comment && self.same_line(prev, node) {
                    self.trailing_comment(w, node);
                    continue;
                }
                let middle = prev.property() && node.kind == Kind::Comment;
                if middle && nodes.get(i + 1).is_none_or(|n| n.kind != Kind::Comment) {
                    w.space();
                } else if node.block()
                    || prev.kind == Kind::Comment
                    || middle
                    || (node.kind == Kind::Comment && !self.same_line(prev, node))
                {
                    self.newline(w, prev);
                    if !prev.property() && self.blank_line(prev, node) {
                        w.hard_line();
                    }
                } else {
                    w.space();
                }
            }
            if node.kind == Kind::Comment {
                ignore = self.ignore(node);
                self.comment(w, node);
                continue;
            }
            if content || !node.content() {
                return Err(node.error("Unexpected YAML value"));
            }
            content = !node.property();
            set |= self.set_tag(node);
            if ignore && content {
                self.verbatim(w, std::slice::from_ref(node));
                continue;
            }
            match node.kind {
                Kind::Scalar(scalar) => self.scalar(w, node, scalar),
                Kind::BlockHeader => self.block_scalar(w, node, position),
                Kind::CollectionStart {
                    kind,
                    style: CollectionStyle::Block,
                } => {
                    let root = matches!(position, ValuePosition::Root);
                    let entries = (0..self.tree.children(node).len()).into();
                    self.block(w, node, kind, PairContext::Block { root, set }, entries)?;
                }
                Kind::CollectionStart {
                    kind,
                    style: CollectionStyle::Flow,
                } => {
                    let skip = i == 0 && matches!(position, ValuePosition::AfterOpeningComment);
                    self.flow(w, &self.tree.children(node)[usize::from(skip)..], kind)?;
                }
                _ => w.text(self.text(node)),
            }
        }
        Ok(())
    }

    pub(super) fn block(
        &self,
        w: &mut Writer<'a>,
        node: &Node,
        kind: CollectionKind,
        context: PairContext,
        entries: std::range::Range<usize>,
    ) -> ResultDoc {
        let nodes = self.tree.children(node);
        // Indented root keys can become document markers in column zero.
        let borrow_pairs = kind == CollectionKind::Mapping
            && self.options.prose_wrap != ProseWrap::Always
            && (node.column == 0 || !matches!(context, PairContext::Block { root: true, .. }));
        let mut i = entries.start;
        let mut ignore = false;
        while i < entries.end {
            let first = &nodes[i];
            if i > entries.start {
                let prev = &nodes[i - 1];
                self.newline(w, prev);
                if self.blank_line(prev, first) {
                    w.hard_line();
                    if prev.kind == Kind::BlockHeader
                        && self.tree.children(prev).last().is_some_and(|body| {
                            body.span.start > prev.span.end
                                && starts_with_blank_line(self.text(body))
                        })
                    {
                        // Preserve one blank content line and one separator.
                        w.hard_line();
                    }
                } else if first.kind == Kind::Comment
                    && matches!(context, PairContext::Block { root: true, .. })
                    && prev.kind != Kind::Comment
                    && nodes[i..].iter().all(|n| n.kind == Kind::Comment)
                    && self.separate_end_comments(prev)
                {
                    w.hard_line();
                }
            }
            if first.kind == Kind::Comment {
                self.comment(w, first);
                ignore = self.ignore(first);
                i += 1;
                continue;
            }
            if borrow_pairs
                && !ignore
                && let Some(text) = self.plain_block_pair(&nodes[i..], node.column)
            {
                w.text(text);
                i += 3;
                continue;
            }
            let start = i;
            i = self.block_entry_end(node, kind, start);
            let item = &nodes[start..i];
            if ignore {
                self.verbatim(w, item);
                ignore = false;
                continue;
            }
            match kind {
                CollectionKind::Sequence => {
                    if first.kind != Kind::SequenceEntry {
                        return Err(first.error("Expected sequence entry"));
                    }
                    if item.len() == 1 {
                        w.text("-");
                        continue;
                    }
                    w.text("- ");
                    if matches!(&item[1..], [comment] if comment.kind == Kind::Comment) {
                        w.space();
                    }
                    self.indicator_value(w, &item[1..])?;
                }
                CollectionKind::Mapping => self.pair(w, item, context)?,
            }
        }
        Ok(())
    }

    // A block entry starts in its collection's column. An explicit key
    // and its ':' may occupy separate lines in that same column.
    pub(super) fn block_entry_end(&self, node: &Node, kind: CollectionKind, start: usize) -> usize {
        let nodes = self.tree.children(node);
        let mut explicit_key = nodes[start].kind == Kind::MappingKey;
        let mut i = start + 1;
        while let Some(next) = nodes.get(i) {
            if next.kind == Kind::Comment {
                let prev = &nodes[i - 1];
                if self.same_line(prev, next)
                    || next.column > node.column && !self.tree.ends_in_block(prev)
                {
                    i += 1;
                    continue;
                }
                // Leading comments can precede a nested collection or the
                // second half of an explicit pair.
                let Some(offset) = nodes[i..].iter().position(|n| n.kind != Kind::Comment) else {
                    break;
                };
                let after = &nodes[i + offset];
                if after.column <= node.column
                    && !after.block()
                    && !(explicit_key && after.kind == Kind::MappingValue)
                {
                    break;
                }
                i += offset;
                continue;
            }
            let boundary = match kind {
                CollectionKind::Sequence => next.kind == Kind::SequenceEntry,
                CollectionKind::Mapping => {
                    next.column == node.column
                        && !next.block()
                        && !(explicit_key && next.kind == Kind::MappingValue)
                }
            };
            if boundary {
                break;
            }
            explicit_key &= next.kind != Kind::MappingValue;
            i += 1;
        }
        i
    }

    fn flow(&self, w: &mut Writer<'a>, nodes: &[Node], kind: CollectionKind) -> ResultDoc {
        let mapping = kind == CollectionKind::Mapping;
        let spacing = mapping && self.options.bracket_spacing;
        let (open, close) = if mapping { ("{", "}") } else { ("[", "]") };
        if nodes.is_empty() {
            w.text(open);
            w.text(close);
            return Ok(());
        }
        let bracket = |w: &mut Writer<'a>| {
            if spacing {
                w.line();
            } else {
                w.soft_line();
            }
        };
        w.group(false, |w| {
            w.text(open);
            let end = w.indent_spaces(|w| {
                bracket(w);
                self.flow_entries(w, nodes, kind)
            })?;
            match end {
                FlowEnd::Value => bracket(w),
                FlowEnd::Property => w.line(),
                // An empty pair already contributes a space after its ':'.
                FlowEnd::EmptyPair => {}
            }
            w.text(close);
            Ok(())
        })
    }

    pub(super) fn flow_ignore(&self, nodes: &[Node], i: usize) -> bool {
        // A comment following a comma on the same line belongs to the preceding entry.
        self.ignore(&nodes[i]) && (i == 0 || !self.same_line(&nodes[i - 1], &nodes[i]))
    }

    fn flow_entries(
        &self,
        w: &mut Writer<'a>,
        nodes: &[Node],
        kind: CollectionKind,
    ) -> Result<FlowEnd, crate::Error> {
        let mapping = kind == CollectionKind::Mapping;
        let mut last = FlowEnd::Value;
        let mut i = 0;
        let mut ignore = false;
        while let Some(node) = nodes.get(i) {
            if i > 0 {
                let prev = &nodes[i - 1];
                if node.kind == Kind::Comment && self.same_line(prev, node) {
                    w.space();
                } else if node.kind == Kind::Comment || prev.kind == Kind::Comment {
                    w.hard_line();
                } else {
                    w.line();
                }
                if self.blank_line(prev, node) {
                    w.soft_line();
                }
            }
            if node.kind == Kind::Comment {
                w.break_parent();
                self.comment(w, node);
                ignore = self.flow_ignore(nodes, i);
                i += 1;
                continue;
            }
            let start = i;
            while nodes.get(i).is_some_and(|n| n.kind != Kind::FlowEntry) {
                i += 1;
            }
            let mut end = i;
            while end > start && nodes[end - 1].kind == Kind::Comment {
                end -= 1;
            }
            let parts = &nodes[start..end];
            if parts.is_empty() {
                return Err(node.error("Missing flow collection entry"));
            }
            last = FlowEnd::of(parts, ignore);
            if ignore {
                self.verbatim(w, parts);
                ignore = false;
            } else if mapping
                || parts
                    .iter()
                    .any(|n| matches!(n.kind, Kind::MappingKey | Kind::MappingValue))
            {
                self.pair(w, parts, PairContext::Flow(kind))?;
            } else {
                self.value(w, parts)?;
            }
            let more = nodes
                .get(i + 1..)
                .is_some_and(|rest| rest.iter().any(|n| n.kind != Kind::Comment));
            let comma = if matches!(last, FlowEnd::Property) {
                " ,"
            } else {
                ","
            };
            if more {
                w.text(comma);
            } else if self.options.trailing_commas {
                w.if_break(comma);
            }
            for j in end..i {
                w.break_parent();
                if self.same_line(&nodes[j - 1], &nodes[j]) {
                    w.space();
                } else {
                    w.hard_line();
                }
                self.comment(w, &nodes[j]);
            }
            i += 1;
        }
        Ok(last)
    }
}
