//! Standalone XML, including SVG, XHTML and MathML. Qualified names keep
//! their source spelling and all nonempty elements require an end tag.

use super::{
    AttributeSyntax, ChildNamespace, Content, Context, Element, Grammar, Namespace, TagSyntax,
};

pub(super) struct Xml;

impl Grammar for Xml {
    const ROOT: Context = Context {
        namespace: ChildNamespace::Inherit(Namespace::Xml),
        literal: true,
    };
    const ATTRIBUTES: AttributeSyntax = AttributeSyntax {
        require_quoted: true,
        ..AttributeSyntax::PLAIN
    };

    fn tag_syntax(&self) -> TagSyntax {
        TagSyntax::Strict
    }

    fn element<'a>(&mut self, name: &'a str, _parent: ChildNamespace) -> Element<'a> {
        Element {
            key: name.into(),
            namespace: Namespace::Xml,
            content: Content::Normal,
        }
    }
}
