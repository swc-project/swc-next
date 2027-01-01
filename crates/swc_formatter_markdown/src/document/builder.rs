//! Reduce completed block events. A parent consumes the suffix formed by its
//! children, so an open list or quote needs no separate allocation stack.

use super::*;
use md::{BlockEvent as B, Sink};

/// Parse with the formatter's default Markdown grammar. For MDX or
/// customized extensions use [`crate::SyntaxOptions::parse`].
pub fn parse_document(source: &str) -> Document<'_> {
    crate::SyntaxOptions::default().parse(source)
}

/// Use the supplied parser settings directly, including resource limits.
/// [`ParseOptions::default`] selects the parser's plain Markdown grammar.
pub fn parse_document_with_options(source: &str, options: ParseOptions) -> Document<'_> {
    let mut builder = Builder::new(source);
    md::parse(source, options, &mut builder);
    builder.into_document(options.syntax)
}

impl<'a> Builder<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            ..Self::default()
        }
    }

    pub(crate) fn into_document(self, syntax: Syntax) -> Document<'a> {
        let (lines, definitions, first_definitions, inline_store) = self.finished.unwrap();
        Document {
            source: self.source,
            has_html_candidate: self.has_html_candidate,
            syntax,
            lines,
            blocks: self.blocks,
            inline_store,
            definitions,
            first_definitions,
        }
    }
}

#[derive(Default)]
pub(crate) struct Builder<'a> {
    source: &'a str,
    has_html_candidate: bool,
    blocks: Vec<Block>,
    items: Vec<ListItem>,
    descriptions: Vec<Description>,
    entries: Vec<DescriptionEntry>,
    inlines: InlineNodes,
    cells: Vec<TableCell>,
    finished: Option<(SourceLines, Vec<DefinitionEntry>, Definitions, InlineStore)>,
}

fn children<T>(stack: &mut Vec<T>, count: usize) -> Vec<T> {
    stack.split_off(stack.len() - count)
}

impl Sink for Builder<'_> {
    const SYNTAX_EVENTS: bool = false;
    const INLINE_GROUPS: bool = true;

    fn start(&mut self, blocks: usize) {
        self.blocks.reserve_exact(blocks);
    }

    fn start_table(&mut self, cells: usize) {
        self.cells.reserve_exact(cells);
    }

    #[inline]
    fn inlines(&mut self, nodes: InlineNodes, cell: Option<&md::TableCell>) {
        if let Some(cell) = cell {
            self.cells.push(TableCell {
                alignment: cell.alignment,
                span: cell.span,
                children: nodes,
            });
        } else {
            self.inlines = nodes;
        }
    }

    #[inline(always)]
    fn block(&mut self, lines: SourceLines, event: B) {
        use BlockExtension as E;
        use BlockKind as K;

        let kind = match event {
            B::Paragraph | B::Term => {
                // Look at projected margins, after list and quote prefixes.
                // Other '<' bytes cannot start a raw block during reflow.
                if !self.has_html_candidate {
                    self.has_html_candidate = lines.iter().any(|line| {
                        let span = line.content;
                        self.source.as_bytes()[span.start as usize..span.end as usize]
                            .trim_ascii_start()
                            .starts_with(b"<")
                    });
                }
                K::Paragraph(self.inlines)
            }
            B::Heading(h) => K::Heading(Heading {
                level: h.level,
                opening: h.opening().unwrap_or((0..0).into()),
                closing: h.closing,
                children: self.inlines,
            }),
            B::ThematicBreak => K::ThematicBreak,
            B::Quote(n) => K::BlockQuote(children(&mut self.blocks, n)),
            B::Item {
                span,
                marker,
                task,
                children: n,
            } => {
                self.items.push(ListItem {
                    span,
                    marker,
                    task,
                    blocks: if n == 1 {
                        ItemBlocks::from_buf([self.blocks.pop().unwrap()])
                    } else {
                        self.blocks.drain(self.blocks.len() - n..).collect()
                    },
                });
                return;
            }
            B::List { start, items } => K::List(List {
                ordered: start.is_some(),
                start: start.unwrap_or_default(),
                items: children(&mut self.items, items),
            }),
            B::Fence(f) => K::Fence(CodeBlock {
                syntax: f,
                replacement: None,
            }),
            B::IndentedCode(code) => K::IndentedCode(CodeBlock {
                syntax: code,
                replacement: None,
            }),
            B::Definition(definition) => K::Definition(definition),
            B::Table(table) => {
                let row_ends = table.into_row_ends();
                let cells = std::mem::take(&mut self.cells).into_boxed_slice();
                K::Table(Table { cells, row_ends })
            }
            B::FrontMatter(front) => K::FrontMatter(front),
            B::MdxEsm => K::Extension(E::MdxEsm),
            B::MdxJsx {
                content,
                has_open_parent,
            } => K::Extension(E::MdxJsx {
                content,
                has_open_parent,
            }),
            B::MdxExpression => K::Extension(E::MdxExpression),
            B::Html => {
                self.has_html_candidate |= lines.first().is_some_and(|line| line.lazy);
                K::Html
            }
            B::Ignore(ignore) => K::Ignore(ignore),
            B::Blank => K::Blank,
            B::Alert { label, children: n } => K::Extension(E::Alert {
                label,
                blocks: children(&mut self.blocks, n),
            }),
            B::Footnote { label, children: n } => K::Extension(E::Footnote {
                label,
                blocks: children(&mut self.blocks, n),
            }),
            B::Description {
                marker,
                span,
                children: n,
            } => {
                self.descriptions.push(Description {
                    marker,
                    span,
                    blocks: children(&mut self.blocks, n),
                });
                return;
            }
            B::Entry {
                terms,
                descriptions,
            } => {
                self.entries.push(DescriptionEntry {
                    terms: children(&mut self.blocks, terms),
                    descriptions: children(&mut self.descriptions, descriptions),
                });
                return;
            }
            B::DescriptionList(n) => K::Extension(E::DescriptionList {
                entries: children(&mut self.entries, n),
            }),
            B::Math {
                opening_end,
                closing,
                body,
            } => K::Extension(E::Math {
                opening_end,
                closing,
                body,
            }),
            B::Liquid { opening, closing } => K::Extension(E::Liquid { opening, closing }),
            B::Recovery(reason) => K::Recovery(reason),
        };
        self.blocks.push(Block { lines, kind });
    }

    fn finish(
        &mut self,
        lines: SourceLines,
        definitions: Vec<DefinitionEntry>,
        index: Definitions,
        store: InlineStore,
    ) {
        self.finished = Some((lines, definitions, index, store));
    }
}
