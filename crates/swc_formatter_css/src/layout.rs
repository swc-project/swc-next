//! Layout of CSS rules, declarations and component lists. Only add whitespace
//! at known grammar boundaries. In particular, a comment between two simple
//! selectors is not a descendant combinator.

mod arguments;
mod component;
mod declaration;
mod directive;
mod preprocessor;
mod range;
mod selector;
mod text;
mod value;

use swc_next_css_parser::{AtRuleKind as At, Span, SyntaxKind as S, TokenKind as K, span_text};
use swc_next_formatter_core::Writer;

use crate::{
    Boundary, Document, Error, SyntaxOptions,
    syntax::{
        self, Entry,
        Kind::{Region, Token},
        Node, siblings,
    },
};

const CSS_SPACE: [char; 5] = [' ', '\t', '\n', '\r', '\u{c}'];

pub(super) struct Formatter<'a, const EXTENDED: bool> {
    source: &'a str,
    options: SyntaxOptions,
    properties: Properties,
    pub(super) template: bool,
    context: Context,
    flat: bool,
    spelling: Spelling,
    property_interpolation: bool,
    keep_nested_quotes: bool,
}

// Preprocessor object keys and font feature value names are case-sensitive.
// ICSS bindings also expose their values as strings to the importing module.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Properties {
    Style,
    CaseSensitive,
    Module,
}

// Bindings and SassScript expressions can be interpolated into a
// case-sensitive identifier. Untyped custom properties can also expose
// exact numeric spelling to style().
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spelling {
    Css,
    LessBinding,
    SassScript,
    Literal,
}

// Ordinary style rules inherit their enclosing directive. A nested
// directive starts its own layout context.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Normal,
    AtRule,
    FontFeatureValues,
    Keyframes,
    Control,
    CustomMedia,
}

#[derive(Default)]
struct Items {
    end: Option<u32>,
    ignore: bool,
    conditional: bool,
    attribute: bool,
    template_prefix: bool,
    // Verbatim, unterminated declarations own all trivia up to the '}'.
    owns_closing_gap: bool,
    // At the end of an embedded input the enclosing document supplies the break.
    trim_final_lines: bool,
}

impl Items {
    fn literal_tail<'a>(&self, w: &mut Writer<'a>, text: &'a str) {
        w.literal_text(if self.trim_final_lines {
            text.trim_end_matches(['\r', '\n'])
        } else {
            text
        });
    }

    fn finish_document(&self, w: &mut Writer<'_>, source: &str) {
        if self.end.is_some() {
            if self.owns_closing_gap {
                if !source.ends_with(['\n', '\r']) {
                    w.literal_line();
                }
            } else {
                w.hard_line();
            }
        }
    }
}

// A long comment or data URL can be a single borrowed text instruction.
// Keep the first chunk in the estimate even if it starts with a license.
// Sample later chunks for rule, statement or list separators.
fn estimated_layout_bytes(source: &str) -> usize {
    const CHUNK: usize = 64 * 1024;
    let (chunks, _) = source.as_bytes().as_chunks::<CHUNK>();
    let sparse = chunks
        .iter()
        .skip(1)
        .map(|chunk| &chunk[..128])
        .filter(|s| !s.contains(&b'{') && !s.contains(&b';') && !s.contains(&b','))
        .count();
    source.len() - sparse * CHUNK
}

// Return (slash, backslash) for the comment and escape checks. After
// finding either byte, only the remaining suffix can contain the other.
fn slashes(text: &str) -> (bool, bool) {
    let bytes = text.as_bytes();
    let Some(first) = memchr::memchr2(b'/', b'\\', bytes) else {
        return (false, false);
    };
    let rest = &bytes[first + 1..];
    if bytes[first] == b'/' {
        (true, memchr::memchr(b'\\', rest).is_some())
    } else {
        (memchr::memchr(b'/', rest).is_some(), true)
    }
}

fn starts_charset(source: &str) -> bool {
    source
        .as_bytes()
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"@charset"))
}

fn module_selector(head: &str) -> bool {
    let Some(pseudo) = head.strip_prefix(':') else {
        return false;
    };
    pseudo.starts_with("import(")
        || pseudo.strip_prefix("export").is_some_and(|tail| {
            let tail = tail.trim_start_matches(CSS_SPACE);
            tail.is_empty() || tail.starts_with(['{', '/'])
        })
}

fn control_directive(name: &str) -> bool {
    matches!(name, "@if" | "@else" | "@while" | "@for" | "@each")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Selector,
    Condition,
    Feature,
    Directive,
    Attribute,
    Object,
    Font,
    Grid,
    Media,
    Import,
    Value,
    Math,
    Arguments,
    Map,
    List,
    MapKey,
    ArgumentList,
    Configuration,
    Url,
    Control,
}

impl<'a, const EXTENDED: bool> Formatter<'a, EXTENDED> {
    pub fn new(source: &'a str, options: SyntaxOptions) -> Self {
        Self {
            source,
            options,
            properties: Properties::Style,
            template: false,
            context: Context::Normal,
            flat: false,
            spelling: Spelling::Css,
            // A mixin can supply a property read by ${name} or $name
            // elsewhere in the file, even outside a formatted range. The
            // attribute suffix operator ($=) is not a property lookup.
            property_interpolation: EXTENDED
                && options.dialect == crate::Dialect::Less
                && source.split('$').skip(1).any(|tail| !tail.starts_with('=')),
            keep_nested_quotes: false,
        }
    }

    // The expression may be consumed outside its declaration, even by a
    // different module. Preserve observable case at the point of definition.
    fn binding(&self) -> Self {
        Self {
            spelling: if self.options.dialect == crate::Dialect::Scss {
                Spelling::SassScript
            } else {
                Spelling::LessBinding
            },
            ..*self
        }
    }

    fn newline(&self, from: u32, to: u32) -> bool {
        span_text(self.source, from..to).contains(['\n', '\r', '\u{c}'])
    }

    fn text(&self, span: Span) -> &'a str {
        span_text(self.source, span)
    }

    pub fn document(&self, w: &mut Writer<'a>, document: Document) -> Result<(), Error> {
        if document.boundary == Boundary::Attribute {
            return self.style_attribute(w, document.root);
        }
        let mut items = Items::default();
        // Allow for extra groups in Less arguments and for the denser
        // layouts of SCSS maps and named arguments.
        let bytes = estimated_layout_bytes(self.source);
        let body_instructions = match self.options.dialect {
            crate::Dialect::Css | crate::Dialect::PostCss => bytes / 3,
            crate::Dialect::Less => bytes / 4 + bytes / 8,
            crate::Dialect::Scss => bytes / 2,
        };
        // The separator after front matter is deferred until the first CSS item.
        let header_breaks = if document.has_front_matter { 2 } else { 0 };
        w.reserve_instructions(body_instructions + header_breaks);
        syntax::parse(self.source, self.options.dialect, document.root, |node| {
            if items.end.is_none() && node.kind != Token(K::Semicolon) {
                if document.has_front_matter {
                    w.hard_line();
                    w.hard_line();
                } else if node.span.start > 0 && !self.source.starts_with('\u{feff}') {
                    // Only byte zero has BOM or encoding declaration semantics.
                    let first = self.text(node.span);
                    if first.starts_with('\u{feff}') || starts_charset(first) {
                        w.literal_text(span_text(self.source, 0..node.span.start));
                    }
                }
            }
            items.trim_final_lines =
                document.boundary != Boundary::File && node.span.end as usize == self.source.len();
            self.item(w, &mut items, node);
        })?;
        if document.boundary == Boundary::File {
            if document.has_front_matter && items.end.is_none() {
                w.hard_line();
            } else {
                items.finish_document(w, self.source);
            }
        }
        Ok(())
    }

    fn style_attribute(&self, w: &mut Writer<'a>, root: syntax::Root) -> Result<(), Error> {
        if self.source.is_empty() {
            return Ok(());
        }
        let mut items = Items {
            attribute: true,
            ..Items::default()
        };
        w.group(false, |w| {
            w.indent(|w| {
                w.soft_line();
                syntax::parse(self.source, self.options.dialect, root, |node| {
                    self.item(w, &mut items, node)
                })
            })?;
            w.soft_line();
            Ok(())
        })
    }

    fn ignore_comment(&self, node: Node<'_>) -> bool {
        let text = self.text(node.span);
        let body = if EXTENDED && node.kind == Token(K::LineComment) {
            &text[2..]
        } else {
            &text[2..text.len() - 2]
        };
        body.trim() == "prettier-ignore"
    }

    fn item(&self, w: &mut Writer<'a>, items: &mut Items, node: Node<'_>) {
        if node.kind == Token(K::Semicolon) {
            return;
        }
        let comment = matches!(node.kind, Token(K::Comment | K::LineComment));
        let directive = (node.kind == Region(S::AtRule(At::Scss))).then(|| self.text(node.span));
        if let Some(start) = items.end {
            let gap = span_text(self.source, start..node.span.start);
            if (comment && !gap.contains(['\n', '\r', '\u{c}']))
                || (items.conditional && directive.is_some_and(|text| text.starts_with("@else")))
            {
                w.space();
            } else if items.attribute && !blank_line(gap) {
                w.line();
            } else {
                w.hard_line();
                if blank_line(gap) {
                    w.hard_line();
                }
            }
        }
        items.end = Some(node.span.end);
        items.conditional = directive.is_some_and(|text| {
            (text.starts_with("@if") || text.starts_with("@else")) && text.ends_with('}')
        });
        if comment {
            let text = self.text(node.span);
            w.literal_text(text);
            if EXTENDED && self.template && text.starts_with("/*\u{e001}") {
                items.template_prefix = true;
                items.ignore = false;
            } else {
                items.ignore |= self.ignore_comment(node);
            }
            return;
        }
        let ignore = std::mem::take(&mut items.ignore);
        if EXTENDED && self.template {
            let prefixed = std::mem::take(&mut items.template_prefix);
            if !ignore
                && node.kind == Region(S::Declaration)
                && self.open_template_declaration(w, node, prefixed)
            {
                return;
            }
        }
        match node.kind {
            Region(S::VariableDeclaration) if EXTENDED => {
                self.binding().declaration(w, node, items, ignore)
            }
            Region(S::CustomProperty)
                if EXTENDED && self.options.dialect == crate::Dialect::Less =>
            {
                Self {
                    spelling: Spelling::Literal,
                    ..*self
                }
                .declaration(w, node, items, ignore)
            }
            Region(
                S::Declaration | S::CustomProperty | S::VariableDeclaration | S::PropertyGroup,
            ) => self.declaration(w, node, items, ignore),
            Region(S::MixinCall) if EXTENDED && !ignore => {
                let last = siblings(node.children).last().unwrap();
                let terminated = last.kind == Token(K::Semicolon);
                let content = if terminated {
                    &node.children[..node.children.len() - 1]
                } else {
                    node.children
                };
                if content
                    .last()
                    .is_some_and(|n| n.kind == Token(K::LineComment))
                {
                    self.verbatim(w, items, self.text(node.span));
                } else {
                    self.binding().statement(w, content, terminated);
                }
            }
            Region(S::QualifiedRule) if !ignore => self.rule(w, node),
            Region(S::AtRule(At::Scss))
                if EXTENDED && !ignore && self.options.dialect == crate::Dialect::Scss =>
            {
                self.binding().at_rule(w, node, At::Scss, items)
            }
            Region(S::AtRule(at)) if !ignore => self.at_rule(w, node, at, items),
            _ => self.verbatim(w, items, self.text(node.span)),
        }
    }

    fn verbatim(&self, w: &mut Writer<'a>, items: &mut Items, text: &'a str) {
        items.literal_tail(w, text);
        // An omitted terminator can leave the final line break inside the
        // prelude. Do not add it again at the end of this block or document.
        if EXTENDED && text.ends_with(CSS_SPACE) {
            items.owns_closing_gap = true;
        }
    }

    fn nested(&self) -> Self {
        Self {
            spelling: Spelling::Css,
            keep_nested_quotes: false,
            ..*self
        }
    }

    fn at_rule_body(&self, at: At, name: &str) -> Self {
        let mut body = Self {
            context: Context::AtRule,
            ..*self
        };
        match at {
            At::Keyframes => body.context = Context::Keyframes,
            // Only the inner blocks map author-defined names to feature indices.
            // The outer rule can have ordinary descriptors such as font-display.
            At::Descriptors if !EXTENDED => {
                if self.context == Context::FontFeatureValues {
                    body.properties = Properties::CaseSensitive;
                } else if name.eq_ignore_ascii_case("@font-feature-values") {
                    body.context = Context::FontFeatureValues;
                }
            }
            _ => {}
        }
        body
    }

    // Keep the separator and opening brace in a single text instruction.
    // A trailing line comment must end before the brace.
    fn open_rule_block(w: &mut Writer<'a>, prelude: Node<'_>) {
        if EXTENDED
            && prelude
                .children
                .last()
                .is_some_and(|n| n.kind == Token(K::LineComment))
        {
            w.hard_line();
            w.text("{");
        } else {
            w.text(" {");
        }
    }

    fn block(&self, w: &mut Writer<'a>, block: Node<'_>) {
        w.text("{");
        self.finish_block(w, block);
    }

    fn finish_block(&self, w: &mut Writer<'a>, block: Node<'_>) {
        let body = inside(block);
        if body.iter().all(|n| n.kind == Token(K::Semicolon)) {
            w.hard_line();
        } else {
            let mut items = Items::default();
            w.indent(|w| {
                w.hard_line();
                let nested = self.nested();
                for node in siblings(body) {
                    nested.item(w, &mut items, node);
                }
            });
            if !items.owns_closing_gap {
                w.hard_line();
            }
        }
        w.text("}");
    }

    fn rule(&self, w: &mut Writer<'a>, rule: Node<'_>) {
        let mut children = siblings(rule.children);
        let list = children.next().unwrap();
        let block = children.next().unwrap();
        let head = self.text(list.span);
        let (slash, escaped) = slashes(head);
        let commented = EXTENDED && slash && head.contains("/*");
        // A gap after a hex escape can be its terminator. Keep selector
        // comments at their exact position, including around combinators.
        if EXTENDED
            && slash
            && list
                .children
                .iter()
                .any(|n| n.kind == Token(K::LineComment))
        {
            let selector = head.trim_end_matches(CSS_SPACE);
            w.literal_text(selector);
            Self::open_rule_block(w, list);
        } else if EXTENDED
            && self.options.dialect == crate::Dialect::Less
            && !commented
            && list
                .children
                .iter()
                .any(|n| n.kind == Token(K::Ident) && self.text(n.span) == "when")
        {
            let mut continuation = None;
            for n in siblings(list.children) {
                if n.kind == Token(K::Comma) {
                    w.text(",");
                    continuation = Some(n.span.end);
                    continue;
                }
                if let Some(after) = continuation {
                    if let Some(first) = n.children.first()
                        && first.kind == Region(S::Parentheses)
                    {
                        let gap = span_text(self.source, after..first.span.start);
                        if gap.is_empty() || gap.contains(['\n', '\r']) {
                            w.space();
                        } else {
                            w.text(gap);
                        }
                    } else {
                        w.hard_line();
                    }
                }
                self.less_signature(w, n.children);
            }
            w.text(" {");
        } else if escaped
            && (EXTENDED
                || list.children.iter().any(|n| {
                    matches!(n.kind, Token(kind) if kind != K::String)
                        && self.text(n.span).contains('\\')
                })
                || head.contains("\\\n")
                || head.contains("\\\r"))
            || commented
        {
            if commented && head.contains(['\r', '\n']) {
                w.literal_text(head.trim_end_matches(CSS_SPACE));
                w.hard_line();
            } else {
                w.literal_text(head);
            }
            w.text("{");
        } else if slash && list.children.iter().any(|n| n.kind == Token(K::Comment)) {
            w.literal_text(head.trim_matches(CSS_SPACE));
            w.text(" {");
        } else {
            let mut after_comma = false;
            let mut interpolated = false;
            for selector in siblings(list.children) {
                if selector.kind == Token(K::Comma) {
                    if EXTENDED
                        && list
                            .children
                            .last()
                            .is_some_and(|n| n.span == selector.span)
                    {
                        continue;
                    }
                    w.text(",");
                    after_comma = true;
                } else {
                    // An interpolation can itself expand to a selector list.
                    // Keep the author's inline comma spacing after it.
                    if after_comma
                        && interpolated
                        && let Some(first) = selector.children.first()
                        && !self.newline(selector.span.start, first.span.start)
                    {
                        if selector.span.start < first.span.start {
                            w.space();
                        }
                        after_comma = false;
                    }
                    self.selector(w, selector, after_comma);
                    interpolated =
                        EXTENDED && self.template && self.text(selector.span).contains('\u{e000}');
                    after_comma = false;
                }
            }
            Self::open_rule_block(w, list);
        }
        if module_selector(head) {
            Self {
                properties: Properties::Module,
                ..*self
            }
            .finish_block(w, block);
        } else {
            self.finish_block(w, block);
            if EXTENDED
                && self.options.dialect == crate::Dialect::Less
                && list
                    .children
                    .get(1)
                    .is_some_and(|e| e.kind == Region(S::Interpolation))
                && list
                    .children
                    .windows(2)
                    .any(|e| e[0].kind == Token(K::Colon) && e[1].kind == Region(S::Interpolation))
            {
                w.text(";");
            }
        }
    }

    fn at_rule(&self, w: &mut Writer<'a>, rule: Node<'_>, at: At, items: &mut Items) {
        let mut children = siblings(rule.children);
        let keyword = children.next().unwrap();
        let prelude = children.next().unwrap();
        let tail = children.next();
        // An empty Sass block has no inner grammar to infer. Opaque bodies
        // with content, including comments, retain their original bytes.
        let block = tail.filter(|node| {
            node.kind == Region(S::Block)
                || EXTENDED
                    && self.options.dialect == crate::Dialect::Scss
                    && at == At::Unknown
                    && node.kind == Region(S::Braces)
                    && inside(*node).is_empty()
        });
        let name = self.text(keyword.span);
        // Sass directives are case-sensitive. Lowercasing an unknown
        // at-rule can turn it into a module load or an import.
        if EXTENDED
            && self.options.dialect == crate::Dialect::Scss
            && (name.bytes().any(|c| c.is_ascii_uppercase())
                || prelude.children.first().is_some_and(|n| {
                    n.kind == Region(S::Interpolation) && keyword.span.end == n.span.start
                }))
        {
            self.verbatim(w, items, self.text(rule.span));
            return;
        }
        let known = matches!(
            name,
            "@custom-media" | "@custom-selector" | "@apply" | "@mixin-content" | "@charset"
        );
        // Normalizing whitespace in a malformed encoding declaration at
        // byte zero can make the browser treat it as an encoding hint.
        if (name.eq_ignore_ascii_case("@charset")
            && rule.span.start == 0
            && !self.text(rule.span).starts_with("@charset \""))
            || (at == At::Unknown && !known && self.options.dialect != crate::Dialect::Scss)
            || block.is_none() && tail.is_some_and(|n| n.kind != Token(K::Semicolon))
        {
            self.verbatim(w, items, self.text(rule.span));
            return;
        }
        // A silent comment must never absorb a following delimiter. Keep
        // ambiguous preludes intact, especially before a block or semicolon.
        if EXTENDED
            && (at != At::Container && self.text(prelude.span).contains('\\')
                || prelude
                    .children
                    .iter()
                    .any(|n| n.kind == Token(K::LineComment))
                    && (prelude.children.windows(2).any(|p| {
                        p[0].kind == Token(K::LineComment) && p[1].kind == Token(K::Comma)
                    }) || tail.is_some()
                        && block.is_none()
                        && prelude
                            .children
                            .last()
                            .is_some_and(|n| n.kind == Token(K::LineComment))
                        || !matches!(at, At::Import | At::Descriptors)
                            && name != "@at-root"
                            && (name != "@each"
                                || prelude
                                    .children
                                    .last()
                                    .is_some_and(|n| n.kind == Token(K::LineComment)))
                            && (at != At::Unknown || known)
                            && (tail.is_some() || at != At::Scss)
                            && siblings(prelude.children).any(|n| n.kind == Token(K::LineComment))))
        {
            self.verbatim(w, items, self.text(rule.span));
            return;
        }
        if EXTENDED && at == At::Scss
            || EXTENDED
                && prelude
                    .children
                    .first()
                    .is_some_and(|n| n.kind == Token(K::Colon))
                && at == At::Unknown
                && !known
        {
            w.text(name);
        } else {
            text::lowercase(w, name);
        }
        // PostCSS treats an empty @else condition as an empty prelude.
        if !EXTENDED && name == "@else" && prelude.children.is_empty() && block.is_some() {
            w.space();
        }
        if !prelude.children.is_empty() {
            let parts = prelude.children;
            let page = at == At::Descriptors && name.eq_ignore_ascii_case("@page");
            if !(EXTENDED && at == At::Unknown && !known && parts[0].kind == Token(K::Colon)
                || !EXTENDED && page && self.text(prelude.span).starts_with(':'))
            {
                w.space();
            }
            // Interpolation and CSS Modules scope operators form part of
            // the name. Keep their token boundaries and comments intact.
            let raw_name = EXTENDED
                && self.options.dialect == crate::Dialect::Scss
                && matches!(at, At::Descriptors | At::Layer | At::Keyframes | At::Media)
                && parts.iter().any(|part| {
                    matches!(part.kind, Region(S::Interpolation) | Token(K::LineComment))
                        || at == At::Keyframes && part.kind == Token(K::Colon)
                });
            if raw_name
                // An escaped at-keyword can denote @page. Keep its prelude
                // intact without decoding the name a second time.
                || at == At::Descriptors && name.contains('\\')
                || at == At::Keyframes && parts[0].kind == Token(K::Delim('~'))
                || matches!(name, "@charset" | "@apply")
                || !EXTENDED
                    && (name == "@utility"
                        || matches!(at, At::Layer | At::Keyframes)
                        || at == At::Descriptors && parts[0].kind == Token(K::Comment))
                || EXTENDED
                    && self.options.dialect == crate::Dialect::Scss
                    && (matches!(name, "@error" | "@warn") || at == At::Unknown && !known)
                || (at == At::Import && !EXTENDED && parts[0].kind == Token(K::Ident))
            {
                w.literal_text(self.text(prelude.span).trim_matches(CSS_SPACE));
            } else if at == At::Scope || EXTENDED && page {
                self.sequence(w, parts, Mode::Selector);
            } else if at == At::Namespace || page || at == At::Keyframes {
                self.sequence(w, parts, Mode::Value);
            } else if !EXTENDED && matches!(name, "@mixin" | "@include" | "@function") {
                self.signature(w, parts);
            } else if name == "@custom-selector" {
                self.custom_selector(w, parts);
            } else if !EXTENDED && name == "@nest" && !value::contains_comma(parts) {
                w.indent(|w| self.compound(w, parts));
            } else if name == "@nest"
                || (name == "@at-root" && !matches!(parts[0].kind, Region(S::Parentheses)))
            {
                self.list(w, parts, Mode::Selector);
            } else if EXTENDED
                && at == At::Scss
                && control_directive(name)
                && let Some(body) = block
            {
                self.control(w, name, parts);
                Self {
                    context: Context::Control,
                    ..*self
                }
                .block(w, body);
                return;
            } else if EXTENDED && matches!(at, At::Scss | At::Import) {
                self.directive(w, name, parts, block.is_some(), tail.is_some());
                if block.is_none() {
                    return;
                }
            } else {
                let mode = match at {
                    At::Media if EXTENDED => Mode::Condition,
                    At::Media => Mode::Media,
                    At::Import => Mode::Import,
                    At::Supports | At::Container => Mode::Condition,
                    At::Scss if !EXTENDED => Mode::Directive,
                    _ if name == "@custom-media" => Mode::Feature,
                    _ => Mode::Value,
                };
                if !EXTENDED && name == "@custom-media" {
                    Self {
                        context: Context::CustomMedia,
                        ..*self
                    }
                    .css_list(w, parts, mode);
                } else if EXTENDED && at == At::Supports {
                    self.css_list(w, parts, Mode::Condition);
                } else if EXTENDED
                    && (at == At::Container
                        || at == At::Media
                            && self.options.dialect == crate::Dialect::Less
                            && parts.windows(2).any(|p| {
                                p[0].kind == Token(K::Comment)
                                    && p[1].kind == Region(S::Parentheses)
                            }))
                {
                    w.literal_text(self.text(prelude.span).trim_matches(CSS_SPACE));
                } else if EXTENDED && at == At::Media && !value::contains_comma(parts) {
                    Self {
                        flat: true,
                        ..*self
                    }
                    .sequence(w, parts, mode);
                } else {
                    self.list(w, parts, mode);
                }
            }
        }
        if let Some(block) = block {
            Self::open_rule_block(w, prelude);
            self.at_rule_body(at, name).finish_block(w, block);
        } else {
            w.text(";");
        }
    }

    fn list(&self, w: &mut Writer<'a>, nodes: &[Entry], mode: Mode) {
        if !EXTENDED {
            self.css_list(w, nodes, mode);
            return;
        }
        let can_break = siblings(nodes).any(|n| {
            n.kind == Token(K::Comma)
                || (mode == Mode::Selector && matches!(n.kind, Token(K::Delim('>' | '+' | '~'))))
        });
        if can_break {
            w.group(false, |w| w.indent(|w| self.sequence(w, nodes, mode)));
        } else {
            self.sequence(w, nodes, mode);
        }
    }

    fn sequence(&self, w: &mut Writer<'a>, nodes: &[Entry], mode: Mode) {
        let mut previous: Option<Node<'_>> = None;
        let mut after_parameter = false;
        if EXTENDED && !matches!(mode, Mode::Attribute | Mode::Selector) {
            self.dialect_sequence(w, nodes, mode);
            return;
        }
        for node in siblings(nodes) {
            if let Some(prev) = previous {
                if after_parameter {
                    w.space();
                } else if !EXTENDED
                    && prev.kind == Token(K::Comma)
                    && blank_line(span_text(self.source, prev.span.end..node.span.start))
                {
                    w.hard_line();
                    w.hard_line();
                } else if mode == Mode::Attribute {
                    if matches!(prev.kind, Token(K::Ident | K::String))
                        && node.kind == Token(K::Ident)
                        || EXTENDED
                            && self.options.dialect == crate::Dialect::Less
                            && prev.kind == Token(K::Delim('~'))
                            && node.kind == Token(K::String)
                            && prev.span.end < node.span.start
                    {
                        w.space();
                    }
                } else if EXTENDED && prev.kind == Token(K::LineComment)
                    || mode == Mode::Selector
                        && (prev.kind == Token(K::Comment)
                            || matches!(node.kind, Token(K::Comment | K::LineComment)))
                        && self.newline(prev.span.end, node.span.start)
                {
                    w.hard_line();
                } else if !EXTENDED
                    && mode == Mode::Value
                    && node.kind != Token(K::Comma)
                    && (prev.kind == Token(K::Comment) || node.kind == Token(K::Comment))
                {
                    w.space();
                } else {
                    separator::<EXTENDED>(w, prev, node, mode);
                }
                // Only named arguments have a colon separator. A pseudo-class
                // in an argument such as :extend(.link:hover) stays adjacent.
                after_parameter = mode == Mode::Arguments
                    && node.kind == Token(K::Colon)
                    && matches!(prev.kind, Token(K::Variable | K::AtKeyword));
            }
            self.component(w, node, previous, mode);
            previous = Some(node);
        }
    }
}

// Both delimiters are present because diagnostics abort document production.
fn inside<'t>(node: Node<'t>) -> &'t [Entry] {
    &node.children[1..node.children.len() - 1]
}

fn one_of(name: &str, names: &[&str]) -> bool {
    names.iter().any(|s| name.eq_ignore_ascii_case(s))
}

fn separator<const EXTENDED: bool>(w: &mut Writer<'_>, prev: Node<'_>, next: Node<'_>, mode: Mode) {
    let gap = prev.span.end < next.span.start;
    match (prev.kind, next.kind) {
        (_, Token(K::Colon)) if matches!(mode, Mode::Condition | Mode::Feature) => {}
        (Token(K::LineComment), _) if EXTENDED => w.hard_line(),
        (_, Token(K::LineComment)) if EXTENDED => w.space(),
        (_, Token(K::Semicolon)) if EXTENDED => {}
        (Token(K::Semicolon), _) if EXTENDED => w.line(),
        (Token(K::Colon), _) if matches!(mode, Mode::Map | Mode::Feature | Mode::Object) => {
            w.space()
        }
        (_, Token(K::Comma)) => {}
        (Token(K::Comma), _) => w.line(),
        (Token(K::Colon), _) if mode == Mode::Selector && !gap => {}
        (_, Token(K::Delim('>' | '+' | '~'))) if mode == Mode::Selector => w.line(),
        (Token(K::Delim('>' | '+' | '~')), _) if mode == Mode::Selector => w.space(),
        (Token(K::Colon), _) if mode == Mode::Condition => w.space(),
        (_, Token(K::Delim('!'))) if mode == Mode::Value => w.space(),
        (Token(K::Delim('<' | '>')), Token(K::Delim('=')))
            if matches!(mode, Mode::Condition | Mode::Feature) && !gap => {}
        (Token(K::Delim('<' | '>' | '=')), _) | (_, Token(K::Delim('<' | '>' | '=')))
            if mode == Mode::Condition =>
        {
            w.space()
        }
        // A sign can be part of a numeric token. Never manufacture a missing
        // space around '+' or '-' or reinterpret a signed operand as a sum.
        (_, Token(K::Delim('+' | '-'))) if mode == Mode::Math => {
            if gap {
                w.line();
            }
        }
        (Token(K::Delim('+' | '-')), _) if mode == Mode::Math => {
            if gap {
                w.space();
            }
        }
        (Token(K::Delim('*' | '/')), _) | (_, Token(K::Delim('*' | '/'))) if mode == Mode::Math => {
            w.space()
        }
        _ if gap => w.space(),
        _ => {}
    }
}

fn blank_line(gap: &str) -> bool {
    let mut bytes = gap.bytes().peekable();
    let mut line = false;
    while let Some(c) = bytes.next() {
        if matches!(c, b'\r' | b'\n' | 12) {
            if line {
                return true;
            }
            line = true;
            if c == b'\r' {
                bytes.next_if_eq(&b'\n');
            }
        }
    }
    false
}
