//! Indentation emission and persistent queues for root and dedent scopes.
use super::{AlignText, Text};
use crate::{IndentStyle, IndentWidth, PrintOptions};

pub(super) fn valid_prefix(prefix: &str) -> bool {
    prefix.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
}

pub(super) fn prefix_width(prefix: &str, options: PrintOptions) -> usize {
    let stop = usize::from(options.indent_width.value().max(1));
    let mut column = 0;
    for byte in prefix.bytes() {
        column += if byte == b'\t' {
            stop - column % stop
        } else {
            1
        };
    }
    column
}

// A source range can start after Unicode horizontal whitespace. With zero
// indentation width its leading tabs add no columns.
pub(super) fn tabbed_width(indent: &str, options: PrintOptions) -> Option<usize> {
    let (first, rest) = indent.split_once('\t')?;
    let stop = usize::from(options.indent_width.value());
    let mut width = crate::measure_text_width(first);
    for part in rest.split('\t') {
        if stop != 0 {
            width += stop - width % stop;
        }
        width += crate::measure_text_width(part);
    }
    Some(width)
}

pub(super) fn remainder(used: u32, options: PrintOptions) -> usize {
    match options.indent_style {
        IndentStyle::Space => {
            usize::from(options.indent_width.value()).saturating_sub(used as usize)
        }
        IndentStyle::Tab => 0,
    }
}

pub(super) fn padding(used: u32, options: PrintOptions) -> Text<'static> {
    const SPACES: &str = match str::from_utf8(&[b' '; IndentWidth::MAX as usize]) {
        Ok(spaces) => spaces,
        Err(_) => unreachable!(),
    };
    Text::ascii(match options.indent_style {
        IndentStyle::Tab => "\t",
        IndentStyle::Space => &SPACES[..remainder(used, options).max(1)],
    })
}

pub(super) fn append_whitespace(output: &mut String, style: IndentStyle, count: usize) {
    const BLOCK: usize = 16;
    if count == 0 {
        return;
    }
    let byte = match style {
        IndentStyle::Space => b' ',
        IndentStyle::Tab => b'\t',
    };
    // SAFETY: Appending ASCII whitespace and truncating within that suffix preserves UTF-8.
    let bytes = unsafe { output.as_mut_vec() };
    // Emit short runs with one fixed-size copy when it cannot force a reallocation.
    if count <= BLOCK && bytes.capacity() - bytes.len() >= BLOCK {
        let end = bytes.len() + count;
        bytes.extend_from_slice(&[byte; BLOCK]);
        bytes.truncate(end);
        return;
    }
    let end = bytes
        .len()
        .checked_add(count)
        .expect("indentation exceeds output capacity");
    bytes.resize(end, byte);
}

#[derive(Clone, Copy, Default)]
pub(super) struct State {
    queue: usize,
    root: usize,
}

#[derive(Clone, Copy, Default)]
// Keep the compressed-history counter after the ordinary queue fields.
#[repr(C)]
struct Queue {
    previous: usize,
    prefix: usize,
    // With fixed unset, emit only spaces. Each pending alignment counts as
    // one tab when the next indent or fixed prefix is added in tab mode.
    // Space mode always keeps fixed unset.
    // With fixed set, emit tabs_or_aligns tabs followed by spaces. These
    // spaces must stay literal even when more tabs follow.
    tabs_or_aligns: usize,
    spaces: usize,
    width: usize,
    fixed: bool,
    non_whitespace: bool,
    // Intermediate indentation states omitted from the previous link.
    skipped_indents: u32,
}

impl Queue {
    fn tabs(self) -> usize {
        if self.fixed { self.tabs_or_aligns } else { 0 }
    }

    fn fix_tabs(&mut self, options: PrintOptions) {
        if !self.fixed {
            self.width = self.width - self.spaces
                + self.tabs_or_aligns * usize::from(options.indent_width.value());
            self.spaces = 0;
            self.fixed = true;
        }
    }
}

#[derive(Clone, Copy)]
struct Prefix<'a> {
    previous: usize,
    tabs: usize,
    spaces: usize,
    text: Option<&'a AlignText<'a>>,
}

impl Prefix<'_> {
    fn emit(self, output: &mut String) {
        append_whitespace(output, IndentStyle::Tab, self.tabs);
        append_whitespace(output, IndentStyle::Space, self.spaces);
        if let Some(text) = self.text {
            output.push_str(text.source);
        }
    }
}

pub(super) struct Rich<'a> {
    queue: Vec<Queue>,
    roots: Vec<State>,
    prefix: Vec<Prefix<'a>>,
    scratch: Vec<usize>,
    last_prefix: usize,
    prefix_text: String,
}

impl Default for Rich<'_> {
    fn default() -> Self {
        Self {
            queue: vec![Queue::default()],
            roots: vec![State::default()],
            prefix: Vec::new(),
            scratch: Vec::new(),
            last_prefix: 0,
            prefix_text: String::new(),
        }
    }
}

impl<'a> Rich<'a> {
    // Retain the exact spelling only when the next operation cannot extend the tail.
    fn freeze(&mut self, queue: &mut Queue, text: Option<&'a AlignText<'a>>) {
        self.prefix.push(Prefix {
            previous: queue.prefix,
            tabs: queue.tabs(),
            spaces: queue.spaces,
            text,
        });
        // One-based links keep zero as the empty prefix without allocating it.
        queue.prefix = self.prefix.len();
        queue.tabs_or_aligns = 0;
        queue.spaces = 0;
        queue.fixed = false;
    }

    fn push(&mut self, state: State, mut queue: Queue) -> State {
        queue.previous = state.queue;
        queue.skipped_indents = 0;
        let id = self.queue.len();
        self.queue.push(queue);
        State { queue: id, ..state }
    }

    pub(super) fn indent(&mut self, state: State, options: PrintOptions) -> State {
        self.indent_levels(state, 1, options)
    }

    fn indent_levels(&mut self, state: State, levels: usize, options: PrintOptions) -> State {
        let mut queue = self.queue[state.queue];
        let width = levels * usize::from(options.indent_width.value());
        if options.indent_style == IndentStyle::Tab {
            queue.fix_tabs(options);
            if queue.spaces != 0 {
                self.freeze(&mut queue, None);
                queue.fixed = true;
            }
            queue.tabs_or_aligns += levels;
        } else {
            queue.spaces += width;
        }
        queue.width += width;
        self.push(state, queue)
    }

    pub(super) fn absolute(&mut self, state: State, width: usize, options: PrintOptions) -> State {
        let unit = usize::from(options.indent_width.value());
        let (levels, remainder) = match width.checked_div(unit) {
            Some(levels) => (levels, width % unit),
            None => (0, width),
        };
        let state = self.align(self.root(state), remainder);
        if levels == 0 {
            return state;
        }
        // The base stays unflushed so exhausting the run restores precisely the
        // alignment state that existed before the first indentation level.
        let state = self.indent_levels(state, levels, options);
        let queue = &mut self.queue[state.queue];
        queue.skipped_indents = u32::try_from(levels - 1).expect("absolute indentation fits u32");
        state
    }

    pub(super) fn align(&mut self, state: State, width: usize) -> State {
        if width == 0 {
            return state;
        }
        let mut queue = self.queue[state.queue];
        if queue.fixed {
            self.freeze(&mut queue, None);
        }
        queue.spaces += width;
        queue.tabs_or_aligns += 1;
        queue.width += width;
        self.push(state, queue)
    }

    pub(super) fn spaces(&mut self, state: State, width: usize, options: PrintOptions) -> State {
        let mut queue = self.queue[state.queue];
        if options.indent_style == IndentStyle::Tab {
            queue.fix_tabs(options);
        }
        queue.spaces += width;
        queue.width += width;
        self.push(state, queue)
    }

    pub(super) fn text(
        &mut self,
        state: State,
        text: &'a AlignText<'a>,
        options: PrintOptions,
    ) -> State {
        if text.source.is_empty() {
            return state;
        }
        let mut queue = self.queue[state.queue];
        if options.indent_style == IndentStyle::Tab {
            queue.fix_tabs(options);
        }
        self.freeze(&mut queue, Some(text));
        queue.width += text.width;
        queue.non_whitespace |= text.source.bytes().any(|b| !matches!(b, b' ' | b'\t'));
        self.push(state, queue)
    }

    #[inline]
    pub(super) fn dedent(&mut self, state: State, options: PrintOptions) -> State {
        if self.queue[state.queue].skipped_indents != 0 {
            return self.dedent_run(state, options);
        }
        State {
            queue: self.queue[state.queue].previous,
            ..state
        }
    }

    #[cold]
    #[inline(never)]
    fn dedent_run(&mut self, state: State, options: PrintOptions) -> State {
        let mut queue = self.queue[state.queue];
        let width = usize::from(options.indent_width.value());
        if options.indent_style == IndentStyle::Tab {
            queue.tabs_or_aligns -= 1;
        } else {
            queue.spaces -= width;
        }
        queue.width -= width;
        queue.skipped_indents -= 1;
        let id = self.queue.len();
        self.queue.push(queue);
        State { queue: id, ..state }
    }

    pub(super) fn mark_root(&mut self, state: State) -> State {
        let root = self.roots.len();
        self.roots.push(state);
        State { root, ..state }
    }

    pub(super) fn root(&self, state: State) -> State {
        self.roots[state.root]
    }
    pub(super) fn width(&self, state: State) -> usize {
        self.queue[state.queue].width
    }
    pub(super) fn is_empty(&self, state: State) -> bool {
        // Even zero-width indentation creates a scope. Only the sentinel is empty.
        state.queue == 0
    }
    pub(super) fn non_whitespace(&self, state: State) -> bool {
        self.queue[state.queue].non_whitespace
    }

    pub(super) fn generated_tabs_in_suffix(&self, state: State, bytes: usize) -> usize {
        let queue = self.queue[state.queue];
        let mut remaining = bytes.saturating_sub(queue.spaces);
        let mut tabs = queue.tabs().min(remaining);
        remaining -= tabs;
        let mut at = queue.prefix;
        while remaining != 0 && at != 0 {
            let prefix = self.prefix[at - 1];
            remaining = remaining
                .saturating_sub(prefix.text.map_or(0, |text| text.source.len()) + prefix.spaces);
            tabs += prefix.tabs.min(remaining);
            remaining = remaining.saturating_sub(prefix.tabs);
            at = prefix.previous;
        }
        tabs
    }

    pub(super) fn emit(&mut self, state: State, output: &mut String) {
        let queue = self.queue[state.queue];
        if queue.prefix != 0 {
            let prefix = self.prefix[queue.prefix - 1];
            if prefix.previous == 0 {
                prefix.emit(output);
            } else {
                // Changing only the numeric tail preserves the cached prefix.
                if self.last_prefix != queue.prefix {
                    self.prefix_text.clear();
                    self.scratch.clear();
                    let mut at = queue.prefix;
                    while at != 0 {
                        self.scratch.push(at);
                        at = self.prefix[at - 1].previous;
                    }
                    for &id in self.scratch.iter().rev() {
                        self.prefix[id - 1].emit(&mut self.prefix_text);
                    }
                    self.last_prefix = queue.prefix;
                }
                output.push_str(&self.prefix_text);
            }
        }
        append_whitespace(output, IndentStyle::Tab, queue.tabs());
        append_whitespace(output, IndentStyle::Space, queue.spaces);
    }
}
