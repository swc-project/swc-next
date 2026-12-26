//! Adapt HTML and Angular fragments to JavaScript templates. The markup
//! producer owns the body. Only this adapter sees escapes and backticks.
use std::{borrow::Cow, fmt::Write, range::Range};

use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, FallbackReason, FormatContext, TemplateDocument,
    TemplateLayout, TemplateQuasi,
};
use swc_next_formatter_markup::{HtmlWhitespaceSensitivity, MarkupDocumentProducer, SyntaxOptions};

use super::{escape_template, escape_template_text};

const OPEN: char = '\u{e000}';
const CLOSE: char = '\u{e001}';

fn text(quasi: TemplateQuasi<'_>) -> Option<&str> {
    // Tagged templates can observe raw escapes. Only decode delimiters
    // needed to quote the template or its enclosing script.
    let mut raw = quasi.raw;
    while let Some((_, escaped)) = raw.split_once('\\') {
        raw = escaped
            .strip_prefix(['\\', '`'])
            .or_else(|| escaped.strip_prefix("${"))
            .or_else(|| escaped.strip_prefix("/script"))?;
    }
    quasi.cooked
}

fn join_quasis<'a>(
    context: FormatContext<'a, '_>,
    quasis: &[TemplateQuasi<'a>],
    prefix: &str,
) -> Option<&'a str> {
    let (first, rest) = quasis.split_first()?;
    let size = quasis.iter().map(|q| q.raw.len()).sum::<usize>();
    let marker_len = prefix.len() + 1 + CLOSE.len_utf8();
    let mut source = String::with_capacity(size + rest.len() * marker_len);
    let literal = |q| text(q).filter(|s| marker_start(s, prefix).is_none());
    source.push_str(literal(*first)?);
    for (index, &quasi) in rest.iter().enumerate() {
        write!(source, "{prefix}{index}{CLOSE}").unwrap();
        source.push_str(literal(quasi)?);
    }
    Some(context.allocator().alloc_str(&source))
}

fn marker_start(text: &str, prefix: &str) -> Option<usize> {
    // Most Doc text has no slot. Check the scope only at opening delimiters.
    text.match_indices(OPEN)
        .find_map(|(start, _)| text[start..].starts_with(prefix).then_some(start))
}

fn marker(text: &str, prefix: &str) -> Option<(Range<usize>, u32)> {
    let start = marker_start(text, prefix)?;
    let digits = start + prefix.len();
    let end = digits + text[digits..].find(CLOSE)?;
    Some((
        (start..end + CLOSE.len_utf8()).into(),
        text[digits..end].parse().ok()?,
    ))
}

pub(super) fn format<'a>(
    context: FormatContext<'a, '_>,
    quasis: &[TemplateQuasi<'a>],
    options: SyntaxOptions,
) -> DispatchResult<TemplateDocument<'a>> {
    let unsupported = DispatchOutcome::Fallback(FallbackReason::Unsupported);
    // Outer substitutions can occur in the literal parts of a nested template.
    // Only consume markers from this dispatch. The JS plugin uses bare indices.
    let (source, prefix) = match quasis {
        [quasi] => (text(*quasi), None),
        _ => {
            let prefix = format!("{OPEN}{}_", context.depth());
            (join_quasis(context, quasis, &prefix), Some(prefix))
        }
    };
    let Some(source) = source else {
        return Ok(unsupported);
    };
    if source.trim_ascii().is_empty() || source.trim_ascii_start().starts_with('\u{feff}') {
        return Ok(unsupported);
    }

    let (writer, multiple) = MarkupDocumentProducer.write_template(context, source, options)?;
    // Preserve the host's escaping of script closers across cooking. A
    // standalone JavaScript template can contain ordinary closing tags.
    let escape_closer = quasis.iter().any(|q| q.raw.contains("<\\/script"));
    let body = writer.finish();
    let mut body = if escape_closer {
        body.map_text(|s| {
            let escaped = escape_template_text(s);
            if escaped.contains("</script") {
                Cow::Owned(escaped.replace("</script", "<\\/script"))
            } else {
                escaped
            }
        })
    } else {
        escape_template(body, quasis)
    };
    if let Some(prefix) = prefix {
        body = body.mark_interpolations(|s| marker(s, &prefix));
        if !body.has_interpolation_slots(quasis.len() - 1) {
            return Ok(unsupported);
        }
    }

    // Only existing whitespace can turn into a line break. A one-sided
    // space must stay on that side even if the body breaks.
    let leading = source.starts_with(|c: char| c.is_ascii_whitespace());
    let trailing = source.ends_with(|c: char| c.is_ascii_whitespace());
    let ignore = options.html_whitespace_sensitivity == HtmlWhitespaceSensitivity::Ignore;
    let block = ignore || leading && trailing;
    let mut w = Writer::new(context.allocator());
    w.group(ignore, |w| {
        w.text("`");
        let content = |w: &mut Writer<'a>| w.group(false, |w| w.write_doc(&body));
        if block {
            w.indent(|w| {
                w.line();
                content(w);
            });
            w.line();
        } else {
            if leading {
                w.space();
            }
            if multiple {
                w.indent(content);
            } else {
                content(w);
            }
            if trailing {
                w.space();
            }
        }
        w.text("`");
    });
    Ok(DispatchOutcome::Formatted(TemplateDocument {
        doc: w.finish(),
        layout: if block {
            TemplateLayout::Hug
        } else {
            TemplateLayout::Separate
        },
    }))
}
