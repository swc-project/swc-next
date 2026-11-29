#[path = "../projection.rs"]
mod projection;

use projection::{ABSENT, Ast, Edits, Row};

const EXPR: u32 = 1 << 31;

pub(crate) fn run(bytes: &[u8]) -> Vec<u8> {
    projection::run(bytes, env)
}

fn safe_read(ast: &Ast<'_>, row: Row<'_>) -> bool {
    let mut parent = row.parent();
    while parent != ABSENT {
        let row = ast.row(parent);
        match row.kind() {
            15 | 19 => return false,
            16 if row.flags() & 1 != 0 => return false,
            17 => parent = row.parent(),
            _ => return true,
        }
    }
    true
}

fn env(ast: &Ast<'_>, edits: &mut Edits) {
    for (index, row) in ast.rows().enumerate() {
        if row.kind() != 6 || row.flags() & EXPR == 0 {
            continue;
        }
        let Some(name) = ast.static_key(row) else {
            continue;
        };
        let (scalar, string) = match name {
            b"MODE" => (3, &b"production"[..]),
            b"DEV" => (1, &b""[..]),
            b"PUBLIC_LABEL" => (3, "café 🧪".as_bytes()),
            _ => continue,
        };
        let object = ast.row(row.first());
        if ast.static_key(object) != Some(b"env") {
            continue;
        }
        let meta = ast.row(object.first());
        if meta.kind() == 10
            && ast.named(meta.first(), b"import")
            && ast.named(meta.second(), b"meta")
            && safe_read(ast, row)
        {
            edits.start(3, index as u32);
            edits.word(scalar);
            if scalar == 3 {
                edits.text(string);
            }
        }
    }
}
