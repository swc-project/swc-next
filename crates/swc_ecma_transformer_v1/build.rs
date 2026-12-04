use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    io::{BufWriter, Write},
    path::Path,
};

use serde_json::Value;

struct StrPool {
    buf: String,
    index: HashMap<String, u32>,
}

impl StrPool {
    fn new() -> Self {
        Self {
            buf: String::new(),
            index: HashMap::new(),
        }
    }

    fn insert(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.index.get(s) {
            return id;
        }
        let offset = self.buf.len();
        let len = s.len();
        assert!(offset < (1 << 24), "corejs3 string pool exceeded 16 MiB");
        assert!(
            len <= u8::MAX as usize,
            "corejs3 string exceeded 255 bytes: {s}"
        );
        self.buf.push_str(s);
        let id = (offset as u32) | ((len as u32) << 24);
        self.index.insert(s.to_owned(), id);
        id
    }
}

fn parse_version(s: &str) -> (u32, u32, u32) {
    let mut parts = s.split('.');
    let major = parts.next().unwrap().parse().unwrap();
    let minor = parts.next().map_or(0, |p| p.parse().unwrap());
    let patch = parts.next().map_or(0, |p| p.parse().unwrap());
    assert!(parts.next().is_none(), "unexpected version format: {s}");
    (major, minor, patch)
}

fn map_engine(name: &str) -> Option<&'static str> {
    match name {
        "android" => Some("Engine::Android"),
        "chrome" => Some("Engine::Chrome"),
        "deno" => Some("Engine::Deno"),
        "edge" => Some("Engine::Edge"),
        "electron" => Some("Engine::Electron"),
        "firefox" => Some("Engine::Firefox"),
        "ie" => Some("Engine::Ie"),
        "ios" => Some("Engine::Ios"),
        "node" => Some("Engine::Node"),
        "opera" => Some("Engine::Opera"),
        "opera_mobile" => Some("Engine::OperaMobile"),
        "safari" => Some("Engine::Safari"),
        "samsung" => Some("Engine::Samsung"),
        _ => None,
    }
}

fn read_json(path: &Path) -> Value {
    println!("cargo:rerun-if-changed={}", path.display());
    let raw = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()))
}

fn push_globals(pool: &mut StrPool, globals: &mut Vec<u32>, desc: &Value) -> (u32, u8) {
    let list = desc["global"].as_array().expect("descriptor.global array");
    let start = u32::try_from(globals.len()).unwrap();
    for item in list {
        globals.push(pool.insert(item.as_str().unwrap()));
    }
    let len = u8::try_from(list.len()).unwrap();
    (start, len)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let data_dir = Path::new(&manifest_dir).join("data/corejs3");
    let out_dir = Path::new(&env::var("OUT_DIR").unwrap()).to_path_buf();

    let mut pool = StrPool::new();

    // 1. entries.json
    let entries_val = read_json(&data_dir.join("entries.json"));
    let mut entry_modules = Vec::<u32>::new();
    let mut entries = Vec::<(&str, u32, u32, u16)>::new();
    for (key, list) in entries_val.as_object().unwrap() {
        let key_id = pool.insert(key);
        let start = u32::try_from(entry_modules.len()).unwrap();
        let arr = list.as_array().unwrap();
        for item in arr {
            entry_modules.push(pool.insert(item.as_str().unwrap()));
        }
        let len = u16::try_from(arr.len()).unwrap();
        entries.push((key.as_str(), key_id, start, len));
    }
    entries.sort_by(|a, b| a.0.cmp(b.0));

    // 2. modules-by-versions.json
    let versions_val = read_json(&data_dir.join("modules-by-versions.json"));
    let mut modules_by_version = Vec::<(&str, u32, (u32, u32, u32))>::new();
    let mut esnext_modules = Vec::<(&str, u32)>::new();
    for (ver_str, list) in versions_val.as_object().unwrap() {
        let ver = parse_version(ver_str);
        for item in list.as_array().unwrap() {
            let name = item.as_str().unwrap();
            let id = pool.insert(name);
            modules_by_version.push((name, id, ver));
            if name.starts_with("esnext.") {
                esnext_modules.push((name, id));
            }
        }
    }
    modules_by_version.sort_by(|a, b| a.0.cmp(b.0));
    esnext_modules.sort_by(|a, b| a.0.cmp(b.0));
    esnext_modules.dedup_by(|a, b| a.0 == b.0);

    // 3. data.json (core-js-compat)
    let compat_val = read_json(&data_dir.join("data.json"));
    let mut compat_entries = Vec::<(&'static str, (u32, u32, u32))>::new();
    let mut compat_modules = Vec::<(&str, u32, u32, u8)>::new();
    for (module, engines_val) in compat_val.as_object().unwrap() {
        let module_id = pool.insert(module);
        let start = u32::try_from(compat_entries.len()).unwrap();
        let mut engine_map = BTreeMap::<&'static str, (u32, u32, u32)>::new();
        for (engine_name, ver_val) in engines_val.as_object().unwrap() {
            if let Some(engine_variant) = map_engine(engine_name) {
                let ver = parse_version(ver_val.as_str().unwrap());
                engine_map.insert(engine_variant, ver);
            }
        }
        let len = u8::try_from(engine_map.len()).unwrap();
        compat_entries.extend(engine_map);
        compat_modules.push((module.as_str(), module_id, start, len));
    }
    compat_modules.sort_by(|a, b| a.0.cmp(b.0));

    // 4. builtin.json
    let builtin_val = read_json(&data_dir.join("builtin.json"));
    let mut builtin_globals = Vec::<u32>::new();

    let mut builtin_types = Vec::<(&str, u32, u32, u8)>::new();
    for (key, desc) in builtin_val["built_ins"].as_object().unwrap() {
        let key_id = pool.insert(key);
        let (start, len) = push_globals(&mut pool, &mut builtin_globals, desc);
        builtin_types.push((key.as_str(), key_id, start, len));
    }
    builtin_types.sort_by(|a, b| a.0.cmp(b.0));

    let mut instance_props = Vec::<(&str, u32, u32, u8)>::new();
    for (key, desc) in builtin_val["instance_properties"].as_object().unwrap() {
        let key_id = pool.insert(key);
        let (start, len) = push_globals(&mut pool, &mut builtin_globals, desc);
        instance_props.push((key.as_str(), key_id, start, len));
    }
    instance_props.sort_by(|a, b| a.0.cmp(b.0));

    let mut static_props_inner = Vec::<(u32, u32, u8)>::new();
    let mut static_props_outer = Vec::<(&str, u32, u16, u16)>::new();
    for (obj_key, props_val) in builtin_val["static_properties"].as_object().unwrap() {
        let obj_id = pool.insert(obj_key);
        let start = u16::try_from(static_props_inner.len()).unwrap();
        let mut inner = Vec::<(&str, u32, u32, u8)>::new();
        for (prop_key, desc) in props_val.as_object().unwrap() {
            let prop_id = pool.insert(prop_key);
            let (g_start, g_len) = push_globals(&mut pool, &mut builtin_globals, desc);
            inner.push((prop_key.as_str(), prop_id, g_start, g_len));
        }
        inner.sort_by(|a, b| a.0.cmp(b.0));
        let len = u16::try_from(inner.len()).unwrap();
        for (_, prop_id, g_start, g_len) in inner {
            static_props_inner.push((prop_id, g_start, g_len));
        }
        static_props_outer.push((obj_key.as_str(), obj_id, start, len));
    }
    static_props_outer.sort_by(|a, b| a.0.cmp(b.0));

    // Write string pool
    fs::write(out_dir.join("corejs3_str.bin"), pool.buf.as_bytes()).unwrap();

    // Write generated Rust tables
    let mut out = BufWriter::new(fs::File::create(out_dir.join("corejs3_data.rs")).unwrap());

    writeln!(
        out,
        "const STR_POOL: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/corejs3_str.bin\"));"
    )
    .unwrap();
    writeln!(out, "#[derive(Clone, Copy)] pub(super) struct StrId(u32);").unwrap();
    writeln!(out, "impl StrId {{ #[inline] pub(super) fn as_str(self) -> &'static str {{ let offset = (self.0 & 0x00ff_ffff) as usize; let len = (self.0 >> 24) as usize; &STR_POOL[offset..offset + len] }} }}").unwrap();

    writeln!(out, "pub(super) const ENTRY_MODULES: &[StrId] = &[").unwrap();
    for id in &entry_modules {
        writeln!(out, "StrId({id}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(out, "pub(super) const ENTRIES: &[(StrId, u32, u16)] = &[").unwrap();
    for &(_, key_id, start, len) in &entries {
        writeln!(out, "(StrId({key_id}), {start}, {len}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const MODULES_BY_VERSION: &[(StrId, Version)] = &["
    )
    .unwrap();
    for &(_, id, (maj, min, pat)) in &modules_by_version {
        writeln!(out, "(StrId({id}), Version({maj}, {min}, {pat})),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(out, "pub(super) const ESNEXT_MODULES: &[StrId] = &[").unwrap();
    for &(_, id) in &esnext_modules {
        writeln!(out, "StrId({id}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const COMPAT_ENTRIES: &[(Engine, Version)] = &["
    )
    .unwrap();
    for &(engine, (maj, min, pat)) in &compat_entries {
        writeln!(out, "({engine}, Version({maj}, {min}, {pat})),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const COMPAT_MODULES: &[(StrId, u32, u8)] = &["
    )
    .unwrap();
    for &(_, id, start, len) in &compat_modules {
        writeln!(out, "(StrId({id}), {start}, {len}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(out, "pub(super) const BUILTIN_GLOBALS: &[StrId] = &[").unwrap();
    for id in &builtin_globals {
        writeln!(out, "StrId({id}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const BUILTIN_TYPES: &[(StrId, u32, u8)] = &["
    )
    .unwrap();
    for &(_, id, start, len) in &builtin_types {
        writeln!(out, "(StrId({id}), {start}, {len}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const INSTANCE_PROPS: &[(StrId, u32, u8)] = &["
    )
    .unwrap();
    for &(_, id, start, len) in &instance_props {
        writeln!(out, "(StrId({id}), {start}, {len}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const STATIC_PROPS_INNER: &[(StrId, u32, u8)] = &["
    )
    .unwrap();
    for &(id, start, len) in &static_props_inner {
        writeln!(out, "(StrId({id}), {start}, {len}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(
        out,
        "pub(super) const STATIC_PROPS_OUTER: &[(StrId, u16, u16)] = &["
    )
    .unwrap();
    for &(_, id, start, len) in &static_props_outer {
        writeln!(out, "(StrId({id}), {start}, {len}),").unwrap();
    }
    writeln!(out, "];").unwrap();
}
