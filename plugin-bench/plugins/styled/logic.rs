use std::collections::HashSet;

#[path = "../projection.rs"]
mod projection;

use projection::{ABSENT, Ast, Edits, Row};

pub(crate) fn run(bytes: &[u8]) -> Vec<u8> {
    projection::run(bytes, styled)
}

fn styled_binding<'a>(ast: &Ast<'a>, mut tag: Row<'a>) -> Option<&'a [u8]> {
    loop {
        match tag.kind() {
            6 if tag.flags() & 3 == 0 && ast.row(tag.second()).kind() == 8 => {
                let object = ast.row(tag.first());
                return (object.kind() == 8).then(|| ast.text(object));
            }
            7 if tag.flags() & 1 == 0 => {
                let callee = ast.row(tag.first());
                if callee.kind() == 8 {
                    return Some(ast.text(callee));
                }
                if callee.kind() != 6
                    || callee.flags() & 3 != 0
                    || !ast.named(callee.second(), b"attrs")
                {
                    return None;
                }
                tag = ast.row(callee.first());
            }
            _ => return None,
        }
    }
}

fn styled(ast: &Ast<'_>, edits: &mut Edits) {
    let mut imports = HashSet::new();
    let mut candidates = Vec::new();
    for row in ast.rows() {
        match row.kind() {
            3 => {
                let declaration = ast.row(row.parent());
                let source = ast.row(declaration.first());
                if declaration.parent() == ast.root
                    && declaration.flags() & 1 == 0
                    && ast.text(source) == b"styled-components"
                {
                    imports.insert(ast.text(ast.row(row.first())));
                }
            }
            4 if row.second() != ABSENT => {
                let binding = ast.row(row.first());
                let init = ast.row(row.second());
                if binding.kind() != 8 || init.kind() != 5 {
                    continue;
                }
                let declaration = ast.row(row.parent());
                if declaration.kind() != 13 || declaration.parent() == ABSENT {
                    continue;
                }
                let parent = ast.row(declaration.parent());
                if !(declaration.parent() == ast.root
                    || (parent.kind() == 14 && parent.parent() == ast.root))
                {
                    continue;
                }
                if let Some(local) = styled_binding(ast, ast.row(init.first())) {
                    candidates.push((row.second(), local, ast.text(binding)));
                }
            }
            _ => {}
        }
    }
    for (index, local, name) in candidates {
        if imports.contains(local) {
            edits.start(4, index);
            edits.text(b"withConfig");
            edits.text(b"displayName");
            edits.word(3);
            edits.text(name);
        }
    }
}
