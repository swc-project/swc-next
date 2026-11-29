#[path = "../projection.rs"]
mod projection;

use projection::{Ast, Edits};

pub(crate) fn run(bytes: &[u8]) -> Vec<u8> {
    projection::run(bytes, react)
}

fn react(ast: &Ast<'_>, edits: &mut Edits) {
    for (index, row) in ast.rows().enumerate() {
        if row.kind() == 12 && ast.row(row.first()).kind() == 8 {
            let name = ast.text(ast.row(row.first()));
            if name.starts_with(b"data-test-") || name == b"data-testid" {
                edits.start(2, index as u32);
            }
        }
    }
}
