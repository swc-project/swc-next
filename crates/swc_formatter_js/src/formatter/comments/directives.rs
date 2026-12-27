//! Source directives used for raw content and embedded language selection.
use crate::formatter::{
    embedded_templates::{TemplateLanguage, annotated_templates},
    source::is_directive_whitespace,
};
use swc_next_ecma_ast::{Ast, Comment, CommentKind, Span};

pub(in crate::formatter) struct FileCommentAnalysis<'ast> {
    pub(in crate::formatter) annotated_templates: Box<[(u32, TemplateLanguage)]>,
    pub(in crate::formatter) has_head_annotations: bool,
    pub(in crate::formatter) suppressions: &'ast [Span],
}

impl<'ast> FileCommentAnalysis<'ast> {
    pub(in crate::formatter) fn new(
        ast: &Ast<'_>,
        allocator: &'ast swc_next_allocator::Allocator,
        embedded: bool,
    ) -> Self {
        let source = ast.source();
        let mut suppressions = allocator.vec::<Span>();
        let mut has_head_annotations = false;
        let mut markers = Vec::new();
        for (index, &comment) in ast.comments().iter().enumerate() {
            let span = comment.span;
            let raw = &source[span.start as usize..span.end as usize];
            has_head_annotations = has_head_annotations || is_head_annotation(source, comment);
            if embedded && let Some(language) = TemplateLanguage::from_comment(raw) {
                markers.push((index, language));
            }
            if strip_delimiters(raw, comment.kind).is_some_and(|value| {
                value.trim_matches(is_directive_whitespace) == "prettier-ignore"
            }) {
                suppressions.push(span);
            }
        }
        Self {
            annotated_templates: if markers.is_empty() {
                Box::default()
            } else {
                annotated_templates(ast, &markers)
            },
            has_head_annotations,
            suppressions: suppressions.into_bump_slice(),
        }
    }
}

fn is_head_annotation(source: &str, comment: Comment) -> bool {
    let span = comment.span;
    is_jsdoc(&source[span.start as usize..span.end as usize])
        || (comment.kind == CommentKind::Block && comment.is_annotation(source))
}

fn is_jsdoc(raw: &str) -> bool {
    raw.starts_with("/**") && !raw.starts_with("/***") && raw.len() > 4
}

impl crate::formatter::Formatter<'_, '_> {
    /// A change of the next token can redirect a JSDoc cast or an optimizer annotation.
    pub(in crate::formatter) fn is_head_annotation(&self, comment: Comment) -> bool {
        self.has_head_annotations && is_head_annotation(self.ast.source(), comment)
    }

    pub(in crate::formatter) fn is_jsdoc(&self, comment: Comment) -> bool {
        self.has_head_annotations && is_jsdoc(self.source(comment.span))
    }

    /// TypeScript only binds JSDoc that follows a line break in the leading
    /// trivia. Diagnostic directives can have JSDoc delimiters too, but depend
    /// on the next line's layout and must keep their existing treatment.
    pub(in crate::formatter) fn has_callable_jsdoc(&self, comments: &[Comment]) -> bool {
        let mut found = false;
        for &comment in comments.iter().rev() {
            let raw = self.source(comment.span);
            let tag = raw
                .rsplit(['\n', '\r', '\u{2028}', '\u{2029}'])
                .next()
                .unwrap()
                .trim_start_matches([' ', '\t'])
                .trim_start_matches(['/', '*'])
                .trim_start_matches([' ', '\t']);
            if tag.starts_with("@ts-ignore") || tag.starts_with("@ts-expect-error") {
                return false;
            }
            found |= is_jsdoc(raw);
            if found && self.source_position_starts_line(comment.span.start) {
                return true;
            }
        }
        false
    }

    pub(in crate::formatter) fn is_jsdoc_type_annotation(&self, comment: Comment) -> bool {
        self.is_jsdoc(comment)
            && self.source(comment.span).split('@').skip(1).any(|tag| {
                let name = tag
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next();
                matches!(name, Some("type" | "satisfies"))
            })
    }
}

// Match Comment::text for an already sliced comment.
#[inline]
fn strip_delimiters(raw: &str, kind: CommentKind) -> Option<&str> {
    match kind {
        CommentKind::Block => raw.strip_prefix("/*")?.strip_suffix("*/"),
        CommentKind::Line => raw
            .strip_prefix("//")
            .or_else(|| raw.strip_prefix("<!--"))
            .or_else(|| raw.strip_prefix("-->"))
            .or_else(|| raw.strip_prefix("#!")),
    }
}

#[cfg(test)]
mod tests {
    use super::strip_delimiters;
    use crate::formatter::test_support::with_first_statement;
    use swc_next_ecma_ast::{Comment, CommentKind, Span};

    #[test]
    fn comment_delimiters() {
        fn check(raw: &str, kind: CommentKind) {
            let comment = Comment::new(Span::new(0, raw.len() as u32), kind);
            assert_eq!(strip_delimiters(raw, kind), comment.text(raw));
        }

        check("//", CommentKind::Line);
        check("<!-- α", CommentKind::Line);
        check("--> β", CommentKind::Line);
        check("#!/bin/sh", CommentKind::Line);
        check("/**/", CommentKind::Block);
        check("/* open", CommentKind::Block);
        check("// line", CommentKind::Block);
    }

    #[test]
    fn ignore_directive_whitespace() {
        let source = "/*\u{feff}prettier-ignore */ value;";
        with_first_statement(source, |formatter, _| {
            let comment = formatter.ast.comments()[0];
            formatter.comments.take(1);
            assert!(formatter.has_suppression_in(comment.span));
        });

        let source = "/*\u{85}prettier-ignore */ value;";
        with_first_statement(source, |formatter, _| {
            let comment = formatter.ast.comments()[0];
            assert!(!formatter.has_suppression_in(comment.span));
        });
    }
}
