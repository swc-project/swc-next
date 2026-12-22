//! Object literal properties and their source-ordered comment boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, ExprData, GetSpan, ObjectExpression, ObjectProperty, ObjectPropertyKind,
    ObjectPropertyKindData, PropertyKind, Span, SubRange,
};

use super::assignment::{RhsContent, RhsLayout};
use super::parentheses::{
    EmittedHeadAnnotation, ExpressionContent, OptionalJsxHeadFrame, PreparedGeneratedEnclosure,
    ResolvedExpressionHead, SourceOpeningPacket,
};
use super::{ExpressionContext, ExpressionPosition, Formatter, RecordedCollection};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRoles, CommentRunLayout, ExpressionTail, NodeHead,
    PreparedCommentAdjacency,
};
use crate::formatter::coverage::gap_is_covered;
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::property_keys::{PropertyKeyContext, PropertyKeyQuoting};
use crate::formatter::source::{is_source_horizontal_whitespace, is_source_whitespace};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{
    FormatError, TrailingCommas,
    document::{BodyOpening, Writer},
};

enum SourceObject<'ast> {
    Verbatim(Span),
    Formatted(FormattedObject<'ast>),
}

struct FormattedObject<'ast> {
    expand: bool,
    contents: ObjectContents<'ast>,
}

enum ObjectContents<'ast> {
    Empty {
        content: Span,
        comments: &'ast [Comment],
    },
    Properties {
        content: Span,
        quoting: PropertyKeyQuoting,
        first: ObjectPropertyKind,
        remaining: SubRange<ObjectPropertyKind>,
    },
}

struct ObjectBoundary<'ast> {
    inline: &'ast [Comment],
    own_line: &'ast [Comment],
    leading: &'ast [Comment],
    trailing_end: u32,
    separator: Span,
}

pub(in crate::formatter) struct PropertySuppression {
    pub(in crate::formatter) key: ContentMode,
    pub(in crate::formatter) value: ContentMode,
    pub(in crate::formatter) enclosing: ContentMode,
}

enum PropertyBeforeColon<'ast> {
    Key(&'ast [Comment]),
    Value(&'ast [Comment]),
}

impl<'ast> PropertyBeforeColon<'ast> {
    fn key(&self) -> &'ast [Comment] {
        match self {
            Self::Key(comments) => comments,
            Self::Value(_) => &[],
        }
    }

    fn value(&self) -> &'ast [Comment] {
        match self {
            Self::Key(_) => &[],
            Self::Value(comments) => comments,
        }
    }
}

enum PropertyHeaderGap {
    Breakable,
    Line,
    EmptyLine,
}

struct PropertyHeader<'ast> {
    before: &'ast [Comment],
    after: &'ast [Comment],
    gap: PropertyHeaderGap,
}

impl PropertyHeader<'_> {
    fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PropertyHeadLayout {
    Inline,
    WithPacket,
    OwnLine,
}

impl PropertyHeadLayout {
    fn from_gap(gap: CommentGap) -> Self {
        match gap {
            CommentGap::Source(LineConstraint::SameLine) => Self::Inline,
            CommentGap::Source(LineConstraint::Unconstrained) => Self::WithPacket,
            CommentGap::LineComment | CommentGap::Source(LineConstraint::NewLine(_)) => {
                Self::OwnLine
            }
        }
    }

    fn required(required: bool) -> Self {
        if required {
            Self::OwnLine
        } else {
            Self::Inline
        }
    }
}

struct PropertyValueHead<'ast> {
    operator_line: &'ast [Comment],
    operator_line_start: u32,
    leading: &'ast [Comment],
    moved_join: CommentGap,
    separator: LineConstraint,
    layout: PropertyHeadLayout,
}

enum PropertyContinuation {
    Independent(RhsLayout),
    FixedKey,
    ShortKey(RhsContent),
}

/// The header split and the remaining packet's source edges, prepared in one pass.
struct PropertyPacket<'ast> {
    header: &'ast [Comment],
    retained: &'ast [Comment],
    header_breaks: u8,
    leading_breaks: u8,
    trailing_breaks: u8,
    internal_line: bool,
    grouped_layout: PropertyHeadLayout,
}

struct ObjectPropertyBoundary<'ast> {
    comments: &'ast [Comment],
    opening: Option<SourceOpeningPacket<'ast>>,
    suppression: PropertySuppression,
    header: PropertyHeader<'ast>,
    before: PropertyBeforeColon<'ast>,
    annotation: Option<EmittedHeadAnnotation>,
    value: PropertyValueHead<'ast>,
    key_end: u32,
    colon: Span,
    value_start: u32,
    line_before_colon: bool,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn object_body_expands(&self, object: ObjectExpression) -> bool {
        let ast = self.ast;
        object.properties(ast).first().is_some_and(|id| {
            let property: ObjectPropertyKind = ast.get_node_in_sub_range(id);
            self.preserve_object_break(object.span(ast).start + 1, property.span(ast).start)
        })
    }

    /// Reindenting a covered first property may change its leading whitespace
    /// while preserving every source token and physical line.
    pub(in crate::formatter) fn covered_first_property_gap(
        &self,
        object: ObjectExpression,
        line_start: u32,
    ) -> Option<Span> {
        let ast = self.ast;
        let opening = object.span(ast).start + 1;
        let first: ObjectPropertyKind = ast.get_node_in_sub_range(object.properties(ast).first()?);
        let first = first.span(ast).start;
        if line_start <= opening || first < line_start {
            return None;
        }
        let before = self.source(Span::new(opening, line_start));
        let indent = self.source(Span::new(line_start, first));
        if !before.chars().all(is_source_whitespace)
            || !indent.chars().all(is_source_horizontal_whitespace)
        {
            return None;
        }
        let before_break = before
            .strip_suffix("\r\n")
            .or_else(|| before.strip_suffix(['\r', '\n']))?;
        Some(Span::new(opening + before_break.len() as u32, first))
    }

    pub(super) fn format_object(
        &mut self,
        object: ObjectExpression,
        opening: BodyOpening,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match self.source_object(object)? {
            SourceObject::Verbatim(span) => self.format_verbatim(span, writer),
            SourceObject::Formatted(source) => {
                let opening = if matches!(&source.contents, ObjectContents::Empty { comments, .. }
                    if comments.is_empty())
                {
                    BodyOpening::Plain
                } else {
                    opening
                };
                if self.observes_source_object_expansion() && source.expand {
                    let ((), intrinsic_lines) = writer.write_with_intrinsic_lines(|writer| {
                        opening.group(writer, true.into(), None, |writer| {
                            self.format_object_contents(source.contents, writer)
                        })
                    })?;
                    if !intrinsic_lines {
                        self.note_source_object_expansion();
                    }
                    return Ok(());
                }
                opening.group(writer, source.expand.into(), None, |writer| {
                    self.format_object_contents(source.contents, writer)
                })
            }
        }
    }

    fn source_object(
        &mut self,
        object: ObjectExpression,
    ) -> Result<SourceObject<'ast>, FormatError> {
        let ast = self.ast;
        let span = object.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let quoting = self.property_group_quoting(|| {
            object.properties(ast).iter().any(|id| {
                let property = ast.get_node_in_sub_range(id);
                match ast.object_property_kind_data(property) {
                    ObjectPropertyKindData::ObjectProperty(property) => self
                        .property_key_requires_quotes(
                            property.key(ast),
                            property.computed(ast),
                            PropertyKeyContext::Ordinary,
                        ),
                    ObjectPropertyKindData::SpreadElement(_) => false,
                }
            })
        });
        let mut remaining = object.properties(ast);
        let Some(first) = remaining.first().map(|id| ast.get_node_in_sub_range(id)) else {
            if self.source_content_mode(content) == ContentMode::Verbatim {
                return Ok(SourceObject::Verbatim(span));
            }
            let comments = self.comments.claim_between(content)?;
            return Ok(SourceObject::Formatted(FormattedObject {
                expand: false,
                contents: ObjectContents::Empty { content, comments },
            }));
        };
        let remaining = remaining.split_off(1);
        Ok(SourceObject::Formatted(FormattedObject {
            expand: self.object_body_expands(object),
            contents: ObjectContents::Properties {
                content,
                quoting,
                first,
                remaining,
            },
        }))
    }

    pub(super) fn record_object(
        &mut self,
        object: ObjectExpression,
        writer: &mut Writer<'ast>,
    ) -> Result<RecordedCollection<'ast>, FormatError> {
        match self.source_object(object)? {
            SourceObject::Verbatim(span) => {
                let (normal, ()) =
                    writer.record_with_value(|writer| self.format_verbatim(span, writer))?;
                Ok(RecordedCollection::fixed(normal))
            }
            SourceObject::Formatted(FormattedObject { expand, contents }) => {
                let (content, ()) = writer
                    .record_with_value(|writer| self.format_object_contents(contents, writer))?;
                if self.observes_source_object_expansion()
                    && expand
                    && !content.has_intrinsic_lines()
                {
                    self.note_source_object_expansion();
                }
                Ok(RecordedCollection::grouped(content, expand, None, writer))
            }
        }
    }

    fn format_object_contents(
        &mut self,
        contents: ObjectContents<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        match contents {
            ObjectContents::Empty { content, comments } => {
                writer.text("{");
                self.format_empty_list_comments(content, comments, writer)?;
                writer.text("}");
                Ok(())
            }
            ObjectContents::Properties {
                content,
                quoting,
                first,
                remaining,
            } => {
                let coverage = self.coverage_lines.ranges(content);
                // An enclosing operand owns an object wholly on its covered line.
                let coverage = if !coverage.is_empty() && !self.source(content).contains('\n') {
                    &[]
                } else {
                    coverage
                };
                writer.text("{");
                let end = writer.indent(|writer| {
                    let first_start = first.span(ast).start;
                    let gap = Span::new(content.start, first_start);
                    let leading = self.comments.between(gap)?;
                    let spacing = FlatSeparator::space_if(self.options.bracket_spacing);
                    let covered_opening = (!coverage.is_empty())
                        .then(|| {
                            let first_token = self
                                .source_comments_in_range(gap)
                                .first()
                                .map_or(first_start, |comment| comment.span.start);
                            Span::new(content.start, first_token)
                        })
                        .filter(|&opening| gap_is_covered(coverage, opening));
                    if let Some(opening) = covered_opening {
                        self.write_coverage_gap(opening, spacing, writer);
                    } else {
                        self.lint_opening_constraint(content.start, first_start)
                            .unwrap_or_else(|| self.opening_line_constraint(content))
                            .write_breakable(writer, spacing);
                    }
                    let mut leading = leading;
                    let mut following_mode = None;
                    let mut properties = remaining
                        .iter()
                        .map(|id| ast.get_node_in_sub_range(id))
                        .peekable();
                    let mut property = first;
                    loop {
                        let property_span = property.span(ast);
                        let terminal = properties.peek().is_none();
                        let next_start = properties
                            .peek()
                            .map_or(content.end, |next| next.span(ast).start);
                        let gap = Span::new(property_span.end, next_start);
                        let anchored_comma = if terminal
                            && self.options.trailing_commas != TrailingCommas::None
                            && self.has_lint_line_directives()
                            && self.lint_gap_is_covered(gap.start, gap.end)
                        {
                            self.find_source_token(gap, ",").filter(|&comma| {
                                self.lint_attaches_to_detached_comma(property_span.end, comma)
                            })
                        } else {
                            None
                        };
                        let comment_start = anchored_comma.map_or(gap.start, |comma| comma + 1);
                        let boundary =
                            self.object_boundary(Span::new(comment_start, gap.end), terminal);
                        let suppression = self.delimited_suppression(
                            property_span,
                            next_start,
                            if terminal {
                                DelimitedFollowing::End
                            } else {
                                DelimitedFollowing::Node
                            },
                        );
                        let leading_mode =
                            following_mode.unwrap_or_else(|| self.content_mode(leading));
                        let mode = if leading_mode == ContentMode::Verbatim
                            || suppression
                                .as_ref()
                                .is_some_and(|source| source.preceding.is_some())
                        {
                            ContentMode::Verbatim
                        } else {
                            ContentMode::Formatted
                        };
                        let coverage_gap = !coverage.is_empty() && gap_is_covered(coverage, gap);
                        let preserves_gap = coverage_gap
                            || !terminal
                                && (suppression
                                    .as_ref()
                                    .is_some_and(|source| source.preceding.is_some())
                                    || self.diagnostic_range_is_sensitive(gap));
                        let terminal_line = if terminal && self.has_lint_line_directives() {
                            self.lint_line_at(property_span.end - 1)
                        } else {
                            None
                        };
                        let protected_gap = preserves_gap.then(|| {
                            let following = if terminal {
                                DelimitedFollowing::End
                            } else {
                                DelimitedFollowing::Node
                            };
                            let mut source = self.prepare_delimited_source_gap(gap, following);
                            // The comma itself may be the last token on a covered line.
                            let comma_edge = source.end.saturating_sub(1).max(gap.start);
                            if source.following == LineConstraint::Unconstrained
                                && let Some(constraint) =
                                    self.lint_gap_constraint(comma_edge, next_start)
                            {
                                source.following = constraint;
                            }
                            source
                        });
                        self.comments.claim(leading)?;
                        self.format_comment_run(leading, CommentRunLayout::Source, writer)?;
                        if let Some(last) = leading.last() {
                            self.comment_gap_after(*last, property_span.start, writer);
                        }
                        let tail = if mode == ContentMode::Verbatim {
                            self.format_verbatim(property_span, writer)?;
                            None
                        } else {
                            self.with_covered_item_end(
                                property_span.end,
                                terminal_line,
                                |formatter| match ast.object_property_kind_data(property) {
                                    ObjectPropertyKindData::ObjectProperty(property) => {
                                        use crate::formatter::fragments::Boundary;
                                        let outer = formatter.fragment_boundary;
                                        if terminal && matches!(outer, Boundary::Interpolation(_)) {
                                            formatter.fragment_boundary = Boundary::Interpolation(
                                                formatter.trailing_object(property.value(ast)),
                                            );
                                        }
                                        let result = formatter.format_object_property(
                                            property,
                                            quoting,
                                            preserves_gap,
                                            !coverage.is_empty(),
                                            writer,
                                        );
                                        formatter.fragment_boundary = outer;
                                        result
                                    }
                                    ObjectPropertyKindData::SpreadElement(spread) => {
                                        let frame = if preserves_gap {
                                            formatter.source_comment_frame(spread.argument(ast))
                                        } else {
                                            None
                                        };
                                        formatter
                                            .format_spread_element(spread, mode, frame, writer)
                                            .map(|output| output.pending)
                                    }
                                },
                            )?
                        };
                        let (end, next_leading) = if let Some(source) = protected_gap {
                            let tail_end = tail
                                .as_ref()
                                .and_then(|tail| tail.comments.last())
                                .map(|comment| comment.span.end);
                            self.format_expression_tail(tail, writer)?;
                            if let Some(tail_end) = tail_end {
                                self.source_line_constraint(tail_end, property_span.end)
                                    .write(writer, FlatSeparator::Empty, |_| {});
                            }
                            self.format_prepared_delimited_source_gap(source, writer)?;
                            if !terminal {
                                if coverage_gap {
                                    self.write_coverage_gap(
                                        Span::new(source.end, next_start),
                                        FlatSeparator::Space,
                                        writer,
                                    );
                                } else {
                                    source
                                        .following
                                        .write_breakable(writer, FlatSeparator::Space);
                                }
                            }
                            (source.end, &[][..])
                        } else {
                            let comma_before_tail = tail.as_ref().is_some_and(|tail| {
                                tail.comments
                                    .iter()
                                    .scan(tail.source_end, |previous, comment| {
                                        let own_line =
                                            self.line_breaks(*previous, comment.span.start) != 0;
                                        *previous = comment.span.end;
                                        Some(own_line || comment.kind == CommentKind::Line)
                                    })
                                    .any(|own_line| own_line)
                            });
                            let trailing_comma = terminal
                                && self.options.trailing_commas != TrailingCommas::None
                                && !self.diagnostic_keeps_list_inline(content);
                            let write_comma = |writer: &mut Writer<'ast>| {
                                if !terminal {
                                    writer.text(",");
                                } else if anchored_comma.is_none() && trailing_comma {
                                    writer.if_break(",");
                                }
                            };
                            if comma_before_tail {
                                write_comma(writer);
                            }
                            let mut adjacency =
                                self.format_expression_tail_adjacency(tail, writer)?;
                            if let Some(comma) = anchored_comma {
                                self.format_commented_object_comma(
                                    gap.start, comma, adjacency, writer,
                                )?;
                                adjacency = PreparedCommentAdjacency::default();
                            }
                            self.comments.claim(boundary.inline)?;
                            self.format_inline_trailing_comments_after(
                                boundary.inline,
                                adjacency,
                                writer,
                            )?;
                            if !comma_before_tail {
                                write_comma(writer);
                            }
                            if !terminal {
                                let source = boundary.separator;
                                // The previous token or comment may end at the covered line's edge.
                                let covered = self.lint_gap_is_covered(
                                    source.start.saturating_sub(1),
                                    source.end,
                                );
                                let constraint = if covered {
                                    self.source_line_constraint(source.start, source.end)
                                } else {
                                    self.line_constraint(source.start, source.end)
                                };
                                constraint.write_breakable(writer, FlatSeparator::Space);
                                if constraint == LineConstraint::Unconstrained
                                    && self.next_line_is_empty(source.start, source.end)
                                {
                                    writer.hard_line();
                                }
                            } else {
                                self.comments.claim(boundary.own_line)?;
                                if let Some(first) = boundary.own_line.first() {
                                    let constraint = self
                                        .line_constraint(boundary.trailing_end, first.span.start);
                                    constraint.write(
                                        writer,
                                        FlatSeparator::Space,
                                        Writer::hard_line,
                                    );
                                    if constraint == LineConstraint::Unconstrained
                                        && self.next_line_is_empty(
                                            boundary.trailing_end,
                                            first.span.start,
                                        )
                                    {
                                        writer.hard_line();
                                    }
                                    self.format_comment_run(
                                        boundary.own_line,
                                        if constraint != LineConstraint::Unconstrained {
                                            CommentRunLayout::Source
                                        } else if boundary
                                            .own_line
                                            .iter()
                                            .all(|&comment| self.comment_roles(comment).is_empty())
                                        {
                                            CommentRunLayout::OwnLineTrailing
                                        } else {
                                            CommentRunLayout::Lines
                                        },
                                        writer,
                                    )?;
                                }
                            }
                            let end = boundary
                                .own_line
                                .last()
                                .map_or(boundary.trailing_end, |comment| comment.span.end);
                            (end, boundary.leading)
                        };
                        following_mode = suppression.map(|source| source.following);
                        leading = next_leading;
                        let Some(next) = properties.next() else {
                            return Ok::<_, FormatError>(end);
                        };
                        property = next;
                    }
                })?;
                let spacing = FlatSeparator::space_if(self.options.bracket_spacing);
                let closing_gap = Span::new(end, content.end);
                if !coverage.is_empty() && gap_is_covered(coverage, closing_gap) {
                    self.write_coverage_gap(closing_gap, spacing, writer);
                } else {
                    let closing = self
                        .enclosing_lint_close(content, end)
                        .unwrap_or_else(|| self.line_constraint(end, content.end));
                    closing.write_breakable(writer, spacing);
                }
                writer.text("}");
                Ok(())
            }
        }
    }

    fn format_commented_object_comma(
        &mut self,
        item_end: u32,
        comma: u32,
        adjacency: PreparedCommentAdjacency,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = self.comments.claim_between(Span::new(item_end, comma))?;
        self.format_comment_run_after(
            comments,
            CommentRunLayout::SourceAfter(item_end),
            adjacency,
            writer,
        )?;
        let end = comments.last().map_or(item_end, |comment| comment.span.end);
        self.source_line_constraint(end, comma)
            .write(writer, FlatSeparator::Empty, |_| {});
        writer.if_break(",");
        Ok(())
    }

    fn object_boundary(&self, span: Span, terminal: bool) -> ObjectBoundary<'ast> {
        let comments = self.comments.in_range(span);
        let comma = if terminal {
            None
        } else {
            self.find_token(span, comments, ",")
        };
        let mut inline_end = span.start;
        let mut count = 0;
        for (index, comment) in comments.iter().enumerate() {
            if self.line_breaks(inline_end, comment.span.start) != 0 {
                break;
            }
            inline_end = comment.span.end;
            if comment.kind == CommentKind::Line {
                count = index + 1;
                break;
            }
            let following_start = comments
                .get(index + 1)
                .map_or(span.end, |next| next.span.start);
            if terminal
                || comma.is_none_or(|comma| comment.span.start < comma)
                || self.line_breaks(comment.span.end, following_start) != 0
            {
                count = index + 1;
            }
        }
        let (inline, remaining) = comments.split_at(count);
        let trailing_end = inline.last().map_or(span.start, |comment| comment.span.end);
        let next_start = remaining
            .first()
            .map_or(span.end, |comment| comment.span.start);
        // The next property's leading comment can precede the source comma.
        let separator_start = match comma {
            Some(comma) if comma < next_start => trailing_end.max(comma + 1),
            _ => trailing_end,
        };
        ObjectBoundary {
            inline,
            own_line: if terminal { remaining } else { &[] },
            leading: if terminal { &[] } else { remaining },
            trailing_end,
            separator: Span::new(separator_start, next_start),
        }
    }

    fn format_object_property(
        &mut self,
        property: ObjectProperty,
        quoting: PropertyKeyQuoting,
        protected_gap: bool,
        has_coverage: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        if property.method(ast) || property.kind(ast) != PropertyKind::Init {
            let header = self.source_method_header(
                super::super::functions::MethodOwner::Object {
                    property,
                    has_coverage,
                },
                quoting,
            )?;
            self.format_method_header(header, writer)?;
            return Ok(None);
        }
        if property.shorthand(ast) {
            let key_end = property.key(ast).span(ast).end;
            self.format_object_key(
                property,
                key_end,
                ContentMode::Formatted,
                PropertyKeyQuoting::Preserve,
                writer,
            )?;
            return Ok(None);
        }
        let value = property.value(ast);
        if has_coverage {
            let head = Span::new(property.span(ast).start, value.span(ast).start + 1);
            if self.coverage_lines.intersects(head) {
                return self.format_covered_data_property(property, quoting, protected_gap, writer);
            }
        }
        self.format_data_property(property, quoting, protected_gap, writer)
    }

    #[cold]
    fn format_covered_data_property(
        &mut self,
        property: ObjectProperty,
        quoting: PropertyKeyQuoting,
        protected_gap: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        let coverage = self.coverage_lines;
        let span = property.span(ast);
        if coverage.covers_single_line(ast.source(), span) {
            self.format_flat_property_line(span, writer, |formatter, writer| {
                formatter.format_data_property(property, quoting, protected_gap, writer)
            })?;
            return Ok(None);
        }

        // Keep the covered prefix through the colon and its comments. A
        // multiline RHS can own further covered lines independently of this key.
        let value = property.value(ast);
        let value_span = value.span(ast);
        let content = self.expression_content(value);
        let boundary = self.object_property_boundary(property, &content, protected_gap)?;
        if boundary.suppression.enclosing == ContentMode::Verbatim {
            self.format_remaining_verbatim(span, writer)?;
            return Ok(None);
        }
        let header = Span::new(span.start, value_span.start);
        let key_and_colon = Span::new(span.start, boundary.colon.end);
        let end = if self.source_comments_in_range(header).is_empty()
            && !self.source(key_and_colon).contains('\n')
        {
            self.format_flat_property_line(key_and_colon, writer, |formatter, writer| {
                formatter.format_object_key(
                    property,
                    boundary.key_end,
                    boundary.suppression.key,
                    quoting,
                    writer,
                )?;
                writer.text(":");
                Ok(None)
            })?;
            boundary.colon.end
        } else {
            self.format_delimited_source_gap(header, DelimitedFollowing::Node, writer)?
                .end
        };
        let gap = Span::new(end, value_span.start);
        let context = ExpressionContext::at(ExpressionPosition::PropertyValue)
            .with_content_mode(boundary.suppression.value);
        let source_head =
            self.source_comments_in_range(Span::new(boundary.colon.end, value_span.start));
        let binding = self.expression_head_binding(source_head, value);
        let binding = content
            .parentheses
            .map_or(binding, |pair| binding.combine(pair.head.binding));
        let format = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            let head = NodeHead {
                comments: &[],
                content_start: value_span.start,
                layout: CommentRunLayout::Leading(value_span.start),
                gap_end: None,
            };
            formatter.format_prepared_expression_with_resolved_head(
                value,
                content,
                ResolvedExpressionHead { head, binding },
                context,
                writer,
            )
        };
        let following_line = self.source(gap).contains('\n');
        let write_value = |writer: &mut Writer<'ast>| {
            self.write_coverage_gap(gap, FlatSeparator::Space, writer);
            if coverage.covers_single_line(ast.source(), value_span) {
                self.format_flat_property_line(value_span, writer, format)?;
            } else if coverage.intersects(value_span) && value.as_object_expression(ast).is_none() {
                self.format_remaining_verbatim(value_span, writer)?;
            } else {
                // The child object owns its covered delimiters and properties.
                return format(self, writer);
            }
            Ok(None)
        };
        if following_line {
            writer.indent(write_value)
        } else {
            write_value(writer)
        }
    }

    fn format_flat_property_line(
        &mut self,
        span: Span,
        writer: &mut Writer<'ast>,
        format: impl FnOnce(
            &mut Self,
            &mut Writer<'ast>,
        ) -> Result<Option<ExpressionTail<'ast>>, FormatError>,
    ) -> Result<(), FormatError> {
        // A pending tail would print outside the selected line.
        let (_, written) = self.try_flat_candidate(writer, format, Option::is_none)?;
        if !written {
            self.format_remaining_verbatim(span, writer)?;
        }
        Ok(())
    }

    fn format_data_property(
        &mut self,
        property: ObjectProperty,
        quoting: PropertyKeyQuoting,
        protected_gap: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        let value = property.value(ast);
        let content = self.expression_content(value);
        let boundary = self.object_property_boundary(property, &content, protected_gap)?;
        if boundary.suppression.enclosing == ContentMode::Verbatim {
            self.format_verbatim(property.span(ast), writer)?;
            return Ok(None);
        }
        // Prepare the physical prefix before the RHS when its diagnostic frame
        // needs a pending comment lease. Unaffected properties stay on the direct path.
        let prepare_key = !boundary.header.is_empty()
            || (!self.diagnostic_lines.is_empty()
                && content.parentheses.is_some()
                && boundary.suppression.value == ContentMode::Formatted);
        let key = if prepare_key {
            let (key, ()) = writer.record_with_value(|writer| {
                self.format_object_key(
                    property,
                    boundary.key_end,
                    boundary.suppression.key,
                    quoting,
                    writer,
                )
            })?;
            self.comments.claim(boundary.comments)?;
            Some(key)
        } else {
            None
        };
        let context = ExpressionContext::at(ExpressionPosition::PropertyValue)
            .with_content_mode(boundary.suppression.value);
        let binding = self.expression_head_binding(boundary.value.leading, value);
        let binding = content
            .parentheses
            .map_or(binding, |removed| binding.combine(removed.head.binding));
        let head_frame = boundary.opening.is_none()
            && boundary.annotation.is_none()
            && self.expression_head_has_optional_jsx_frame(
                !boundary.value.leading.is_empty() || !boundary.before.value().is_empty(),
                || content.data,
                binding,
                context,
            );
        let head_layout = if head_frame && boundary.value.layout == PropertyHeadLayout::WithPacket {
            PropertyHeadLayout::Inline
        } else {
            boundary.value.layout
        };
        let (diagnostic_head, diagnostic_head_breaks) =
            if !head_frame && boundary.opening.is_none() && boundary.annotation.is_none() {
                self.prepare_property_diagnostic_head(
                    &content,
                    context,
                    &NodeHead {
                        comments: boundary.value.leading,
                        content_start: boundary.value_start,
                        layout: CommentRunLayout::GroupedLeading(boundary.value_start),
                        gap_end: None,
                    },
                )
            } else {
                (None, false)
            };
        if !boundary.header.is_empty() {
            self.format_property_header(&boundary.header, writer)?;
        }
        let before_colon = boundary
            .before
            .key()
            .last()
            .map_or(boundary.key_end, |comment| comment.span.end);
        let before_colon_constraint = self.line_constraint(before_colon, boundary.colon.start);
        let continuation = if !diagnostic_head_breaks && head_layout == PropertyHeadLayout::Inline {
            let data = self.source_parentheses_rhs_content(&content, context);
            self.property_value_continuation(data, boundary.suppression.value)
        } else {
            PropertyContinuation::Independent(RhsLayout::BreakAfterOperator)
        };
        let computed = property.computed(ast) && boundary.suppression.key == ContentMode::Formatted;
        writer.group(false, |writer| {
            let mut write_left = |writer: &mut Writer<'ast>| {
                if let Some(key) = key {
                    writer.write_fragment(key);
                } else {
                    self.format_object_key(
                        property,
                        boundary.key_end,
                        boundary.suppression.key,
                        quoting,
                        writer,
                    )?;
                    self.comments.claim(boundary.comments)?;
                }
                self.format_comment_run(
                    boundary.before.key(),
                    CommentRunLayout::SourceAfter(boundary.key_end),
                    writer,
                )?;
                before_colon_constraint.write(writer, FlatSeparator::Empty, |writer| {
                    if boundary.line_before_colon {
                        writer.hard_line();
                    }
                });
                Ok::<_, FormatError>(())
            };
            let layout = match continuation {
                PropertyContinuation::Independent(layout) => {
                    write_left(writer)?;
                    layout
                }
                PropertyContinuation::FixedKey => {
                    let fixed = if computed && boundary.suppression.value == ContentMode::Formatted
                    {
                        !writer.write_with_line_breaks(write_left)?
                    } else {
                        writer.write_with_clean_text_width(write_left)?.is_some()
                    };
                    if fixed {
                        RhsLayout::NeverBreakAfterOperator
                    } else {
                        RhsLayout::Fluid
                    }
                }
                PropertyContinuation::ShortKey(content) => {
                    let width = writer.write_with_clean_text_width(write_left)?;
                    if width.is_some_and(|width| {
                        self.is_short_object_key(property.key(ast), computed, width)
                    }) {
                        RhsLayout::NeverBreakAfterOperator
                    } else {
                        let prefix_start = boundary
                            .value
                            .leading
                            .first()
                            .map_or(boundary.value_start, |comment| comment.span.start);
                        self.rhs_content_layout(content, prefix_start)
                    }
                }
            };
            writer.text(":");
            self.format_comment_run(
                boundary.value.operator_line,
                CommentRunLayout::SourceAfter(boundary.value.operator_line_start),
                writer,
            )?;
            let write_value = |writer: &mut Writer<'ast>| {
                let prefix = |formatter: &mut Self, writer: &mut Writer<'ast>| {
                    formatter.format_comment_run(
                        boundary.before.value(),
                        CommentRunLayout::Source,
                        writer,
                    )?;
                    if !boundary.before.value().is_empty() {
                        boundary.value.moved_join.constraint().write(
                            writer,
                            FlatSeparator::Space,
                            Writer::space,
                        );
                    }
                    Ok(())
                };
                if !head_frame {
                    prefix(self, writer)?;
                }
                let mut context = context;
                if context.is_formatted_conditional_rhs(content.data) {
                    context = context.with_operand_indent(layout.operand_indent());
                    if boundary.value_start > value.span(ast).start {
                        context.claimed_head_end = boundary.value_start;
                    }
                }
                if let Some(opening) = boundary.opening {
                    self.format_comment_run(
                        boundary.value.leading,
                        CommentRunLayout::GroupedLeading(boundary.value_start),
                        writer,
                    )?;
                    return self.format_source_opening_packet(opening, context, writer);
                }
                let head = NodeHead {
                    comments: boundary.value.leading,
                    content_start: boundary.value_start,
                    layout: CommentRunLayout::GroupedLeading(boundary.value_start),
                    gap_end: None,
                };
                if head_frame {
                    let start = boundary
                        .before
                        .value()
                        .first()
                        .or_else(|| boundary.value.leading.first())
                        .map_or(boundary.value_start, |comment| comment.span.start);
                    return self.format_optional_jsx_head_frame(
                        OptionalJsxHeadFrame {
                            span: Span::new(start, value.span(ast).end),
                            expression: value,
                            content: Some(content),
                            head: ResolvedExpressionHead { head, binding },
                        },
                        context,
                        writer,
                        prefix,
                    );
                }
                if let Some(frame) = diagnostic_head {
                    return self.format_property_diagnostic_head(
                        value,
                        content,
                        ResolvedExpressionHead { head, binding },
                        frame,
                        context,
                        writer,
                    );
                }
                let enclosure = boundary.annotation.and_then(|annotation| {
                    self.emitted_head_enclosure_owner(value, &content, annotation, binding, context)
                });
                // Promotion can expose a cast before a required generated pair.
                // Give that pair the same owner/layout it has on the next parse.
                match enclosure {
                    Some(owner) => self.format_prepared_generated_enclosure_with_head(
                        PreparedGeneratedEnclosure { owner, content },
                        head,
                        context,
                        writer,
                    ),
                    None => self.format_prepared_expression_with_resolved_head(
                        value,
                        content,
                        ResolvedExpressionHead { head, binding },
                        context,
                        writer,
                    ),
                }
            };
            let separator = |writer: &mut Writer<'ast>| {
                boundary
                    .value
                    .separator
                    .write(writer, FlatSeparator::Space, |writer| {
                        if head_layout == PropertyHeadLayout::OwnLine {
                            writer.hard_line();
                        } else if matches!(layout, RhsLayout::NeverBreakAfterOperator) {
                            writer.space();
                        } else {
                            writer.line();
                        }
                    });
            };
            layout.write(writer, separator, write_value)
        })
    }

    fn property_value_continuation(
        &self,
        data: ExprData,
        mode: ContentMode,
    ) -> PropertyContinuation {
        match data {
            ExprData::BooleanLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::TaggedTemplateExpression(_) => PropertyContinuation::FixedKey,
            ExprData::Class(class) if class.decorators(self.ast).is_empty() => {
                PropertyContinuation::FixedKey
            }
            ExprData::CallExpression(_)
                if mode == ContentMode::Formatted && self.is_require_call(data) =>
            {
                PropertyContinuation::Independent(RhsLayout::NeverBreakAfterOperator)
            }
            ExprData::ConditionalExpression(conditional) if self.options.experimental_ternaries => {
                PropertyContinuation::Independent(self.ternary_rhs_layout(conditional))
            }
            _ => self.assignment_right_fluid_content(data).map_or(
                PropertyContinuation::Independent(RhsLayout::BreakAfterOperator),
                PropertyContinuation::ShortKey,
            ),
        }
    }

    fn object_property_boundary(
        &self,
        property: ObjectProperty,
        content: &ExpressionContent,
        protected_gap: bool,
    ) -> Result<ObjectPropertyBoundary<'ast>, FormatError> {
        let value = property.value(self.ast);
        let value_start = value.span(self.ast).start;
        let key_span = property.key(self.ast).span(self.ast);
        let opening = self.source_opening_packet(value);
        let inspection_end = opening.map_or(value_start, |packet| packet.content_span.start);
        let inspected = self
            .comments
            .in_range(Span::new(key_span.end, inspection_end));
        let key_end = if property.computed(self.ast) {
            self.find_token(Span::new(key_span.end, value_start), inspected, "]")
                .map(|closing| closing + 1)
                .ok_or_else(|| self.unsupported("computed object key boundary", property))?
        } else {
            key_span.end
        };
        let inside_count = inspected.partition_point(|comment| comment.span.end <= key_end);
        let external_end = inspected.partition_point(|comment| comment.span.end <= value_start);
        let comments = &inspected[inside_count..external_end];
        let gap = Span::new(key_end, value_start);
        let Some(colon_start) = self.find_token(gap, comments, ":") else {
            return Err(self.unsupported("object property colon", property));
        };
        let colon = Span::new(colon_start, colon_start + 1);
        let count = comments.partition_point(|comment| comment.span.end <= colon.start);
        let before = &comments[..count];
        let key_trailing = if property.computed(self.ast) {
            &inspected[..inside_count + count]
        } else {
            before
        };
        let key_leading = (self.has_suppression && property.computed(self.ast))
            .then(|| Span::new(property.span(self.ast).start + 1, key_span.start));
        let inspection_after = &inspected[inside_count + count..];
        let suppression = self.property_suppression(
            key_leading,
            key_trailing,
            inspection_after,
            colon,
            inspection_end,
        );
        let opening = opening.or_else(|| {
            if protected_gap {
                self.source_comment_frame(value)
            } else {
                None
            }
        });
        let mut boundary = ObjectPropertyBoundary {
            comments,
            opening,
            suppression,
            header: PropertyHeader {
                before: &[],
                after: &[],
                gap: PropertyHeaderGap::Breakable,
            },
            before: PropertyBeforeColon::Key(&[]),
            annotation: None,
            value: PropertyValueHead {
                operator_line: &[],
                operator_line_start: colon.end,
                leading: &[],
                moved_join: CommentGap::Source(LineConstraint::SameLine),
                separator: LineConstraint::Unconstrained,
                layout: PropertyHeadLayout::Inline,
            },
            key_end,
            colon,
            value_start,
            line_before_colon: false,
        };
        let context = ExpressionContext::at(ExpressionPosition::PropertyValue);
        // The property can lay out its complete value head or the opening of
        // a test. A nested operation still owns its own operand packet.
        let release_source = if opening.is_none()
            && boundary.suppression.value == ContentMode::Formatted
            && boundary.suppression.enclosing == ContentMode::Formatted
        {
            content
                .parentheses
                .filter(|removed| {
                    removed.head.has_comments
                        && !self.expression_head_has_optional_jsx_frame(
                            true,
                            || content.data,
                            CommentBinding::Unbound,
                            context,
                        )
                })
                .map(|removed| removed.source.outer)
                .or_else(|| match content.data {
                    ExprData::ConditionalExpression(node) => {
                        let test = node.test(self.ast);
                        test.as_parenthesized_expression(self.ast)
                            .map(|pair| pair.span(self.ast))
                    }
                    _ => None,
                })
        } else {
            None
        };
        let value_separator = || {
            self.lint_gap_constraint(colon.end, value_start)
                .unwrap_or_else(|| self.line_constraint(colon.end, value_start))
        };
        if comments.is_empty() && release_source.is_none() {
            boundary.value.separator = value_separator();
            return Ok(boundary);
        }
        let key_covered =
            self.diagnostic_range_is_sensitive(Span::new(property.span(self.ast).start, key_end));
        let relocatable = self
            .comment_binding(comments, gap, None)
            .allows_relocation(None);
        if let Some(release_source) = release_source
            && relocatable
            && !key_covered
        {
            let start = comments
                .first()
                .map_or(value_start, |comment| comment.span.start);
            let (_, packet) = self.split_source_comments_by_start(start);
            if let Some(head) = self.ordinary_released_expression_head(
                value,
                content,
                context,
                &packet[comments.len()..],
            )? && head.source == release_source
            {
                boundary.comments = &packet[..comments.len() + head.comments.len()];
                boundary.value_start = head.content_start;
            }
        }
        if boundary.comments.is_empty() {
            boundary.value.separator = value_separator();
            return Ok(boundary);
        }
        let after = &boundary.comments[count..];
        let covers_value = after.iter().any(|comment| {
            comment.span.end <= boundary.value_start
                && self.is_next_line_directive(comment.span)
                && self.source_line_breaks(comment.span.end, boundary.value_start) == 1
        });
        // Both packet paths must preserve the covered key's preceding directive.
        if relocatable && !covers_value {
            let before_packet = self.property_packet(before, key_end, colon.start);
            let after_packet = self.property_packet(after, colon.end, boundary.value_start);
            if !key_covered || before_packet.header.is_empty() && after_packet.header.is_empty() {
                self.prepare_ordinary_property_packets(&mut boundary, before_packet, after_packet);
                return Ok(boundary);
            }
        }
        // An ordinary end-of-line packet leads the complete data property.
        // Own-line packets and semantic/source-bound roles keep their existing owner.
        // A preceding diagnostic must remain adjacent to the key it covers.
        let header = !key_covered
            && before
                .last()
                .is_some_and(|last| last.kind == CommentKind::Line)
            && {
                let mut previous = key_end;
                before.iter().all(|&comment| {
                    let inline = self.line_breaks(previous, comment.span.start) == 0
                        && self.line_breaks(comment.span.start, comment.span.end) == 0
                        && self.comment_roles(comment).is_empty();
                    previous = comment.span.end;
                    inline
                })
            };
        let (header, before) = if header {
            (before, &[][..])
        } else {
            (&[][..], before)
        };
        let relocatable_before = self
            .comment_run_binding(before.iter().copied(), |comment| {
                let roles = self.comment_roles(comment);
                // The actual colon separates these comments from any expression
                // target. Cast and optimizer markers here are originally inactive;
                // source suppression and diagnostic packets retain their boundary.
                if roles.intersects(
                    CommentRoles::SUPPRESSION
                        | CommentRoles::DIAGNOSTIC
                        | CommentRoles::FILE_DIRECTIVE,
                ) {
                    CommentBinding::SourceBound
                } else {
                    CommentBinding::Unbound
                }
            })
            .allows_relocation(None);
        let promoted = relocatable_before
            && before.first().is_some_and(|first| {
                self.line_breaks(key_end, first.span.start) != 0
                    || before.last().is_some_and(|last| {
                        self.line_breaks(last.span.start, last.span.end) != 0
                            && self.line_breaks(last.span.end, colon.start) != 0
                    })
            });
        let (before, moved) = if promoted {
            (&[][..], before)
        } else {
            (before, &[][..])
        };
        let line_before_colon = before
            .last()
            .is_some_and(|comment| comment.kind == CommentKind::Line);
        let count = if promoted {
            0
        } else {
            self.property_operator_line_count(after, colon.end)
        };
        let (operator_line, leading) = after.split_at(count);
        let (before, operator_line, operator_line_start, leading) =
            if relocatable_before && line_before_colon {
                // Only the key's inline packet follows the emitted colon.
                // Later own-line comments already belong to the indented value.
                let inline_count = self.property_operator_line_count(before, key_end);
                (
                    &[][..],
                    &before[..inline_count],
                    key_end,
                    &comments[inline_count..],
                )
            } else {
                (before, operator_line, colon.end, leading)
            };
        let line_before_colon = line_before_colon && !relocatable_before;
        let line_after_colon = promoted
            || !operator_line.is_empty()
            || leading.first().is_some_and(|comment| {
                comment.kind == CommentKind::Line
                    || self.line_breaks(colon.end, comment.span.start) != 0
            });
        let before = if promoted {
            PropertyBeforeColon::Value(moved)
        } else {
            PropertyBeforeColon::Key(before)
        };
        boundary.header = PropertyHeader {
            before: header,
            after: &[],
            gap: PropertyHeaderGap::Line,
        };
        boundary.before = before;
        boundary.annotation = if promoted {
            self.emitted_head_annotation(comments)
        } else {
            None
        };
        // Bound packets retain their source geometry even when the colon moves.
        let prefix_start = leading
            .first()
            .map_or(boundary.value_start, |comment| comment.span.start);
        let after_colon = operator_line
            .last()
            .map_or(colon.end, |comment| comment.span.end);
        let moved_gap = |end| {
            let before = self.line_breaks(end, colon.start);
            let after = self.line_breaks(colon.end, prefix_start);
            match before.max(after) {
                0 => LineConstraint::SameLine,
                count => LineConstraint::NewLine(count),
            }
        };
        let moved_join = moved
            .last()
            .map_or(LineConstraint::SameLine, |last| moved_gap(last.span.end));
        boundary.value = PropertyValueHead {
            operator_line,
            operator_line_start,
            leading,
            moved_join: CommentGap::Source(moved_join),
            separator: if after_colon < colon.start && colon.end <= prefix_start {
                // The moved colon occupied this source gap. Its line is not an
                // empty line in the packet's final exit boundary.
                moved_gap(after_colon)
            } else if operator_line.is_empty() {
                self.line_constraint(after_colon, prefix_start)
            } else {
                self.source_line_constraint(after_colon, prefix_start)
            },
            layout: PropertyHeadLayout::required(line_after_colon),
        };
        boundary.line_before_colon = line_before_colon;
        Ok(boundary)
    }

    fn property_operator_line_count(&self, comments: &[Comment], start: u32) -> usize {
        let mut previous = start;
        for (index, comment) in comments.iter().enumerate() {
            if self.line_breaks(previous, comment.span.start) != 0 {
                return index;
            }
            if comment.kind == CommentKind::Line {
                return index + 1;
            }
            previous = comment.span.end;
        }
        0
    }

    fn property_packet(
        &self,
        comments: &'ast [Comment],
        start: u32,
        end: u32,
    ) -> PropertyPacket<'ast> {
        let mut header_count = None;
        let mut header_breaks = 0;
        let mut leading_breaks = 0;
        let mut internal_line = false;
        let mut grouped_layout = PropertyHeadLayout::Inline;
        let mut previous: Option<Comment> = None;
        for (index, &comment) in comments.iter().enumerate() {
            let edge = previous.map(|previous| {
                self.prepare_leading_comment_gap(
                    previous.span,
                    previous.kind,
                    comment.span.start,
                    false,
                )
            });
            let breaks = edge.as_ref().map_or_else(
                || self.line_breaks(start, comment.span.start),
                |edge| edge.source_breaks,
            );
            if index == 0 {
                leading_breaks = breaks;
                if breaks != 0 {
                    header_count = Some(0);
                }
            } else if header_count.is_none() && breaks != 0 {
                header_count = Some(index);
                header_breaks = breaks;
                leading_breaks = breaks;
            } else if header_count.is_some()
                && let Some(edge) = edge
            {
                internal_line |= breaks != 0;
                grouped_layout = grouped_layout.max(PropertyHeadLayout::from_gap(edge.gap));
            }
            previous = Some(comment);
        }
        let exit = previous.map(|previous| {
            self.prepare_leading_comment_gap(previous.span, previous.kind, end, false)
        });
        let trailing_breaks = exit
            .as_ref()
            .map_or_else(|| self.line_breaks(start, end), |edge| edge.source_breaks);
        let header_count = header_count.unwrap_or_else(|| {
            if trailing_breaks != 0 {
                header_breaks = trailing_breaks;
                comments.len()
            } else {
                0
            }
        });
        let (header, retained) = comments.split_at(header_count);
        if !retained.is_empty()
            && let Some(exit) = exit
        {
            grouped_layout = grouped_layout.max(PropertyHeadLayout::from_gap(exit.gap));
        }
        PropertyPacket {
            header,
            retained,
            header_breaks,
            leading_breaks,
            trailing_breaks,
            internal_line,
            grouped_layout,
        }
    }

    fn prepare_ordinary_property_packets(
        &self,
        boundary: &mut ObjectPropertyBoundary<'ast>,
        before: PropertyPacket<'ast>,
        after: PropertyPacket<'ast>,
    ) {
        let moved = !before.retained.is_empty() && before.leading_breaks != 0;
        // A now precedes B, so its exit at the old colon replaces B's
        // operator-leading edge. A removed header supplies neither edge.
        let moved_join = match before.trailing_breaks {
            0 if before
                .retained
                .last()
                .is_some_and(|comment| comment.kind == CommentKind::Line) =>
            {
                CommentGap::LineComment
            }
            0 => CommentGap::Source(LineConstraint::SameLine),
            count => CommentGap::Source(LineConstraint::NewLine(count)),
        };
        let source_start = !moved && after.header.is_empty();
        let leading_layout = if after.retained.is_empty() {
            PropertyHeadLayout::Inline
        } else {
            after.grouped_layout.max(PropertyHeadLayout::required(
                source_start && after.leading_breaks != 0,
            ))
        };
        let header_end = after
            .header
            .last()
            .map(|comment| (comment, after.header_breaks))
            .or_else(|| {
                before
                    .header
                    .last()
                    .map(|comment| (comment, before.header_breaks))
            });
        let gap = match header_end {
            Some((_, breaks)) if breaks > 1 => PropertyHeaderGap::EmptyLine,
            Some((comment, _)) if comment.kind == CommentKind::Line => PropertyHeaderGap::Line,
            _ => PropertyHeaderGap::Breakable,
        };
        boundary.header = PropertyHeader {
            before: before.header,
            after: after.header,
            gap,
        };
        boundary.before = if moved {
            PropertyBeforeColon::Value(before.retained)
        } else {
            PropertyBeforeColon::Key(before.retained)
        };
        boundary.annotation = None;
        let prefix_start = after
            .retained
            .first()
            .map_or(boundary.value_start, |comment| comment.span.start);
        boundary.value = PropertyValueHead {
            operator_line: &[],
            operator_line_start: boundary.colon.end,
            leading: after.retained,
            moved_join,
            separator: self.line_constraint(boundary.colon.end, prefix_start),
            // Placement follows the complete packet's owned edges; a fresh
            // start cannot inherit B's old operator-leading source gap.
            layout: leading_layout.max(PropertyHeadLayout::required(
                moved && (before.internal_line || moved_join.requires_line()),
            )),
        };
        boundary.line_before_colon = false;
    }

    fn format_property_header(
        &self,
        header: &PropertyHeader<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_comment_run(header.before, CommentRunLayout::Source, writer)?;
        if let (Some(before), Some(after)) = (header.before.last(), header.after.first()) {
            self.comment_gap_after(*before, after.span.start, writer);
        }
        self.format_comment_run(header.after, CommentRunLayout::Source, writer)?;
        match header.gap {
            PropertyHeaderGap::Breakable => writer.line(),
            PropertyHeaderGap::Line => writer.hard_line(),
            PropertyHeaderGap::EmptyLine => {
                writer.hard_line();
                writer.hard_line();
            }
        }
        Ok(())
    }

    pub(in crate::formatter) fn property_suppression(
        &self,
        key_leading: Option<Span>,
        before: &[Comment],
        after: &[Comment],
        colon: Span,
        value_start: u32,
    ) -> PropertySuppression {
        let mut suppression = PropertySuppression {
            key: ContentMode::Formatted,
            value: ContentMode::Formatted,
            enclosing: ContentMode::Formatted,
        };
        if let Some(span) = key_leading {
            let leading = self.source_comments_in_range(span);
            if self
                .suppression_positions(leading, span.end)
                .any(|position| matches!(position, SuppressionPosition::EndOfLine))
            {
                suppression.enclosing = ContentMode::Verbatim;
            }
        }
        for position in self.suppression_positions(before, colon.start) {
            match position {
                SuppressionPosition::OwnLine => suppression.value = ContentMode::Verbatim,
                SuppressionPosition::EndOfLine => suppression.enclosing = ContentMode::Verbatim,
                SuppressionPosition::Inline => suppression.key = ContentMode::Verbatim,
            }
        }
        for position in self.suppression_positions(after, value_start) {
            match position {
                SuppressionPosition::EndOfLine => suppression.enclosing = ContentMode::Verbatim,
                SuppressionPosition::OwnLine | SuppressionPosition::Inline => {
                    suppression.value = ContentMode::Verbatim;
                }
            }
        }
        suppression
    }

    fn format_object_key(
        &mut self,
        property: ObjectProperty,
        key_end: u32,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let computed = property
            .computed(self.ast)
            .then_some(Span::new(property.span(self.ast).start, key_end));
        self.format_property_key(
            property.key(self.ast),
            computed,
            mode,
            PropertyKeyContext::Ordinary,
            quoting,
            writer,
        )
    }
}
