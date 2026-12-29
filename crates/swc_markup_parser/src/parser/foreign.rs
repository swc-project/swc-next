//! SVG and MathML embedded in HTML and component templates.
//! Only the child context switches at an integration point. The element
//! itself keeps its namespace until its closing event.

use super::Namespace;

/// Some MathML integration points depend on the incoming start tag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChildNamespace {
    Inherit(Namespace),
    MathText,
    AnnotationXml,
}

impl ChildNamespace {
    pub(super) fn resolve(self, name: &str) -> Namespace {
        match self {
            Self::Inherit(Namespace::Html) => html_child(name),
            Self::Inherit(ns) => ns,
            Self::MathText if matches!(name, "mglyph" | "malignmark") => Namespace::MathMl,
            Self::MathText => html_child(name),
            Self::AnnotationXml if name == "svg" => Namespace::Svg,
            Self::AnnotationXml => Namespace::MathMl,
        }
    }
}

fn html_child(name: &str) -> Namespace {
    match name {
        "svg" => Namespace::Svg,
        "math" => Namespace::MathMl,
        _ => Namespace::Html,
    }
}

pub(super) fn html_encoding(value: &[u8]) -> bool {
    value.eq_ignore_ascii_case(b"text/html") || value.eq_ignore_ascii_case(b"application/xhtml+xml")
}

pub(super) fn children(ns: Namespace, name: &str, html_annotation: bool) -> ChildNamespace {
    match (ns, name) {
        (Namespace::Svg, "foreignobject" | "desc" | "title") => {
            ChildNamespace::Inherit(Namespace::Html)
        }
        (Namespace::MathMl, "mi" | "mo" | "mn" | "ms" | "mtext") => ChildNamespace::MathText,
        (Namespace::MathMl, "annotation-xml") if html_annotation => {
            ChildNamespace::Inherit(Namespace::Html)
        }
        (Namespace::MathMl, "annotation-xml") => ChildNamespace::AnnotationXml,
        _ => ChildNamespace::Inherit(ns),
    }
}
