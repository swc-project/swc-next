use std::{
    cmp::{max, min},
    fmt,
    num::NonZeroU32,
    ops::{Deref, DerefMut},
    range::Range,
    sync::Arc,
};

use swc_next_simd::prelude::{SimdPartialEq, u8x64};

/// Half-open UTF-8 byte offsets into the original input.
///
/// Pass a span or a `start..end` range to [`span_text`].
pub type Span = Range<u32>;

fn indices(span: impl Into<Span>) -> Range<usize> {
    let span = span.into();
    (span.start as usize..span.end as usize).into()
}

/// Read the original spelling of a source span.
pub fn span_text(source: &str, span: impl Into<Span>) -> &str {
    &source[indices(span)]
}

/// Slice bytes directly so ASCII scans only check bounds, without checking UTF-8 boundaries.
pub(crate) fn span_bytes(source: &str, span: impl Into<Span>) -> &[u8] {
    &source.as_bytes()[indices(span)]
}

pub(crate) fn full_span(source: &str) -> Span {
    let end = u32::try_from(source.len()).expect("Markdown source exceeds u32::MAX bytes");
    (0..end).into()
}

/// A view of one physical source line after stripping container prefixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceLine {
    /// Original physical line excluding its ending, including container markers and any initial BOM.
    pub raw: Span,
    pub content: Span,
    // A clipped CRLF needs two offsets from raw.end, each in 0..=2.
    pub(crate) ending_offsets: u8,
    /// Remaining spaces when a container boundary consumed only part of a tab.
    pub virtual_spaces: u8,
    // Only the column modulo four affects the next tab stop.
    pub(crate) tab_offset: u8,
    /// An enclosing container accepted this line as a lazy paragraph continuation.
    pub lazy: bool,
}

/// A contiguous view of physical lines or of the logical lines of one container.
#[derive(Clone)]
pub struct SourceLines(LineStorage);

#[derive(Clone)]
enum LineStorage {
    Local(Option<SourceLine>),
    Shared(SharedLines),
}

// A shared view always contains at least two rows. Keep its nonzero end first
// so the other variant can use the remaining 20 bytes for a single line.
#[derive(Clone)]
#[repr(C)]
struct SharedLines {
    end: NonZeroU32,
    start: u32,
    rows: Arc<[SourceLine]>,
}

impl SharedLines {
    #[inline]
    fn as_slice(&self) -> &[SourceLine] {
        &self.rows[self.start as usize..self.end.get() as usize]
    }
}

impl Default for SourceLines {
    fn default() -> Self {
        Self(LineStorage::Local(None))
    }
}

impl SourceLines {
    /// Lines in source order after any enclosing container prefixes were identified.
    #[inline]
    pub fn as_slice(&self) -> &[SourceLine] {
        match &self.0 {
            LineStorage::Local(line) => line.as_slice(),
            LineStorage::Shared(view) => view.as_slice(),
        }
    }

    #[inline]
    pub(crate) fn slice(&self, range: impl Into<Range<usize>>) -> Self {
        let range = range.into();
        match &self[range] {
            [] => return Self(LineStorage::Local(None)),
            [line] => return (*line).into(),
            _ => {}
        }
        let LineStorage::Shared(view) = &self.0 else {
            unreachable!("multiple lines share a table")
        };
        Self(LineStorage::Shared(SharedLines {
            rows: view.rows.clone(),
            start: view.start + range.start as u32,
            end: NonZeroU32::new(view.start + range.end as u32).unwrap(),
        }))
    }

    pub(crate) fn skip_first(&mut self) {
        *self = self.slice(1..self.len());
    }

    fn shared(rows: Arc<[SourceLine]>) -> Self {
        Self(LineStorage::Shared(SharedLines {
            end: NonZeroU32::new(rows.len() as u32).unwrap(),
            start: 0,
            rows,
        }))
    }
}

impl From<SourceLine> for SourceLines {
    fn from(line: SourceLine) -> Self {
        Self(LineStorage::Local(Some(line)))
    }
}

impl From<Vec<SourceLine>> for SourceLines {
    fn from(rows: Vec<SourceLine>) -> Self {
        match rows.as_slice() {
            [] => Self(LineStorage::Local(None)),
            [line] => (*line).into(),
            _ => Self::shared(rows.into()),
        }
    }
}

impl From<&[SourceLine]> for SourceLines {
    fn from(rows: &[SourceLine]) -> Self {
        match rows {
            [] => Self(LineStorage::Local(None)),
            [line] => (*line).into(),
            _ => Self::shared(rows.into()),
        }
    }
}

impl FromIterator<SourceLine> for SourceLines {
    fn from_iter<T: IntoIterator<Item = SourceLine>>(iter: T) -> Self {
        let mut iter = iter.into_iter();
        let Some(first) = iter.next() else {
            return Self(LineStorage::Local(None));
        };
        let Some(second) = iter.next() else {
            return first.into();
        };
        Self::shared([first, second].into_iter().chain(iter).collect())
    }
}

impl Deref for SourceLines {
    type Target = [SourceLine];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl DerefMut for SourceLines {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.0 {
            LineStorage::Local(line) => line.as_mut_slice(),
            LineStorage::Shared(view) => {
                if (view.end.get() - view.start) as usize != view.rows.len() {
                    view.rows = view.as_slice().into();
                    view.start = 0;
                    view.end = NonZeroU32::new(view.rows.len() as u32).unwrap();
                }
                Arc::make_mut(&mut view.rows)
            }
        }
    }
}

impl<'a> IntoIterator for &'a SourceLines {
    type Item = &'a SourceLine;
    type IntoIter = std::slice::Iter<'a, SourceLine>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl fmt::Debug for SourceLines {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_slice().fmt(f)
    }
}

pub(crate) fn lines(source: &str) -> SourceLines {
    let bytes = source.as_bytes();
    // Estimate the first allocation without counting newlines in a separate pass.
    // Bound it for documents dominated by a single long line.
    let mut lines = smallvec::SmallVec::<[SourceLine; 8]>::with_capacity(
        (bytes.len() / 32).min(4096).next_power_of_two(),
    );
    let mut start = 0;
    scan_line_endings(bytes, |end| {
        // A batch can include the LF of a CRLF already consumed, even
        // when the CR was the last byte of the previous batch.
        if end < start {
            return start;
        }
        let crlf = bytes[end] == b'\r' && bytes.get(end + 1) == Some(&b'\n');
        let next = end + 1 + usize::from(crlf);
        lines.push(SourceLine::new(
            (start as u32..end as u32).into(),
            (end as u32..next as u32).into(),
        ));
        start = next;
        next
    });
    if start < source.len() {
        let end = source.len() as u32;
        lines.push(SourceLine::new(
            (start as u32..end).into(),
            (end..end).into(),
        ));
    }
    if source.starts_with('\u{feff}') {
        lines[0].content.start = 3;
    }
    SourceLines::from(lines.as_slice())
}

// Process all breaks in a chunk together. After two chunks without a
// break, search for individual endings until a short line resumes.
// The callback returns the next line's start, accounting for CRLF.
fn scan_line_endings(bytes: &[u8], mut push_line: impl FnMut(usize) -> usize) {
    const WIDTH: usize = u8x64::LEN;
    let mut offset = 0;
    loop {
        let mut previous_empty = false;
        for chunk in bytes[offset..].as_chunks::<WIDTH>().0 {
            let block = u8x64::from_array(*chunk);
            let breaks = block.simd_eq(u8x64::splat(b'\r')) | block.simd_eq(u8x64::splat(b'\n'));
            let mut ends = breaks.to_bitmask();
            let empty = ends == 0;
            while ends != 0 {
                push_line(offset + ends.trailing_zeros() as usize);
                ends &= ends - 1;
            }
            offset += WIDTH;
            if empty && previous_empty {
                break;
            }
            previous_empty = empty;
        }
        loop {
            let Some(next) = memchr::memchr2(b'\r', b'\n', &bytes[offset..]) else {
                return;
            };
            offset = push_line(offset + next);
            if next < WIDTH {
                break;
            }
        }
    }
}

/// The source already contains these logical lines joined by single line feeds.
pub(crate) fn contiguous_content(source: &str, lines: &[SourceLine]) -> Option<Span> {
    let (first, rest) = lines.split_first()?;
    let mut end = first.content.end;
    if first.virtual_spaces != 0 {
        return None;
    }
    for line in rest {
        if line.virtual_spaces != 0
            || end + 1 != line.content.start
            || source.as_bytes().get(end as usize) != Some(&b'\n')
        {
            return None;
        }
        end = line.content.end;
    }
    Some(Span::from(first.content.start..end))
}

impl SourceLine {
    fn new(raw: Span, ending: Span) -> Self {
        Self {
            raw,
            content: raw,
            ending_offsets: (ending.end - raw.end) as u8,
            virtual_spaces: 0,
            tab_offset: 0,
            lazy: false,
        }
    }

    /// Original line terminator, clipped to the selected fragment.
    pub fn ending(self) -> Span {
        let lo = (self.ending_offsets >> 2) as u32;
        let hi = (self.ending_offsets & 3) as u32;
        Span::from(self.raw.end + lo..self.raw.end + hi)
    }
    /// Compute tab stops relative to a new starting column.
    pub fn with_column(mut self, col: usize) -> Self {
        self.tab_offset = (col % 4) as u8;
        self
    }
    fn advance(&mut self, by: usize) {
        self.tab_offset = (self.tab_offset + (by % 4) as u8) % 4;
    }
    pub(crate) fn single(text: &str) -> Self {
        let raw = full_span(text);
        Self::new(raw, (raw.end..raw.end).into())
    }

    pub(crate) fn content_text(self, source: &str) -> &str {
        span_text(source, self.content)
    }

    pub(crate) fn content_bytes(self, source: &str) -> &[u8] {
        span_bytes(source, self.content)
    }

    pub(crate) fn content_prefix(self, len: usize) -> Span {
        let start = self.content.start;
        (start..start + len as u32).into()
    }

    pub(crate) fn content_len(self) -> usize {
        (self.content.end - self.content.start) as usize
    }

    /// The whole physical line, including container prefixes and its line ending.
    pub fn physical(self) -> Span {
        Span::from(self.raw.start..self.ending().end)
    }
    /// Physical bytes preceding this logical line, including enclosing prefixes.
    /// A tab shared with the content is kept in `raw_content`.
    pub fn prefix(self) -> Span {
        Span::from(self.raw.start..self.start())
    }
    /// Source bytes for the content, including a tab shared with the prefix.
    /// Use [`Self::append`] to materialize only the logical part of that tab.
    pub fn raw_content(self) -> Span {
        Span::from(self.start()..self.content.end)
    }
    /// Append the logical content without its prefix or line ending.
    pub fn append(&self, source: &str, output: &mut String) {
        if self.virtual_spaces != 0 {
            output.extend(std::iter::repeat_n(' ', self.virtual_spaces as usize));
        }
        output.push_str(self.content_text(source));
    }
    pub(crate) fn start(self) -> u32 {
        self.content.start - u32::from(self.virtual_spaces != 0)
    }
    pub(crate) fn blank(self, source: &str) -> bool {
        self.first_content_byte(source).is_none()
    }
    pub(crate) fn first_content_byte(self, source: &str) -> Option<u8> {
        self.content_bytes(source)
            .iter()
            .copied()
            .find(|b| !matches!(b, b' ' | b'\t'))
    }
    /// Leading indentation in columns after removing enclosing container prefixes.
    pub fn indent(self, source: &str) -> usize {
        let mut col = usize::from(self.tab_offset) + usize::from(self.virtual_spaces);
        for b in self.content_bytes(source) {
            match b {
                b' ' => col += 1,
                b'\t' => col += 4 - col % 4,
                _ => break,
            }
        }
        col - usize::from(self.tab_offset)
    }
    /// Remove up to the requested number of indentation columns, even through a tab stop.
    pub(crate) fn strip(self, source: &str, columns: usize) -> Self {
        self.strip_with_width(source, columns).0
    }
    /// Return the actual number of columns consumed, even across a tab stop.
    pub(crate) fn strip_with_width(mut self, source: &str, mut columns: usize) -> (Self, usize) {
        let requested = columns;
        let virtual_used = min(usize::from(self.virtual_spaces), columns);
        self.virtual_spaces -= virtual_used as u8;
        self.advance(virtual_used);
        columns -= virtual_used;
        while columns != 0 && self.content.start < self.content.end {
            let width = match source.as_bytes()[self.content.start as usize] {
                b' ' => 1,
                b'\t' => 4 - usize::from(self.tab_offset),
                _ => break,
            };
            self.content.start += 1;
            let used = min(columns, width);
            self.advance(used);
            columns -= used;
            self.virtual_spaces = (width - used) as u8;
        }
        (self, requested - columns)
    }
    /// Advance across an ASCII syntax marker with no preceding logical indentation.
    pub(crate) fn marker(self, bytes: usize) -> Self {
        self.marker_with_columns(bytes, bytes)
    }
    /// Advance across a syntax marker whose byte length and column width can differ.
    pub(crate) fn marker_with_columns(mut self, bytes: usize, columns: usize) -> Self {
        debug_assert_eq!(self.virtual_spaces, 0);
        self.content.start += bytes as u32;
        self.advance(columns);
        self
    }
    /// Restrict content and line ending to the intersecting bytes, if any.
    pub fn clipped(&self, span: Span) -> Option<Self> {
        if span.end <= self.start() || self.ending().end <= span.start {
            return None;
        }
        let mut line = *self;
        line.content.start = max(line.content.start, span.start).min(line.content.end);
        line.content.end = min(line.content.end, span.end).max(line.content.start);
        if span.start > self.start() {
            line.virtual_spaces = 0;
        }
        let mut ending = line.ending();
        ending.start = max(ending.start, span.start).min(ending.end);
        ending.end = min(ending.end, span.end).max(ending.start);
        line.ending_offsets =
            (((ending.start - line.raw.end) << 2) | (ending.end - line.raw.end)) as u8;
        Some(line)
    }
}
