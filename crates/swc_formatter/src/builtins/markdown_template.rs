//! Adapt Markdown text and its returned Doc to JavaScript template delimiters.

use super::escape_template;
use swc_next_formatter_core::Writer;
use swc_next_formatter_host::{
    DispatchOutcome, DispatchResult, FallbackReason, FormatContext, TemplateDocument,
    TemplateLayout, TemplateQuasi,
};
use swc_next_formatter_markdown::{BlockKind, Document, SyntaxOptions, ast_to_writer};

pub(super) fn format<'a>(
    context: FormatContext<'a, '_>,
    quasi: TemplateQuasi<'a>,
    options: SyntaxOptions,
) -> DispatchResult<TemplateDocument<'a>> {
    let Some(text) = markdown_text(quasi) else {
        return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
    };
    let mut writer = Writer::new(context.allocator());
    if text.trim().is_empty() {
        writer.text("``");
        return Ok(DispatchOutcome::Formatted(TemplateDocument {
            doc: writer.finish(),
            layout: TemplateLayout::Ordinary,
        }));
    }
    let indent = candidate_margin(text, options);
    let source = if indent.is_empty() {
        text
    } else {
        context.allocator().alloc_str(&dedent(text, indent))
    };
    let document = options.parse(source);
    let Some(layout) = layout(indent, &document) else {
        return Ok(DispatchOutcome::Fallback(FallbackReason::Unsupported));
    };
    let doc = ast_to_writer(&document, context, options)?.finish();
    let doc = escape_template(doc, &[quasi]);
    writer.text("`");
    match layout {
        Layout::FrontMatter => {
            // Front matter is recognized only at the very start of the guest.
            writer.dedent_to_root(|w| w.write_doc(&doc));
            if source.ends_with('\n') {
                writer.literal_line();
            }
        }
        Layout::Indented { indent, fixed } => {
            // A flat first pass would discard the template margin.
            let body = |w: &mut Writer<'a>| {
                w.hard_line();
                w.write_doc(&doc);
            };
            if fixed {
                writer.dedent_to_root(|w| w.align_text(indent, body));
            } else {
                writer.indent(body);
            }
            writer.hard_line();
        }
        Layout::Root => {
            writer.literal_line();
            writer.dedent_to_root(|w| w.write_doc(&doc));
            writer.hard_line();
        }
    }
    writer.text("`");
    Ok(DispatchOutcome::Formatted(TemplateDocument {
        doc: writer.finish(),
        layout: TemplateLayout::Hug,
    }))
}

// A tag can read its raw input. Pass cooked text to Markdown only when its
// escapes represent a backslash, backtick or literal interpolation delimiter.
fn markdown_text(quasi: TemplateQuasi<'_>) -> Option<&str> {
    let cooked = quasi.cooked?;
    let mut raw = quasi.raw;
    while let Some((_, escaped)) = raw.split_once('\\') {
        raw = escaped
            .strip_prefix(['\\', '`'])
            .or_else(|| escaped.strip_prefix("${"))?;
    }
    Some(cooked)
}

fn code_indent(line: &str) -> bool {
    line.starts_with("    ") || line.trim_start_matches(' ').starts_with('\t')
}

fn dedent(text: &str, indent: &str) -> String {
    let mut source = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        source.push_str(line.strip_prefix(indent).unwrap_or(line));
    }
    source
}

pub(crate) enum Layout<'a> {
    Root,
    Indented { indent: &'a str, fixed: bool },
    FrontMatter,
}

impl<'a> Layout<'a> {
    fn body(indent: &'a str) -> Self {
        if indent.is_empty() {
            Self::Root
        } else {
            Self::Indented {
                indent,
                fixed: !code_indent(indent),
            }
        }
    }
}

// Only move a guest that has Markdown structure outside indented code.
// Headings and thematic breaks alone can also be comments in a listing.
fn layout<'a>(indent: &'a str, document: &Document<'_>) -> Option<Layout<'a>> {
    if document.source().starts_with('\u{feff}') {
        return None;
    }
    if header_end(document).is_some() {
        // Dedenting must not turn ordinary text into a header.
        return indent.is_empty().then_some(Layout::FrontMatter);
    }
    let code_margin = code_indent(indent);
    let markdown = document.blocks.iter().any(|block| match block.kind {
        BlockKind::Blank | BlockKind::IndentedCode(_) | BlockKind::Recovery(_) => false,
        BlockKind::Paragraph(_)
        | BlockKind::Html
        | BlockKind::Heading(_)
        | BlockKind::ThematicBreak
        | BlockKind::Ignore(_) => !code_margin,
        _ => true,
    });
    markdown.then(|| Layout::body(indent))
}

fn header_end(document: &Document<'_>) -> Option<usize> {
    let BlockKind::FrontMatter(header) = &document.blocks.first()?.kind else {
        return None;
    };
    Some(header.closing.end as usize)
}

#[cfg(feature = "bridge")]
pub(crate) fn plugin_layout(quasi: TemplateQuasi<'_>) -> Option<Layout<'_>> {
    let text = markdown_text(quasi)?;
    let options = SyntaxOptions::default();
    let indent = candidate_margin(text, options);
    // Ordinary prose needs no second Markdown parse before delegation.
    let start = text.strip_prefix(indent).unwrap_or(text);
    let header = swc_next_formatter_host::FrontMatter::has_prefix(start);
    if !header
        && !start.starts_with('\u{feff}')
        && text
            .lines()
            .find(|line| !line.trim().is_empty())
            .is_some_and(|line| !code_indent(line))
    {
        return Some(Layout::body(indent));
    }
    let body;
    let source = if indent.is_empty() {
        text
    } else {
        body = dedent(text, indent);
        &body
    };
    let document = options.parse(source);
    let layout = layout(indent, &document)?;
    // Prettier looks for a delimiter prefix, even inside a longer
    // thematic break. Delegate only if both parsers agree on the boundary.
    if header && prettier_header_end(source) != header_end(&document) {
        return None;
    }
    Some(layout)
}

#[cfg(feature = "bridge")]
fn prettier_header_end(source: &str) -> Option<usize> {
    let (opening, _) = source.split_once('\n')?;
    let closing = if opening.starts_with("---") {
        "\n---"
    } else {
        "\n+++"
    };
    if let Some(start) = source.find(closing) {
        return Some(start + closing.len());
    }
    let tag = opening.strip_prefix("---")?.trim();
    if matches!(tag, "" | "yaml") {
        return source.find("\n...").map(|start| start + "\n...".len());
    }
    None
}

fn candidate_margin(text: &str, options: SyntaxOptions) -> &str {
    let indent = common_indent(text);
    let fixed = !code_indent(indent);
    // Even a short prefix can be part of a later code block's four columns.
    // Format those documents at the Markdown root, with their original spaces.
    if indent.is_empty()
        || fixed && has_top_level_indented_code(text, options)
        || !fixed && !text.starts_with('\n')
    {
        return "";
    }
    indent
}

fn has_top_level_indented_code(text: &str, options: SyntaxOptions) -> bool {
    // Lines inside a fence, list or paragraph can also reach four columns.
    text.lines()
        .any(|line| code_indent(line) && !line.trim().is_empty())
        && options
            .parse(text)
            .blocks
            .iter()
            .any(|block| matches!(block.kind, BlockKind::IndentedCode(_)))
}

fn common_indent(text: &str) -> &str {
    let mut lines = text.split('\n').filter(|line| !line.trim().is_empty());
    let Some(first) = lines.next() else { return "" };
    let mut indent = &first[..first.len() - first.trim_start_matches([' ', '\t']).len()];
    for line in lines {
        if indent.is_empty() {
            break;
        }
        let width = indent
            .bytes()
            .zip(line.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        indent = &indent[..width];
    }
    indent
}
