//! The HTML and inline-helper subset of embedded Handlebars templates.
//! Blocks, raw sections and whitespace control need a Handlebars grammar.
use super::*;

/// Format a fragment of static tags, text and inline Handlebars helpers.
/// Decline the whole fragment when its boundaries cannot be preserved.
pub fn handlebars_to_doc<'a>(
    context: FormatContext<'a, '_>,
    source: &'a str,
    single_quote: bool,
) -> Option<Doc<'a>> {
    let source = source.trim_ascii();
    // The fragment grammar recognizes HTML and balanced double braces,
    // without interpreting a top-level element as a Vue SFC block.
    let entries = syntax::parse(source, Dialect::Vue, true);
    if entries.iter().any(|e| e.damaged) || source.contains("{{{") {
        return None;
    }
    let (root, _) = split(&entries)?;
    let mut w = Writer::new(context.allocator());
    let quote = if single_quote { "'" } else { "\"" };
    children(source, root.children, quote, &mut w)?;
    Some(w.finish())
}

fn children<'a>(
    source: &'a str,
    nodes: &[syntax::Entry],
    quote: &'static str,
    w: &mut Writer<'a>,
) -> Option<()> {
    for node in siblings(nodes) {
        let text = node.text(source);
        match node.kind {
            R(S::Element(_)) => {
                let (tag, rest) = split(node.children)?;
                let name = tag.tag_name(source);
                if matches!(name, "pre" | "textarea" | "script" | "style") {
                    return None;
                }
                let mut cursor = tag.span.start as usize;
                for attr in siblings(tag.children).filter(|n| n.kind == R(S::Attribute)) {
                    if let Some(value) = attr.find(R(S::AttributeValue)) {
                        w.literal_text(&source[cursor..value.span.start as usize]);
                        quoted(value.text(source), quote, w);
                        cursor = value.span.end as usize;
                    }
                }
                w.literal_text(&source[cursor..tag.span.end as usize]);
                if let Some(end) = siblings(rest).last() {
                    if end.kind != R(S::EndTag) {
                        return None;
                    }
                    let body = &rest[..rest.len() - end.children.len() - 1];
                    w.indent(|w| children(source, body, quote, w))?;
                    w.literal_text(end.text(source));
                }
            }
            R(S::Interpolation) => {
                let expr = node.find(T(K::Expression))?.text(source).trim_ascii();
                let mut args = expression::parts(expr, " ").filter(|part| !part.is_empty());
                let name = args.next()?;
                if !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '@' | '.' | '/' | '-'))
                    || name.starts_with('/')
                    || name == "else"
                    || expr.ends_with('~')
                {
                    return None;
                }
                w.group(false, |w| {
                    w.text("{{");
                    w.text(name);
                    w.indent(|w| {
                        for arg in args {
                            w.line();
                            if let Some((key, value)) =
                                swc_next_markup_parser::split_expression_once(arg, "=")
                            {
                                w.text(key);
                                w.text("=");
                                quoted(value, quote, w);
                            } else {
                                quoted(arg, quote, w);
                            }
                        }
                    });
                    w.soft_line();
                    w.text("}}");
                });
            }
            T(K::Text) if text.trim_ascii().is_empty() && text.contains(['\r', '\n']) => {
                w.hard_line()
            }
            T(K::Text | K::Entity | K::Comment) => w.literal_text(text),
            _ => return None,
        }
    }
    Some(())
}

fn quoted<'a>(raw: &'a str, quote: &'static str, w: &mut Writer<'a>) {
    let value = syntax::unquote(raw);
    if raw.len() == value.len() || value.contains(quote) || value.contains('\\') {
        w.literal_text(raw);
    } else {
        w.text(quote);
        w.literal_text(value);
        w.text(quote);
    }
}
