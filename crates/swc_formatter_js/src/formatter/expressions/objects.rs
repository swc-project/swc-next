//! Object literal properties and their source-ordered comment boundaries.

use crate::formatter::comments::CommentRoles;
use swc_next_ecma_ast::{
    Comment, CommentKind, Expr, ExprData, GetSpan, ObjectExpression, ObjectProperty,
    ObjectPropertyKind, ObjectPropertyKindData, PropertyKey, PropertyKeyData, PropertyKind, Span,
    StringLiteral, SubRange,
};

use super::assignment::RhsLayout;
use super::parentheses::{
    EmittedHeadAnnotation, ExpressionContent, OptionalJsxHeadFrame, PreparedGeneratedEnclosure,
    ResolvedExpressionHead, SourceOpeningPacket,
};
use super::{ExpressionContext, ExpressionPosition, Formatter, OperandIndent};
use crate::formatter::comments::{
    CommentBinding, CommentGap, CommentRunLayout, ExpressionTail, NodeHead,
};
use crate::formatter::diagnostics::{FlatSeparator, LineConstraint};

use crate::formatter::literals::StringContext;
use crate::formatter::source::{is_source_horizontal_whitespace, is_source_whitespace};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{
    FormatError, QuoteProperties, QuoteStyle, TrailingCommas,
    document::{BodyOpening, Fragment, Writer},
};

/// A whole key group resolves `consistent` once before formatting any member.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(in crate::formatter) enum PropertyKeyQuoting {
    AsNeeded,
    Preserve,
    Quote,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum ConstructorKeyGrammar {
    Equivalent,
    DistinctClassification,
    DistinctDiagnostics,
}

#[derive(Clone, Copy)]
pub(in crate::formatter) enum PropertyKeyContext {
    Ordinary,
    ObjectMethod,
    FunctionValueBinding,
    ClassField,
    ModuleAttribute,
    TypeProperty,
    TypeMethod,
    ClassMethod(ConstructorKeyGrammar),
}

/// The real brackets and their borrowed leading packet form one source frame.
pub(in crate::formatter) struct ComputedKeySource<'ast> {
    pub(in crate::formatter) span: Span,
    pub(in crate::formatter) leading: &'ast [Comment],
}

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

#[derive(Clone, Copy)]
pub(super) struct RecordedObject<'ast> {
    pub(super) normal: Fragment<'ast>,
    pub(super) forced: Option<Fragment<'ast>>,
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

struct PreparedComputedKey<'ast> {
    transparent: bool,
    indent_inner: bool,
    inner: Fragment<'ast>,
    opening: LineConstraint,
    closing: LineConstraint,
}

impl<'ast> PreparedComputedKey<'ast> {
    fn write(self, writer: &mut Writer<'ast>) {
        if !self.transparent {
            // Keep comment packets inside their delimiter scope so their source
            // attachment remains stable when the formatted key is parsed again.
            writer.group(false, |writer| {
                writer.text("[");
                writer.indent(|writer| {
                    self.opening
                        .write(writer, FlatSeparator::Empty, Writer::soft_line);
                    writer.write_fragment(self.inner);
                });
                self.closing
                    .write(writer, FlatSeparator::Empty, Writer::soft_line);
                writer.text("]");
            });
        } else {
            writer.text("[");
            self.opening.write(writer, FlatSeparator::Empty, |_| {});
            if self.indent_inner {
                writer.indent(|writer| writer.write_fragment(self.inner));
            } else {
                writer.write_fragment(self.inner);
            }
            self.closing.write(writer, FlatSeparator::Empty, |_| {});
            writer.text("]");
        }
    }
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
            self.line_breaks(object.span(ast).start + 1, property.span(ast).start) != 0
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
                if self.source_object_layout.observing && source.expand {
                    let ((), intrinsic_lines) = writer.write_with_intrinsic_lines(|writer| {
                        opening.group(writer, true.into(), None, |writer| {
                            self.format_object_contents(source.contents, writer)
                        })
                    })?;
                    if !intrinsic_lines {
                        self.source_object_layout.generation += 1;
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
        let quoting = self.property_key_quoting(|| {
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
            let comments = self.comments.between(content)?;
            if self.content_mode(comments) == ContentMode::Verbatim {
                return Ok(SourceObject::Verbatim(span));
            }
            let comments = self.comments.take(comments.len());
            return Ok(SourceObject::Formatted(FormattedObject {
                expand: false,
                contents: ObjectContents::Empty { content, comments },
            }));
        };
        let remaining = remaining.split_off(1);
        let expand = self.object_body_expands(object);
        Ok(SourceObject::Formatted(FormattedObject {
            expand,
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
    ) -> Result<RecordedObject<'ast>, FormatError> {
        match self.source_object(object)? {
            SourceObject::Verbatim(span) => {
                let (normal, ()) =
                    writer.record_with_value(|writer| self.format_verbatim(span, writer))?;
                Ok(RecordedObject {
                    normal,
                    forced: None,
                })
            }
            SourceObject::Formatted(FormattedObject { expand, contents }) => {
                let (content, ()) = writer
                    .record_with_value(|writer| self.format_object_contents(contents, writer))?;
                if self.source_object_layout.observing && expand && !content.has_intrinsic_lines() {
                    self.source_object_layout.generation += 1;
                }
                let normal = writer.group_fragment(expand, content);
                let forced = if normal.preferred_breaks() {
                    None
                } else {
                    Some(writer.group_fragment(true, content))
                };
                Ok(RecordedObject { normal, forced })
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
                if !comments.is_empty() {
                    writer.indent(|writer| {
                        self.opening_line_constraint(content).write(
                            writer,
                            FlatSeparator::Empty,
                            Writer::soft_line,
                        );
                        let layout = if self.diagnostic_range_is_sensitive(content) {
                            CommentRunLayout::Source
                        } else {
                            CommentRunLayout::Lines
                        };
                        self.format_comment_run(comments, layout, writer)
                    })?;
                    let end = comments
                        .last()
                        .map_or(content.start, |comment| comment.span.end);
                    self.line_constraint(end, content.end).write(
                        writer,
                        FlatSeparator::Empty,
                        Writer::soft_line,
                    );
                    if comments
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line)
                    {
                        writer.break_parent();
                    }
                } else {
                    self.opening_line_constraint(content).write(
                        writer,
                        FlatSeparator::Empty,
                        |_| {},
                    );
                }
                writer.text("}");
                Ok(())
            }
            ObjectContents::Properties {
                content,
                quoting,
                first,
                remaining,
            } => {
                writer.text("{");
                let end = writer.indent(|writer| {
                    let first_start = first.span(ast).start;
                    let gap = Span::new(content.start, first_start);
                    let leading = self.comments.between(gap)?;
                    let opening = self
                        .lint_opening_constraint(content.start, first_start)
                        .unwrap_or_else(|| self.opening_line_constraint(content));
                    opening.write(
                        writer,
                        if self.options.bracket_spacing {
                            FlatSeparator::Space
                        } else {
                            FlatSeparator::Empty
                        },
                        |writer| self.object_brace_line(writer),
                    );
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
                        let boundary = self.object_boundary(gap, terminal);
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
                        let preserves_gap = !terminal
                            && (suppression
                                .as_ref()
                                .is_some_and(|source| source.preceding.is_some())
                                || self.diagnostic_range_is_sensitive(gap));
                        let protected_gap = preserves_gap.then(|| {
                            let mut source =
                                self.prepare_delimited_source_gap(gap, DelimitedFollowing::Node);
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
                            match ast.object_property_kind_data(property) {
                                ObjectPropertyKindData::ObjectProperty(property) => self
                                    .format_object_property(
                                        property,
                                        quoting,
                                        preserves_gap,
                                        writer,
                                    )?,
                                ObjectPropertyKindData::SpreadElement(spread) => {
                                    let frame = if preserves_gap {
                                        self.source_comment_frame(spread.argument(ast))
                                    } else {
                                        None
                                    };
                                    self.format_spread_element(spread, mode, frame, writer)?
                                }
                            }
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
                            source
                                .following
                                .write(writer, FlatSeparator::Space, Writer::line);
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
                            let trailing_comma =
                                self.options.trailing_commas != TrailingCommas::None;
                            let covered_close = terminal
                                && self
                                    .lint_closing_constraint(property_span.end, content.end)
                                    .is_some();
                            let source_comma =
                                covered_close && self.find_source_token(gap, ",").is_some();
                            let write_comma = |writer: &mut Writer<'ast>| {
                                if !terminal || source_comma {
                                    writer.text(",");
                                } else if !covered_close && trailing_comma {
                                    writer.if_break(",");
                                }
                            };
                            if comma_before_tail {
                                write_comma(writer);
                            }
                            let adjacency = self.format_expression_tail_adjacency(tail, writer)?;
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
                                constraint.write(writer, FlatSeparator::Space, Writer::line);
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
                self.lint_closing_constraint(end, content.end)
                    .unwrap_or_else(|| self.line_constraint(end, content.end))
                    .write(
                        writer,
                        if self.options.bracket_spacing {
                            FlatSeparator::Space
                        } else {
                            FlatSeparator::Empty
                        },
                        |writer| self.object_brace_line(writer),
                    );
                writer.text("}");
                Ok(())
            }
        }
    }

    fn object_boundary(&self, span: Span, terminal: bool) -> ObjectBoundary<'ast> {
        let comments = self.comments.in_range(span);
        let comma = self.find_token(span, comments, ",");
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

    fn object_brace_line(&self, writer: &mut Writer<'ast>) {
        if self.options.bracket_spacing {
            writer.line();
        } else {
            writer.soft_line();
        }
    }

    fn format_object_property(
        &mut self,
        property: ObjectProperty,
        quoting: PropertyKeyQuoting,
        protected_gap: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        if property.method(ast) || property.kind(ast) != PropertyKind::Init {
            let header = self.source_method_header(
                super::super::functions::MethodOwner::Object(property),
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
        let prefix_start = boundary
            .value
            .leading
            .first()
            .map_or(boundary.value_start, |comment| comment.span.start);
        writer.group(false, |writer| {
            let clean_width = {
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
                if head_layout == PropertyHeadLayout::OwnLine {
                    write_left(writer)?;
                    None
                } else {
                    writer.write_with_clean_text_width(write_left)?
                }
            };
            // A break is useful only when the key overlaps its indented value by three columns.
            let overlap = usize::from(self.options.indent_width.value()) + 3;
            let has_short_key = clean_width.is_some_and(|width| width < overlap);
            let layout = if diagnostic_head_breaks || head_layout != PropertyHeadLayout::Inline {
                RhsLayout::BreakAfterOperator
            } else {
                let data = self.property_rhs_content(&content, boundary.suppression.value);
                let layout = self.property_rhs_layout(data, prefix_start, has_short_key);
                if matches!(layout, RhsLayout::Fluid)
                    && clean_width.is_some()
                    && matches!(
                        data,
                        ExprData::BooleanLiteral(_)
                            | ExprData::NumericLiteral(_)
                            | ExprData::TemplateLiteral(_)
                            | ExprData::TaggedTemplateExpression(_)
                            | ExprData::Class(_)
                    )
                {
                    RhsLayout::NeverBreakAfterOperator
                } else {
                    layout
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
                        boundary.value.moved_join.write(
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
                        None,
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
            .map_or(value_start, |comment| comment.span.start);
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
        self.format_property_key(property.key(self.ast), computed, mode, quoting, writer)
    }

    pub(in crate::formatter) fn format_string_property_name(
        &self,
        literal: StringLiteral,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) {
        if let Some(content) = self.unquoted_string_key(literal, context, quoting) {
            writer.text(content);
        } else {
            self.format_string_literal(literal, StringContext::Expression, writer);
        }
    }

    pub(in crate::formatter) fn unquoted_string_key(
        &self,
        literal: swc_next_ecma_ast::StringLiteral,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
    ) -> Option<&'ast str> {
        if quoting != PropertyKeyQuoting::AsNeeded {
            return None;
        }
        self.unquoted_string_key_content(literal, context)
    }

    fn unquoted_string_key_content(
        &self,
        literal: StringLiteral,
        context: PropertyKeyContext,
    ) -> Option<&'ast str> {
        if matches!(context, PropertyKeyContext::FunctionValueBinding)
            || matches!(context, PropertyKeyContext::ClassField) && self.ast.lang().is_typescript()
            || self.property_key_quoting_context(
                PropertyKey::Expr(Expr::StringLiteral(literal)),
                false,
                context,
                PropertyKeyQuoting::AsNeeded,
            ) == PropertyKeyQuoting::Preserve
        {
            return None;
        }
        let content = self.string_literal_raw_content(literal);
        if matches!(context, PropertyKeyContext::TypeMethod) && content == "new" {
            return None;
        }
        (crate::formatter::es5_identifier::is_es5_identifier_name(content)
            || !matches!(context, PropertyKeyContext::ModuleAttribute)
                && !self.ast.lang().is_typescript()
                && numeric_property_name(content))
        .then_some(content)
    }

    pub(in crate::formatter) fn property_key_identifier(
        &self,
        key: PropertyKey,
        context: PropertyKeyContext,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
    ) -> Option<&'ast str> {
        match self.ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(identifier)
                if quoting != PropertyKeyQuoting::Quote || mode == ContentMode::Verbatim =>
            {
                Some(self.ast.get_utf8(identifier.name(self.ast)))
            }
            PropertyKeyData::Expr(expression) if mode == ContentMode::Formatted => {
                if let ExprData::StringLiteral(literal) = self.ast.expr_data(expression) {
                    self.unquoted_string_key(literal, context, quoting)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(in crate::formatter) fn unquoted_key_mode(
        &self,
        key: PropertyKey,
        computed: Option<Span>,
        context: PropertyKeyContext,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
    ) -> ContentMode {
        if computed.is_some() || mode == ContentMode::Formatted {
            return mode;
        }
        if let PropertyKeyData::Expr(expression) = self.ast.property_key_data(key)
            && let ExprData::StringLiteral(literal) = self.ast.expr_data(expression)
            && self
                .unquoted_string_key(literal, context, quoting)
                .is_some()
        {
            return ContentMode::Formatted;
        }
        mode
    }

    pub(in crate::formatter) fn property_key_quoting(
        &self,
        requires_quotes: impl FnOnce() -> bool,
    ) -> PropertyKeyQuoting {
        match self.options.quote_properties {
            QuoteProperties::AsNeeded => PropertyKeyQuoting::AsNeeded,
            QuoteProperties::Preserve => PropertyKeyQuoting::Preserve,
            QuoteProperties::Consistent if requires_quotes() => PropertyKeyQuoting::Quote,
            QuoteProperties::Consistent => PropertyKeyQuoting::AsNeeded,
        }
    }

    pub(in crate::formatter) fn property_key_requires_quotes(
        &self,
        key: PropertyKey,
        computed: bool,
        context: PropertyKeyContext,
    ) -> bool {
        !computed
            && matches!(self.ast.property_key_data(key), PropertyKeyData::Expr(expression)
                if matches!(self.ast.expr_data(expression), ExprData::StringLiteral(literal)
                    if self.unquoted_string_key_content(literal, context).is_none()))
    }

    pub(in crate::formatter) fn format_identifier_property_name(
        &self,
        name: &'ast str,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) {
        if quoting == PropertyKeyQuoting::Quote {
            let quote = match self.options.quote_style {
                QuoteStyle::Double => "\"",
                QuoteStyle::Single => "'",
            };
            writer.text(quote);
            writer.text(name);
            writer.text(quote);
        } else {
            writer.text(name);
        }
    }

    pub(in crate::formatter) fn property_key_quoting_context(
        &self,
        key: PropertyKey,
        computed: bool,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
    ) -> PropertyKeyQuoting {
        if !self.ast.lang().is_typescript()
            || computed
            || !matches!(
                context,
                PropertyKeyContext::ClassMethod(
                    ConstructorKeyGrammar::DistinctClassification
                        | ConstructorKeyGrammar::DistinctDiagnostics
                )
            )
        {
            return quoting;
        }
        let constructor = match self.ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(identifier) => {
                self.ast.get_utf8(identifier.name(self.ast)) == "constructor"
            }
            PropertyKeyData::Expr(expression) => {
                if let ExprData::StringLiteral(literal) = self.ast.expr_data(expression) {
                    self.string_literal_raw_content(literal) == "constructor"
                } else {
                    false
                }
            }
        };
        // Generics/optional markers change TS constructor classification; accessor
        // and generator names also have identifier-only constructor diagnostics.
        if constructor {
            PropertyKeyQuoting::Preserve
        } else {
            quoting
        }
    }

    pub(in crate::formatter) fn format_property_key(
        &mut self,
        key: PropertyKey,
        computed: Option<Span>,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_property_key_context(
            key,
            computed,
            mode,
            PropertyKeyContext::Ordinary,
            quoting,
            writer,
        )
    }

    pub(in crate::formatter) fn format_property_key_context(
        &mut self,
        key: PropertyKey,
        computed: Option<Span>,
        mode: ContentMode,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        self.format_property_key_context_with_leading(
            key,
            computed.map(|span| ComputedKeySource { span, leading: &[] }),
            mode,
            context,
            quoting,
            writer,
        )
    }

    pub(in crate::formatter) fn format_property_key_context_with_leading(
        &mut self,
        key: PropertyKey,
        computed: Option<ComputedKeySource<'ast>>,
        mode: ContentMode,
        context: PropertyKeyContext,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let key_span = key.span(ast);
        if let Some(ComputedKeySource {
            span: computed,
            leading,
        }) = computed
        {
            let PropertyKeyData::Expr(expression) = ast.property_key_data(key) else {
                return Err(self.unsupported("computed object key", key));
            };
            self.prepare_computed_property_key(
                expression, computed, leading, mode, context, writer,
            )?
            .write(writer);
            return Ok(());
        }
        if mode == ContentMode::Verbatim {
            return self.format_remaining_verbatim(key_span, writer);
        }
        match ast.property_key_data(key) {
            PropertyKeyData::IdentifierName(identifier) => {
                self.format_identifier_property_name(
                    ast.get_utf8(identifier.name(ast)),
                    quoting,
                    writer,
                );
            }
            PropertyKeyData::Expr(expression) => match ast.expr_data(expression) {
                ExprData::StringLiteral(literal) => {
                    self.format_string_property_name(literal, context, quoting, writer);
                }
                ExprData::NumericLiteral(literal)
                    if quoting == PropertyKeyQuoting::Quote && !ast.lang().is_typescript() =>
                {
                    let text = self.numeric_literal_text(literal);
                    if numeric_property_name(&text) {
                        let quote = match self.options.quote_style {
                            QuoteStyle::Double => "\"",
                            QuoteStyle::Single => "'",
                        };
                        writer.text(quote);
                        writer.text(text);
                        writer.text(quote);
                    } else {
                        writer.text(text);
                    }
                }
                ExprData::NumericLiteral(literal) => self.format_numeric_literal(literal, writer),
                ExprData::BigIntLiteral(literal) => self.format_bigint_literal(literal, writer),
                ExprData::PrivateIdentifier(identifier) => {
                    writer.text("#");
                    writer.text(ast.get_utf8(identifier.name(ast)));
                }
                _ => return Err(self.unsupported("object property key", key)),
            },
        }
        Ok(())
    }

    fn prepare_computed_property_key(
        &mut self,
        expression: Expr,
        computed: Span,
        prefix: &'ast [Comment],
        mode: ContentMode,
        context: PropertyKeyContext,
        writer: &mut Writer<'ast>,
    ) -> Result<PreparedComputedKey<'ast>, FormatError> {
        let key_span = expression.span(self.ast);
        let closing = computed.end - 1;
        let content = Span::new(computed.start + 1, closing);
        let leading_start = prefix
            .first()
            .map_or(content.start, |comment| comment.span.start);
        let comments = self.comments.in_range(Span::new(leading_start, closing));
        let has_comments = !comments.is_empty();
        let expression_content = self.expression_content(expression);
        let child_span = expression_content.expression.span(self.ast);
        let function_owns_comments = matches!(
            expression_content.data,
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        ) && comments
            .first()
            .is_some_and(|comment| child_span.start <= comment.span.start)
            && comments
                .last()
                .is_some_and(|comment| comment.span.end <= child_span.end);
        let opening_constraint = self.opening_line_constraint(content);
        let closing_constraint = if self.has_suppression {
            let comments = self.comments.in_range(Span::new(key_span.end, closing));
            if self.content_mode(comments) == ContentMode::Verbatim {
                comments
                    .last()
                    .map(|comment| self.source_line_constraint(comment.span.end, closing))
            } else {
                None
            }
        } else {
            None
        };
        // A function owns comments within its own span; other packets select
        // the bracket frame before child width decisions.
        let transparent = !has_comments
            || (mode == ContentMode::Formatted
                && opening_constraint == LineConstraint::Unconstrained
                && !self.diagnostic_range_is_sensitive(computed)
                && (function_owns_comments
                    || (comments.iter().all(|comment| {
                        comment.kind == CommentKind::Block
                            && self.line_breaks(comment.span.start, comment.span.end) == 0
                            && (!self.layout_line_starts_line(comment.span.start)
                                || child_span.start <= comment.span.start
                                    && comment.span.end <= child_span.end)
                            && self.comment_roles(*comment).is_empty()
                            && !self.comment_is_jsdoc_binding(*comment)
                            && self.comment_directive(*comment).is_none()
                    }) && self
                        .comment_binding(comments, content, None)
                        .allows_relocation(None))));
        let method = matches!(
            context,
            PropertyKeyContext::ObjectMethod
                | PropertyKeyContext::TypeMethod
                | PropertyKeyContext::ClassMethod(_)
        );
        let position = match context {
            PropertyKeyContext::TypeProperty => ExpressionPosition::TypePropertyKey,
            _ => ExpressionPosition::Nested,
        };
        let (inner, (tail_constraint, indent_inner)) = writer.record_with_value(|writer| {
            let leading = self
                .comments
                .between(Span::new(leading_start, key_span.start))?;
            let content = expression_content;
            let indent_inner = transparent
                && matches!(context, PropertyKeyContext::TypeProperty)
                && matches!(
                    content.data,
                    ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
                );
            let binding = self.expression_head_binding(leading, expression);
            let binding = content
                .parentheses
                .map_or(binding, |removed| binding.combine(removed.head.binding));
            let mode = if mode == ContentMode::Verbatim {
                mode
            } else {
                self.content_mode(leading)
            };
            let operand_indent = if mode == ContentMode::Formatted
                && (matches!(content.data, ExprData::ConditionalExpression(_))
                    || (transparent
                        && !method
                        && matches!(
                            content.data,
                            ExprData::BinaryExpression(_) | ExprData::LogicalExpression(_)
                        ))) {
                OperandIndent::Parent
            } else {
                OperandIndent::Expression
            };
            let leading = self.comments.take(leading.len());
            let tail = self.format_prepared_expression_with_resolved_head(
                expression,
                content,
                ResolvedExpressionHead {
                    head: NodeHead {
                        comments: leading,
                        content_start: key_span.start,
                        layout: CommentRunLayout::GroupedLeading(key_span.start),
                        gap_end: None,
                    },
                    binding,
                },
                ExpressionContext::at(position)
                    .with_operand_indent(operand_indent)
                    .with_content_mode(mode),
                writer,
            )?;
            let tail = self.capture_expression_tail(Span::new(key_span.end, closing), tail)?;
            let tail_constraint = self.line_constraint_after_comments(
                tail.as_ref().map_or(&[], |tail| tail.comments),
                key_span.end,
                closing,
            );
            self.format_expression_tail(tail, writer)?;
            Ok::<_, FormatError>((tail_constraint, indent_inner))
        })?;
        let closing_constraint = closing_constraint.unwrap_or(tail_constraint);
        Ok(PreparedComputedKey {
            transparent,
            indent_inner,
            inner,
            opening: opening_constraint,
            closing: closing_constraint,
        })
    }
}

fn numeric_property_name(content: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let (integer, fraction) = content
        .split_once('.')
        .map_or((content, None), |(integer, fraction)| {
            (integer, Some(fraction))
        });
    if !digits(integer) || fraction.is_some_and(|fraction| !digits(fraction)) {
        return false;
    }
    // Numeric keys must round-trip through ECMAScript's number-to-string conversion.
    content
        .parse::<f64>()
        .is_ok_and(|number| zmij_ecma::Buffer::new().format(number) == content)
}
