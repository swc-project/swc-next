use crate::document::Document;
use swc_next_markdown_parser::{Inline, InlineKind, Span, span_text, syntax::delimiter_flanking};

use super::{bit, source_marker};
use crate::inline::unresolved_reference;

#[derive(Default)]
pub(super) struct LiteralRuns {
    open: u8,
    conflicts: u8,
    count: usize,
    pairs: usize,
}

impl LiteralRuns {
    pub(super) fn any(&self) -> bool {
        self.count != 0
    }

    pub(super) fn can_open(&self, mark: char) -> bool {
        self.open & bit(mark) != 0
    }

    pub(super) fn openers(&self) -> u8 {
        self.open
    }

    pub(super) fn can_pair(&self) -> bool {
        self.conflicts != 0
    }

    pub(super) fn conflicts_with(&self, mark: char) -> bool {
        self.conflicts & bit(mark) != 0
    }

    pub(super) fn isolated(&self) -> bool {
        self.count == 1 && self.pairs == 1
    }

    pub(super) fn in_scope(document: &Document<'_>, nodes: &[Inline]) -> Self {
        let mut runs = Self::default();
        runs.collect(document, nodes, false);
        runs
    }

    fn collect(&mut self, document: &Document<'_>, nodes: &[Inline], in_reference: bool) {
        for node in nodes {
            match node.kind {
                InlineKind::Text => {
                    for (mark, flanks) in marker_runs(document.source, node.span) {
                        self.record(mark, flanks, in_reference);
                    }
                }
                // The parser attaches an unpaired opening run to a bare
                // address. Only that prefix is still visible to emphasis.
                InlineKind::Autolink if document.text(node.span).starts_with('_') => {
                    if let Some((mark, flanks)) = marker_runs(document.source, node.span).next() {
                        self.record(mark, flanks, in_reference);
                    }
                }
                InlineKind::Emphasis(children) | InlineKind::Strong(children) => {
                    self.pairs += 1;
                    if in_reference {
                        self.reference_pair(document.source, node);
                        self.collect(document, document.inlines(children), true);
                    }
                }
                InlineKind::Delete(children) => {
                    self.collect(document, document.inlines(children), in_reference)
                }
                InlineKind::Link(id) | InlineKind::Image(id) => {
                    let link = document.link(id);
                    if unresolved_reference(document, link) {
                        self.collect(document, document.inlines(link.children), true);
                    }
                }
                _ => {}
            }
        }
    }

    fn reference_pair(&mut self, source: &str, node: &Inline) {
        // An opener inside literal brackets can close an enclosing emphasis.
        let marker = source_marker(source, node);
        let mark = char::from(marker.as_bytes()[0]);
        let width = marker.len() as u32;
        let opening = Span::from(node.span.start..node.span.start + width);
        let closing = Span::from(node.span.end - width..node.span.end);
        if source_flanking(source, opening, mark).1
            || source_flanking(source, closing, mark).0
            || super::touches_tilde_run(source, node.span, marker.len())
        {
            self.record(mark, (true, true), true);
        }
    }

    fn record(&mut self, mark: char, (opens, closes): (bool, bool), in_reference: bool) {
        if opens {
            self.open |= bit(mark);
        }
        if opens || closes {
            // Literal brackets can expose a marker to either the source or
            // proposed delimiter, including inside an unresolved full label.
            self.conflicts |= if in_reference {
                bit('*') | bit('_')
            } else {
                bit(mark)
            };
        }
        self.count += 1;
    }
}

fn marker_runs(source: &str, span: Span) -> impl Iterator<Item = (char, (bool, bool))> + '_ {
    let mut rest = span_text(source, span);
    std::iter::from_fn(move || {
        let run = &rest[memchr::memchr2(b'*', b'_', rest.as_bytes())?..];
        let mark = char::from(run.as_bytes()[0]);
        rest = run.trim_start_matches(mark);
        let run = Span::from(span.end - run.len() as u32..span.end - rest.len() as u32);
        Some((mark, source_flanking(source, run, mark)))
    })
}

fn source_flanking(source: &str, span: Span, mark: char) -> (bool, bool) {
    // A leftover beside emphasis still has the flanks of its full source run.
    let left = source[..span.start as usize]
        .trim_end_matches(mark)
        .chars()
        .next_back();
    let right = source[span.end as usize..]
        .trim_start_matches(mark)
        .chars()
        .next();
    delimiter_flanking(mark, left, right)
}
