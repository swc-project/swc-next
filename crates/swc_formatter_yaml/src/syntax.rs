//! Fold delimiters into nested nodes, retaining punctuation and comments.
//! The parser also serves highlighters and recovers from incomplete input.
//! Reject gaps and synthesized flow closers before constructing a document.

use std::range::Range;

use swc_next_yaml_parser::{
    BlockBody, CollectionKind, CollectionStyle, Event, EventKind as Kind, Scalar, ScalarStyle,
    Span, bom_len, span_text,
};

use crate::{Error, lines::last_line_start, scalar::has_closing_quote, strip_line_break};

#[derive(Debug, Clone, Copy)]
pub(super) struct Node {
    pub kind: Kind,
    pub span: Span,
    pub column: u32,
    children: Range<u32>,
}

impl Node {
    pub fn line_start(&self) -> u32 {
        self.span.start - self.column
    }

    pub fn plain_line(&self) -> bool {
        matches!(
            self.kind,
            Kind::Scalar(Scalar {
                style: ScalarStyle::Plain,
                multiline: false,
                ..
            })
        )
    }

    pub fn block(&self) -> bool {
        matches!(
            self.kind,
            Kind::CollectionStart {
                style: CollectionStyle::Block,
                ..
            }
        )
    }

    pub fn property(&self) -> bool {
        matches!(self.kind, Kind::Anchor | Kind::Tag)
    }

    pub fn content(&self) -> bool {
        matches!(
            self.kind,
            Kind::Scalar(_) | Kind::CollectionStart { .. } | Kind::BlockHeader | Kind::Alias
        ) || self.property()
    }

    pub fn error(&self, message: &'static str) -> Error {
        Error {
            span: self.span,
            message,
        }
    }
}

// Each group of siblings occupies one contiguous range in source order.
// The stream's roots form the final range.
pub(super) struct Tree {
    pub nonempty_flows: usize,
    nodes: Vec<Node>,
    roots_start: usize,
}

impl Tree {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn roots(&self) -> &[Node] {
        &self.nodes[self.roots_start..]
    }

    pub fn children(&self, node: &Node) -> &[Node] {
        &self.nodes[node.children.start as usize..node.children.end as usize]
    }

    pub fn last_content<'a>(&'a self, mut node: &'a Node) -> &'a Node {
        while node.block() {
            let Some(child) = self
                .children(node)
                .iter()
                .rev()
                .find(|c| c.kind != Kind::Comment)
            else {
                break;
            };
            node = child;
        }
        node
    }

    pub fn ends_in_block(&self, node: &Node) -> bool {
        let last = self.last_content(node);
        last.kind == Kind::BlockHeader && last.span.end == node.span.end
    }
}

pub(super) fn parse(source: &str) -> Result<Tree, Error> {
    let start = bom_len(source);
    let mut builder = Builder {
        source,
        nonempty_flows: 0,
        previous: start,
        line_start: start,
        stack: Vec::with_capacity(8),
        // Pending siblings share a small scratch buffer.
        pending: Vec::with_capacity((source.len() / 24).min(128)),
        children: Vec::new(),
    };
    let mut result = Ok(());
    swc_next_yaml_parser::parse(
        source,
        #[inline(always)]
        |event| {
            if result.is_ok() {
                result = builder.event(event);
            }
        },
    );
    result?;
    builder.gap(source.len())?;

    // Release the sibling scratch buffer before allocating the document.
    // The final length is known, so a few roots needn't double the capacity.
    let roots_start = builder.children.len();
    let nodes = if roots_start == 0 {
        builder.pending
    } else {
        builder.children.reserve_exact(builder.pending.len());
        builder.children.extend_from_slice(&builder.pending);
        builder.children
    };
    Ok(Tree {
        nonempty_flows: builder.nonempty_flows,
        nodes,
        roots_start,
    })
}

struct Builder<'s> {
    source: &'s str,
    nonempty_flows: usize,
    previous: usize,
    line_start: usize,
    // Each open collection or block scalar marks its position in the shared
    // buffer. Its children follow it until the collection or scalar closes.
    stack: Vec<usize>,
    pending: Vec<Node>,
    children: Vec<Node>,
}

impl Builder<'_> {
    // Validate whitespace and locate the first tab on the last line in one pass.
    fn gap(&mut self, start: usize) -> Result<Option<usize>, Error> {
        let invalid = || Error {
            span: (self.previous as u32..start as u32).into(),
            message: "Unrecognized YAML syntax",
        };
        let mut gap = self
            .source
            .as_bytes()
            .get(self.previous..start)
            .ok_or_else(invalid)?;
        // Most gaps are spaces, optionally preceded by a single line break.
        // Remove only trailing spaces so tabs retain their original offsets.
        while let [prefix @ .., b' '] = gap {
            gap = prefix;
        }
        match gap {
            [] => return Ok(None),
            [b'\r' | b'\n'] | [b'\r', b'\n'] => {
                self.line_start = self.previous + gap.len();
                return Ok(None);
            }
            _ => {}
        }
        let mut tab = None;
        for (i, &byte) in gap.iter().enumerate() {
            match byte {
                b' ' => {}
                b'\t' => {
                    tab.get_or_insert(self.previous + i);
                }
                b'\r' | b'\n' => {
                    self.line_start = self.previous + i + 1;
                    tab = None;
                }
                _ => return Err(invalid()),
            }
        }
        Ok(tab)
    }

    // Block indicators require spaces. Once the required indentation is
    // present, a tab can separate a key or value from its indentation.
    fn tab_in_indent(&self, kind: Kind, spaces: usize) -> bool {
        match kind {
            Kind::CollectionStart {
                style: CollectionStyle::Block,
                ..
            }
            | Kind::SequenceEntry => true,
            Kind::Comment | Kind::CollectionEnd | Kind::BlockBody(_) => false,
            _ => self.stack.last().is_some_and(|&index| {
                let parent = &self.pending[index];
                parent.block()
                    && (matches!(kind, Kind::MappingKey | Kind::MappingValue)
                        || spaces <= parent.column as usize)
            }),
        }
    }

    #[inline(always)]
    fn event(&mut self, event: Event) -> Result<(), Error> {
        let start = event.span.start as usize;
        let end = event.span.end as usize;
        if self.previous != start
            && let Some(tab) = self.gap(start)?
            && self.previous <= self.line_start
            && self.tab_in_indent(event.kind, tab - self.line_start)
        {
            let offset = tab as u32;
            return Err(Error {
                span: (offset..offset + 1).into(),
                message: "Tabs cannot indent YAML",
            });
        }
        let node = Node {
            kind: event.kind,
            span: event.span,
            column: (start - self.line_start) as u32,
            children: (0..0).into(),
        };
        self.previous = end;
        match event.kind {
            Kind::CollectionStart { .. } | Kind::BlockHeader => {
                // Bound the subsequent recursive layout walk, including on malformed input.
                if self.stack.len() >= 96 {
                    return Err(node.error("YAML nesting is too deep"));
                }
                self.stack.push(self.pending.len());
            }
            Kind::CollectionEnd => return self.close(node),
            Kind::BlockBody(info) => {
                let text = span_text(self.source, event.span);
                self.advance_lines(start, text);
                return self.block_body(node, info, text);
            }
            Kind::Scalar(scalar) => {
                // Only EOF recovery can leave an escaped quote as the final
                // byte. A document marker has a line break before it.
                if scalar.style != ScalarStyle::Plain
                    && !has_closing_quote(
                        &self.source.as_bytes()[start..end],
                        scalar.has_escapes && end == self.source.len(),
                    )
                {
                    return Err(node.error("Unterminated quoted scalar"));
                }
                if scalar.multiline {
                    self.advance_lines(start, span_text(self.source, event.span));
                }
            }
            _ => {}
        }
        self.pending.push(node);
        Ok(())
    }

    fn advance_lines(&mut self, start: usize, text: &str) {
        let offset = last_line_start(text);
        if offset != 0 {
            self.line_start = start + offset;
        }
    }

    fn block_body(&mut self, node: Node, info: BlockBody, text: &str) -> Result<(), Error> {
        let index = self
            .stack
            .pop()
            .ok_or_else(|| node.error("Missing block header"))?;
        let header = &self.pending[index];
        let keep = span_text(self.source, header.span).contains('+');
        let mut body = strip_line_break(text);
        if !keep {
            while !body.is_empty() {
                let start = last_line_start(body);
                if body.len() - start > info.content_indent as usize {
                    break;
                }
                body = strip_line_break(&body[..start]);
            }
        }
        self.pending[index].span.end = if body.is_empty() && (!keep || text.is_empty()) {
            // The last node is the header itself or its trailing comment.
            self.pending.last().unwrap().span.end
        } else {
            node.span.start + body.len() as u32
        };
        self.pending.push(node);
        self.finish_children(index, self.pending.len())
    }

    fn finish_children(&mut self, index: usize, end: usize) -> Result<(), Error> {
        let children = &self.pending[index + 1..end];
        let start = self.children.len();
        let child_end = u32::try_from(start + children.len())
            .map_err(|_| self.pending[index].error("Too many YAML nodes"))?;
        if self.children.capacity() == 0 {
            // On the first close, count known nodes and estimate only the
            // unread suffix. A long scalar can occupy most of the source.
            let remaining = self.source.len() - self.previous;
            self.children
                .reserve(self.pending.len() + (remaining / 8).min(4096));
        }
        self.children.extend_from_slice(children);
        self.pending[index].children = (start as u32..child_end).into();
        // Retain any dedented comments after the completed node.
        self.pending.drain(index + 1..end);
        Ok(())
    }

    fn close(&mut self, end: Node) -> Result<(), Error> {
        let Some(index) = self.stack.pop() else {
            return Err(end.error("Unexpected closing delimiter"));
        };
        let node = &self.pending[index];
        let mut split = self.pending.len();
        if node.block() {
            // The first dedent ends the block, even if subsequent comments
            // are indented again (for example, a commented-out mapping).
            for i in (index + 1..split).rev() {
                let comment = &self.pending[i];
                if comment.kind != Kind::Comment {
                    break;
                }
                // Only an indentless sequence shares its parent's column.
                // At that column a comment belongs to the parent mapping.
                let indentless = self
                    .stack
                    .last()
                    .is_some_and(|&parent| self.pending[parent].column == node.column);
                if comment.column < node.column || indentless && comment.column == node.column {
                    split = i;
                }
            }
            if split == index + 1 {
                return Err(node.error("Empty block collection"));
            }
            self.pending[index].span.end = self.pending[split - 1].span.end;
        } else {
            self.nonempty_flows += usize::from(split > index + 1);
            let close = match node.kind {
                Kind::CollectionStart {
                    kind: CollectionKind::Sequence,
                    ..
                } => "]",
                _ => "}",
            };
            if span_text(self.source, end.span) != close {
                return Err(end.error("Expected matching flow delimiter"));
            }
            self.pending[index].span.end = end.span.end;
        }
        self.finish_children(index, split)
    }
}
