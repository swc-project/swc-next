//! Enum declarations retain real member names, initializer expressions and comma owners.

use swc_next_ecma_ast::{
    BindingIdentifier, CommentKind, Expr, GetSpan, PropertyKey, Span, SubRange, TsEnumBody,
    TsEnumDeclaration, TsEnumMember, TsEnumMemberName, TsEnumMemberNameData,
};

use super::Formatter;
use super::declarations::AmbientDeclarationHead;
use crate::formatter::bindings::{InitializerLayout, InitializerLeft, PreparedInitializer};
use crate::formatter::comments::{CommentBoundary, CommentRunLayout, ExpressionTail};
use crate::formatter::expressions::assignment::RhsLayout;
use crate::formatter::expressions::objects::{PropertyKeyContext, PropertyKeyQuoting};
use crate::formatter::expressions::{ExpressionContext, ExpressionPosition};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::lists::{
    DelimitedClose, FollowingItem, ItemBoundary, ListLayout, PreparedItem, TrailingCommaPolicy,
};
use crate::formatter::literals::StringContext;
use crate::formatter::suppression::ContentMode;
use crate::formatter::types::TypeGap;
use crate::{FormatError, TrailingCommas, document::Writer};

enum EnumPrefix<'ast> {
    Name(CommentBoundary<'ast>),
    Source {
        ambient: Option<AmbientDeclarationHead<'ast>>,
        modifier: Option<TypeGap<'ast>>,
        name: TypeGap<'ast>,
    },
}

struct EnumHead<'ast> {
    declare: bool,
    constant: bool,
    name: BindingIdentifier,
    name_mode: ContentMode,
    prefix: EnumPrefix<'ast>,
    body: TsEnumBody,
    body_prefix: TypeGap<'ast>,
    body_mode: ContentMode,
}

struct EnumMemberKey {
    name: TsEnumMemberName,
    computed: Option<Span>,
    span: Span,
}

struct EnumMember {
    node: TsEnumMember,
    key: EnumMemberKey,
    span: Span,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_enum(
        &mut self,
        node: TsEnumDeclaration,
        ambient: Option<AmbientDeclarationHead<'ast>>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if node.declare(self.ast) && ambient.is_none() {
            return Err(self.unsupported("ambient enum declaration keyword", node));
        }
        let head = self.prepare_enum_head(node, ambient)?;
        match head.prefix {
            EnumPrefix::Name(boundary) => {
                if head.declare {
                    writer.text("declare");
                    writer.space();
                }
                if head.constant {
                    writer.text("const");
                    writer.space();
                }
                writer.text("enum");
                self.format_type_gap(TypeGap::Formatted(boundary), FlatSeparator::Space, writer)?;
            }
            EnumPrefix::Source {
                ambient,
                modifier,
                name,
            } => {
                if let Some(ambient) = ambient {
                    self.format_ambient_declaration_prefix(&ambient, writer)?;
                }
                if let Some(modifier) = modifier {
                    writer.text("const");
                    self.format_type_gap(modifier, FlatSeparator::Space, writer)?;
                }
                writer.text("enum");
                self.format_type_gap(name, FlatSeparator::Space, writer)?;
            }
        }
        if head.name_mode == ContentMode::Verbatim {
            self.format_verbatim(head.name.span(self.ast), writer)?;
        } else {
            writer.text(self.ast.get_utf8(head.name.name(self.ast)));
        }
        self.format_type_gap(head.body_prefix, FlatSeparator::Space, writer)?;
        if head.body_mode == ContentMode::Verbatim {
            self.format_remaining_verbatim(head.body.span(self.ast), writer)
        } else {
            self.format_enum_body(head.body, writer)
        }
    }

    fn prepare_enum_head(
        &self,
        node: TsEnumDeclaration,
        ambient: Option<AmbientDeclarationHead<'ast>>,
    ) -> Result<EnumHead<'ast>, FormatError> {
        let ast = self.ast;
        let name = node.id(ast);
        let name_span = name.span(ast);
        let declare = node.declare(ast);
        let constant = node.is_const(ast);
        let keyword = ambient.as_ref().map(|head| head.keyword);
        let start = keyword.map_or(node.span(ast).start, |keyword| keyword.span.start);
        let (modifier, enum_end) = if constant {
            let const_end = start + "const".len() as u32;
            let search = Span::new(const_end, name_span.start);
            let enum_start = self
                .find_source_token(search, "enum")
                .ok_or_else(|| self.unsupported("const enum keyword boundary", node))?;
            (
                Some(Span::new(const_end, enum_start)),
                enum_start + "enum".len() as u32,
            )
        } else {
            (None, start + "enum".len() as u32)
        };
        let prefix_start = if declare {
            node.span(ast).start + "declare".len() as u32
        } else {
            modifier.map_or(enum_end, |span| span.start)
        };
        let prefix_span = Span::new(prefix_start, name_span.start);
        let prefix_comments = self.source_comments_in_range(prefix_span);
        let name_mode = if keyword.is_some_and(|keyword| keyword.suppresses_name(name)) {
            ContentMode::Verbatim
        } else {
            self.content_mode(prefix_comments)
        };
        let binding = self.comment_binding(prefix_comments, prefix_span, Some(name_span));
        let prefix = if binding.allows_relocation(Some(name_span)) {
            EnumPrefix::Name(self.prepare_comment_boundary(
                prefix_comments,
                prefix_start,
                name_span.start,
            ))
        } else {
            let name_prefix = Span::new(enum_end, name_span.start);
            EnumPrefix::Source {
                ambient,
                modifier: modifier.map(|span| {
                    let mode = self.source_content_mode(span);
                    self.prepare_type_gap(span, mode == ContentMode::Verbatim)
                }),
                name: self.prepare_type_gap(
                    name_prefix,
                    self.source_content_mode(name_prefix) == ContentMode::Verbatim,
                ),
            }
        };
        let body = node.body(ast);
        let body_span = Span::new(name_span.end, body.span(ast).start);
        let body_mode = self.source_content_mode(body_span);
        Ok(EnumHead {
            declare,
            constant,
            name,
            name_mode,
            prefix,
            body,
            body_prefix: self.prepare_type_gap(body_span, body_mode == ContentMode::Verbatim),
            body_mode,
        })
    }

    fn format_enum_body(
        &mut self,
        body: TsEnumBody,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = body.span(ast);
        let content = Span::new(span.start + 1, span.end - 1);
        let quoting = self.property_key_quoting(|| {
            body.members(ast).iter().any(|id| {
                let member = ast.get_node_in_sub_range(id);
                let TsEnumMemberNameData::StringLiteral(literal) =
                    ast.ts_enum_member_name_data(member.id(ast))
                else {
                    return false;
                };
                self.property_key_requires_quotes(
                    PropertyKey::Expr(Expr::StringLiteral(literal)),
                    member.computed(ast),
                    PropertyKeyContext::Ordinary,
                )
            })
        });
        let mut remaining = body.members(ast);
        let Some(first) = remaining.first().map(|id| ast.get_node_in_sub_range(id)) else {
            if self.source_content_mode(content) == ContentMode::Verbatim {
                return self.format_remaining_verbatim(span, writer);
            }
            let comments = self.comments.between(content)?;
            let boundary = self.prepare_comment_boundary(comments, content.start, content.end);
            self.comments.claim(comments)?;
            writer.text("{");
            if !comments.is_empty() {
                let multiline = comments.len() > 1;
                writer.group(multiline, |writer| {
                    writer.indent(|writer| {
                        self.opening_line_constraint(content)
                            .write_breakable(writer, FlatSeparator::Empty);
                        self.format_comment_run(
                            comments,
                            if multiline {
                                CommentRunLayout::Lines
                            } else {
                                CommentRunLayout::Source
                            },
                            writer,
                        )
                    })?;
                    boundary
                        .line_constraint()
                        .write_breakable(writer, FlatSeparator::Empty);
                    Ok::<_, FormatError>(())
                })?;
            }
            writer.text("}");
            return Ok(());
        };
        let remaining = remaining.split_off(1);
        self.format_enum_members(content, first, remaining, quoting, writer)
    }

    fn format_enum_members(
        &mut self,
        content: Span,
        first: TsEnumMember,
        remaining: SubRange<TsEnumMember>,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let mut members = remaining.iter().map(|id| ast.get_node_in_sub_range(id));
        let mut member = self.prepare_enum_member(first, content.start)?;
        writer.group(true, |writer| {
            writer.text("{");
            let end = writer.indent(|writer| {
                self.opening_line_constraint(content).write(
                    writer,
                    FlatSeparator::Empty,
                    Writer::line,
                );
                let mut previous: Option<ItemBoundary> = None;
                loop {
                    let previous_end = previous.map_or(content.start, |boundary| boundary.end);
                    let next = members
                        .next()
                        .map(|node| self.prepare_enum_member(node, member.span.end))
                        .transpose()?;
                    if let Some(boundary) = previous {
                        let next_start = self
                            .comments
                            .in_range(Span::new(previous_end, member.span.start))
                            .first()
                            .map_or(member.span.start, |comment| comment.span.start);
                        ListLayout::Lines.separator(
                            boundary.separator,
                            self.source_separator_constraint(
                                previous_end,
                                next_start,
                                boundary.transition.as_ref(),
                            ),
                            writer,
                        );
                    }
                    let following = next
                        .as_ref()
                        .map_or(FollowingItem::End, |next| FollowingItem::Node(next.span));
                    let mut item = self.prepare_delimited_item(
                        member.span,
                        following,
                        Span::new(previous_end, content.end),
                        TrailingCommaPolicy::optional(
                            self.options.trailing_commas != TrailingCommas::None,
                        ),
                        previous.and_then(|boundary| boundary.transition),
                        writer,
                    )?;
                    if let Some(boundary) = previous {
                        item.set_leading_mode(boundary.following_mode);
                    }
                    let tail = self.format_enum_member(member, &item, quoting, writer)?;
                    previous = Some(self.finish_delimited_item_with_closing(
                        item,
                        tail,
                        DelimitedClose::Source,
                        writer,
                    )?);
                    let Some(next) = next else {
                        break;
                    };
                    member = next;
                }
                Ok::<_, FormatError>(previous.map_or(content.start, |boundary| boundary.end))
            })?;
            self.line_constraint(end, content.end).write(
                writer,
                FlatSeparator::Empty,
                Writer::line,
            );
            writer.text("}");
            Ok(())
        })
    }

    fn prepare_enum_member(
        &self,
        node: TsEnumMember,
        previous_end: u32,
    ) -> Result<EnumMember, FormatError> {
        let ast = self.ast;
        let name = node.id(ast);
        let name_span = name.span(ast);
        let computed = if node.computed(ast) {
            let prefix = Span::new(previous_end, name_span.start);
            let opening = self
                .find_source_token(prefix, "[")
                .ok_or_else(|| self.unsupported("computed enum name opening", node))?;
            let suffix = Span::new(
                name_span.end,
                node.initializer(ast)
                    .map_or(node.span(ast).end, |right| right.span(ast).start),
            );
            let closing = self
                .find_source_token(suffix, "]")
                .ok_or_else(|| self.unsupported("computed enum name closing", node))?;
            Some(Span::new(opening, closing + 1))
        } else {
            None
        };
        let key_span = computed.unwrap_or(name_span);
        Ok(EnumMember {
            node,
            key: EnumMemberKey {
                name,
                computed,
                span: key_span,
            },
            span: Span::new(key_span.start, node.span(ast).end),
        })
    }

    fn format_enum_member(
        &mut self,
        member: EnumMember,
        item: &PreparedItem,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<Option<ExpressionTail<'ast>>, FormatError> {
        let mode = item.mode;
        if mode == ContentMode::Verbatim {
            self.format_verbatim(member.span, writer)?;
            return Ok(None);
        }
        let ast = self.ast;
        let Some(right) = member.node.initializer(ast) else {
            self.format_enum_member_key(
                member.key.name,
                member.key.computed,
                mode,
                quoting,
                writer,
            )?;
            return Ok(None);
        };
        let key_end = member.key.span.end;
        let gap = Span::new(key_end, right.span(ast).start);
        let equals = self
            .declarator_initializer(gap)
            .ok_or_else(|| self.unsupported("enum initializer boundary", member.node))?;
        let position = ExpressionPosition::EnumInitializer;
        let content = self.expression_content_for_position(right, position);
        let rhs = self.assignment_rhs(right, &content).in_list_item(item);
        let initializer_context = ExpressionContext::at(position);
        let left_mode = equals.left_mode;
        let boundary = self.prepare_initializer_boundary(
            member.key.span,
            &rhs,
            equals.operator,
            equals.source,
            initializer_context,
        )?;
        let value_end = content.expression.span(ast).end;
        let rhs_layout = if !boundary.trailing.is_empty()
            && self.enum_value_has_multiline_tail(Span::new(value_end, item.suffix_end()))
        {
            // Moving the line comment to the value would split the member's
            // trailing block from its comma and change attachment on reparse.
            RhsLayout::Fluid
        } else if boundary.own_line || boundary.operator_line_has_suffix() {
            RhsLayout::BreakAfterOperator
        } else {
            RhsLayout::NeverBreakAfterOperator
        };
        self.format_initializer(
            PreparedInitializer {
                left: InitializerLeft::Enum {
                    name: member.key.name,
                    computed: member.key.computed,
                    quoting,
                },
                right,
                layout: InitializerLayout::Formatted {
                    boundary,
                    rhs_layout,
                },
                left_mode,
                context: initializer_context,
            },
            writer,
        )
    }

    /// Inspect the value's inline block packet up to its actual comma.
    fn enum_value_has_multiline_tail(&self, span: Span) -> bool {
        let mut end = span.start;
        for comment in self.source_comments_in_range(span) {
            let gap = self.source(Span::new(end, comment.span.start));
            if comment.kind != CommentKind::Block || gap.contains([',', '\r', '\n']) {
                return false;
            }
            if self.line_breaks(comment.span.start, comment.span.end) != 0 {
                return true;
            }
            end = comment.span.end;
        }
        false
    }

    pub(in crate::formatter) fn format_enum_member_key(
        &mut self,
        name: TsEnumMemberName,
        computed: Option<Span>,
        mode: ContentMode,
        quoting: PropertyKeyQuoting,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let span = computed.unwrap_or_else(|| name.span(ast));
        if mode == ContentMode::Verbatim {
            return self.format_verbatim(span, writer);
        }
        if let Some(computed) = computed {
            writer.text("[");
            self.format_module_gap(computed.start + 1, name.span(ast).start, false, writer)?;
        }
        match ast.ts_enum_member_name_data(name) {
            TsEnumMemberNameData::IdentifierName(node) => self.format_identifier_property_name(
                ast.get_utf8(node.name(ast)),
                if computed.is_some() {
                    PropertyKeyQuoting::Preserve
                } else {
                    quoting
                },
                writer,
            ),
            TsEnumMemberNameData::StringLiteral(node) => {
                if computed.is_some() {
                    self.format_string_literal(node, StringContext::Expression, writer);
                } else {
                    self.format_string_property_name(
                        node,
                        PropertyKeyContext::Ordinary,
                        quoting,
                        writer,
                    );
                }
            }
            TsEnumMemberNameData::TemplateLiteral(node) => {
                if computed.is_none() {
                    return Err(self.unsupported("noncomputed template enum member name", node));
                }
                self.format_zero_slot_template(node, writer)?;
            }
        }
        if let Some(computed) = computed {
            self.format_module_gap(name.span(ast).end, computed.end - 1, false, writer)?;
            writer.text("]");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::test_support::assert_output_after_claims;

    #[test]
    fn released_member_initializers() {
        let source = "enum Entry { Item = (\n/* note */\n/* prettier-ignore */\nread(  key  )\n) }";
        assert_output_after_claims(source, "read(  key  )");

        let retained = "enum Entry { Item = /* prettier-ignore */ (read(  key  )) }";
        assert_output_after_claims(retained, "read(  key  )");
    }

    #[test]
    fn enum_source_boundaries() {
        assert_output_after_claims(
            r"declare const /* enum */ enum /* prettier-ignore */ \u0046lags { A }",
            r"\u0046lags",
        );
        assert_output_after_claims(
            "enum Flags /* prettier-ignore */ { A  =  1 /* member */ }",
            "A  =  1",
        );
        assert_output_after_claims("enum Empty { /* note */ /* prettier-ignore */   }", "   }");
    }
}
