use memchr::memchr2_iter;
use swc_next_ecma_ast::*;

use super::undefined;

pub(crate) struct JsxSrc {
    lines: Vec<usize>,
    last_line: usize,
    filename_atom: AstUtf8,
    file_name_key: AstUtf8,
    line_number_key: AstUtf8,
    column_number_key: AstUtf8,
}

impl JsxSrc {
    /// Next AST adapter for SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_common/src/syntax_pos/analyze_source_file.rs#L19>.
    pub(crate) fn new(ast: &mut Ast<'_>, filename: &str) -> Self {
        let mut lines = vec![0];
        let bytes = ast.source().as_bytes();
        for offset in memchr2_iter(b'\r', b'\n', bytes) {
            if bytes[offset] == b'\n' && offset > 0 && bytes[offset - 1] == b'\r' {
                *lines.last_mut().unwrap() = offset + 1;
            } else {
                lines.push(offset + 1);
            }
        }
        let filename_atom = ast.add_utf8(filename);
        let file_name_key = ast.add_utf8("fileName");
        let line_number_key = ast.add_utf8("lineNumber");
        let column_number_key = ast.add_utf8("columnNumber");
        Self {
            lines,
            last_line: 0,
            filename_atom,
            file_name_key,
            line_number_key,
            column_number_key,
        }
    }

    #[inline]
    fn line_index(&mut self, offset: usize) -> usize {
        let len = self.lines.len();
        let last = self.last_line;
        if offset >= self.lines[last] {
            let mut idx = last;
            let limit = (last + 4).min(len);
            while idx + 1 < limit && self.lines[idx + 1] <= offset {
                idx += 1;
            }
            if idx + 1 == len || offset < self.lines[idx + 1] {
                self.last_line = idx;
                return idx;
            }
            let found = self.lines[idx..].partition_point(|&start| start <= offset) - 1;
            let idx = idx + found;
            self.last_line = idx;
            idx
        } else {
            let idx = self.lines[..last].partition_point(|&start| start <= offset) - 1;
            self.last_line = idx;
            idx
        }
    }

    #[inline]
    fn prop_with_key(ast: &mut Ast<'_>, key: AstUtf8, value: Expr) -> ObjectPropertyKind {
        let key = PropertyKey::IdentifierName(ast.identifier_name(DUMMY_SP, key));
        ObjectPropertyKind::ObjectProperty(ast.object_property(
            DUMMY_SP,
            key,
            value,
            PropertyKind::Init,
            false,
            false,
            false,
        ))
    }

    /// SWC source object: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_react/src/jsx_src.rs#L18>.
    /// SWC fragment source argument: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_react/src/jsx/mod.rs#L499>.
    /// SWC line lookup: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_common/src/source_map.rs#L319>.
    /// SWC UTF-16 columns: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_common/src/source_map.rs#L1019>.
    pub(crate) fn jsx_dev_source_arg(&mut self, ast: &mut Ast<'_>, span: Span) -> Expr {
        if span == DUMMY_SP {
            return undefined(ast);
        }
        let offset = span.start as usize;
        let line_idx = self.line_index(offset);
        let prefix = &ast.source()[self.lines[line_idx]..offset];
        // SWC SourceMap reports UTF-16 columns.
        let column = if prefix.is_ascii() {
            prefix.len() + 1
        } else {
            prefix.encode_utf16().count() + 1
        };
        let filename = ast.expr_string_literal(DUMMY_SP, self.filename_atom.into(), AstUtf8::EMPTY);
        let line = ast.expr_numeric_literal(DUMMY_SP, (line_idx + 1) as f64, None);
        let column = ast.expr_numeric_literal(DUMMY_SP, column as f64, None);
        let props = [
            Self::prop_with_key(ast, self.file_name_key, filename),
            Self::prop_with_key(ast, self.line_number_key, line),
            Self::prop_with_key(ast, self.column_number_key, column),
        ];
        let properties = ast.add_sub_range(props);
        ast.expr_object_expression(DUMMY_SP, properties)
    }
}
