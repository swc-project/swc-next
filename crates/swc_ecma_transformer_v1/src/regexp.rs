//! RegExp transform options, independent of the ECMAScript edition groups.

use swc_next_ecma_ast::*;

use crate::common::{build as b, resolver::context::Resolver};

/// SWC's `swc_ecma_transformer::RegExpOptions` feature switches.
///
/// All flags default to `false`. Supported switches rewrite selected literals
/// as `RegExp(...)` calls, preserving the original pattern and flags for the
/// runtime to interpret.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RegExpOptions {
    /// Rewrite literals with the `s` (dotAll) flag.
    pub dot_all_regex: bool,
    /// Rewrite literals with the `d` (hasIndices) flag.
    pub has_indices: bool,
    /// Rewrite literals containing lookbehind assertions (`(?<=...)` / `(?<!...)`).
    pub lookbehind_assertion: bool,
    /// Reserved for named capture group lowering. Currently ignored.
    pub named_capturing_groups_regex: bool,
    /// Reserved for duplicate named capture group lowering. Currently ignored.
    pub duplicate_named_capturing_groups_regex: bool,
    /// Rewrite literals with the `y` (sticky) flag.
    pub sticky_regex: bool,
    /// Reserved for Unicode property escape lowering. Currently ignored.
    pub unicode_property_regex: bool,
    /// Rewrite literals with the `u` (Unicode) flag.
    pub unicode_regex: bool,
    /// Rewrite literals with the `v` (Unicode sets) flag.
    pub unicode_sets_regex: bool,
    /// Reserved for RegExp modifiers (`(?ims-ims:...)`) lowering. Currently ignored.
    pub regexp_modifiers: bool,
}

impl RegExpOptions {
    pub fn is_enabled(self) -> bool {
        self.dot_all_regex
            || self.has_indices
            || self.lookbehind_assertion
            || self.sticky_regex
            || self.unicode_regex
            || self.unicode_sets_regex
    }
}

pub(crate) fn transform(ast: &mut Ast<'_>, resolver: &mut Resolver, options: RegExpOptions) {
    if options.is_enabled() {
        ast.root_program().visit_mut_with(&mut RegexpPass {
            ast,
            resolver,
            options,
        });
    }
}

struct RegexpPass<'a, 'ast> {
    ast: &'a mut Ast<'ast>,
    resolver: &'a mut Resolver,
    options: RegExpOptions,
}

impl RegexpPass<'_, '_> {
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/regexp.rs#L403>.
    fn needs_regexp_constructor(&self, pattern: &str, flags: &str) -> bool {
        (self.options.dot_all_regex && flags.contains('s'))
            || (self.options.sticky_regex && flags.contains('y'))
            || (self.options.unicode_regex && flags.contains('u'))
            || (self.options.unicode_sets_regex && flags.contains('v'))
            || (self.options.has_indices && flags.contains('d'))
            || (self.options.lookbehind_assertion
                && has_lookbehind_assertion(pattern, flags.contains('v')))
    }
}

/// Returns `true` if `pattern` contains an unescaped lookbehind assertion
/// (`(?<=` or `(?<!`) outside character classes.
fn has_lookbehind_assertion(pattern: &str, unicode_sets: bool) -> bool {
    let bytes = pattern.as_bytes();
    let mut i = 0;
    let mut class_depth = 0u32;

    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                // Skip escaped byte; if multibyte UTF-8 follows, skipping its
                // leading byte is safe because continuation bytes are >= 0x80.
                i += 2;
            }
            b'[' => {
                if class_depth == 0 || unicode_sets {
                    class_depth += 1;
                }
                i += 1;
            }
            b']' => {
                class_depth = class_depth.saturating_sub(1);
                i += 1;
            }
            b'(' if class_depth == 0 => {
                if bytes[i + 1..].starts_with(b"?<=") || bytes[i + 1..].starts_with(b"?<!") {
                    return true;
                }
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    false
}

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/regexp.rs#L488>.
impl<'ast> VisitMut<'ast> for RegexpPass<'_, 'ast> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    fn visit_mut_expr(&mut self, node: Expr) -> Option<Expr> {
        let Some(regex) = node.as_reg_exp_literal(self.ast) else {
            return node.visit_mut_children_with(self);
        };
        let span = regex.span(self.ast);
        let pattern = self.ast.get_utf8(regex.pattern(self.ast));
        let flags = self.ast.get_utf8(regex.flags(self.ast));
        if !self.needs_regexp_constructor(pattern, flags) {
            return None;
        }

        let mut args = vec![b::string(self.ast, pattern)];
        if !flags.is_empty() {
            args.push(b::string(self.ast, flags));
        }
        let arguments = self.ast.add_sub_range(args.into_iter().map(Argument::Expr));
        let callee = self.resolver.marked_reference(self.ast, "RegExp", true);
        Some(
            self.ast
                .expr_call_expression(span, callee, None, arguments, false, false),
        )
    }
}
