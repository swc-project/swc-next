//! A template may interpolate fragments between complete GraphQL documents.
//! Keep JS in interpolation slots. Decline partial documents and holes inside
//! comments so that a layout change cannot move an expression into the query.

use swc_next_formatter_core::Writer;
use swc_next_formatter_graphql::{GraphqlDocumentProducer, SyntaxOptions};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, FallbackReason, FormatContext, TemplateDocument,
    TemplateLayout, TemplateQuasi,
};

use super::escape_template_text;

pub(super) fn format<'a>(
    context: FormatContext<'a, '_>,
    quasis: &[TemplateQuasi<'a>],
    options: SyntaxOptions,
) -> DispatchResult<TemplateDocument<'a>> {
    let mut w = Writer::new(context.allocator());
    if let [quasi] = quasis
        && quasi.raw.trim().is_empty()
    {
        w.text("``");
        return Ok(DispatchOutcome::Formatted(TemplateDocument {
            doc: w.finish(),
            layout: TemplateLayout::Ordinary,
        }));
    }
    w.text("`");
    if w.indent(|w| body(w, context, quasis, options)).is_none() {
        return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
    }
    w.hard_line();
    w.text("`");
    Ok(DispatchOutcome::Formatted(TemplateDocument {
        doc: w.finish(),
        layout: TemplateLayout::Hug,
    }))
}

fn body<'a>(
    w: &mut Writer<'a>,
    context: FormatContext<'a, '_>,
    quasis: &[TemplateQuasi<'a>],
    options: SyntaxOptions,
) -> Option<()> {
    for (index, quasi) in quasis.iter().enumerate() {
        let text = quasi.cooked?;
        let last = index + 1 == quasis.len();
        if !last && text.rsplit(['\r', '\n']).next()?.contains('#') {
            return None;
        }
        let empty = text.trim().is_empty();
        if index > 0 && (!empty || !last) && blank_margin(text.split('\n')) {
            w.hard_line();
        }
        if !empty {
            w.hard_line();
            if text
                .lines()
                .all(|s| s.trim().is_empty() || s.trim_start().starts_with('#'))
            {
                write_comments(w, text);
            } else {
                let doc = context
                    .produce(&GraphqlDocumentProducer, text, &options)
                    .ok()?
                    .strip_trailing_hardline()
                    .map_text(escape_template_text);
                w.write_doc(&doc);
            }
            if !last && blank_margin(text.rsplit('\n')) {
                w.hard_line();
            }
        }
        if !last {
            w.hard_line();
            w.write_fragment(w.interpolation_slot(index as u32));
        }
    }
    Some(())
}

fn blank_margin<'a>(mut lines: impl Iterator<Item = &'a str>) -> bool {
    lines.next().is_some_and(|s| s.trim().is_empty())
        && lines.next().is_some_and(|s| s.trim().is_empty())
        && lines.next().is_some()
}

fn write_comments<'a>(w: &mut Writer<'a>, text: &'a str) {
    let mut first = true;
    let mut blank = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            blank = true;
            continue;
        }
        if !first {
            w.hard_line();
            if blank {
                w.hard_line();
            }
        }
        w.text(escape_template_text(line));
        first = false;
        blank = false;
    }
}
