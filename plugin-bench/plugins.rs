use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::ffi::c_void;

const ABSENT: u32 = u32::MAX;
const EXPR: u32 = 1 << 31;

struct Ast<'a> {
    rows: &'a [u8],
    strings: &'a [u8],
    root: u32,
}

#[derive(Clone, Copy)]
struct Row<'a>(&'a [u8]);

impl<'a> Ast<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        assert_eq!(word(bytes, 0), 1);
        let (rows, strings) = bytes[16..].split_at(word(bytes, 1) as usize * 32);
        Self {
            rows,
            strings,
            root: word(bytes, 2),
        }
    }

    fn row(&self, index: u32) -> Row<'a> {
        let index = index as usize * 32;
        Row(&self.rows[index..][..32])
    }

    fn text(&self, row: Row<'a>) -> &'a [u8] {
        let start = word(row.0, 5) as usize;
        let length = word(row.0, 6) as usize;
        &self.strings[start..start + length]
    }

    fn named(&self, index: u32, name: &[u8]) -> bool {
        index != ABSENT && self.row(index).kind() == 8 && self.text(self.row(index)) == name
    }

    fn static_key(&self, row: Row<'a>) -> Option<&'a [u8]> {
        if row.kind() != 6 || row.flags() & 2 != 0 {
            return None;
        }
        let property = self.row(row.second());
        let kind = if row.flags() & 1 != 0 { 9 } else { 8 };
        (property.kind() == kind && (kind != 9 || property.flags() & 1 == 0))
            .then(|| self.text(property))
    }
}

impl Row<'_> {
    fn kind(self) -> u32 {
        word(self.0, 0)
    }
    fn parent(self) -> u32 {
        word(self.0, 1)
    }
    fn first(self) -> u32 {
        word(self.0, 2)
    }
    fn second(self) -> u32 {
        word(self.0, 3)
    }
    fn flags(self) -> u32 {
        word(self.0, 4)
    }
}

struct Edits {
    count: u32,
    bytes: Vec<u8>,
}

impl Edits {
    fn new() -> Self {
        Self {
            count: 0,
            bytes: vec![0; 4],
        }
    }
    fn word(&mut self, value: u32) {
        self.bytes.extend(value.to_le_bytes());
    }
    fn text(&mut self, value: &[u8]) {
        self.word(value.len() as u32);
        self.bytes.extend_from_slice(value);
    }
    fn start(&mut self, opcode: u32, index: u32) {
        self.count += 1;
        self.word(opcode);
        self.word(index);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.count == 0 {
            return Vec::new();
        }
        self.bytes[..4].copy_from_slice(&self.count.to_le_bytes());
        self.bytes
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..][..4].try_into().unwrap())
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
    for bytes in ast.rows.chunks_exact(32) {
        let row = Row(bytes);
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

fn react(ast: &Ast<'_>, edits: &mut Edits) {
    for (index, bytes) in ast.rows.chunks_exact(32).enumerate() {
        let row = Row(bytes);
        if row.kind() == 12 && ast.row(row.first()).kind() == 8 {
            let name = ast.text(ast.row(row.first()));
            if name.starts_with(b"data-test-") || name == b"data-testid" {
                edits.start(2, index as u32);
            }
        }
    }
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
    for (index, bytes) in ast.rows.chunks_exact(32).enumerate() {
        let row = Row(bytes);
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

fn run(bytes: &[u8]) -> Vec<u8> {
    let ast = Ast::new(bytes);
    let mut edits = Edits::new();
    match option_env!("SWC_WORKLOAD").unwrap_or("empty") {
        "styled" => styled(&ast, &mut edits),
        "react" => react(&ast, &mut edits),
        "env" => env(&ast, &mut edits),
        "empty" => {}
        _ => unreachable!(),
    }
    edits.finish()
}

#[cfg(not(target_arch = "wasm32"))]
type Transform = unsafe extern "C" fn(*const Api, *mut c_void) -> i32;

#[cfg(not(target_arch = "wasm32"))]
#[repr(C)]
pub struct Api {
    abi: u32,
    size: usize,
    numeric_literals: unsafe extern "C" fn(*mut c_void, *mut *const c_void) -> usize,
    replace_numeric_literals: unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> i32,
    snapshot: unsafe extern "C" fn(*mut c_void, *mut *const u8) -> usize,
    submit: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> i32,
    clock: unsafe extern "C" fn() -> u64,
    record: unsafe extern "C" fn(u64),
}

#[cfg(not(target_arch = "wasm32"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn swc_next_plugin_init_v1(
    api: *const Api,
    callback: *mut Option<Transform>,
) -> i32 {
    let required = if cfg!(instrument) {
        size_of::<Api>()
    } else {
        std::mem::offset_of!(Api, clock)
    };
    if unsafe { (*api).abi != 1 || (*api).size < required } {
        return 1;
    }
    unsafe { callback.write(Some(transform)) };
    0
}

#[cfg(not(target_arch = "wasm32"))]
unsafe extern "C" fn transform(api: *const Api, context: *mut c_void) -> i32 {
    let mut pointer = std::ptr::null();
    let length = unsafe { ((*api).snapshot)(context, &mut pointer) };
    if pointer.is_null() {
        return 1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(pointer, length) };
    #[cfg(instrument)]
    let start = unsafe { ((*api).clock)() };
    let output = run(bytes);
    #[cfg(instrument)]
    unsafe {
        ((*api).record)(((*api).clock)() - start)
    };
    if output.is_empty() {
        return 0;
    }
    unsafe { ((*api).submit)(context, output.as_ptr(), output.len()) }
}

#[cfg(all(target_arch = "wasm32", instrument))]
#[link(wasm_import_module = "swc_next_bench")]
unsafe extern "C" {
    fn clock() -> u64;
    fn record(duration: u64);
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_abi() -> u32 {
    1
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_alloc(length: u32) -> *mut u8 {
    Box::into_raw(vec![0; length as usize].into_boxed_slice()).cast()
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn swc_next_plugin_transform(
    pointer: *const u8,
    ast_len: usize,
    _config_len: usize,
) -> u64 {
    let bytes = unsafe { std::slice::from_raw_parts(pointer, ast_len) };
    #[cfg(instrument)]
    let start = unsafe { clock() };
    let output = run(bytes);
    #[cfg(instrument)]
    unsafe {
        record(clock() - start)
    };
    let length = output.len() as u64;
    if length == 0 {
        return 0;
    }
    (length << 32) | u64::from(Box::into_raw(output.into_boxed_slice()).cast::<u8>() as u32)
}
