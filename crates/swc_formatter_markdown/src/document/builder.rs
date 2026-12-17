//! Reduce completed block events. A parent consumes the suffix formed by its
//! children, so an open list or quote needs no separate allocation stack.

use super::*;
use md::{BlockEvent as B, Sink};

/// Parse a Markdown document for formatting.
pub fn parse_document(source: &str) -> Document<'_> {
    parse_document_with_options(source, ParseOptions::default())
}

/// Build a formatter document from the parser's finalized events.
pub fn parse_document_with_options(source: &str, options: ParseOptions) -> Document<'_> {
    let mut builder = Builder::default();
    md::parse_with(source, options, &mut builder);
    builder.into_document(source, options.dialect)
}

impl Builder {
    pub(super) fn into_document(self, source: &str, dialect: Dialect) -> Document<'_> {
        let (lines, definitions, first_definitions, inline_store) = self.finished.unwrap();
        Document {
            source,
            dialect,
            lines,
            blocks: self.blocks,
            inline_store,
            definitions,
            first_definitions,
        }
    }
}

#[derive(Default)]
pub(super) struct Builder {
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

fn retain(nodes: &[Inline], store: &mut InlineStore) -> InlineNodes {
    if nodes.is_empty() {
        InlineNodes::default()
    } else {
        store.append(nodes)
    }
}

impl Sink for Builder {
    const LEXICAL: bool = false;

    fn start(&mut self, blocks: usize, store: &mut InlineStore) {
        self.blocks.reserve_exact(blocks);
        *store = InlineStore::with_capacity(blocks);
    }

    #[inline]
    fn inlines(&mut self, nodes: &[Inline], store: &mut InlineStore) {
        self.inlines = retain(nodes, store);
    }

    fn start_table(&mut self, cells: usize) {
        self.cells.reserve_exact(cells);
    }

    fn cell(&mut self, cell: &md::TableCell, nodes: &[Inline], store: &mut InlineStore) {
        self.cells.push(TableCell {
            alignment: cell.alignment,
            span: cell.span,
            children: retain(nodes, store),
        });
    }

    #[inline(always)]
    fn block(&mut self, lines: SourceLines, event: B) {
        use BlockExtension as E;
        use BlockKind as K;

        let kind = match event {
            B::Paragraph | B::Term => K::Paragraph(self.inlines),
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
                        smallvec::smallvec![self.blocks.pop().unwrap()]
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
            B::Fence(f) => K::Fence(f),
            B::IndentedCode(code) => K::IndentedCode(code),
            B::Definition(definition) => K::Definition(definition),
            B::Table(table) => {
                let row_ends = table.into_row_ends();
                let cells = std::mem::take(&mut self.cells).into_boxed_slice();
                K::Table(Table { cells, row_ends })
            }
            B::FrontMatter(front) => K::FrontMatter(front),
            B::MdxEsm => K::Extension(E::MdxEsm),
            B::MdxJsx { has_text } => K::Extension(E::MdxJsx { has_text }),
            B::MdxExpression => K::Extension(E::MdxExpression),
            B::Html => K::Html,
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
