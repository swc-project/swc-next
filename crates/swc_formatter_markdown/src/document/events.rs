//! Test helpers for asserting lexical event nesting alongside the formatter's tree.
use super::builder::Builder;
use super::*;
use md::{EventKind, Sink, SyntaxKind, SyntaxPart};
use std::ops::{Deref, DerefMut};

pub(super) struct Parsed<'a> {
    doc: Document<'a>,
    events: Vec<Record>,
}

impl<'a> Deref for Parsed<'a> {
    type Target = Document<'a>;
    fn deref(&self) -> &Self::Target {
        &self.doc
    }
}

impl DerefMut for Parsed<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.doc
    }
}

pub(super) fn parse(source: &str) -> Parsed<'_> {
    parse_with_options(source, ParseOptions::default())
}
pub(super) fn parse_with_options(source: &str, options: ParseOptions) -> Parsed<'_> {
    let mut recording = Recording::default();
    md::parse_with(source, options, &mut recording);
    assert!(recording.stack.is_empty());
    Parsed {
        doc: recording.builder.into_document(source, options.dialect),
        events: recording.records,
    }
}

pub(super) struct Record {
    pub kind: SyntaxKind,
    pub span: Span,
    pub parts: Vec<SyntaxPart>,
    lines: Vec<SourceLine>,
    surface: Vec<SourceLine>,
    pub projected: Option<Vec<SourceLine>>,
    end: usize,
}

// Exercise both projections of the same parse, including the real formatter builder.
#[derive(Default)]
struct Recording {
    builder: Builder,
    records: Vec<Record>,
    stack: Vec<usize>,
}

impl Sink for Recording {
    fn event(&mut self, event: md::Event<'_>) {
        let kind = match event.kind {
            EventKind::Start(k) => {
                self.stack.push(self.records.len());
                k
            }
            EventKind::Token(k) => k,
            EventKind::End(_) => {
                self.records[self.stack.pop().unwrap()].end = self.records.len();
                return;
            }
        };
        let mut parts = Vec::new();
        event.parts(&mut parts);
        self.records.push(Record {
            kind,
            span: event.span,
            parts,
            lines: event.lines().to_vec(),
            surface: event.surface_lines().to_vec(),
            projected: event.container_lines().map(Iterator::collect),
            end: self.records.len() + 1,
        });
    }

    fn start(&mut self, count: usize, store: &mut InlineStore) {
        self.builder.start(count, store);
    }

    fn inlines(&mut self, nodes: &[Inline], store: &mut InlineStore) {
        self.builder.inlines(nodes, store);
    }

    fn start_table(&mut self, cells: usize) {
        self.builder.start_table(cells);
    }

    fn cell(&mut self, cell: &md::TableCell, nodes: &[Inline], store: &mut InlineStore) {
        self.builder.cell(cell, nodes, store);
    }

    fn block(&mut self, lines: SourceLines, event: md::BlockEvent) {
        self.builder.block(lines, event);
    }

    fn finish(
        &mut self,
        lines: SourceLines,
        definitions: Vec<DefinitionEntry>,
        index: Definitions,
        store: InlineStore,
    ) {
        self.builder.finish(lines, definitions, index, store);
    }
}

impl Parsed<'_> {
    pub fn syntax(&self) -> Node<'_> {
        Node {
            records: &self.events,
            index: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Node<'a> {
    records: &'a [Record],
    index: usize,
}
impl Deref for Node<'_> {
    type Target = Record;
    fn deref(&self) -> &Record {
        &self.records[self.index]
    }
}
impl<'a> Node<'a> {
    pub fn lines(self) -> &'a [SourceLine] {
        &self.records[self.index].lines
    }
    pub fn fragments(self) -> impl Iterator<Item = Span> + 'a {
        self.fragments_in(self.span)
    }
    pub fn fragments_in(self, span: Span) -> impl Iterator<Item = Span> + 'a {
        md::syntax::fragments_in(&self.records[self.index].surface, span)
    }
    pub fn for_each_child(self, mut visit: impl FnMut(Self)) {
        let mut index = self.index + 1;
        while index < self.end {
            visit(Self { index, ..self });
            index = self.records[index].end;
        }
    }
    pub fn heading_content(self) -> Option<Span> {
        let children = &self.records[self.index + 1..self.end];
        Some((children.first()?.span.start..children.last()?.span.end).into())
    }
    pub fn walk(self, visit: &mut impl FnMut(Self)) {
        for index in self.index..self.end {
            visit(Self { index, ..self });
        }
    }
    pub fn for_each_gap(self, mut visit: impl FnMut(Span)) {
        let mut previous = self.span.start;
        self.for_each_child(|child| {
            if previous < child.span.start {
                visit((previous..child.span.start).into());
            }
            previous = previous.max(child.span.end);
        });
        if previous < self.span.end {
            visit((previous..self.span.end).into());
        }
    }
}
