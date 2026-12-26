//! Every nonempty container breaks, so text and Doc consumers can share the
//! same stream of layout decisions without measuring or buffering values.

mod package;

use swc_next_formatter_core::{PrintOptions, Writer};
use swc_next_formatter_host::FormatContext;
use swc_next_json_parser::{Error, EventKind, ParseOptions, parse, span_text};

use crate::printer::Output;

enum Part<'a> {
    Text(&'a str),
    Indent,
    Dedent,
    Line,
}

fn layout<'a>(source: &'a str, sort: bool, mut emit: impl FnMut(Part<'a>)) -> Result<(), Error> {
    use EventKind::*;

    // Defer the opening line until we know whether the container is empty.
    let mut opened = false;
    let mut token = |kind, text| {
        let closing = matches!(kind, ObjectEnd | ArrayEnd);
        if opened && !closing {
            emit(Part::Indent);
            emit(Part::Line);
        } else if !opened && closing {
            emit(Part::Dedent);
            emit(Part::Line);
        }
        opened = matches!(kind, ObjectStart | ArrayStart);
        match kind {
            Colon => emit(Part::Text(": ")),
            Comma => {
                emit(Part::Text(","));
                emit(Part::Line);
            }
            _ => emit(Part::Text(text)),
        }
    };
    if sort {
        return package::sorted(source, token);
    }
    parse(source, ParseOptions::JSON, |event| {
        token(event.kind, span_text(source, event.span));
    })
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
    layout(source, sort, |part| match part {
        Part::Text(text) => writer.text(text),
        Part::Indent => indents.push(writer.begin_indent()),
        Part::Dedent => writer.end_indent(indents.pop().unwrap()),
        Part::Line => writer.hard_line(),
    })?;
    Ok(writer)
}
