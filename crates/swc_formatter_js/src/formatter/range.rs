use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Comment, Span};
use swc_next_formatter_core::{Doc, Writer};
use swc_next_formatter_host::RangeDocument;

use super::{
    EmbeddedTemplates, Formatter,
    source::{is_source_horizontal_whitespace, is_source_whitespace},
};
use crate::{FormatError, TemplateCallLayout};

type Templates<'a> = Option<Box<EmbeddedTemplates<'a>>>;

// A selected writer owns both the group IDs and the template labels in its Doc.
pub(super) struct RangeCapture<'a> {
    pub(super) writer: Writer<'a>,
    outside: Templates<'a>,
}

impl<'a> RangeCapture<'a> {
    pub(super) fn begin(
        allocator: &'a Allocator,
        active: &mut Templates<'a>,
        call_layouts: Option<&'a [TemplateCallLayout]>,
    ) -> Self {
        Self {
            writer: Writer::new(allocator),
            outside: std::mem::replace(active, call_layouts.map(EmbeddedTemplates::new)),
        }
    }

    fn finish(
        self,
        outer: &mut Writer<'a>,
        active: &mut Templates<'a>,
    ) -> (Doc<'a>, Templates<'a>) {
        let doc = self.writer.finish();
        outer.write_doc(&doc);
        (doc, std::mem::replace(active, self.outside))
    }
}

pub(super) struct RangeFormatting<'a> {
    pub(super) call_layouts: Option<&'a [TemplateCallLayout]>,
    requested: Span,
    whitespace_only: bool,
    innermost_list: Option<Span>,
    selected: Option<(Span, Doc<'a>, Templates<'a>)>,
    preserved: bool,
}

pub(super) enum BlockRangeTrigger {
    BracesOrWhitespace,
    Whitespace,
}

impl<'ast> RangeFormatting<'ast> {
    pub(super) fn in_sequence(&mut self, sequence: Span) -> Option<StatementRange<'ast>> {
        if !contains(sequence, self.requested) {
            return None;
        }
        // A selection entirely in a list's trivia or omitted empty statements
        // has no replacement, even if the enclosing function would change.
        if self
            .innermost_list
            .is_none_or(|list| contains(list, sequence))
        {
            self.innermost_list = Some(sequence);
            self.selected = None;
        }
        Some(StatementRange {
            sequence,
            requested: self.requested,
            select_statements: !self.whitespace_only,
            capture: None,
            call_layouts: self.call_layouts,
        })
    }

    pub(super) fn enter_block(
        &mut self,
        block: Span,
        trigger: BlockRangeTrigger,
        mut statements: impl Iterator<Item = Span>,
    ) -> bool {
        if !contains(block, self.requested) {
            return false;
        }
        let touches_brace = self.requested.start == block.start || self.requested.end == block.end;
        let selected = if touches_brace {
            matches!(trigger, BlockRangeTrigger::BracesOrWhitespace)
        } else {
            self.whitespace_only && !statements.any(|span| intersects(span, self.requested))
        };
        if !selected {
            return false;
        }
        // The whole block now owns both braces and its statement gaps. Its children
        // print normally and an enclosing statement cannot replace this selection.
        self.requested = block;
        self.innermost_list = None;
        true
    }

    pub(super) fn finish_block(
        &mut self,
        span: Span,
        block: RangeCapture<'ast>,
        outer: &mut Writer<'ast>,
        active: &mut Templates<'ast>,
    ) {
        let (doc, templates) = block.finish(outer, active);
        self.selected = Some((span, doc, templates));
    }
}

pub(super) struct StatementRange<'a> {
    sequence: Span,
    requested: Span,
    select_statements: bool,
    call_layouts: Option<&'a [TemplateCallLayout]>,
    capture: Option<Box<(u32, RangeCapture<'a>)>>,
}

impl<'ast> StatementRange<'ast> {
    pub(super) fn intersects(&self, statement: Span) -> bool {
        intersects(statement, self.requested)
    }

    pub(super) fn starts(&self, statement: Span) -> bool {
        self.select_statements && self.capture.is_none() && self.intersects(statement)
    }

    pub(super) fn selection_ending_after(
        &self,
        statement: Span,
        next: Option<u32>,
    ) -> Option<Span> {
        (self.select_statements
            && self.intersects(statement)
            && next.is_none_or(|start| self.requested.end <= start))
        .then_some(self.requested)
    }

    /// A window can cross several iterations of the statement list. Its writer
    /// owns a separate group namespace until the finished Doc is imported back.
    pub(super) fn begin(
        &mut self,
        formatter: &mut Formatter<'ast, '_>,
        head_start: u32,
        terminate_previous: Option<u32>,
    ) {
        let mut capture = RangeCapture::begin(
            formatter.allocator,
            &mut formatter.embedded_templates,
            self.call_layouts,
        );
        // Extend only to the previous statement's end. The gap can contain
        // trailing comments already claimed by that unformatted statement.
        let start = if let Some(end) = terminate_previous {
            capture.writer.text(";");
            capture
                .writer
                .literal_text(formatter.source(Span::new(end, head_start)));
            end
        } else {
            head_start
        };
        self.capture = Some(Box::new((start, capture)));
    }

    pub(super) fn writer<'w>(
        range: Option<&'w mut Self>,
        outer: &'w mut Writer<'ast>,
    ) -> &'w mut Writer<'ast> {
        range
            .and_then(|range| range.capture.as_deref_mut())
            .map_or(outer, |(_, capture)| &mut capture.writer)
    }

    pub(super) fn finish(
        &mut self,
        end: u32,
        writer: &mut Writer<'ast>,
        result: &mut RangeFormatting<'ast>,
        active: &mut Templates<'ast>,
    ) {
        let (start, captured) = *self.capture.take().expect("statement range has started");
        let (doc, templates) = captured.finish(writer, active);
        if result.innermost_list == Some(self.sequence) {
            result.selected = Some((Span::new(start, end), doc, templates));
        }
    }
}

fn contains(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn intersects(left: Span, right: Span) -> bool {
    left.start < right.end && right.start < left.end
}

impl<'ast> Formatter<'ast, '_> {
    /// A statement edit can include its own leading lines. Comments transferred
    /// across a brace or sharing a preceding token's line stay in the source.
    pub(super) fn range_leading_comments(
        &self,
        comments: &'ast [Comment],
        sequence: Span,
    ) -> &'ast [Comment] {
        let start = comments.iter().position(|comment| {
            comment.span.start >= sequence.start
                && self.source_position_starts_line(comment.span.start)
        });
        start.map_or(&[], |start| &comments[start..])
    }

    pub(crate) fn format_program_range(
        &mut self,
        requested: Span,
    ) -> Result<Option<RangeDocument<'ast>>, FormatError> {
        let source = self.ast.source();
        let selection = self.source(requested);
        let content = selection.trim_matches(is_source_whitespace);
        let whitespace_only = content.is_empty();
        let requested = if whitespace_only {
            if !self.source_comments_overlapping(requested).is_empty() {
                return Ok(None);
            }
            requested
        } else {
            let start = requested.start
                + (selection.len() - selection.trim_start_matches(is_source_whitespace).len())
                    as u32;
            Span::new(start, start + content.len() as u32)
        };
        self.range = Some(Box::new(RangeFormatting {
            requested,
            call_layouts: self
                .embedded_templates
                .take()
                .map(|templates| templates.call_layouts),
            whitespace_only,
            innermost_list: None,
            selected: None,
            preserved: false,
        }));
        self.format_program(&mut Writer::new(self.allocator))?;
        let result = self.range.take().unwrap();
        let Some((span, doc, templates)) = result.selected.filter(|_| !result.preserved) else {
            return Ok(None);
        };
        self.embedded_templates = templates;
        let prefix = source[..span.start as usize]
            .rsplit(['\r', '\n', '\u{2028}', '\u{2029}'])
            .next()
            .unwrap();
        let indent = &prefix[..prefix.len()
            - prefix
                .trim_start_matches(is_source_horizontal_whitespace)
                .len()];
        let selection = RangeDocument::new(
            span.start..span.end,
            prefix,
            indent.trim_start_matches('\u{feff}'),
            doc,
        );
        Ok(Some(selection.with_leading_indent(self.allocator, source)))
    }

    pub(super) fn preserve_range_in(&mut self, span: Span) {
        if let Some(range) = &mut self.range
            && contains(span, range.requested)
        {
            range.preserved = true;
        }
    }
}
