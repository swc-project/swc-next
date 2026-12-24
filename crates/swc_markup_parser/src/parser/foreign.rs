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
        match (self, name) {
            (Self::AnnotationXml, "svg") => Namespace::Svg,
            (Self::AnnotationXml, _) | (Self::MathText, "mglyph" | "malignmark") => {
                Namespace::MathMl
            }
            (Self::MathText | Self::Inherit(Namespace::Html), "svg") => Namespace::Svg,
            (Self::MathText | Self::Inherit(Namespace::Html), "math") => Namespace::MathMl,
            (Self::MathText, _) => Namespace::Html,
            (Self::Inherit(ns), _) => ns,
        }
    }
}

pub(super) fn html_encoding(value: &str) -> bool {
    value.eq_ignore_ascii_case("text/html") || value.eq_ignore_ascii_case("application/xhtml+xml")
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
