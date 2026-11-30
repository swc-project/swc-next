//! Ambient prefixes retain the real keyword and the actual following declaration owner.

use swc_next_ecma_ast::{
    BindingIdentifier, CommentKind, Decl, DeclData, GetSpan, IdentifierName, Span,
    TsModuleDeclarationKind, TsModuleName, VariableDeclarator,
};

use super::Formatter;
use crate::formatter::comments::{CommentBinding, CommentBoundary};
use crate::formatter::line_layout::FlatSeparator;
use crate::formatter::suppression::ContentMode;
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy)]
enum DeclarationLeading {
    Name(BindingIdentifier),
    Variable(VariableDeclarator),
    ModuleName(TsModuleName),
    Global(IdentifierName),
}

impl DeclarationLeading {
    fn span(self, formatter: &Formatter<'_, '_>) -> Span {
        match self {
            Self::Name(node) => node.span(formatter.ast),
            Self::Variable(node) => node.span(formatter.ast),
            Self::ModuleName(node) => node.span(formatter.ast),
            Self::Global(node) => node.span(formatter.ast),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::formatter) struct DeclarationKeyword {
    pub(in crate::formatter) span: Span,
    incoming: Option<DeclarationLeading>,
    name_prefix_start: u32,
}

impl DeclarationKeyword {
    pub(super) fn for_name(span: Span, name: BindingIdentifier, mode: ContentMode) -> Self {
        Self {
            span,
            name_prefix_start: span.end,
            incoming: (mode == ContentMode::Verbatim).then_some(DeclarationLeading::Name(name)),
        }
    }

    pub(in crate::formatter) fn name_prefix_start(self) -> u32 {
        self.name_prefix_start
    }

    pub(in crate::formatter) fn suppresses_name(self, name: BindingIdentifier) -> bool {
        matches!(self.incoming, Some(DeclarationLeading::Name(owner)) if owner == name)
    }

    pub(in crate::formatter) fn suppresses_module_name(self, node: TsModuleName) -> bool {
        matches!(self.incoming, Some(DeclarationLeading::ModuleName(owner)) if owner == node)
    }

    pub(in crate::formatter) fn suppresses_global(self, node: IdentifierName) -> bool {
        matches!(self.incoming, Some(DeclarationLeading::Global(owner)) if owner == node)
    }

    pub(in crate::formatter) fn suppresses_variable(self, node: VariableDeclarator) -> bool {
        matches!(self.incoming, Some(DeclarationLeading::Variable(owner)) if owner == node)
    }
}

enum DeclarationPrefix<'ast> {
    Name,
    Source(Span),
    Formatted(CommentBoundary<'ast>),
}

pub(super) struct AmbientDeclarationHead<'ast> {
    pub(super) keyword: DeclarationKeyword,
    prefix: DeclarationPrefix<'ast>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(in crate::formatter) fn prepare_declaration_type_tail(
        &self,
        declaration: Span,
        content: Span,
    ) -> Option<CommentBoundary<'ast>> {
        let end = self
            .statement_source_terminator(declaration)
            .map_or(declaration.end, |terminator| terminator.start());
        let comments = self.source_comments_in_range(Span::new(content.end, end));
        let last = comments.last()?;
        if self.line_breaks(content.end, last.span.start) != 0
            || !comments
                .iter()
                .all(|comment| comment.kind == CommentKind::Block)
            || !matches!(
                self.comment_binding(comments, declaration, Some(content)),
                CommentBinding::Unbound
            )
        {
            return None;
        }
        Some(self.prepare_comment_boundary(comments, content.end, end))
    }

    pub(in crate::formatter) fn format_declaration_type_tail(
        &mut self,
        trailing: &CommentBoundary<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        self.format_comment_boundary(&trailing.pending(&self.comments), writer)?;
        Ok(trailing.end())
    }

    pub(super) fn prepare_ambient_declaration_keyword(
        &self,
        declaration: Decl,
    ) -> Result<AmbientDeclarationHead<'ast>, FormatError> {
        let (keyword, following) = match self.ast.decl_data(declaration) {
            DeclData::TsEnumDeclaration(node) => (
                if node.is_const(self.ast) {
                    "const"
                } else {
                    "enum"
                },
                DeclarationLeading::Name(node.id(self.ast)),
            ),

            DeclData::TsFunction(node) => {
                if node.r#async(self.ast) {
                    return Err(self.unsupported("async ambient function", node));
                }
                let Some(name) = node.id(self.ast) else {
                    return Err(self.unsupported("anonymous ambient function", node));
                };
                ("function", DeclarationLeading::Name(name))
            }
            DeclData::TsTypeAliasDeclaration(node) => {
                ("type", DeclarationLeading::Name(node.id(self.ast)))
            }
            DeclData::TsInterfaceDeclaration(node) => {
                ("interface", DeclarationLeading::Name(node.id(self.ast)))
            }
            DeclData::VariableDeclaration(node) => {
                let Some(first) = node.declarators(self.ast).first() else {
                    return Err(self.unsupported("empty ambient variable declaration", declaration));
                };
                (
                    node.kind(self.ast).as_str(),
                    DeclarationLeading::Variable(self.ast.get_node_in_sub_range(first)),
                )
            }
            DeclData::TsModuleDeclaration(node) => (
                match node.kind(self.ast) {
                    TsModuleDeclarationKind::Namespace => "namespace",
                    TsModuleDeclarationKind::Module => "module",
                },
                DeclarationLeading::ModuleName(node.id(self.ast)),
            ),
            DeclData::TsGlobalDeclaration(node) => {
                ("global", DeclarationLeading::Global(node.id(self.ast)))
            }
            _ => return Err(self.unsupported("ambient declaration prefix", declaration)),
        };
        let start = declaration.span(self.ast).start + "declare".len() as u32;
        let following_span = following.span(self);
        let search_end = if matches!(following, DeclarationLeading::Global(_)) {
            following_span.end
        } else {
            following_span.start
        };
        let gap = Span::new(start, search_end);
        let comments = self.source_comments_in_range(gap);
        let keyword_start = self
            .find_token(gap, comments, keyword)
            .ok_or_else(|| self.unsupported("ambient declaration keyword", declaration))?;
        let prefix_span = Span::new(start, keyword_start);
        let prefix_comments =
            &comments[..comments.partition_point(|comment| comment.span.end <= keyword_start)];
        let suppressed = self.content_mode(prefix_comments) == ContentMode::Verbatim;
        let keyword_end = keyword_start + keyword.len() as u32;
        let head_span = Span::new(start, following_span.start);
        let name_prefix = !prefix_comments.is_empty()
            && !matches!(following, DeclarationLeading::Global(_))
            && self
                .comment_binding(comments, head_span, None)
                .allows_relocation(None);
        let prefix = if name_prefix {
            DeclarationPrefix::Name
        } else if suppressed {
            DeclarationPrefix::Source(prefix_span)
        } else {
            DeclarationPrefix::Formatted(self.prepare_comment_boundary(
                prefix_comments,
                start,
                keyword_start,
            ))
        };
        Ok(AmbientDeclarationHead {
            keyword: DeclarationKeyword {
                span: Span::new(keyword_start, keyword_end),
                name_prefix_start: if name_prefix { start } else { keyword_end },
                incoming: suppressed.then_some(following),
            },
            prefix,
        })
    }

    pub(super) fn format_ambient_declaration_prefix(
        &mut self,
        head: &AmbientDeclarationHead<'ast>,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        writer.text("declare");
        match &head.prefix {
            DeclarationPrefix::Name => {
                writer.space();
                Ok(())
            }
            DeclarationPrefix::Source(span) => self.format_remaining_verbatim(*span, writer),
            DeclarationPrefix::Formatted(boundary) => {
                let boundary = boundary.pending(&self.comments);
                self.format_comment_boundary(&boundary, writer)?;
                boundary
                    .line_constraint()
                    .write(writer, FlatSeparator::Space, Writer::space);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_first_statement};
    use swc_next_ecma_ast::StmtData;

    #[test]
    fn ambient_keyword_ownership() {
        let source = "declare /* const */ /* prettier-ignore */ const name: T;";
        with_first_statement(source, |formatter, stmt| {
            let ast = formatter.ast;
            let StmtData::Declaration(decl) = ast.stmt_data(stmt) else {
                panic!()
            };
            let DeclData::VariableDeclaration(var) = ast.decl_data(decl) else {
                panic!()
            };
            let binding = ast.get_node_in_sub_range(var.declarators(ast).first().unwrap());
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let head = f.prepare_ambient_declaration_keyword(decl).unwrap();
                assert_eq!(
                    head.keyword.span.start as usize,
                    source.rfind("const").unwrap()
                );
                assert!(head.keyword.suppresses_variable(binding));
            }
        });
        assert_output_after_claims(
            r"declare /* prettier-ignore */ const \u006eame: T;",
            r"\u006eame",
        );
        assert_output_after_claims("declare /* note */ global {}", "global");
    }

    #[test]
    fn declaration_result_boundaries() {
        let source = "declare function read(): T /* first */ /* last */;";
        with_first_statement(source, |formatter, stmt| {
            let ast = formatter.ast;
            let StmtData::Declaration(decl) = ast.stmt_data(stmt) else {
                panic!()
            };
            let DeclData::TsFunction(node) = ast.decl_data(decl) else {
                panic!()
            };
            let result = node
                .return_type(ast)
                .unwrap()
                .type_annotation(ast)
                .span(ast);
            let comments = ast.comments();
            for claimed in 0..=comments.len() {
                let mut f = Formatter::new(ast, formatter.options, formatter.allocator);
                f.comments.claim(&comments[..claimed]).unwrap();
                let tail = f
                    .prepare_declaration_type_tail(node.span(ast), result)
                    .unwrap();
                assert_eq!(tail.end(), comments.last().unwrap().span.end);
            }
        });
        assert_output_after_claims(source, "read(): T");
        assert_output_after_claims("type Item = T /* first */ /* last */;", "Item = T");
        assert_output_after_claims(
            "declare function read( /* note */ /* prettier-ignore */  ): N . Type;",
            "N . Type",
        );
    }
}
