//! Static module declarations, their typed names, and source-owned header gaps.

use swc_next_ecma_ast::{
    BindingIdentifier, Comment, CommentKind, Decl, DeclData, ExportAllDeclaration,
    ExportDefaultDeclaration, ExportDefaultDeclarationKindData, ExportNamedDeclaration,
    ExportSpecifier, Expr, GetSpan, ImportAttribute, ImportDeclaration, ImportDeclarationSpecifier,
    ImportDeclarationSpecifierData, ImportOrExportKind, ImportPhase, ModuleExportName,
    ModuleExportNameData, PropertyKey, Span, StringLiteral, SubRange,
};

use super::{Formatter, PrintedStatement, StatementBoundary, StatementPunctuation};
use crate::formatter::bindings::InitializerLayout;
use crate::formatter::comments::{CommentRunLayout, InputPlacement, NodeHead};
use crate::formatter::decorators::{DecoratorLayout, DecoratorPrefix};
use crate::formatter::expressions::assignment::AssignmentBoundary;
use crate::formatter::expressions::{ExpressionContext, ExpressionPosition};
use crate::formatter::line_layout::{FlatSeparator, LineConstraint};
use crate::formatter::lists::{
    DelimitedClose, FollowingItem, ListLayout, ListPosition, TrailingCommaPolicy,
};
use crate::formatter::literals::StringContext;
use crate::formatter::property_keys::{PropertyKeyContext, PropertyKeyQuoting};
use crate::formatter::suppression::{ContentMode, DelimitedSuppression};
use crate::{FormatError, TrailingCommas, document::Writer};

#[derive(Clone, Copy)]
pub(super) enum DeclarationOwner {
    Statement(Decl),
    Export(Decl),
}

impl DeclarationOwner {
    fn declaration(self) -> Decl {
        match self {
            Self::Statement(declaration) | Self::Export(declaration) => declaration,
        }
    }
}

#[derive(Clone, Copy)]
enum ModuleName {
    Export(ModuleExportName),
    Binding(BindingIdentifier),
}

impl ModuleName {
    fn span(self, formatter: &Formatter<'_, '_>) -> Span {
        match self {
            Self::Export(name) => name.span(formatter.ast),
            Self::Binding(name) => name.span(formatter.ast),
        }
    }
}

#[derive(Clone, Copy)]
enum ModuleItem {
    Import(ImportDeclarationSpecifier),
    Export(ExportSpecifier),
    Attribute(ImportAttribute),
}

impl ModuleItem {
    fn span(self, formatter: &Formatter<'_, '_>) -> Span {
        match self {
            Self::Import(node) => node.span(formatter.ast),
            Self::Export(node) => node.span(formatter.ast),
            Self::Attribute(node) => node.span(formatter.ast),
        }
    }
}

struct NameModes {
    left: ContentMode,
    right: ContentMode,
    enclosing: ContentMode,
}

enum ModuleItemContent<'ast> {
    Name(ModuleName),
    Alias {
        left: Option<ModuleName>,
        right: ModuleName,
        operator: Span,
        modes: NameModes,
    },
    Attribute {
        quoting: PropertyKeyQuoting,
        key: ModuleExportName,
        value: StringLiteral,
        colon: Span,
        modes: NameModes,
        boundary: Option<AssignmentBoundary<'ast>>,
    },
}

struct ModuleNamePrefix<'ast> {
    is_type: bool,
    span: Span,
    keyword_end: u32,
    comments: &'ast [Comment],
    source: ModulePrefixSource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModulePrefixSource {
    Formatted,
    Name,
    Item,
}

struct PreparedModuleItem<'ast> {
    content: ModuleItemContent<'ast>,
    prefix: Option<ModuleNamePrefix<'ast>>,
}

struct ModuleList<'ast> {
    key_quoting: PropertyKeyQuoting,
    span: Span,
    comments: &'ast [Comment],
    layout: ModuleListLayout,
    kind: ModuleListKind,
    terminal: Option<DelimitedSuppression>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModuleListLayout {
    Inline,
    Breakable,
    Expanded,
}

impl ModuleListLayout {
    fn write<'ast>(
        self,
        opening: LineConstraint,
        spaced: bool,
        writer: &mut Writer<'ast>,
        items: impl FnOnce(&mut Writer<'ast>) -> Result<LineConstraint, FormatError>,
    ) -> Result<(), FormatError> {
        let flat = FlatSeparator::space_if(spaced);
        let edge = |constraint: LineConstraint, writer: &mut Writer<'ast>| {
            constraint.write(writer, flat, |writer| match (self, spaced) {
                (Self::Inline, true) => writer.space(),
                (Self::Inline, false) => {}
                (_, true) => writer.line(),
                (_, false) => writer.soft_line(),
            });
        };
        let braces = |writer: &mut Writer<'ast>| {
            writer.text("{");
            let closing = writer.indent(|writer| {
                edge(opening, writer);
                items(writer)
            })?;
            edge(closing, writer);
            writer.text("}");
            Ok(())
        };
        match self {
            Self::Inline => braces(writer),
            Self::Breakable | Self::Expanded => writer.group(self == Self::Expanded, braces),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModuleListKind {
    SourceSpecifiers,
    LocalSpecifiers,
    Attributes,
}

enum ModuleSourcePrefix<'a, 'ast> {
    SideEffect(u32),
    Empty(u32),
    Standalone(Span),
    Braced {
        keyword_end: u32,
        list: &'a ModuleList<'ast>,
        last: Option<Span>,
    },
    Star(Span),
}

struct ModuleAttributes<'ast> {
    keyword: Span,
    list: ModuleList<'ast>,
    mode: ContentMode,
}

struct ModuleSource<'ast> {
    literal: StringLiteral,
    from: Option<Span>,
    mode: ContentMode,
    preceding: ContentMode,
    specifier_tail: Option<DelimitedSuppression>,
    attributes: Option<ModuleAttributes<'ast>>,
    empty_header: Option<Span>,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_declaration(
        &mut self,
        owner: DeclarationOwner,
        mode: ContentMode,
        punctuation: StatementPunctuation,
        declaration_source: super::ContinuationBoundary,
        punctuation_destination: super::PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let declaration = owner.declaration();
        let data = self.ast.decl_data(declaration);
        if mode == ContentMode::Verbatim {
            let span = declaration.span(self.ast);
            let content = self.verbatim_declaration_content(declaration, None);
            let mut printed = self.format_verbatim_statement(span, content, punctuation, writer)?;
            if matches!(
                data,
                DeclData::TsFunction(_)
                    | DeclData::TsTypeAliasDeclaration(_)
                    | DeclData::TsModuleDeclaration(_)
                    | DeclData::TsGlobalDeclaration(_)
                    | DeclData::TsImportEqualsDeclaration(_)
                    | DeclData::TsEnumDeclaration(_)
                    | DeclData::TsInterfaceDeclaration(_)
            ) {
                printed.boundary = printed.boundary.grammar_end();
            }
            return Ok(printed);
        }
        let ambient = match data {
            DeclData::TsFunction(node) => node.declare(self.ast),
            DeclData::VariableDeclaration(node) => node.declare(self.ast),
            DeclData::TsTypeAliasDeclaration(node) => node.declare(self.ast),
            DeclData::TsInterfaceDeclaration(node) => node.declare(self.ast),
            DeclData::TsModuleDeclaration(node) => node.declare(self.ast),
            DeclData::TsGlobalDeclaration(node) => node.declare(self.ast),
            DeclData::TsEnumDeclaration(node) => node.declare(self.ast),
            _ => false,
        };
        let head = if ambient {
            Some(self.prepare_ambient_declaration_keyword(declaration)?)
        } else {
            None
        };
        if let DeclData::TsEnumDeclaration(node) = data {
            self.format_enum(node, head, writer)?;
            return Ok(StatementBoundary::SourceEnd {
                end: node.body(self.ast).span(self.ast).end,
                has_terminator: false,
            }
            .grammar_end()
            .into());
        }
        if let DeclData::TsFunction(node) = data {
            return self.format_bodyless_function(node, head, punctuation, writer);
        }
        let keyword = if let Some(head) = head {
            self.format_ambient_declaration_prefix(&head, writer)?;
            Some(head.keyword)
        } else {
            None
        };
        match data {
            DeclData::Function(function) => {
                let _scope = self.recursion_scope(function)?;
                self.format_function(function, writer)?;
                Ok(StatementBoundary::SourceEnd {
                    end: function.span(self.ast).end,
                    has_terminator: false,
                }
                .into())
            }
            DeclData::Class(class) => {
                let _scope = self.recursion_scope(class)?;
                self.format_class(class, ExpressionPosition::ExportDefault, false, writer)?;
                Ok(StatementBoundary::SourceEnd {
                    end: class.span(self.ast).end,
                    has_terminator: false,
                }
                .into())
            }
            DeclData::VariableDeclaration(variable) => {
                let output = self.format_variable_declaration(
                    variable,
                    keyword,
                    punctuation.tail_boundary(),
                    punctuation_destination,
                    writer,
                )?;
                let punctuation =
                    declaration_source
                        .after_source_tail(punctuation, self.ast, || output.source_tail);
                self.finish_statement_with_punctuation_tail(
                    output.end,
                    output.tail,
                    output.punctuation_tail,
                    punctuation,
                    writer,
                )
            }
            DeclData::TsInterfaceDeclaration(interface) => {
                self.format_interface(interface, keyword, writer)?;
                Ok(StatementBoundary::SourceEnd {
                    end: interface.span(self.ast).end,
                    has_terminator: false,
                }
                .grammar_end()
                .into())
            }
            DeclData::TsTypeAliasDeclaration(alias) => {
                let trailing = match owner {
                    DeclarationOwner::Statement(_) => self.prepare_declaration_type_tail(
                        alias.span(self.ast),
                        alias.type_annotation(self.ast).span(self.ast),
                    ),
                    DeclarationOwner::Export(_) => None,
                };
                let (end, tail) = self.format_type_alias(alias, keyword, trailing, writer)?;
                let mut printed = self.finish_statement(end, tail, punctuation, writer)?;
                printed.boundary = printed.boundary.grammar_end();
                Ok(printed)
            }
            DeclData::TsModuleDeclaration(node) => {
                let _scope = self.recursion_scope(node)?;
                self.format_namespace_declaration(node, keyword, punctuation, writer)
            }
            DeclData::TsGlobalDeclaration(node) => {
                let _scope = self.recursion_scope(node)?;
                self.format_global_declaration(node, keyword, writer)
            }
            DeclData::TsImportEqualsDeclaration(node) => {
                self.format_import_equals_declaration(node, punctuation, writer)
            }
            _ => Err(self.unsupported("declaration", declaration)),
        }
    }

    pub(super) fn format_import_declaration(
        &mut self,
        node: ImportDeclaration,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let keyword_end = span.start + 6;
        let type_only = node.import_kind(ast) == ImportOrExportKind::Type;
        let prefix = match node.phase(ast) {
            Some(ImportPhase::Source) => Some("source"),
            Some(ImportPhase::Defer) => Some("defer"),
            None => type_only.then_some("type"),
        };
        let mut specifiers = node.specifiers(ast);
        let first = specifiers.first().map(|id| ast.get_node_in_sub_range(id));
        let standalone = first.filter(|&node| {
            !matches!(
                ast.import_declaration_specifier_data(node),
                ImportDeclarationSpecifierData::ImportSpecifier(_)
            )
        });
        if standalone.is_some() {
            specifiers.remove_first();
        }
        let second = specifiers.first().map(|id| ast.get_node_in_sub_range(id));
        let namespace = second.filter(|&node| {
            matches!(
                ast.import_declaration_specifier_data(node),
                ImportDeclarationSpecifierData::ImportNamespaceSpecifier(_)
            )
        });
        if namespace.is_some() {
            specifiers.remove_first();
        }
        let first_named = specifiers.first().map(|id| ast.get_node_in_sub_range(id));
        let last = node
            .specifiers(ast)
            .last()
            .map(|id| ast.get_node_in_sub_range(id));
        let source_start = node.source(ast).span(ast).start;
        let list = if first_named.is_some() {
            Some(
                self.module_list(
                    standalone.map_or(keyword_end, |node| node.span(ast).end),
                    source_start,
                    first_named.map(|node| node.span(ast)),
                    specifiers
                        .last()
                        .map(|id| ast.get_node_in_sub_range(id).span(ast)),
                    ModuleListKind::SourceSpecifiers,
                    standalone.is_some(),
                )?,
            )
        } else if first.is_none() {
            let header = Span::new(keyword_end, source_start);
            let comments = self.comments.in_range(header);
            self.find_token(header, comments, "{")
                .map(|_| {
                    self.module_list(
                        keyword_end,
                        source_start,
                        None,
                        None,
                        ModuleListKind::SourceSpecifiers,
                        false,
                    )
                })
                .transpose()?
        } else {
            None
        };
        let source_prefix = match list.as_ref() {
            Some(list) => ModuleSourcePrefix::Braced {
                keyword_end,
                list,
                last: last.map(|node| node.span(ast)),
            },
            None => match last {
                Some(node) => ModuleSourcePrefix::Standalone(node.span(ast)),
                None if type_only => ModuleSourcePrefix::Empty(keyword_end),
                None => ModuleSourcePrefix::SideEffect(keyword_end),
            },
        };
        let source = self.prepare_module_source(
            node.source(ast),
            node.attributes(ast),
            span.end,
            source_prefix,
        )?;
        writer.text("import");
        let mut end = if let Some(prefix) = prefix {
            let head_end = match (standalone, list.as_ref()) {
                (Some(node), _) => node.span(ast).start,
                (None, Some(list)) => list.span.start,
                (None, None) => source.from.map_or(source_start, |token| token.start),
            };
            self.format_module_keyword_prefix(Span::new(keyword_end, head_end), prefix, writer)?
        } else {
            keyword_end
        };
        let mut incoming = ContentMode::Formatted;
        if let Some(node) = standalone {
            let owner = node.span(ast);
            let next = namespace.or(first_named);
            let target_end = next.map_or(
                source.from.map_or(source_start, |token| token.start),
                |node| node.span(ast).start,
            );
            let gap_mode = self.source_content_mode(Span::new(keyword_end, owner.start));
            let suppression = self.delimited_suppression(
                owner,
                target_end,
                crate::formatter::suppression::DelimitedFollowing::Node,
            );
            let mode = if gap_mode == ContentMode::Verbatim
                || suppression
                    .as_ref()
                    .is_some_and(|mode| mode.preceding.is_some())
                || next.is_none() && source.preceding == ContentMode::Verbatim
            {
                ContentMode::Verbatim
            } else {
                ContentMode::Formatted
            };
            let content =
                self.prepare_module_item(ModuleItem::Import(node), PropertyKeyQuoting::Preserve)?;
            self.format_module_gap(end, owner.start, true, writer)?;
            self.format_module_item(owner, content, mode, writer)?;
            end = owner.end;
            if let Some(next) = next {
                incoming = suppression
                    .as_ref()
                    .map_or(ContentMode::Formatted, |mode| mode.following);
                let slot_start = list
                    .as_ref()
                    .filter(|_| namespace.is_none())
                    .map_or(next.span(ast).start, |list| list.span.start);
                if suppression
                    .as_ref()
                    .is_some_and(|mode| mode.preceding.is_some())
                {
                    let packet = self.format_delimited_source_gap(
                        Span::new(end, slot_start),
                        crate::formatter::suppression::DelimitedFollowing::Node,
                        writer,
                    )?;
                    packet
                        .following
                        .write(writer, FlatSeparator::Space, Writer::space);
                } else {
                    self.format_module_comma_gap(end, slot_start, writer)?;
                }
                end = slot_start;
            }
        }
        if let Some(node) = namespace {
            let owner = node.span(ast);
            let content =
                self.prepare_module_item(ModuleItem::Import(node), PropertyKeyQuoting::Preserve)?;
            let mode = if source.preceding == ContentMode::Verbatim {
                source.preceding
            } else {
                incoming
            };
            self.format_module_item(owner, content, mode, writer)?;
            end = owner.end;
        }
        if source.empty_header.is_some() {
            writer.space();
            writer.text("{}");
        } else if let Some(mut list) = list {
            list.terminal = source.specifier_tail;
            if standalone.is_none() {
                incoming = self.source_content_mode(Span::new(keyword_end, list.span.start));
                self.format_module_gap(end, list.span.start, true, writer)?;
            }
            end = list.span.end;
            self.format_module_list(
                specifiers
                    .iter()
                    .map(|id| ModuleItem::Import(ast.get_node_in_sub_range(id)))
                    .peekable(),
                list,
                incoming,
                source.preceding,
                writer,
            )?;
        }
        let end = self.format_module_source(source, node.attributes(ast), end, writer)?;
        self.finish_statement(end, None, punctuation, writer)
    }

    pub(super) fn format_export_named(
        &mut self,
        node: ExportNamedDeclaration,
        punctuation: StatementPunctuation,
        declaration_source: super::ContinuationBoundary,
        punctuation_destination: super::PunctuationDestination,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let keyword_end = span.start + 6;
        if let Some(declaration) = node.declaration(ast) {
            let mode =
                self.source_content_mode(Span::new(keyword_end, declaration.span(ast).start));
            writer.text("export");
            self.format_module_gap(keyword_end, declaration.span(ast).start, true, writer)?;
            return self.format_declaration(
                DeclarationOwner::Export(declaration),
                mode,
                punctuation,
                declaration_source,
                punctuation_destination,
                writer,
            );
        }
        let specifiers = node.specifiers(ast);
        let first = specifiers.first().map(|id| ast.get_node_in_sub_range(id));
        let last = specifiers.last().map(|id| ast.get_node_in_sub_range(id));
        let literal = node.source(ast);
        let kind = if literal.is_some() {
            ModuleListKind::SourceSpecifiers
        } else {
            ModuleListKind::LocalSpecifiers
        };
        let mut list = self.module_list(
            keyword_end,
            literal.map_or(span.end, |node| node.span(ast).start),
            first.map(|node| node.span(ast)),
            last.map(|node| node.span(ast)),
            kind,
            false,
        )?;
        let source = literal
            .map(|literal| {
                self.prepare_module_source(
                    literal,
                    node.attributes(ast),
                    span.end,
                    ModuleSourcePrefix::Braced {
                        keyword_end,
                        list: &list,
                        last: last.map(|node| node.span(ast)),
                    },
                )
            })
            .transpose()?;
        list.terminal = source.as_ref().and_then(|source| source.specifier_tail);
        if first.is_none()
            && source.is_none()
            && self.source_content_mode(Span::new(keyword_end, list.span.end - 1))
                == ContentMode::Verbatim
        {
            self.format_verbatim(Span::new(span.start, list.span.end), writer)?;
            return self.finish_statement(list.span.end, None, punctuation, writer);
        }
        let type_only = node.export_kind(ast) == ImportOrExportKind::Type;
        let header = Span::new(keyword_end, list.span.start);
        // Suppression of the first specifier includes comments before the type keyword.
        let mode = if self.has_suppression {
            self.source_content_mode(header)
        } else {
            ContentMode::Formatted
        };
        writer.text("export");
        let head_end = if type_only {
            self.format_module_keyword_prefix(header, "type", writer)?
        } else {
            keyword_end
        };
        self.format_module_gap(head_end, list.span.start, true, writer)?;
        let mut end = list.span.end;
        self.format_module_list(
            specifiers
                .iter()
                .map(|id| ModuleItem::Export(ast.get_node_in_sub_range(id)))
                .peekable(),
            list,
            mode,
            source
                .as_ref()
                .map_or(ContentMode::Formatted, |source| source.preceding),
            writer,
        )?;
        if let Some(source) = source {
            end = self.format_module_source(source, node.attributes(ast), end, writer)?;
        }
        self.finish_statement(end, None, punctuation, writer)
    }

    pub(super) fn format_export_all(
        &mut self,
        node: ExportAllDeclaration,
        punctuation: StatementPunctuation,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let span = node.span(ast);
        let header = Span::new(span.start + 6, node.source(ast).span(ast).start);
        let comments = self.comments.in_range(header);
        let Some(star) = self.find_token(header, comments, "*") else {
            return Err(self.unsupported("export namespace boundary", node));
        };
        let namespace = node
            .exported(ast)
            .map(|name| {
                let owner = Span::new(star, name.span(ast).end);
                self.prepare_module_namespace(owner, ModuleName::Export(name))
                    .map(|content| {
                        (
                            owner,
                            PreparedModuleItem {
                                content,
                                prefix: None,
                            },
                        )
                    })
            })
            .transpose()?;
        let end = namespace.as_ref().map_or(star + 1, |(owner, _)| owner.end);
        let prefix = namespace.as_ref().map_or(
            ModuleSourcePrefix::Star(Span::new(header.start, end)),
            |(owner, _)| ModuleSourcePrefix::Standalone(*owner),
        );
        let source =
            self.prepare_module_source(node.source(ast), node.attributes(ast), span.end, prefix)?;
        let incoming = if self.has_suppression && namespace.is_some() {
            self.source_content_mode(Span::new(header.start, star))
        } else {
            ContentMode::Formatted
        };
        writer.text("export");
        let type_only = node.export_kind(ast) == ImportOrExportKind::Type;
        let head_end = if type_only {
            self.format_module_keyword_prefix(Span::new(header.start, star), "type", writer)?
        } else {
            header.start
        };
        self.format_module_gap(head_end, star, true, writer)?;
        if let Some((owner, content)) = namespace {
            let mode = if source.preceding == ContentMode::Verbatim {
                source.preceding
            } else {
                incoming
            };
            self.format_module_item(owner, content, mode, writer)?;
        } else {
            writer.text("*");
        }
        let end = self.format_module_source(source, node.attributes(ast), end, writer)?;
        self.finish_statement(end, None, punctuation, writer)
    }

    pub(super) fn format_export_default(
        &mut self,
        node: ExportDefaultDeclaration,
        punctuation: StatementPunctuation,
        source_terminator: super::ContinuationBoundary,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let declaration = node.declaration(ast);
        let span = declaration.span(ast);
        let prefix = Span::new(node.span(ast).start + 6, span.start);
        let operator = self.module_operator(prefix, "default")?;
        let mode = self.source_content_mode(prefix);
        writer.text("export");
        self.format_module_gap(prefix.start, operator.start, true, writer)?;
        writer.text("default");
        match ast.export_default_declaration_kind_data(declaration) {
            ExportDefaultDeclarationKindData::Expr(expression) => {
                let comments = self.comments.between(Span::new(operator.end, span.start))?;
                let comments = self.comments.take(comments.len());
                writer.space();
                let source = mode == ContentMode::Verbatim
                    || comments
                        .iter()
                        .any(|comment| comment.kind == CommentKind::Line);
                let output = self.format_expression_with_leading_comments_and_raw_end(
                    expression,
                    NodeHead {
                        comments,
                        content_start: span.start,
                        layout: if source {
                            CommentRunLayout::Source
                        } else {
                            CommentRunLayout::FlatLeading(span.start)
                        },
                        gap_end: source
                            .then_some(span.start)
                            .filter(|_| !comments.is_empty()),
                    },
                    ExpressionContext::at(ExpressionPosition::ExportDefault)
                        .with_content_mode(mode)
                        .with_decorated_function_call(self.decorated_function_call(expression)),
                    writer,
                )?;
                let punctuation = self.punctuation_for_expression_output(
                    punctuation,
                    source_terminator,
                    node.span(ast),
                    &output,
                );
                self.finish_statement(span.end, output.pending, punctuation, writer)
            }
            kind => {
                let declaration = match kind {
                    ExportDefaultDeclarationKindData::Function(function) => {
                        Decl::Function(function)
                    }
                    ExportDefaultDeclarationKindData::Class(class) => Decl::Class(class),
                    ExportDefaultDeclarationKindData::TsFunction(function) => {
                        Decl::TsFunction(function)
                    }
                    ExportDefaultDeclarationKindData::TsInterfaceDeclaration(interface) => {
                        Decl::TsInterfaceDeclaration(interface)
                    }
                    _ => return Err(self.unsupported("default export declaration", declaration)),
                };
                self.format_module_gap(operator.end, span.start, true, writer)?;
                self.format_declaration(
                    DeclarationOwner::Export(declaration),
                    mode,
                    punctuation,
                    super::ContinuationBoundary::End,
                    super::PunctuationDestination::Local,
                    writer,
                )
            }
        }
    }

    pub(super) fn module_source_content_end(
        &self,
        literal: StringLiteral,
        attributes: SubRange<ImportAttribute>,
        end: u32,
    ) -> u32 {
        let start = attributes.last().map_or(literal.span(self.ast).end, |id| {
            self.ast.get_node_in_sub_range(id).span(self.ast).end
        });
        let gap = Span::new(start, end);
        self.find_source_token(gap, "}")
            .map_or(literal.span(self.ast).end, |position| position + 1)
    }

    pub(super) fn module_named_content_end(&self, node: ExportNamedDeclaration) -> u32 {
        if let Some(declaration) = node.declaration(self.ast) {
            return self.declaration_content_end(declaration);
        }
        if let Some(source) = node.source(self.ast) {
            return self.module_source_content_end(
                source,
                node.attributes(self.ast),
                node.span(self.ast).end,
            );
        }
        let start = node
            .specifiers(self.ast)
            .last()
            .map_or(node.span(self.ast).start + 6, |id| {
                self.ast.get_node_in_sub_range(id).span(self.ast).end
            });
        let gap = Span::new(start, node.span(self.ast).end);
        self.find_source_token(gap, "}")
            .map_or(node.span(self.ast).end, |position| position + 1)
    }

    pub(super) fn module_operator(&self, span: Span, token: &str) -> Result<Span, FormatError> {
        let Some(start) = self.find_source_token(span, token) else {
            return Err(FormatError::unsupported(
                "module token boundary",
                None,
                span,
            ));
        };
        Ok(Span::new(start, start + token.len() as u32))
    }

    fn module_list(
        &self,
        start: u32,
        end: u32,
        first: Option<Span>,
        last: Option<Span>,
        kind: ModuleListKind,
        standalone: bool,
    ) -> Result<ModuleList<'ast>, FormatError> {
        let opening =
            self.module_operator(Span::new(start, first.map_or(end, |span| span.start)), "{")?;
        let closing = self.module_operator(
            Span::new(last.map_or(opening.end, |span| span.end), end),
            "}",
        )?;
        let span = Span::new(opening.start, closing.end);
        let comments = self.comments.in_range(span);
        let singleton = first == last;
        let named = kind != ModuleListKind::Attributes;
        Ok(ModuleList {
            key_quoting: PropertyKeyQuoting::Preserve,
            span,
            comments,
            layout: if named && singleton && !standalone {
                ModuleListLayout::Inline
            } else if !named
                && self.preserve_object_break(
                    opening.end,
                    first.map_or(closing.start, |span| span.start),
                )
            {
                ModuleListLayout::Expanded
            } else {
                ModuleListLayout::Breakable
            },
            kind,
            terminal: None,
        })
    }

    fn prepare_module_source(
        &self,
        literal: StringLiteral,
        attributes: SubRange<ImportAttribute>,
        end: u32,
        prefix: ModuleSourcePrefix<'_, 'ast>,
    ) -> Result<ModuleSource<'ast>, FormatError> {
        let ast = self.ast;
        let (preceding_end, preceding, list) = match &prefix {
            ModuleSourcePrefix::SideEffect(end) | ModuleSourcePrefix::Empty(end) => {
                (*end, None, None)
            }
            ModuleSourcePrefix::Star(header) => (header.end, None, None),
            ModuleSourcePrefix::Standalone(target) => (target.end, Some(*target), None),
            ModuleSourcePrefix::Braced { list, last, .. } => (list.span.end, *last, Some(*list)),
        };
        let source_span = literal.span(ast);
        let from = (!matches!(
            prefix,
            ModuleSourcePrefix::SideEffect(_) | ModuleSourcePrefix::Empty(_)
        ))
        .then(|| self.module_operator(Span::new(preceding_end, source_span.start), "from"))
        .transpose()?;
        let after = self.source_comments_in_range(Span::new(
            from.map_or(preceding_end, |token| token.end),
            source_span.start,
        ));
        let before = from.map_or(&[][..], |from| {
            self.comments.in_range(Span::new(preceding_end, from.start))
        });
        let mut mode = self.content_mode(after);
        let specifier_tail = match &prefix {
            ModuleSourcePrefix::Braced {
                list,
                last: Some(last),
                ..
            } => self
                .module_source_specifier_boundary(*last, Span::new(last.end, list.span.end - 1))
                .filter(|boundary| boundary.following == ContentMode::Verbatim),
            _ => None,
        };
        if specifier_tail.is_some() {
            mode = ContentMode::Verbatim;
        }
        let source_relation = match (from, preceding.filter(|_| list.is_some())) {
            (Some(from), Some(last)) => {
                self.module_source_specifier_boundary(last, Span::new(preceding_end, from.start))
            }
            _ => None,
        };
        if self.has_suppression
            && let ModuleSourcePrefix::Star(header) = &prefix
            && self.source_content_mode(*header) == ContentMode::Verbatim
        {
            mode = ContentMode::Verbatim;
        }
        let mut preceding_mode = ContentMode::Formatted;
        if let Some(from) = from {
            if preceding.is_some() && list.is_some() {
                if let Some(relation) = source_relation {
                    if relation.following == ContentMode::Verbatim {
                        mode = ContentMode::Verbatim;
                    }
                    if relation.preceding.is_some() {
                        preceding_mode = ContentMode::Verbatim;
                    }
                }
            } else {
                for position in self.suppression_positions(before, from.start) {
                    if matches!(position, InputPlacement::Leading) && list.is_none() {
                        mode = ContentMode::Verbatim;
                    } else if preceding.is_some() {
                        preceding_mode = ContentMode::Verbatim;
                    } else {
                        mode = ContentMode::Verbatim;
                    }
                }
            }
        }
        // The literal is the next target when the list has no specifier.
        // Its ignore marker still prints inside the gap where it was written.
        let empty_header = match prefix {
            ModuleSourcePrefix::Empty(start) => Some(Span::new(start, source_span.start)),
            _ => None,
        };
        let source_head = match prefix {
            ModuleSourcePrefix::Braced {
                keyword_end,
                list,
                last: None,
            } => Some(Span::new(keyword_end, list.span.end - 1)),
            _ => empty_header,
        };
        if source_head.is_some_and(|head| self.has_suppression_in(head)) {
            mode = ContentMode::Verbatim;
        }
        let first = attributes.first().map(|id| ast.get_node_in_sub_range(id));
        let last = attributes.last().map(|id| ast.get_node_in_sub_range(id));
        let header = Span::new(
            source_span.end,
            first.map_or(end, |node| node.span(ast).start),
        );
        let comments = self.source_comments_in_range(header);
        let attribute_keyword = self
            .find_token(header, comments, "with")
            .map(|start| Span::new(start, start + 4))
            .or_else(|| {
                self.find_token(header, comments, "assert")
                    .map(|start| Span::new(start, start + 6))
            });
        let mut attribute_list = attribute_keyword
            .map(|token| {
                self.module_list(
                    token.end,
                    end,
                    first.map(|node| node.span(ast)),
                    last.map(|node| node.span(ast)),
                    ModuleListKind::Attributes,
                    false,
                )
            })
            .transpose()?;
        if let Some(list) = attribute_list.as_mut() {
            list.key_quoting = self.property_group_quoting(|| {
                attributes.iter().any(|id| {
                    let attribute = ast.get_node_in_sub_range(id);
                    let key = match ast.module_export_name_data(attribute.key(ast)) {
                        ModuleExportNameData::IdentifierName(name) => {
                            PropertyKey::IdentifierName(name)
                        }
                        ModuleExportNameData::StringLiteral(literal) => {
                            PropertyKey::Expr(Expr::StringLiteral(literal))
                        }
                    };
                    self.property_key_requires_quotes(
                        key,
                        false,
                        PropertyKeyContext::ModuleAttribute,
                    )
                })
            });
        }
        if let (Some(list), Some(first)) = (attribute_list.as_mut(), first) {
            let key = first.key(ast);
            let type_key = match ast.module_export_name_data(key) {
                ModuleExportNameData::IdentifierName(name) => {
                    ast.get_utf8(name.name(ast)) == "type"
                }
                ModuleExportNameData::StringLiteral(literal) => {
                    self.string_literal_raw_content(literal) == "type"
                }
            };
            if attributes.len() == 1 && type_key && self.comments.in_range(list.span).is_empty() {
                list.layout = ModuleListLayout::Inline;
            }
        }
        if let Some(list) = attribute_list.as_ref()
            && first.is_none()
            && self.source_content_mode(Span::new(list.span.start + 1, list.span.end - 1))
                == ContentMode::Verbatim
        {
            mode = ContentMode::Verbatim;
        }
        let attributes = attribute_keyword
            .zip(attribute_list)
            .map(|(keyword, list)| {
                let head_end = if first.is_some() {
                    list.span.start
                } else {
                    list.span.end - 1
                };
                let header = Span::new(source_span.end, head_end);
                let comments = self.source_comments_in_range(header);
                let mut following_mode = ContentMode::Formatted;
                if first.is_none() {
                    if self.content_mode(comments) == ContentMode::Verbatim {
                        mode = ContentMode::Verbatim;
                    }
                } else {
                    for position in self.suppression_positions(comments, list.span.start) {
                        if matches!(position, InputPlacement::Leading) {
                            following_mode = ContentMode::Verbatim;
                        } else {
                            mode = ContentMode::Verbatim;
                        }
                    }
                }
                ModuleAttributes {
                    keyword,
                    list,
                    mode: following_mode,
                }
            });
        Ok(ModuleSource {
            literal,
            from,
            mode,
            preceding: preceding_mode,
            specifier_tail,
            attributes,
            empty_header,
        })
    }

    /// A named list's following literal remains a real comment target across its closer.
    fn module_source_specifier_boundary(
        &self,
        last: Span,
        boundary: Span,
    ) -> Option<DelimitedSuppression> {
        if !self.has_suppression {
            return None;
        }
        let comments = self.comments.in_range(boundary);
        if self.content_mode(comments) != ContentMode::Verbatim {
            return None;
        }
        let mut relation = DelimitedSuppression {
            preceding: None,
            following: ContentMode::Formatted,
        };
        for (run, position) in self.suppressed_comment_runs(comments, boundary.end) {
            for (index, &comment) in run.iter().enumerate() {
                let next = run
                    .get(index + 1)
                    .map_or(boundary.end, |comment| comment.span.start);
                let following = matches!(position, InputPlacement::Leading)
                    && !self.comment_run_ends_line(comment, next);
                if self.has_suppression_in(comment.span) {
                    if following {
                        relation.following = ContentMode::Verbatim;
                    } else {
                        relation.preceding = Some(last);
                    }
                }
            }
        }
        Some(relation)
    }

    fn format_module_source_specifier_tail(
        &mut self,
        boundary: Span,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        let comments = self.source_comments_in_range(boundary);
        let mut end = boundary.start;
        if let Some(comma) = self.find_comma(boundary, comments) {
            self.format_module_gap(end, comma, false, writer)?;
            writer.text(",");
            end = comma + 1;
        }
        let comments = self.comments.between(Span::new(end, boundary.end))?;
        self.comments.claim(comments)?;
        self.format_comment_run(comments, CommentRunLayout::SourceAfter(end), writer)?;
        Ok(comments.last().map_or(end, |comment| comment.span.end))
    }

    fn format_module_source(
        &mut self,
        source: ModuleSource<'ast>,
        attributes: SubRange<ImportAttribute>,
        preceding_end: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        let ast = self.ast;
        let literal = source.literal;
        let mut end = preceding_end;
        if let Some(header) = source.empty_header {
            let comments = self.comments.between(header)?;
            self.comments.claim(comments)?;
            writer.text(" from");
            writer.space();
            self.format_comment_run(
                comments,
                CommentRunLayout::FlatLeading(literal.span(ast).start),
                writer,
            )?;
        } else {
            if let Some(from) = source.from {
                self.format_module_gap(end, from.start, true, writer)?;
                writer.text("from");
                end = from.end;
            }
            self.format_module_gap(end, literal.span(ast).start, true, writer)?;
        }
        if source.mode == ContentMode::Verbatim {
            self.format_verbatim(literal.span(ast), writer)?;
        } else {
            self.format_string_literal(literal, StringContext::Expression, writer);
        }
        end = literal.span(ast).end;
        if let Some(attributes_source) = source.attributes {
            let ModuleAttributes {
                keyword,
                list,
                mode,
            } = attributes_source;
            self.format_module_gap(end, keyword.start, true, writer)?;
            writer.text(self.source(keyword));
            self.format_module_gap(keyword.end, list.span.start, true, writer)?;
            end = list.span.end;
            self.format_module_list(
                attributes
                    .iter()
                    .map(|id| ModuleItem::Attribute(ast.get_node_in_sub_range(id)))
                    .peekable(),
                list,
                mode,
                ContentMode::Formatted,
                writer,
            )?;
        }
        Ok(end)
    }

    fn format_module_list(
        &mut self,
        mut items: std::iter::Peekable<impl Iterator<Item = ModuleItem>>,
        list: ModuleList<'ast>,
        opening_mode: ContentMode,
        last_mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let content = Span::new(list.span.start + 1, list.span.end - 1);
        let Some(first) = items.next() else {
            writer.text("{");
            let comments = self.comments.between(content)?;
            let comments = self.comments.take(comments.len());
            if let Some(last) = comments.last() {
                writer.indent(|writer| {
                    self.format_comment_run(
                        comments,
                        CommentRunLayout::SourceAfter(content.start),
                        writer,
                    )
                })?;
                self.comment_gap_after(*last, content.end, writer);
            }
            writer.text("}");
            return Ok(());
        };
        let has_comments = !list.comments.is_empty();
        let layout = if list.layout == ModuleListLayout::Inline && has_comments {
            ModuleListLayout::Breakable
        } else {
            list.layout
        };
        let named = list.kind != ModuleListKind::Attributes;
        let trailing_comma = layout != ModuleListLayout::Inline
            && self.options.trailing_commas != TrailingCommas::None;
        let opening = if layout == ModuleListLayout::Inline {
            LineConstraint::SameLine
        } else {
            LineConstraint::Unconstrained
        };
        layout.write(opening, self.options.bracket_spacing, writer, |writer| {
            let mut current = Some((first, self.prepare_module_item(first, list.key_quoting)?));
            let mut position = ListPosition::new(content.start, opening_mode);
            while let Some((item, prepared_content)) = current {
                let next = items.next();
                let span = item.span(self);
                let following = match next {
                    Some(next) => FollowingItem::Node(next.span(self)),
                    None => list
                        .terminal
                        .map_or(FollowingItem::End, FollowingItem::ResolvedTerminal),
                };
                let mut prepared = self.prepare_delimited_item(
                    span,
                    following,
                    Span::new(position.end, content.end),
                    TrailingCommaPolicy::optional(trailing_comma),
                    position.transition,
                    writer,
                )?;
                position.apply_leading_mode(&mut prepared);
                if next.is_none() && last_mode == ContentMode::Verbatim {
                    prepared.set_leading_mode(last_mode);
                }
                if named {
                    prepared.retain_spacing_before_leading_comments();
                }
                self.format_module_item(span, prepared_content, prepared.mode, writer)?;
                if next.is_none() && list.terminal.is_some() {
                    position.end = self.format_module_source_specifier_tail(
                        Span::new(span.end, content.end),
                        writer,
                    )?;
                    break;
                }
                let closing = if next.is_some() {
                    Some(DelimitedClose::Source)
                } else if prepared.mode == ContentMode::Verbatim && {
                    let gap = Span::new(span.end, content.end);
                    self.find_source_token(gap, ",").is_none()
                } {
                    None
                } else {
                    Some(DelimitedClose::Source)
                };
                let boundary = if let Some(closing) = closing {
                    self.finish_delimited_item_with_closing(prepared, None, closing, writer)?
                } else {
                    self.finish_delimited_item(prepared, None, writer)?
                };
                position.advance(boundary);
                let next = next
                    .map(|item| {
                        self.prepare_module_item(item, list.key_quoting)
                            .map(|content| (item, content))
                    })
                    .transpose()?;
                if next.is_some() {
                    ListLayout::Lines.separator(boundary.separator, writer);
                }
                current = next;
            }
            Ok({
                if list.terminal.is_some() {
                    self.source_line_constraint(position.end, content.end)
                } else {
                    LineConstraint::Unconstrained
                }
            })
        })
    }

    fn prepare_module_item(
        &self,
        item: ModuleItem,
        quoting: PropertyKeyQuoting,
    ) -> Result<PreparedModuleItem<'ast>, FormatError> {
        let ast = self.ast;
        let content = match item {
            ModuleItem::Import(node) => match ast.import_declaration_specifier_data(node) {
                ImportDeclarationSpecifierData::ImportDefaultSpecifier(node) => Ok(
                    ModuleItemContent::Name(ModuleName::Binding(node.local(ast))),
                ),
                ImportDeclarationSpecifierData::ImportNamespaceSpecifier(node) => self
                    .prepare_module_namespace(node.span(ast), ModuleName::Binding(node.local(ast))),
                ImportDeclarationSpecifierData::ImportSpecifier(node) => {
                    return self.prepare_module_specifier(
                        node.span(ast),
                        ModuleName::Export(node.imported(ast)),
                        ModuleName::Binding(node.local(ast)),
                        node.import_kind(ast),
                    );
                }
            },
            ModuleItem::Export(node) => {
                return self.prepare_module_specifier(
                    node.span(ast),
                    ModuleName::Export(node.local(ast)),
                    ModuleName::Export(node.exported(ast)),
                    node.export_kind(ast),
                );
            }
            ModuleItem::Attribute(node) => {
                let key = node.key(ast);
                let value = node.value(ast);
                let gap = Span::new(key.span(ast).end, value.span(ast).start);
                let colon = self.module_operator(gap, ":")?;
                let mut modes = NameModes {
                    left: ContentMode::Formatted,
                    right: ContentMode::Formatted,
                    enclosing: ContentMode::Formatted,
                };
                if self.has_suppression {
                    let key_printed = match ast.module_export_name_data(key) {
                        ModuleExportNameData::IdentifierName(_) => true,
                        ModuleExportNameData::StringLiteral(literal) => self
                            .unquoted_string_key(
                                literal,
                                PropertyKeyContext::ModuleAttribute,
                                quoting,
                            )
                            .is_none(),
                    };
                    if key_printed
                        && self.source_content_mode(Span::new(gap.start, colon.start))
                            == ContentMode::Verbatim
                    {
                        modes.left = ContentMode::Verbatim;
                    }
                    for position in self.suppression_positions(
                        self.comments.in_range(Span::new(colon.end, gap.end)),
                        gap.end,
                    ) {
                        if matches!(position, InputPlacement::Trailing) {
                            if key_printed {
                                modes.left = ContentMode::Verbatim;
                            }
                        } else {
                            modes.right = ContentMode::Verbatim;
                        }
                    }
                }
                let boundary = if modes.left == ContentMode::Formatted {
                    let content = self.expression_content(Expr::StringLiteral(value));
                    let rhs = self.assignment_rhs(Expr::StringLiteral(value), &content);
                    Some(self.prepare_initializer_boundary(
                        key.span(ast),
                        &rhs,
                        colon,
                        crate::formatter::expressions::assignment::InitializerSource::VALUE,
                        ExpressionContext::at(ExpressionPosition::Nested),
                    )?)
                } else {
                    None
                };
                Ok(ModuleItemContent::Attribute {
                    quoting,
                    key,
                    value,
                    colon,
                    modes,
                    boundary,
                })
            }
        }?;
        Ok(PreparedModuleItem {
            content,
            prefix: None,
        })
    }

    fn prepare_module_specifier(
        &self,
        owner: Span,
        left: ModuleName,
        right: ModuleName,
        kind: ImportOrExportKind,
    ) -> Result<PreparedModuleItem<'ast>, FormatError> {
        let is_type = kind == ImportOrExportKind::Type;
        let span = Span::new(owner.start, left.span(self).start);
        let prefix = if is_type || span.start < span.end {
            let comments = if span.start < span.end {
                self.comments.in_range(span)
            } else {
                &[]
            };
            let keyword_end = if is_type && !comments.is_empty() {
                self.find_token(span, comments, "type")
                    .map_or(span.start, |start| start + 4)
            } else {
                span.start
            };
            let mut source = ModulePrefixSource::Formatted;
            if self.has_suppression {
                for position in self.suppression_positions(comments, span.end) {
                    if matches!(position, InputPlacement::Inline) {
                        source = ModulePrefixSource::Name;
                    } else {
                        source = ModulePrefixSource::Item;
                        break;
                    }
                }
            }
            Some(ModuleNamePrefix {
                is_type,
                span,
                keyword_end,
                comments,
                source,
            })
        } else {
            None
        };
        Ok(PreparedModuleItem {
            content: self.prepare_module_alias(left, right)?,
            prefix,
        })
    }

    fn prepare_module_namespace(
        &self,
        owner: Span,
        right: ModuleName,
    ) -> Result<ModuleItemContent<'ast>, FormatError> {
        let gap = Span::new(owner.start + 1, right.span(self).start);
        let operator = self.module_operator(gap, "as")?;
        let mode = if self.has_suppression {
            self.source_content_mode(gap)
        } else {
            ContentMode::Formatted
        };
        Ok(ModuleItemContent::Alias {
            left: None,
            right,
            operator,
            modes: NameModes {
                left: ContentMode::Formatted,
                right: mode,
                enclosing: ContentMode::Formatted,
            },
        })
    }

    fn prepare_module_alias(
        &self,
        left: ModuleName,
        right: ModuleName,
    ) -> Result<ModuleItemContent<'ast>, FormatError> {
        let left_span = left.span(self);
        let right_span = right.span(self);
        if left_span == right_span {
            return Ok(ModuleItemContent::Name(left));
        }
        let operator = self.module_operator(Span::new(left_span.end, right_span.start), "as")?;
        let mut modes = NameModes {
            left: ContentMode::Formatted,
            right: ContentMode::Formatted,
            enclosing: ContentMode::Formatted,
        };
        if self.has_suppression {
            for position in self.suppression_positions(
                self.comments
                    .in_range(Span::new(left_span.end, operator.start)),
                operator.start,
            ) {
                if matches!(position, InputPlacement::Inline) {
                    modes.left = ContentMode::Verbatim;
                } else {
                    modes.enclosing = ContentMode::Verbatim;
                }
            }
            for position in self.suppression_positions(
                self.comments
                    .in_range(Span::new(operator.end, right_span.start)),
                right_span.start,
            ) {
                if matches!(position, InputPlacement::Inline) {
                    modes.right = ContentMode::Verbatim;
                } else {
                    modes.enclosing = ContentMode::Verbatim;
                }
            }
        }
        Ok(ModuleItemContent::Alias {
            left: Some(left),
            right,
            operator,
            modes,
        })
    }

    fn format_module_item(
        &mut self,
        owner: Span,
        item: PreparedModuleItem<'ast>,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let PreparedModuleItem { content, prefix } = item;
        let enclosing = match &content {
            ModuleItemContent::Alias { modes, .. } | ModuleItemContent::Attribute { modes, .. } => {
                modes.enclosing
            }
            _ => ContentMode::Formatted,
        };
        if mode == ContentMode::Verbatim
            || enclosing == ContentMode::Verbatim
            || prefix
                .as_ref()
                .is_some_and(|prefix| prefix.source == ModulePrefixSource::Item)
        {
            return self.format_verbatim(owner, writer);
        }
        if let Some(prefix) = &prefix {
            self.comments.claim(prefix.comments)?;
        }
        let name_mode = prefix
            .as_ref()
            .filter(|prefix| prefix.source == ModulePrefixSource::Name)
            .map_or(ContentMode::Formatted, |_| ContentMode::Verbatim);
        if let Some(prefix) = prefix {
            if prefix.is_type {
                writer.text("type");
            }
            if prefix.comments.is_empty() {
                if prefix.is_type {
                    writer.space();
                }
            } else {
                self.format_comment_run(
                    prefix.comments,
                    if prefix.is_type {
                        CommentRunLayout::SourceAfter(prefix.keyword_end)
                    } else {
                        CommentRunLayout::FlatLeading(prefix.span.end)
                    },
                    writer,
                )?;
                let end = prefix
                    .comments
                    .last()
                    .map_or(prefix.keyword_end, |comment| comment.span.end);
                let constraint = self.source_line_constraint(end, prefix.span.end);
                constraint.write(writer, FlatSeparator::Space, Writer::space);
            }
        }
        match content {
            ModuleItemContent::Name(name) => self.format_module_name(name, name_mode, writer),
            ModuleItemContent::Alias {
                left,
                right,
                operator,
                mut modes,
            } => {
                if name_mode == ContentMode::Verbatim {
                    modes.left = name_mode;
                }

                let end = if let Some(left) = left {
                    self.format_module_name(left, modes.left, writer)?;
                    left.span(self).end
                } else {
                    writer.text("*");
                    owner.start + 1
                };
                self.format_module_gap(end, operator.start, true, writer)?;
                writer.text("as");
                self.format_module_gap(operator.end, right.span(self).start, true, writer)?;
                self.format_module_name(right, modes.right, writer)
            }
            ModuleItemContent::Attribute {
                quoting,
                key,
                value,
                colon,
                modes,
                boundary,
            } => {
                match self.ast.module_export_name_data(key) {
                    ModuleExportNameData::IdentifierName(name) => self.format_static_property_key(
                        PropertyKey::IdentifierName(name),
                        modes.left,
                        PropertyKeyContext::ModuleAttribute,
                        quoting,
                        writer,
                    )?,
                    ModuleExportNameData::StringLiteral(literal)
                        if modes.left == ContentMode::Verbatim =>
                    {
                        self.format_verbatim(literal.span(self.ast), writer)?
                    }
                    ModuleExportNameData::StringLiteral(literal) => self
                        .format_string_property_name(
                            literal,
                            PropertyKeyContext::ModuleAttribute,
                            quoting,
                            writer,
                        ),
                }
                if let Some(boundary) = boundary {
                    let rhs_layout = boundary.compact_rhs_layout();
                    let tail = self.format_operator_right(
                        key.span(self.ast).end,
                        Expr::StringLiteral(value),
                        InitializerLayout::Formatted {
                            boundary,
                            rhs_layout,
                        },
                        ExpressionContext::at(ExpressionPosition::Nested),
                        FlatSeparator::Empty,
                        writer,
                    )?;
                    return self.format_expression_tail(tail, writer);
                }
                self.format_module_gap(key.span(self.ast).end, colon.start, false, writer)?;
                writer.text(":");
                self.format_module_gap(colon.end, value.span(self.ast).start, true, writer)?;
                if modes.right == ContentMode::Verbatim {
                    self.format_verbatim(value.span(self.ast), writer)
                } else {
                    self.format_string_literal(value, StringContext::Expression, writer);
                    Ok(())
                }
            }
        }
    }

    fn format_module_name(
        &mut self,
        name: ModuleName,
        mode: ContentMode,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        if mode == ContentMode::Verbatim {
            return self.format_verbatim(name.span(self), writer);
        }
        match name {
            ModuleName::Binding(name) => writer.text(self.ast.get_utf8(name.name(self.ast))),
            ModuleName::Export(name) => match self.ast.module_export_name_data(name) {
                ModuleExportNameData::IdentifierName(name) => {
                    writer.text(self.ast.get_utf8(name.name(self.ast)))
                }
                ModuleExportNameData::StringLiteral(value) => {
                    self.format_string_literal(value, StringContext::Expression, writer)
                }
            },
        }
        Ok(())
    }

    fn format_module_comma_gap(
        &mut self,
        start: u32,
        end: u32,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comma = self.module_operator(Span::new(start, end), ",")?;
        self.format_module_gap(start, comma.start, false, writer)?;
        writer.text(",");
        self.format_module_gap(comma.end, end, true, writer)
    }

    pub(super) fn format_module_gap(
        &mut self,
        start: u32,
        end: u32,
        space: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<(), FormatError> {
        let comments = self.comments.between(Span::new(start, end))?;
        let suppressed = self.content_mode(comments) == ContentMode::Verbatim;
        let source = suppressed
            || comments
                .iter()
                .any(|comment| comment.kind == CommentKind::Line);
        if !source {
            return self.format_source_token_gap(start, end, space, writer);
        }
        self.comments.claim(comments)?;
        let layout = if suppressed {
            CommentRunLayout::SourceLineTail(start)
        } else {
            CommentRunLayout::SourceAfter(start)
        };
        self.format_comment_run(comments, layout, writer)?;
        let last = comments.last().map_or(start, |comment| comment.span.end);
        self.source_line_constraint(last, end).write(
            writer,
            if space {
                FlatSeparator::Space
            } else {
                FlatSeparator::Empty
            },
            |writer| {
                if comments
                    .last()
                    .is_some_and(|comment| comment.kind == CommentKind::Line)
                {
                    writer.hard_line()
                } else if space {
                    writer.space()
                }
            },
        );
        Ok(())
    }

    fn format_module_keyword_prefix(
        &mut self,
        header: Span,
        keyword: &'static str,
        writer: &mut Writer<'ast>,
    ) -> Result<u32, FormatError> {
        let token = self.module_operator(header, keyword)?;
        self.format_module_gap(header.start, token.start, true, writer)?;
        writer.text(keyword);
        Ok(token.end)
    }

    pub(super) fn format_decorated_export_class(
        &mut self,
        node: swc_next_ecma_ast::Class,
        prefix: DecoratorPrefix,
        native: Span,
        default: bool,
        writer: &mut Writer<'ast>,
    ) -> Result<PrintedStatement<'ast>, FormatError> {
        let ast = self.ast;
        let prepared = self.prepare_class(node, Some(prefix))?;
        if prepared.is_verbatim() {
            if prefix.physical.start < native.start {
                // The prepared statement envelope includes the export between
                // the protected decorator and its class; print it once.
                self.format_verbatim(prefix.envelope, writer)?;
                return Ok(StatementBoundary::SourceEnd {
                    end: native.end,
                    has_terminator: false,
                }
                .into());
            }
            let class_native = node.span(ast);
            let source = Span::new(
                class_native.start.min(prefix.physical.start),
                class_native.end,
            );
            if source.start < native.start + 6 {
                return Err(self.unsupported("decorated class child source envelope", node));
            }
            let mut end = native.start + 6;
            let operator = if default {
                let gap = Span::new(end, source.start);
                let comments = self.comments.in_range(gap);
                Some(self.find_token(gap, comments, "default").ok_or_else(|| {
                    self.unsupported("decorated class child source export boundary", node)
                })?)
            } else {
                None
            };
            writer.text("export");
            if let Some(operator) = operator {
                self.format_module_gap(end, operator, true, writer)?;
                writer.text("default");
                end = operator + 7;
            }
            self.format_module_gap(end, source.start, true, writer)?;
            self.format_verbatim(source, writer)?;
            return Ok(StatementBoundary::SourceEnd {
                end: native.end,
                has_terminator: false,
            }
            .into());
        }
        let core_start = prepared.core_start();
        let before_export = prefix.physical.start < native.start;
        let operator = if default {
            let mut start = native.start + 6;
            let span = Span::new(start, core_start);
            let comments = self.comments.in_range(span);
            let mut found = None;
            for decorator in std::iter::once(prefix.first).chain(
                prefix
                    .remaining
                    .iter()
                    .map(|id| ast.get_node_in_sub_range(id)),
            ) {
                let decorator = decorator.span(ast);
                if decorator.end <= start || decorator.start >= core_start {
                    continue;
                }
                let end = decorator.start.max(start);
                let first = comments.partition_point(|comment| comment.span.start < start);
                let last = comments.partition_point(|comment| comment.span.end <= end);
                if let Some(position) =
                    self.find_token(Span::new(start, end), &comments[first..last], "default")
                {
                    found = Some(Span::new(position, position + 7));
                    break;
                }
                start = decorator.end;
            }
            if found.is_none() {
                let first = comments.partition_point(|comment| comment.span.start < start);
                found = self
                    .find_token(Span::new(start, core_start), &comments[first..], "default")
                    .map(|position| Span::new(position, position + 7));
            }
            Some(found.ok_or_else(|| self.unsupported("decorated export default boundary", node))?)
        } else {
            None
        };
        if before_export {
            self.format_decorators(
                prefix,
                DecoratorLayout::Class,
                native.start.max(prefix.physical.end),
                writer,
            )?;
        }
        writer.text("export");
        let mut end = native.start + 6;
        if let Some(operator) = operator {
            if operator.start < prefix.physical.start || before_export {
                self.format_module_gap(end, operator.start, true, writer)?;
            } else {
                writer.space();
            }
            writer.text("default");
            end = operator.end;
        }
        if before_export {
            self.format_module_gap(end, core_start, true, writer)?;
            self.format_prepared_class(prepared, false, writer)?;
        } else {
            let start = prefix.physical.start;
            let gap = Span::new(end.min(start), start);
            let comments = self.comments.between(gap)?;
            if comments.is_empty() {
                writer.hard_line();
                self.format_prepared_class(prepared, true, writer)?;
            } else {
                let boundary = self.prepare_comment_boundary(comments, gap.start, start);
                self.format_comment_boundary(&boundary, writer)?;
                boundary.gap().write_separator(writer);
                writer.group(false, |writer| {
                    self.format_decorators(
                        prefix,
                        DecoratorLayout::ClassShared,
                        core_start,
                        writer,
                    )?;
                    self.format_prepared_class(prepared, false, writer)
                })?;
            }
        }
        Ok(StatementBoundary::SourceEnd {
            end: native.end,
            has_terminator: false,
        }
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};
    use swc_next_ecma_ast::StmtData;

    fn with_import_claims(source: &str, check: impl Fn(&Formatter<'_, '_>, ImportDeclaration)) {
        with_statement_claims(source, |formatter, statement| {
            let StmtData::ImportDeclaration(node) = formatter.ast.stmt_data(statement) else {
                panic!("expected an import declaration");
            };
            check(formatter, node);
        });
    }

    #[test]
    fn module_token_boundaries() {
        let source = "import name /* from */ from 'pkg';";
        with_import_claims(source, |formatter, node| {
            let ast = formatter.ast;
            let specifier = ast.get_node_in_sub_range(node.specifiers(ast).first().unwrap());
            let gap = Span::new(specifier.span(ast).end, node.source(ast).span(ast).start);
            let token = formatter.module_operator(gap, "from").unwrap();
            assert_eq!(token.start, source.rfind("from").unwrap() as u32);
        });
    }

    #[test]
    fn module_source_ends() {
        let source = "import 'pkg' with { type: 'json' /* } */ };";
        with_import_claims(source, |formatter, node| {
            let ast = formatter.ast;
            let end = formatter.module_source_content_end(
                node.source(ast),
                node.attributes(ast),
                node.span(ast).end,
            );
            assert_eq!(end, source.rfind('}').unwrap() as u32 + 1);
        });
    }

    #[test]
    fn module_attribute_keywords() {
        let source = "import 'pkg' /* with */ with { type: 'json' };";
        with_import_claims(source, |formatter, node| {
            let ast = formatter.ast;
            let prepared = formatter
                .prepare_module_source(
                    node.source(ast),
                    node.attributes(ast),
                    node.span(ast).end,
                    ModuleSourcePrefix::SideEffect(6),
                )
                .unwrap();
            let keyword = prepared.attributes.unwrap().keyword;
            assert_eq!(keyword.start, source.rfind("with").unwrap() as u32);
        });
    }

    #[test]
    fn module_source_comment_owners() {
        assert_output_after_claims("import /* prettier-ignore */ 'pkg';", "'pkg'");
        assert_output_after_claims("export { name } from /* prettier-ignore */ 'pkg';", "'pkg'");

        let source = "export { first  as  a,\n// prettier-ignore\nsecond  as  b };";
        assert_output_after_claims(source, "first as a,");
        assert_output_after_claims(source, "second  as  b");

        let source = "export { first  as  a, // prettier-ignore\nsecond  as  b };";
        assert_output_after_claims(source, "first  as  a");
        assert_output_after_claims(source, "second as b");
    }

    #[test]
    fn module_attribute_comment_owners() {
        let source = "import 'pkg' with /* prettier-ignore */ { type: 'json' };";
        assert_output_after_claims(source, "import 'pkg'");

        let source = "import 'pkg' with /* disabled */ { type: 'json' };";
        assert_output_after_claims(source, "import \"pkg\"");

        let source = "import 'pkg' with\n// prettier-ignore\n{ type:  'json' };";
        assert_output_after_claims(source, "type:  'json'");

        let source = "import 'pkg' with\n// disabled\n{ type:  'json' };";
        assert_output_after_claims(source, "type: \"json\"");
    }
}
