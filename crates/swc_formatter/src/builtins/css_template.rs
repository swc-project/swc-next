//! Format raw template parts together so selectors, units and strings can
//! span interpolations. JavaScript owns the expressions and their layout.

use std::{fmt::Write, range::Range};

use swc_next_formatter_core::Writer;
use swc_next_formatter_css::{CssDocumentProducer, SyntaxOptions};
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, FallbackReason, FormatContext, TemplateDocument,
    TemplateLayout, TemplateQuasi,
};

// Private-use characters are CSS identifier characters even next to a
// dimension, hash or custom property. They must never occur in input text.
const OPEN: char = '\u{e000}';
const CLOSE: char = '\u{e001}';

// A substitution between statements can expand to entire rules. Represent
// a terminated one as an opaque at-rule so it owns its semicolon and any
// ignore directive. A line on its own uses a comment to avoid inventing a
// terminator. Inline substitutions stay identifiers.
fn at_item_start(before: &str, at_boundary: bool) -> bool {
    let mut left = before.trim_end();
    while let Some(comment) = left.strip_suffix("*/")
        && let Some((prefix, _)) = comment.rsplit_once("/*")
    {
        left = prefix.trim_end();
    }
    left.ends_with([';', '{', '}']) || at_boundary && left.is_empty()
}

fn marker(text: &str) -> Option<(Range<usize>, u32)> {
    if text.is_ascii() {
        return None;
    }
    let pos = text.find([OPEN, CLOSE])?;
    let (start, digits, tail) = if text[pos..].starts_with(OPEN) {
        (pos, pos + OPEN.len_utf8(), "\u{e001}")
    } else if let Some(prefix) = text[..pos].strip_suffix('@') {
        (prefix.len(), pos + CLOSE.len_utf8(), "\u{e001}")
    } else {
        (
            text[..pos].strip_suffix("/*")?.len(),
            pos + CLOSE.len_utf8(),
            "*/",
        )
    };
    let end = digits + text[digits..].find(tail)?;
    Some((
        (start..end + tail.len()).into(),
        text[digits..end].parse().ok()?,
    ))
}

pub(super) fn format<'a>(
    context: FormatContext<'a, '_>,
    quasis: &[TemplateQuasi<'a>],
    options: SyntaxOptions,
) -> DispatchResult<TemplateDocument<'a>> {
    let unsupported = DispatchOutcome::Fallback(FallbackReason::Unsupported);
    // JavaScript escapes are observable in a tagged template. Requoting a
    // CSS string could change the raw escape sequence seen by its consumer.
    // The raw check only needs to know if either delimiter occurs. Separate
    // character searches avoid decoding every scalar in the template.
    if quasis.iter().any(|q| {
        let raw = q.raw;
        raw.contains('\\') || !raw.is_ascii() && (raw.contains(OPEN) || raw.contains(CLOSE))
    }) {
        return Ok(unsupported);
    }
    let mut writer = Writer::new(context.allocator());
    let source = match quasis {
        [] => return Ok(unsupported),
        [quasi] if quasi.raw.trim().is_empty() => {
            writer.text("``");
            return Ok(DispatchOutcome::Formatted(TemplateDocument {
                doc: writer.finish(),
                layout: TemplateLayout::Ordinary,
            }));
        }
        [quasi] => quasi.raw,
        [first, rest @ ..] => {
            // Allow two private-use delimiters and two index digits per slot.
            let size = quasis.iter().map(|part| part.raw.len()).sum::<usize>();
            let mut text = String::with_capacity(size + rest.len() * 8);
            text.push_str(first.raw);
            let mut boundary = true;
            for (index, quasi) in rest.iter().enumerate() {
                let right = quasi.raw.trim_start_matches([' ', '\t']);
                let start = at_item_start(quasis[index].raw, boundary);
                boundary = start
                    && !quasi.raw.is_empty()
                    && (right.is_empty() || right.starts_with(['\r', '\n']));
                if start && right.trim_start().starts_with(';') {
                    write!(text, "@{CLOSE}{index}{CLOSE}").unwrap();
                } else if boundary {
                    write!(text, "/*{CLOSE}{index}*/").unwrap();
                } else {
                    write!(text, "{OPEN}{index}{CLOSE}").unwrap();
                }
                text.push_str(quasi.raw);
            }
            context.allocator().alloc_str(&text)
        }
    };
    let Ok(doc) = CssDocumentProducer.write_template(context, source, options) else {
        return Ok(unsupported);
    };
    let mut body = doc.finish();
    if quasis.len() > 1 {
        body = body.mark_interpolations(marker);
        if !body.has_interpolation_slots(quasis.len() - 1) {
            return Ok(unsupported);
        }
    }
    writer.text("`");
    writer.indent(|w| {
        w.hard_line();
        w.write_doc(&body);
    });
    writer.hard_line();
    writer.text("`");
    Ok(DispatchOutcome::Formatted(TemplateDocument {
        doc: writer.finish(),
        layout: TemplateLayout::Hug,
    }))
}
