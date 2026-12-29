//! Every nonempty container breaks, so text and Doc consumers can share the
//! same stream of layout decisions without measuring or buffering values.

mod package;

use swc_next_formatter_core::{PrintOptions, Writer};
use swc_next_formatter_host::FormatContext;
use swc_next_json_parser::{Error, Event, EventKind, ParseOptions, Sink, span_text};

use crate::{parse_tokens, printer::Output};

enum Part<'a> {
    Text(&'a str),
    Indent,
    Dedent,
    Line,
}

struct Layout<'a, F> {
    source: &'a str,
    emit: F,
    // Defer the opening line until we know whether the container is empty.
    opened: bool,
}

impl<'a, F: FnMut(Part<'a>)> Layout<'a, F> {
    fn text(&mut self, text: &'a str) {
        if self.opened {
            (self.emit)(Part::Indent);
            (self.emit)(Part::Line);
            self.opened = false;
        }
        (self.emit)(Part::Text(text));
    }

    fn open(&mut self, text: &'a str) {
        self.text(text);
        self.opened = true;
    }

    fn close(&mut self, text: &'a str) {
        if !self.opened {
            (self.emit)(Part::Dedent);
            (self.emit)(Part::Line);
        }
        self.opened = false;
        (self.emit)(Part::Text(text));
    }

    fn colon(&mut self) {
        (self.emit)(Part::Text(": "));
    }

    fn comma(&mut self) {
        (self.emit)(Part::Text(","));
        (self.emit)(Part::Line);
    }
}

impl<'a, F: FnMut(Part<'a>)> Sink for Layout<'a, F> {
    // Specialize the layout at each emission site in the parser.
    #[inline(always)]
    fn event(&mut self, event: Event) {
        use EventKind::*;

        match event.kind {
            ObjectStart => self.open("{"),
            ArrayStart => self.open("["),
            ObjectEnd => self.close("}"),
            ArrayEnd => self.close("]"),
            Comma => self.comma(),
            Colon => self.colon(),
            _ => self.text(span_text(self.source, event.span)),
        }
    }
}

fn layout<'a>(source: &'a str, sort: bool, emit: impl FnMut(Part<'a>)) -> Result<(), Error> {
    let mut layout = Layout {
        source,
        emit,
        opened: false,
    };
    if sort {
        return package::sorted(&mut layout);
    }
    parse_tokens(source, ParseOptions::JSON, &mut layout)
}

#[inline(never)]
pub(super) fn print(source: &str, sort: bool, options: PrintOptions) -> Result<String, Error> {
    let mut out = Output::new(source.len(), options, None);
    let mut depth = 0;
    layout(source, sort, |part| match part {
        Part::Text(text) => out.text.push_str(text),
        Part::Indent => depth += 1,
        Part::Dedent => depth -= 1,
        Part::Line => out.hard_line(depth),
    })?;
    out.hard_line(0);
    Ok(out.text)
}

pub(super) fn write<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    sort: bool,
) -> Result<Writer<'a>, Error> {
    let mut writer = Writer::new(context.allocator());
    let mut indents = Vec::new();
    layout(
        source,
        sort,
        // Each layout operation emits a known part.
        #[inline(always)]
        |part| match part {
            Part::Text(text) => writer.text(text),
            Part::Indent => indents.push(writer.begin_indent()),
            Part::Dedent => writer.end_indent(indents.pop().unwrap()),
            Part::Line => writer.hard_line(),
        },
    )?;
    Ok(writer)
}
