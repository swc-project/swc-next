//! Contiguous sibling groups and their variable-size payloads for a sink.

use std::range::Range;

use crate::{Inline, Link};

/// Ordered siblings. Resolve with [`InlineStore::nodes`].
#[derive(Debug, Clone, Copy, Default)]
pub struct InlineNodes {
    start: u32,
    end: u32,
}

/// Link or image payload. Resolve with [`InlineStore::link`].
#[derive(Debug, Clone, Copy)]
pub struct LinkId(usize);

/// Parsed inline value. Resolve with [`InlineStore::text`].
#[derive(Debug, Clone, Copy)]
pub struct InlineText(usize);

/// Backing storage for a finalized group and its nested spans, links and text.
/// Handles are valid in this store until the group is discarded. A [`crate::Sink`]
/// that retains groups receives the store in [`crate::Sink::finish`].
#[derive(Debug, Default)]
pub struct InlineStore {
    nodes: Vec<Inline>,
    links: Vec<Link>,
    text: String,
    values: Vec<Range<usize>>,
}

#[derive(Clone, Copy)]
pub(super) struct Checkpoint {
    nodes: usize,
    links: usize,
    values: usize,
}

impl InlineStore {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            nodes: Vec::with_capacity(capacity),
            ..Default::default()
        }
    }

    pub(super) fn clear(&mut self) {
        self.nodes.clear();
        self.links.clear();
        self.text.clear();
        self.values.clear();
    }

    #[inline]
    pub fn append(&mut self, nodes: &[Inline]) -> InlineNodes {
        let start = self.nodes.len();
        if let [node] = nodes {
            self.nodes.push(*node);
        } else {
            self.nodes.extend_from_slice(nodes);
        }
        InlineNodes {
            start: start as u32,
            end: self.nodes.len() as u32,
        }
    }

    pub(super) fn push_link(&mut self, link: Link) -> LinkId {
        let id = LinkId(self.links.len());
        self.links.push(link);
        id
    }

    pub(super) fn push_text(&mut self, value: &str) -> InlineText {
        let start = self.text.len();
        self.text.push_str(value);
        self.finish_value(start)
    }

    pub(super) fn push_identifier(&mut self, label: &str) -> InlineText {
        let start = self.text.len();
        crate::link::append_identifier(&mut self.text, label);
        self.finish_value(start)
    }

    fn finish_value(&mut self, start: usize) -> InlineText {
        let id = InlineText(self.values.len());
        self.values.push((start..self.text.len()).into());
        id
    }

    pub fn nodes(&self, range: InlineNodes) -> &[Inline] {
        &self.nodes[range.start as usize..range.end as usize]
    }

    pub fn link(&self, id: LinkId) -> &Link {
        &self.links[id.0]
    }

    pub fn text(&self, id: InlineText) -> &str {
        &self.text[self.values[id.0]]
    }

    pub(super) fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            nodes: self.nodes.len(),
            links: self.links.len(),
            values: self.values.len(),
        }
    }

    // Nested descendants are appended before their parent. Dropping a tentative
    // link label or replacing an over-depth subtree can discard its whole suffix.
    pub(super) fn rewind(&mut self, point: Checkpoint) {
        self.nodes.truncate(point.nodes);
        self.links.truncate(point.links);
        self.values.truncate(point.values);
        self.text
            .truncate(self.values.last().map_or(0, |span| span.end));
    }
}
