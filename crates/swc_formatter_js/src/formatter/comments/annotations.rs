//! Tool annotations are source facts, independent of comment placement and emission.

use crate::formatter::{
    Formatter,
    coverage::CoverageLines,
    diagnostics::{DiagnosticLines, is_diagnostic_directive},
    embedded_templates::{TemplateLanguage, annotated_templates},
    lint_lines::{LintCommentMarkers, LintLineCoverage},
    source::{is_directive_whitespace, is_source_whitespace},
};
use swc_next_ecma_ast::{Ast, Comment, CommentKind};

bitflags::bitflags! {
    /// A single comment can affect several independent tools.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(in crate::formatter) struct CommentRoles: u8 {
        const SUPPRESSION = 1 << 0;
        const DIAGNOSTIC = 1 << 1;
        const FILE_DIRECTIVE = 1 << 2;
        const OPTIMIZER = 1 << 3;
        const TYPE_CAST = 1 << 4;
        const TARGET_ANNOTATION = Self::OPTIMIZER.bits() | Self::TYPE_CAST.bits();
    }
}

/// Line coverage and annotation flags derived from the file's comments.
pub(in crate::formatter) struct FileCommentAnalysis<'ast> {
    pub(in crate::formatter) annotated_templates: Box<[(u32, TemplateLanguage)]>,
    pub(in crate::formatter) coverage_lines: CoverageLines<'ast>,
    pub(in crate::formatter) lint_lines: LintLineCoverage,
    pub(in crate::formatter) diagnostic_lines: DiagnosticLines,
    pub(in crate::formatter) has_type_casts: bool,
    pub(in crate::formatter) has_target_annotations: bool,
    pub(in crate::formatter) has_file_directives: bool,
}

impl<'ast> FileCommentAnalysis<'ast> {
    pub(in crate::formatter) fn new(
        ast: &Ast<'_>,
        allocator: &'ast swc_next_allocator::Allocator,
        embedded: bool,
    ) -> Self {
        let source = ast.source();
        let comments = ast.comments();
        let mut diagnostic_ends = Vec::new();
        let mut has_type_casts = false;
        let mut has_target_annotations = false;
        let mut has_file_directives = false;
        let mut lint_markers = LintCommentMarkers::default();
        let mut markers = Vec::new();
        for (index, &comment) in comments.iter().enumerate() {
            let span = comment.span;
            let raw = &source[span.start as usize..span.end as usize];
            if embedded && let Some(language) = TemplateLanguage::from_comment(raw) {
                markers.push((index, language));
            }
            // Reference directives may contain neither tag marker.
            if raw.starts_with("///") || memchr::memchr2(b'@', b'#', raw.as_bytes()).is_some() {
                if is_diagnostic_directive(raw, comment.kind) {
                    diagnostic_ends.push(span.end);
                }
                has_type_casts = has_type_casts || comment_is_type_cast(raw);
                has_target_annotations = has_target_annotations
                    || has_type_casts
                    || comment_is_optimizer_annotation(raw);
                has_file_directives =
                    has_file_directives || comment_is_file_directive(raw, comment.kind);
            }

            if let Some(value) = strip_delimiters(raw, comment.kind) {
                lint_markers.record(comment, value);
            }
        }
        let coverage_lines = lint_markers.coverage_lines(source, allocator);
        let lint_lines = LintLineCoverage::new(source, comments, lint_markers);
        let diagnostic_lines = DiagnosticLines::new(source, comments, diagnostic_ends);
        Self {
            annotated_templates: if markers.is_empty() {
                Box::default()
            } else {
                annotated_templates(ast, &markers)
            },
            coverage_lines,
            lint_lines,
            diagnostic_lines,
            has_type_casts,
            has_target_annotations,
            has_file_directives,
        }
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

fn line_comment_directive_marker(raw: &str) -> Option<&str> {
    let marker = raw
        .strip_prefix("///")
        .or_else(|| raw.strip_prefix("//"))?
        .trim_start_matches(is_directive_whitespace);
    Some(marker)
}

fn checking_mode_tag(marker: &str) -> Option<bool> {
    let tag = marker
        .split(|character| character == ':' || is_directive_whitespace(character))
        .next()
        .unwrap_or(marker);
    if tag.eq_ignore_ascii_case("@ts-check") {
        Some(true)
    } else if tag.eq_ignore_ascii_case("@ts-nocheck") {
        Some(false)
    } else {
        None
    }
}

fn comment_is_file_directive(raw: &str, kind: CommentKind) -> bool {
    if !raw.contains('@') && !raw.starts_with("///") {
        return false;
    }
    match kind {
        CommentKind::Line => {
            let marker = line_comment_directive_marker(raw).unwrap_or("");
            if checking_mode_tag(marker).is_some() {
                return true;
            }
            raw.starts_with("///")
                && ["<reference", "<amd-module", "<amd-dependency"]
                    .iter()
                    .any(|tag| {
                        marker
                            .strip_prefix(tag)
                            .is_some_and(|rest| rest.starts_with([' ', '\t', '/', '>']))
                    })
        }
        CommentKind::Block => memchr::memchr_iter(b'@', raw.as_bytes()).any(|offset| {
            let tag = &raw[offset + 1..];
            ["jsx", "jsxfrag", "jsximportsource", "jsxruntime"]
                .iter()
                .any(|name| {
                    tag.get(..name.len())
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(name))
                        && tag[name.len()..]
                            .chars()
                            .next()
                            .is_none_or(is_source_whitespace)
                })
        }),
    }
}

fn comment_is_optimizer_annotation(raw: &str) -> bool {
    memchr::memchr2_iter(b'@', b'#', raw.as_bytes()).any(|offset| {
        let tag = &raw[offset + 1..];
        tag.starts_with("__PURE__") || tag.starts_with("__NO_SIDE_EFFECTS__")
    })
}

fn comment_is_type_cast(raw: &str) -> bool {
    if !raw.starts_with("/**") {
        return false;
    }
    for (offset, _) in raw.match_indices('@') {
        let tag = &raw[offset..];
        let after = tag
            .strip_prefix("@type")
            .or_else(|| tag.strip_prefix("@satisfies"));
        if after.is_some_and(|after| {
            after
                .as_bytes()
                .first()
                .is_none_or(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
        }) {
            return true;
        }
    }
    false
}

#[derive(Default)]
struct JsDocBindingRoles {
    cast: bool,
    non_cast: bool,
}

impl JsDocBindingRoles {
    fn needs_enclosure(&self, raw: &str) -> bool {
        self.non_cast || self.cast && !comment_is_type_cast(raw)
    }

    fn is_empty(&self) -> bool {
        !self.cast && !self.non_cast
    }
}

enum JsDocBindingRole {
    Cast,
    NonCast,
}

fn jsdoc_binding_roles(raw: &str) -> JsDocBindingRoles {
    let mut roles = JsDocBindingRoles::default();
    if raw.starts_with("/**") {
        for (offset, _) in raw.match_indices('@') {
            match jsdoc_binding_tag(&raw[offset + 1..]) {
                Some(JsDocBindingRole::Cast) => roles.cast = true,
                Some(JsDocBindingRole::NonCast) => roles.non_cast = true,
                None => {}
            }
        }
    }
    roles
}

fn jsdoc_binding_tag(mut tag: &str) -> Option<JsDocBindingRole> {
    // Every supported role is ASCII; constructor is the longest name.
    let mut name = [0; 11];
    let mut length = 0;
    while let Some(mut character) = tag.chars().next() {
        tag = &tag[character.len_utf8()..];
        let escaped = character == '\\';
        if escaped {
            let rest = tag.strip_prefix('u')?;
            let (digits, rest) = if let Some(braced) = rest.strip_prefix('{') {
                let end = braced.bytes().take_while(u8::is_ascii_hexdigit).count();
                let (digits, rest) = braced.split_at(end);
                let rest = rest.strip_prefix('}')?;
                (digits, rest)
            } else {
                let (Some(digits), Some(rest)) = (rest.get(..4), rest.get(4..)) else {
                    return None;
                };
                (digits, rest)
            };
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            let decoded = u32::from_str_radix(digits, 16)
                .ok()
                .and_then(char::from_u32)?;
            character = decoded;
            tag = rest;
        }
        let identifier_part = if character.is_ascii() {
            swc_next_ecma_ast::is_ident_continue_ascii(character as u8)
        } else {
            let mut identifier = [0; 5];
            identifier[0] = b'x';
            let end = 1 + character.encode_utf8(&mut identifier[1..]).len();
            swc_next_ecma_ast::is_identifier(&identifier[..end])
        };
        if !identifier_part {
            if escaped {
                return None;
            }
            break;
        }
        if !character.is_ascii() || length == name.len() {
            return None;
        }
        name[length] = character as u8;
        length += 1;
    }
    match &name[..length] {
        b"type" | b"satisfies" => Some(JsDocBindingRole::Cast),
        b"typedef" | b"callback" | b"overload" | b"template" | b"param" | b"arg" | b"argument"
        | b"return" | b"returns" | b"extends" | b"augments" | b"implements" | b"class"
        | b"constructor" | b"enum" | b"this" | b"import" | b"deprecated" | b"public"
        | b"private" | b"protected" | b"readonly" | b"override" => Some(JsDocBindingRole::NonCast),
        _ => None,
    }
}

impl Formatter<'_, '_> {
    pub(in crate::formatter) fn comment_roles(&self, comment: Comment) -> CommentRoles {
        let mut roles = CommentRoles::empty();
        roles.set(
            CommentRoles::SUPPRESSION,
            self.has_suppression_in(comment.span),
        );
        roles.set(
            CommentRoles::DIAGNOSTIC,
            self.comment_is_diagnostic_directive(comment),
        );
        roles.set(
            CommentRoles::FILE_DIRECTIVE,
            self.has_file_directives && self.comment_is_file_directive(comment),
        );
        roles.set(
            CommentRoles::OPTIMIZER,
            self.has_target_annotations && self.comment_is_optimizer_annotation(comment),
        );
        roles.set(
            CommentRoles::TYPE_CAST,
            self.has_type_casts && self.comment_is_type_cast(comment),
        );
        roles
    }

    pub(in crate::formatter) fn comment_checking_mode(&self, comment: Comment) -> Option<bool> {
        if comment.kind != CommentKind::Line {
            return None;
        }
        checking_mode_tag(line_comment_directive_marker(self.source(comment.span))?)
    }

    pub(in crate::formatter) fn comment_is_file_directive(&self, comment: Comment) -> bool {
        comment_is_file_directive(self.source(comment.span), comment.kind)
    }

    pub(in crate::formatter) fn comment_is_optimizer_annotation(&self, comment: Comment) -> bool {
        comment_is_optimizer_annotation(self.source(comment.span))
    }

    pub(in crate::formatter) fn comment_has_target_annotation(&self, comment: Comment) -> bool {
        self.comment_is_optimizer_annotation(comment) || self.comment_is_type_cast(comment)
    }

    /// Only parentheses consult enclosure tags. Type-only files can have extensive JSDoc.
    pub(in crate::formatter) fn has_jsdoc_enclosures(&self) -> bool {
        *self.has_jsdoc_enclosures.get_or_init(|| {
            self.ast
                .comments()
                .iter()
                .any(|&comment| self.comment_needs_jsdoc_enclosure(comment))
        })
    }

    /// Compiler-recognized JSDoc roles retain their original syntax owner.
    /// Optimizer markers and unknown documentation tags have separate policies.
    pub(in crate::formatter) fn comment_is_jsdoc_binding(&self, comment: Comment) -> bool {
        !jsdoc_binding_roles(self.source(comment.span)).is_empty()
    }

    /// Preserve roles that have no existing Closure-cast enclosure policy.
    pub(in crate::formatter) fn comment_needs_jsdoc_enclosure(&self, comment: Comment) -> bool {
        let raw = self.source(comment.span);
        jsdoc_binding_roles(raw).needs_enclosure(raw)
    }

    pub(in crate::formatter) fn comment_is_type_cast(&self, comment: Comment) -> bool {
        comment_is_type_cast(self.source(comment.span))
    }
}

#[cfg(test)]
mod tests {
    use super::{CommentRoles, strip_delimiters};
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
    fn overlapping_annotations() {
        let source = "/** @type {number} @__PURE__ */ (value);";
        with_first_statement(source, |formatter, _| {
            let comment = formatter.ast.comments()[0];
            let expected = CommentRoles::TYPE_CAST | CommentRoles::OPTIMIZER;
            assert_eq!(formatter.comment_roles(comment), expected);
            formatter.comments.take(1);
            assert_eq!(formatter.comment_roles(comment), expected);
        });

        let source = "/* @ts-ignore @__PURE__ */\nvalue;";
        with_first_statement(source, |formatter, _| {
            let comment = formatter.ast.comments()[0];
            assert_eq!(
                formatter.comment_roles(comment),
                CommentRoles::DIAGNOSTIC | CommentRoles::OPTIMIZER
            );
        });
    }

    #[test]
    fn ignore_directive_whitespace() {
        let source = "/*\u{feff}prettier-ignore */ value;";
        with_first_statement(source, |formatter, _| {
            let comment = formatter.ast.comments()[0];
            formatter.comments.take(1);
            assert_eq!(formatter.comment_roles(comment), CommentRoles::SUPPRESSION);
        });

        let source = "/*\u{85}prettier-ignore */ value;";
        with_first_statement(source, |formatter, _| {
            let comment = formatter.ast.comments()[0];
            assert!(formatter.comment_roles(comment).is_empty());
        });
    }
}
