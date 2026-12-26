//! HTML element names and default display categories for whitespace handling.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Display {
    Inline,
    InlineBlock,
    Block,
    Table,
    Hidden,
}

impl Display {
    pub(super) fn block(self) -> bool {
        matches!(self, Self::Block | Self::Table)
    }
}

fn block_tag(name: &str) -> bool {
    matches!(
        name,
        "html"
            | "head"
            | "body"
            | "title"
            | "meta"
            | "base"
            | "link"
            | "script"
            | "style"
            | "noscript"
            | "address"
            | "article"
            | "aside"
            | "blockquote"
            | "details"
            | "dialog"
            | "div"
            | "dl"
            | "dt"
            | "dd"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "hr"
            | "li"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "search"
            | "section"
            | "summary"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "caption"
            | "colgroup"
            | "col"
            | "ul"
            | "datalist"
            | "select"
            | "option"
            | "optgroup"
            | "template"
            | "legend"
            | "frameset"
            | "frame"
    )
}

impl<'a> Formatter<'a, '_> {
    pub(crate) fn known_html_tag(name: &str) -> bool {
        block_tag(name)
            || matches!(
                name,
                "a" | "abbr"
                    | "area"
                    | "audio"
                    | "b"
                    | "bdi"
                    | "bdo"
                    | "br"
                    | "button"
                    | "canvas"
                    | "cite"
                    | "code"
                    | "data"
                    | "del"
                    | "dfn"
                    | "em"
                    | "embed"
                    | "i"
                    | "iframe"
                    | "img"
                    | "input"
                    | "ins"
                    | "kbd"
                    | "label"
                    | "map"
                    | "mark"
                    | "meter"
                    | "object"
                    | "output"
                    | "param"
                    | "picture"
                    | "progress"
                    | "q"
                    | "rp"
                    | "rt"
                    | "ruby"
                    | "s"
                    | "samp"
                    | "slot"
                    | "small"
                    | "source"
                    | "span"
                    | "strong"
                    | "sub"
                    | "sup"
                    | "textarea"
                    | "time"
                    | "track"
                    | "u"
                    | "var"
                    | "video"
                    | "wbr"
                    | "listing"
                    | "plaintext"
                    | "xmp"
                    | "marquee"
                    | "center"
                    | "dir"
            )
    }

    pub(crate) fn element_name(&self, name: &'a str, html: bool) -> &'a str {
        if !html || !name.as_bytes().iter().any(u8::is_ascii_uppercase) {
            return name;
        }
        let lower = name.to_ascii_lowercase();
        if Self::known_html_tag(&lower) {
            self.context.allocator().alloc_str(&lower)
        } else {
            name
        }
    }

    pub(crate) fn html_layout(&self) -> bool {
        matches!(
            self.dialect(),
            Dialect::Html | Dialect::Vue | Dialect::Angular
        )
    }

    pub(super) fn display(&self, name: &str, ns: Namespace, position: Position<'_>) -> Display {
        use Display::*;
        let html = self.html_layout();
        if html {
            if position.top && self.dialect() == Dialect::Vue && !self.html_document {
                return Block;
            }
            if let Some(value) = position
                .comment
                .and_then(|value| value.strip_prefix("display:"))
            {
                match value.trim() {
                    "inline" => return Inline,
                    "block" => return Block,
                    "none" => return Hidden,
                    "table" => return Table,
                    _ => {}
                }
            }
            if ns == Namespace::Svg {
                // A text element starts a new run, but nested spans and
                // links continue it without introducing word boundaries.
                return match name {
                    "svg" => InlineBlock,
                    "tspan" | "textPath" | "a" => Inline,
                    _ => Block,
                };
            }
        }
        if self.dialect() == Dialect::Astro && matches!(name, "br" | "Fragment" | "") {
            return Block;
        }
        if self.dialect() == Dialect::Svelte && name.starts_with(char::is_uppercase) {
            return Inline;
        }
        match self.options.html_whitespace_sensitivity {
            HtmlWhitespaceSensitivity::Strict => return Inline,
            HtmlWhitespaceSensitivity::Ignore => return Block,
            HtmlWhitespaceSensitivity::Css => {}
        }
        if ns != Namespace::Html {
            return match ns {
                Namespace::Svg if !matches!(name, "svg" | "text" | "tspan" | "textPath" | "a") => {
                    Block
                }
                Namespace::Xml => Block,
                _ => Inline,
            };
        }
        let lower;
        let name = if self.html_document && name.as_bytes().iter().any(u8::is_ascii_uppercase) {
            lower = name.to_ascii_lowercase();
            lower.as_str()
        } else {
            name
        };
        if html {
            match name {
                "audio" | "button" | "input" | "marquee" | "meter" | "object" | "progress"
                | "select" | "video" => return InlineBlock,
                "area" | "base" | "basefont" | "datalist" | "head" | "link" | "meta"
                | "noembed" | "noframes" | "rp" | "style" | "title" => return Hidden,
                "script" if self.html_document && !(position.top && self.metadata_only) => {
                    return Hidden;
                }
                "table" | "thead" | "tbody" | "tr" | "tfoot" | "caption" | "col" | "colgroup" => {
                    return Table;
                }
                "template" | "noscript" | "frameset" | "frame" => return Inline,
                "param" | "source" | "track" | "center" | "dir" | "listing" | "xmp"
                | "plaintext" => return Block,
                _ => {}
            }
        }
        if block_tag(name) { Block } else { Inline }
    }

    // A document containing only metadata can separate adjacent scripts.
    // In mixed content, whitespace around hidden elements is visible.
    pub(crate) fn has_only_metadata(&self, nodes: &[syntax::Entry]) -> bool {
        siblings(nodes).all(|node| match node.kind {
            T(K::Text) => node.text(self.source).trim_ascii().is_empty(),
            T(K::Comment | K::Doctype | K::ProcessingInstruction) => true,
            R(S::Element(Namespace::Html)) => {
                let tag = node.find(R(S::StartTag)).unwrap();
                self.display(
                    tag.tag_name(self.source),
                    Namespace::Html,
                    Position::default(),
                ) == Display::Hidden
            }
            _ => false,
        })
    }

    pub(crate) fn block_child(&self, node: Node<'_>, position: Position<'_>) -> bool {
        match node.kind {
            R(S::Element(ns)) => {
                let tag = node.find(R(S::StartTag)).unwrap();
                self.display(tag.tag_name(self.source), ns, position)
                    .block()
            }
            T(K::ProcessingInstruction) => !self.html_document,
            R(S::Block(_) | S::FrontMatter) | T(K::Doctype | K::Declaration) => true,
            _ => false,
        }
    }
}
