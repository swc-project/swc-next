//! Resolve file-header JSX pragmas once, before runtime imports and fresh names.
use super::JsxRuntime;
use crate::{TransformInput, TransformerOptions};
use swc_next_ecma_ast::{Ast, GetSpan, Program};

pub(super) struct Pragmas<'o> {
    pub runtime: JsxRuntime,
    pub factory: Option<&'o str>,
    pub fragment: Option<&'o str>,
    pub source: Option<&'o str>,
    pub end: u32,
}

impl<'o> Pragmas<'o> {
    pub fn resolve<'a: 'o>(
        options: &'o TransformerOptions,
        input: &TransformInput<'_, 'a>,
    ) -> Self {
        let jsx = options.jsx.as_ref();
        let lowering = jsx.filter(|jsx| !jsx.preserve);
        let mut result = Self {
            runtime: lowering.map_or(JsxRuntime::Classic, |jsx| jsx.runtime),
            factory: jsx.and_then(|jsx| jsx.pragma.as_deref()),
            fragment: jsx.and_then(|jsx| jsx.pragma_frag.as_deref()),
            source: jsx.and_then(|jsx| jsx.import_source.as_deref()),
            end: 0,
        };
        if lowering.is_none()
            && let Some(ts) = &options.typescript
        {
            result.factory = ts.jsx.pragma.as_deref().or(result.factory);
            result.fragment = ts.jsx.pragma_frag.as_deref().or(result.fragment);
        }
        let program = input.ctx.root_program();
        // SAFETY: Only inspect this program's header. Pragma values borrow source bytes.
        let ast = unsafe { input.ctx.ast() };
        for (kind, value, end) in pragmas(program, ast) {
            result.end = end;
            match kind {
                PragmaKind::Jsx => result.factory = Some(value),
                PragmaKind::Fragment => result.fragment = Some(value),
                PragmaKind::Runtime => match value {
                    "classic" => result.runtime = JsxRuntime::Classic,
                    "automatic" => result.runtime = JsxRuntime::Automatic,
                    _ => {}
                },
                PragmaKind::ImportSource => result.source = Some(value),
            }
        }
        result
    }
}

fn pragmas<'a>(
    program: Program,
    ast: &Ast<'a>,
) -> impl Iterator<Item = (PragmaKind, &'a str, u32)> {
    let mut boundary = u32::MAX;
    if let Some(id) = program.directives(ast).iter().next() {
        boundary = boundary.min(ast.get_node_in_sub_range(id).span(ast).start);
    }
    if let Some(id) = program.body(ast).iter().next() {
        boundary = boundary.min(ast.get_node_in_sub_range(id).span(ast).start);
    }
    let source = ast.source().as_bytes();
    ast.comments()
        .iter()
        .take_while(move |comment| comment.span.end <= boundary)
        .flat_map(move |comment| {
            let mut text = ast.get_utf8(comment.value(source));
            std::iter::from_fn(move || {
                let (kind, value, rest) = find_pragma(text)?;
                text = rest;
                Some((kind, value, comment.span.end))
            })
        })
}

#[derive(Clone, Copy)]
enum PragmaKind {
    Jsx,
    Runtime,
    ImportSource,
    Fragment,
}

fn find_pragma(mut source: &str) -> Option<(PragmaKind, &str, &str)> {
    loop {
        let at = source.find('@')?;
        let boundary = at == 0
            || matches!(
                source.as_bytes()[at - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'*'
            );
        source = &source[at + 1..];
        if !boundary {
            continue;
        }

        let end = source
            .as_bytes()
            .iter()
            .position(|byte| byte.is_ascii_whitespace())
            .unwrap_or(source.len());
        let (name, rest) = source.split_at(end);
        source = rest;
        let kind = match name {
            "jsx" => PragmaKind::Jsx,
            "jsxRuntime" => PragmaKind::Runtime,
            "jsxImportSource" => PragmaKind::ImportSource,
            "jsxFrag" => PragmaKind::Fragment,
            _ => continue,
        };
        // Arguments belong to the same line and require a separator after the
        // complete tag. A malformed tag must not hide later valid pragmas.
        if !source.starts_with([' ', '\t']) {
            continue;
        }
        source = source.trim_start_matches([' ', '\t']);
        let end = source
            .as_bytes()
            .iter()
            .position(|byte| byte.is_ascii_whitespace())
            .unwrap_or(source.len());
        let (value, rest) = source.split_at(end);
        source = rest;
        if !value.is_empty() {
            return Some((kind, value, rest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PragmaKind, find_pragma};

    #[test]
    fn pragma_boundaries() {
        assert!(find_pragma("@jsxFactory h").is_none());
        assert!(find_pragma("@jsxRuntimeautomatic").is_none());
        assert!(find_pragma("`@jsx h`").is_none());
        assert!(find_pragma("@jsx").is_none());

        let (kind, value, rest) = find_pragma("@jsx\th @jsxFrag Frag").unwrap();
        assert!(matches!(kind, PragmaKind::Jsx));
        assert_eq!(value, "h");

        let (kind, value, _) = find_pragma(rest).unwrap();
        assert!(matches!(kind, PragmaKind::Fragment));
        assert_eq!(value, "Frag");
    }

    #[test]
    fn malformed_pragmas() {
        let (kind, value, _) = find_pragma("@jsxFactory h @jsxRuntime automatic").unwrap();
        assert!(matches!(kind, PragmaKind::Runtime));
        assert_eq!(value, "automatic");

        let (kind, value, _) = find_pragma("@jsx\n * @jsx h").unwrap();
        assert!(matches!(kind, PragmaKind::Jsx));
        assert_eq!(value, "h");

        let (kind, value, _) = find_pragma("@jsx \r\n * @jsxImportSource preact").unwrap();
        assert!(matches!(kind, PragmaKind::ImportSource));
        assert_eq!(value, "preact");
    }
}
