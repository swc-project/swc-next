//! Object literal properties and their source-ordered comment boundaries.

use swc_next_ecma_ast::{
    Comment, CommentKind, ExprData, GetSpan, ObjectExpression, ObjectProperty, ObjectPropertyKind,
    ObjectPropertyKindData, PropertyKind, Span, SubRange,
};

use super::assignment::{RhsContent, RhsLayout};
use super::parentheses::{
    ExpressionContent, OptionalJsxHeadFrame, ResolvedExpressionHead, SourceOpeningPacket,
};
use super::{ExpressionContext, ExpressionPosition, Formatter, RecordedCollection};
use crate::formatter::comments::{CommentBinding, CommentRunLayout, ExpressionTail, NodeHead};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::property_keys::{PropertyKeyContext, PropertyKeyQuoting};
use crate::formatter::suppression::{ContentMode, DelimitedFollowing, SuppressionPosition};
use crate::{FormatError, TrailingCommas, document::Writer};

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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PropertyHeadLayout {
    Inline,
    OwnLine,
}

impl PropertyHeadLayout {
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
    separator: LineConstraint,
    layout: PropertyHeadLayout,
}

enum PropertyContinuation {
    Independent(RhsLayout),
    FixedKey,
    ShortKey(RhsContent),
}

struct ObjectPropertyBoundary<'ast> {
    comments: &'ast [Comment],
    opening: Option<SourceOpeningPacket<'ast>>,
    suppression: PropertySuppression,
    before: &'ast [Comment],
    value: PropertyValueHead<'ast>,
    key_end: u32,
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

    pub(super) fn format_object(
        &mut self,
        object: ObjectExpression,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        match self.source_object(object)? {
            SourceObject::Verbatim(span) => self.format_verbatim(span, writer),
            SourceObject::Formatted(source) => {
                if self.observes_source_object_expansion() && source.expand {
                    let ((), intrinsic_lines) = writer.write_with_intrinsic_lines(|writer| {
                        writer.group(true, |writer| {
                            self.format_object_contents(source.contents, writer)
                        })
                    })?;
                    if !intrinsic_lines {
                        self.note_source_object_expansion();
                    }
                    return Ok(());
                }
                writer.group(source.expand, |writer| {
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
                writer.text("{");
                writer.indent(|writer| {
                    let first_start = first.span(ast).start;
                    let gap = Span::new(content.start, first_start);
                    let leading = self.comments.between(gap)?;
                    let spacing = FlatSeparator::space_if(self.options.bracket_spacing);
                    self.child_opening_constraint(gap).write(
                        writer,
                        FlatSeparator::Space,
                        |writer| spacing.write_breakable(writer),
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
                                .is_some_and(|source| source.preceding.is_some()));
                        let protected_gap = preserves_gap.then(|| {
                            let following = if terminal {
                                DelimitedFollowing::End
                            } else {
                                DelimitedFollowing::Node
                            };
                            self.prepare_delimited_source_gap(gap, following)
                        });
                        self.comments.claim(leading)?;
                        if !leading.is_empty() {
                            let layout = self.source_leading_layout(leading, property_span.start);
                            self.format_comment_run(leading, layout, writer)?;
                        }
                        let tail = if mode == ContentMode::Verbatim {
                            self.format_verbatim(property_span, writer)?;
                            None
                        } else {
                            match ast.object_property_kind_data(property) {
                                ObjectPropertyKindData::ObjectProperty(property) => {
                                    use crate::formatter::fragments::Boundary;
                                    let outer = self.fragment_boundary;
                                    if terminal && matches!(outer, Boundary::Interpolation(_)) {
                                        self.fragment_boundary = Boundary::Interpolation(
                                            self.trailing_object(property.value(ast)),
                                        );
                                    }
                                    let result = self.format_object_property(
                                        property,
                                        quoting,
                                        preserves_gap,
                                        writer,
                                    );
                                    self.fragment_boundary = outer;
                                    result
                                }
                                ObjectPropertyKindData::SpreadElement(spread) => {
                                    let frame = if preserves_gap {
                                        self.source_comment_frame(spread.argument(ast))
                                    } else {
                                        None
                                    };
                                    self.format_spread_element(spread, mode, frame, writer)
                                        .map(|output| output.pending)
                                }
                            }?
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
                                source
                                    .following
                                    .write_breakable(writer, FlatSeparator::Space);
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
                            let trailing_comma =
                                terminal && self.options.trailing_commas != TrailingCommas::None;
                            let write_comma = |writer: &mut Writer<'ast>| {
                                if !terminal {
                                    writer.text(",");
                                } else if trailing_comma {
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
                                writer.line();
                                if self.next_line_is_empty(source.start, source.end) {
                                    writer.hard_line();
                                }
                            } else {
                                self.comments.claim(boundary.own_line)?;
                                if let Some(first) = boundary.own_line.first() {
                                    writer.hard_line();
                                    if self
                                        .next_line_is_empty(boundary.trailing_end, first.span.start)
                                    {
                                        writer.hard_line();
                                    }
                                    self.format_comment_run(
                                        boundary.own_line,
                                        if boundary
                                            .own_line
                                            .iter()
                                            .all(|&comment| !self.has_suppression_in(comment.span))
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
                spacing.write_breakable(writer);
                writer.text("}");
                Ok(())
            }
        }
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
            // A type annotation after the comma introduces the next property.
            if self.line_breaks(inline_end, comment.span.start) != 0
                || comma.is_some_and(|pos| pos < comment.span.start)
                    && self.is_jsdoc_type_annotation(*comment)
            {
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
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let ast = self.ast;
        if property.method(ast) || property.kind(ast) != PropertyKind::Init {
            let header = self.source_method_header(
                super::super::functions::MethodOwner::Object { property },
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
        self.format_data_property(property, quoting, protected_gap, writer)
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
        let context = ExpressionContext::at(ExpressionPosition::PropertyValue)
            .with_content_mode(boundary.suppression.value)
            .with_arrow_assignment_gap(
                boundary.value.separator,
                !boundary.value.leading.is_empty(),
            );
        let binding = self.expression_head_binding(boundary.value.leading, value);
        let binding = content
            .parentheses
            .map_or(binding, |removed| binding.combine(removed.head.binding));
        let head_frame = boundary.opening.is_none()
            && self.expression_head_has_optional_jsx_frame(
                !boundary.value.leading.is_empty(),
                || content.data,
                binding,
                context,
            );
        let head_layout = boundary.value.layout;

        let continuation = if head_layout == PropertyHeadLayout::Inline {
            let data = self.source_parentheses_rhs_content(&content, context);
            self.property_value_continuation(data, boundary.suppression.value)
        } else {
            PropertyContinuation::Independent(RhsLayout::BreakAfterOperator)
        };
        let computed = property.computed(ast) && boundary.suppression.key == ContentMode::Formatted;
        writer.group(false, |writer| {
            let mut write_left = |writer: &mut Writer<'ast>| {
                self.format_object_key(
                    property,
                    boundary.key_end,
                    boundary.suppression.key,
                    quoting,
                    writer,
                )?;
                self.comments.claim(boundary.comments)?;
                self.format_comment_run(
                    boundary.before,
                    CommentRunLayout::SourceAfter(boundary.key_end),
                    writer,
                )?;
                if boundary.line_before_colon {
                    writer.hard_line();
                };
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
                    return self.format_optional_jsx_head_frame(
                        OptionalJsxHeadFrame {
                            expression: value,
                            content: Some(content),
                            head: ResolvedExpressionHead { head, binding },
                        },
                        context,
                        writer,
                        |_, _| Ok(()),
                    );
                }
                self.format_prepared_expression_with_resolved_head(
                    value,
                    content,
                    ResolvedExpressionHead { head, binding },
                    context,
                    writer,
                )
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
            before: &[],
            value: PropertyValueHead {
                operator_line: &[],
                operator_line_start: colon.end,
                leading: &[],
                separator: LineConstraint::Unconstrained,
                layout: PropertyHeadLayout::Inline,
            },
            key_end,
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
        if comments.is_empty() && release_source.is_none() {
            return Ok(boundary);
        }
        let relocatable = self.comment_binding(comments, None).allows_relocation(None);
        if let Some(release_source) = release_source
            && relocatable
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
            return Ok(boundary);
        }
        let after = &boundary.comments[count..];
        // A colon may rejoin its key before a trailing comment. Keep the
        // comments on either side in source order when doing so.
        let rejoin = before
            .first()
            .is_some_and(|c| self.line_breaks(key_end, c.span.start) == 0)
            && before.last().is_some_and(|&c| self.comment_ends_line(c))
            && !self.has_suppression_in(gap);
        let (before, after, operator_line_start) = if rejoin {
            (&[][..], boundary.comments, key_end)
        } else {
            (before, after, colon.end)
        };
        boundary.before = before;
        boundary.line_before_colon = before.last().is_some_and(|&c| self.comment_ends_line(c));
        let mut end = operator_line_start;
        let mut count = 0;
        for (i, &comment) in after.iter().enumerate() {
            if self.line_breaks(end, comment.span.start) != 0 {
                break;
            }
            end = comment.span.end;
            if self.comment_ends_line(comment) {
                count = i + 1;
                break;
            }
        }
        let (operator_line, leading) = after.split_at(count);
        let own_line = !operator_line.is_empty()
            || leading
                .first()
                .is_some_and(|c| self.layout_position_starts_line(c.span.start));
        boundary.value = PropertyValueHead {
            operator_line,
            operator_line_start,
            leading,
            separator: if let Some(last) = operator_line.last() {
                self.comment_gap_after_constraint(
                    *last,
                    leading
                        .first()
                        .map_or(boundary.value_start, |c| c.span.start),
                )
            } else {
                LineConstraint::Unconstrained
            },
            layout: PropertyHeadLayout::required(own_line),
        };
        Ok(boundary)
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
