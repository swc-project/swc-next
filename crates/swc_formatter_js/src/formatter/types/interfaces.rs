//! Interface heads keep their declaration, heritage, body and incoming member owners.

use swc_next_ecma_ast::{
    BindingIdentifier, CommentKind, GetSpan, Span, SubRange, TsInterfaceBody,
    TsInterfaceDeclaration, TsInterfaceHeritage, TsTypeElement, TsTypeParameterDeclaration,
};

use super::generics::TypeParameterContext;
use super::members::{IncomingTypeMember, TypeMemberBodyIncoming, TypeMemberBodyKind};
use super::{Formatter, TypeGap};
use crate::formatter::comments::{CommentBinding, CommentBoundary, CommentGap};
use crate::formatter::heritage::{HeritageItem, HeritageLayout, HeritageOwners, HeritagePrefix};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::statements::DeclarationKeyword;
use crate::formatter::suppression::{ContentMode, SuppressionPosition};
use crate::{FormatError, document::Writer};

struct InterfaceParameters<'ast> {
    node: TsTypeParameterDeclaration,
    mode: ContentMode,
    prefix: TypeGap<'ast>,
}

struct InterfaceHead<'ast> {
    name: BindingIdentifier,
    name_mode: ContentMode,
    prefix: TypeGap<'ast>,
    parameters: Option<InterfaceParameters<'ast>>,
    heritage: Option<InterfaceHeritageList<'ast>>,
    body: TsInterfaceBody,
    body_mode: ContentMode,
    incoming: Option<IncomingTypeMember>,
    body_prefix: InterfaceBodyPrefix<'ast>,
}

enum InterfaceBodyPrefix<'ast> {
    Source(Span),
    Comments {
        boundary: CommentBoundary<'ast>,
        following: CommentGap,
    },
}

struct InterfaceHeritageList<'ast> {
    first: TsInterfaceHeritage,
    remaining: SubRange<TsInterfaceHeritage>,
    end: u32,
    frame: InterfaceHeritageFrame<'ast>,
}

enum InterfaceHeritageFrame<'ast> {
    Formatted {
        prefix: HeritagePrefix<'ast>,
        first_mode: ContentMode,
        layout: HeritageLayout,
    },
    Source(Span),
}

#[derive(Clone, Copy)]
enum InterfaceBodyOwner {
    Member(TsTypeElement),
    Body,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn format_interface(
        &mut self,
        node: TsInterfaceDeclaration,
        keyword: Option<DeclarationKeyword>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let head = self.prepare_interface(node, keyword)?;
        let InterfaceHead {
            name,
            name_mode,
            prefix,
            parameters,
            heritage,
            body,
            body_mode,
            incoming,
            body_prefix,
        } = head;
        let grouped = heritage.as_ref().is_some_and(|heritage| {
            matches!(
                heritage.frame,
                InterfaceHeritageFrame::Formatted { layout, .. } if layout.grouped()
            )
        });
        writer.text("interface");
        let write_head = |formatter: &mut Self, writer: &mut Writer<'ast>| {
            formatter.format_type_gap(prefix, FlatSeparator::Space, writer)?;
            if name_mode == ContentMode::Verbatim {
                formatter.format_verbatim(name.span(formatter.ast), writer)?;
            } else {
                writer.text(formatter.ast.get_utf8(name.name(formatter.ast)));
            }
            if let Some(parameters) = parameters {
                formatter.format_type_gap(parameters.prefix, FlatSeparator::Empty, writer)?;
                formatter.format_type_parameters(
                    parameters.node,
                    TypeParameterContext::TypeDeclaration,
                    parameters.mode,
                    writer,
                )?;
            }
            if let Some(heritage) = heritage {
                if grouped {
                    writer
                        .indent(|writer| formatter.format_interface_heritage(heritage, writer))?;
                } else {
                    formatter.format_interface_heritage(heritage, writer)?;
                }
            }
            Ok(())
        };
        if grouped {
            writer.group(false, |writer| write_head(self, writer))?;
        } else {
            write_head(self, writer)?;
        }
        match body_prefix {
            InterfaceBodyPrefix::Source(span) => self.format_remaining_verbatim(span, writer)?,
            InterfaceBodyPrefix::Comments {
                boundary,
                following,
            } => {
                self.format_comment_boundary(&boundary.pending(&self.comments), writer)?;
                following
                    .constraint()
                    .write(writer, FlatSeparator::Space, Writer::space);
            }
        }
        let body_span = body.span(self.ast);
        if body_mode == ContentMode::Verbatim {
            self.format_remaining_verbatim(body_span, writer)
        } else {
            self.format_type_member_body(
                body_span,
                body.body(self.ast),
                TypeMemberBodyKind::Interface,
                TypeMemberBodyIncoming {
                    member: incoming,
                    ..TypeMemberBodyIncoming::default()
                },
                writer,
            )
        }
    }

    fn prepare_interface(
        &self,
        node: TsInterfaceDeclaration,
        keyword: Option<DeclarationKeyword>,
    ) -> Result<InterfaceHead<'ast>, FormatError> {
        let ast = self.ast;
        let name = node.id(ast);
        let name_span = name.span(ast);
        let keyword_end = keyword
            .map_or(node.span(ast).start + "interface".len() as u32, |keyword| {
                keyword.name_prefix_start()
            });
        let head_gap = Span::new(keyword_end, name_span.start);
        let comments = self.source_comments_in_range(head_gap);
        let mut name_mode = self.content_mode(comments);
        if keyword.is_some_and(|keyword| keyword.suppresses_name(name)) {
            name_mode = ContentMode::Verbatim;
        }
        let prefix = if name_mode == ContentMode::Verbatim {
            TypeGap::Source(head_gap)
        } else {
            TypeGap::Formatted(self.prepare_comment_boundary(
                comments,
                head_gap.start,
                head_gap.end,
            ))
        };
        let mut parameters = node.type_parameters(ast).map(|node| {
            let gap = Span::new(name_span.end, node.span(ast).start);
            let comments = self.source_comments_in_range(gap);
            let source =
                self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim;
            let mut mode = ContentMode::Formatted;
            if source {
                for (_, position) in self.suppressed_comment_runs(comments, gap.end) {
                    if matches!(position, SuppressionPosition::EndOfLine) {
                        name_mode = ContentMode::Verbatim;
                    } else {
                        mode = ContentMode::Verbatim;
                    }
                }
            }
            InterfaceParameters {
                node,
                mode,
                prefix: if source {
                    TypeGap::Source(gap)
                } else {
                    TypeGap::Formatted(self.prepare_comment_boundary(comments, gap.start, gap.end))
                },
            }
        });
        let head_end = parameters
            .as_ref()
            .map_or(name_span.end, |parameters| parameters.node.span(ast).end);
        let body = node.body(ast);
        let mut heritage_nodes = node.extends(ast);
        let mut end = head_end;
        let mut covered_heritage_line_end = None;
        let heritage = if let Some(first) = heritage_nodes.first() {
            let first = ast.get_node_in_sub_range(first);
            let remaining = heritage_nodes.split_off(1);
            end = remaining.last().map_or(first.span(ast).end, |last| {
                ast.get_node_in_sub_range(last).span(ast).end
            });
            let gap = Span::new(head_end, first.span(ast).start);
            let comments = self.source_comments_in_range(gap);
            let keyword = self
                .find_token(gap, comments, "extends")
                .ok_or_else(|| FormatError::unsupported("interface extends boundary", None, gap))?;
            let keyword = Span::new(keyword, keyword + "extends".len() as u32);
            let prepared = self.prepare_heritage_prefix(
                gap,
                keyword,
                comments,
                || {
                    let preceding = parameters
                        .as_ref()
                        .map_or(name_span, |parameters| parameters.node.span(ast));
                    HeritageOwners {
                        inline_before: preceding,
                        line_preceding: preceding,
                        line_decorator: None,
                    }
                },
                first.span(ast),
            );
            if !matches!(prepared.preceding, CommentBinding::Unbound) {
                if let Some(parameters) = &mut parameters {
                    parameters.mode = ContentMode::Verbatim;
                } else {
                    name_mode = ContentMode::Verbatim;
                }
            }
            let layout = if !remaining.is_empty() {
                HeritageLayout::Multiple
            } else if prepared.prefix.has_comments
                || first.type_arguments(ast).is_none()
                    && self.heritage_expression_is_member(first.expression(ast))
            {
                HeritageLayout::Single
            } else {
                HeritageLayout::Inline
            };
            let mut list = InterfaceHeritageList {
                first,
                remaining,
                end,
                frame: InterfaceHeritageFrame::Formatted {
                    prefix: prepared.prefix.with_comments_after_keyword(),
                    first_mode: prepared.first_mode,
                    layout,
                },
            };
            let after_keyword = Span::new(keyword.end, gap.end);
            if self.has_line_directive_in(after_keyword)
                && let Some(line) = self.lint_line_at(first.span(ast).start)
            {
                // Keep the packet after `extends` with the items starting on
                // its covered line. The final such item still owns its comma.
                let mut covered = remaining;
                let count = covered
                    .iter()
                    .take_while(|&id| ast.get_node_in_sub_range(id).span(ast).start < line.end)
                    .count();
                list.remaining = covered.split_off(count);
                list.first = covered
                    .last()
                    .map_or(first, |id| ast.get_node_in_sub_range(id));
                list.frame =
                    InterfaceHeritageFrame::Source(Span::new(head_end, list.first.span(ast).start));
                covered_heritage_line_end = Some(line.end);
            }
            Some(list)
        } else {
            None
        };
        let body_gap = Span::new(end, body.span(ast).start);
        let comments = self.source_comments_in_range(body_gap);
        // The body opener must stay outside the covered line when the heritage
        // list ends on it.
        let body_starts_after_covered_heritage = covered_heritage_line_end
            .is_some_and(|line_end| body_gap.start <= line_end && line_end < body_gap.end);
        let body_gap_is_bound = body_starts_after_covered_heritage
            || self.has_line_directive_in(body_gap) && self.lint_line_at(end - 1).is_some();
        let source = self.has_suppression && self.content_mode(comments) == ContentMode::Verbatim;
        let mut body_mode = ContentMode::Formatted;
        let mut incoming = None;
        if source {
            let mut selected = None;
            for (_, position) in self.suppressed_comment_runs(comments, body_gap.end) {
                if matches!(position, SuppressionPosition::Inline) {
                    body_mode = ContentMode::Verbatim;
                } else {
                    let owner = *selected.get_or_insert_with(|| {
                        body.body(ast)
                            .first()
                            .map_or(InterfaceBodyOwner::Body, |first| {
                                InterfaceBodyOwner::Member(ast.get_node_in_sub_range(first))
                            })
                    });
                    match owner {
                        InterfaceBodyOwner::Member(node) => {
                            incoming = Some(IncomingTypeMember {
                                node,
                                mode: ContentMode::Verbatim,
                            });
                        }
                        InterfaceBodyOwner::Body => body_mode = ContentMode::Verbatim,
                    }
                }
            }
        }
        // The interface header owns comments before the opener, including
        // an own-line block comment immediately before the body.
        let body_prefix = if source || body_gap_is_bound {
            InterfaceBodyPrefix::Source(body_gap)
        } else {
            let boundary = self.prepare_comment_boundary(comments, body_gap.start, body_gap.end);
            let following = if let Some(last) = comments.last()
                && last.kind == CommentKind::Block
                && self.layout_position_starts_line(last.span.start)
            {
                self.prepare_leading_comment_gap(last.span, last.kind, body_gap.end, false)
                    .gap
            } else {
                boundary.gap()
            };
            InterfaceBodyPrefix::Comments {
                boundary,
                following,
            }
        };
        Ok(InterfaceHead {
            name,
            name_mode,
            prefix,
            parameters,
            heritage,
            body,
            body_mode,
            incoming,
            body_prefix,
        })
    }

    fn format_interface_heritage(
        &mut self,
        list: InterfaceHeritageList<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let ast = self.ast;
        let items = std::iter::once(list.first)
            .chain(
                list.remaining
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id)),
            )
            .map(|node| HeritageItem {
                span: node.span(ast),
                expression: node.expression(ast),
                arguments: node.type_arguments(ast),
            });
        match list.frame {
            InterfaceHeritageFrame::Formatted {
                prefix,
                first_mode,
                layout,
            } => self.format_heritage_clause(
                prefix,
                "extends",
                layout,
                writer,
                |formatter, writer| {
                    formatter.format_heritage_items(items, first_mode, list.end, writer)
                },
            ),
            InterfaceHeritageFrame::Source(span) => {
                self.format_remaining_verbatim(span, writer)?;
                writer.indent(|writer| {
                    writer.group(!list.remaining.is_empty(), |writer| {
                        self.format_heritage_items(items, ContentMode::Verbatim, list.end, writer)
                    })
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::formatter::test_support::assert_output_after_claims;

    #[test]
    fn interface_ownership() {
        assert_output_after_claims(
            r"interface /* prettier-ignore */ \u004eame {}",
            r"\u004eame",
        );
        assert_output_after_claims(
            "interface Name /* prettier-ignore */ <T  extends  N . Type> {}",
            "T  extends  N . Type",
        );
        assert_output_after_claims(
            "interface Name /* fake extends */ extends /* prettier-ignore */ N . Base {}",
            "N . Base",
        );
        assert_output_after_claims(
            "interface Name /* prettier-ignore */ { /* member */ name   : N . T }",
            "name   : N . T",
        );
    }
}
