use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    io::{BufWriter, Write},
    path::Path,
};

use serde_json::Value;

const ENTRY_PREFIXES: &[&str] = &[
    "",
    "core-js/features/",
    "core-js/full/",
    "core-js/actual/",
    "core-js/stable/",
    "core-js/es/",
    "core-js/proposals/",
    "core-js/stage/",
    "core-js/web/",
    "core-js/modules/",
    "core-js/",
];

struct StrPool {
    buf: String,
    index: HashMap<String, (u16, u8)>,
}

impl StrPool {
    fn new() -> Self {
        Self {
            buf: String::new(),
            index: HashMap::new(),
        }
    }

    fn insert(&mut self, s: &str) -> (u16, u8) {
        if let Some(&id) = self.index.get(s) {
            return id;
        }
        let offset = u16::try_from(self.buf.len()).expect("corejs3 string pool exceeded 64 KiB");
        let len = u8::try_from(s.len()).unwrap_or_else(|_| panic!("string too long: {s}"));
        self.buf.push_str(s);
        let id = (offset, len);
        self.index.insert(s.to_owned(), id);
        id
    }
}

fn split_entry_prefix(key: &str) -> (u8, &str) {
    for (idx, &prefix) in ENTRY_PREFIXES.iter().enumerate().skip(1) {
        if let Some(rest) = key.strip_prefix(prefix) {
            return (idx as u8, rest);
        }
    }
    (0, key)
}

fn parse_version(s: &str) -> (u8, u8, u8) {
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

fn push_globals(
    module_ids: &HashMap<String, u16>,
    globals: &mut Vec<u16>,
    dedup: &mut HashMap<Vec<u16>, (u16, u8)>,
    desc: &Value,
) -> (u16, u8) {
    let list: Vec<u16> = desc["global"]
        .as_array()
        .expect("descriptor.global array")
        .iter()
        .map(|item| module_ids[item.as_str().unwrap()])
        .collect();
    if let Some(&range) = dedup.get(&list) {
        return range;
    }
    let start = u16::try_from(globals.len()).expect("BUILTIN_GLOBALS exceeded u16::MAX");
    let len = u8::try_from(list.len()).expect("global list exceeded u8::MAX");
    globals.extend_from_slice(&list);
    let range = (start, len);
    dedup.insert(list, range);
    range
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let data_dir = Path::new(&manifest_dir).join("data/corejs3");
    let out_dir = Path::new(&env::var("OUT_DIR").unwrap()).to_path_buf();

    let entries_val = read_json(&data_dir.join("entries.json"));
    let versions_val = read_json(&data_dir.join("modules-by-versions.json"));
    let compat_val = read_json(&data_dir.join("data.json"));
    let builtin_val = read_json(&data_dir.join("builtin.json"));

    // Collect and sort all unique core-js module names to assign compact u16 ModuleIds.
    let mut all_modules = BTreeSet::<String>::new();
    for list in entries_val.as_object().unwrap().values() {
        for item in list.as_array().unwrap() {
            all_modules.insert(item.as_str().unwrap().to_owned());
        }
    }
    for list in versions_val.as_object().unwrap().values() {
        for item in list.as_array().unwrap() {
            all_modules.insert(item.as_str().unwrap().to_owned());
        }
    }
    for module in compat_val.as_object().unwrap().keys() {
        all_modules.insert(module.clone());
    }
    for section in ["built_ins", "instance_properties"] {
        for desc in builtin_val[section].as_object().unwrap().values() {
            for item in desc["global"].as_array().unwrap() {
                all_modules.insert(item.as_str().unwrap().to_owned());
            }
        }
    }
    for props in builtin_val["static_properties"]
        .as_object()
        .unwrap()
        .values()
    {
        for desc in props.as_object().unwrap().values() {
            for item in desc["global"].as_array().unwrap() {
                all_modules.insert(item.as_str().unwrap().to_owned());
            }
        }
    }

    let mut pool = StrPool::new();
    let module_list: Vec<String> = all_modules.into_iter().collect();
    let module_count = module_list.len();
    assert!(module_count < u16::MAX as usize, "too many core-js modules");
    let mut module_ids = HashMap::<String, u16>::with_capacity(module_count);
    let mut module_name_offs = Vec::<u16>::with_capacity(module_count);
    let mut module_name_lens = Vec::<u8>::with_capacity(module_count);
    for (idx, name) in module_list.iter().enumerate() {
        module_ids.insert(name.clone(), idx as u16);
        let (off, len) = pool.insert(name);
        module_name_offs.push(off);
        module_name_lens.push(len);
    }

    // 1. modules-by-versions.json -> O(1) table indexed by ModuleId.
    let mut module_versions = vec![(u8::MAX, u8::MAX); module_count];
    for (ver_str, list) in versions_val.as_object().unwrap() {
        let (major, minor, patch) = parse_version(ver_str);
        assert_eq!(major, 3, "expected core-js@3 version, got {ver_str}");
        assert!(minor != u8::MAX || patch != u8::MAX);
        for item in list.as_array().unwrap() {
            let id = module_ids[item.as_str().unwrap()] as usize;
            module_versions[id] = (minor, patch);
        }
    }

    // 2. data.json -> O(1) offset table + 2-byte (Engine, ver_idx) entries.
    let mut compat_versions = Vec::<(u8, u8, u8)>::new();
    let mut compat_version_index = HashMap::<(u8, u8, u8), u8>::new();
    let mut compat_entries = Vec::<(&'static str, u8)>::new();
    let mut compat_offsets = Vec::<u16>::with_capacity(module_count + 1);
    let compat_obj = compat_val.as_object().unwrap();
    for name in &module_list {
        compat_offsets.push(u16::try_from(compat_entries.len()).unwrap());
        if let Some(engines_val) = compat_obj.get(name) {
            let mut engine_map = BTreeMap::<&'static str, u8>::new();
            for (engine_name, ver_val) in engines_val.as_object().unwrap() {
                if let Some(engine_variant) = map_engine(engine_name) {
                    let ver = parse_version(ver_val.as_str().unwrap());
                    let ver_idx = *compat_version_index.entry(ver).or_insert_with(|| {
                        let idx = u8::try_from(compat_versions.len())
                            .expect("compat_versions exceeded u8::MAX");
                        compat_versions.push(ver);
                        idx
                    });
                    engine_map.insert(engine_variant, ver_idx);
                }
            }
            compat_entries.extend(engine_map);
        }
    }
    compat_offsets.push(u16::try_from(compat_entries.len()).unwrap());

    // 3. entries.json -> prefix-split keys + deduplicated u16 module lists.
    let mut entry_modules = Vec::<u16>::new();
    let mut entry_list_offsets = Vec::<u16>::new();
    let mut entry_list_dedup = HashMap::<Vec<u16>, u16>::new();
    let mut entries_by_ns: Vec<Vec<(&str, u16, u8, u16)>> = vec![Vec::new(); ENTRY_PREFIXES.len()];
    for (key, list) in entries_val.as_object().unwrap() {
        let mods: Vec<u16> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|item| module_ids[item.as_str().unwrap()])
            .collect();
        let list_id = *entry_list_dedup.entry(mods.clone()).or_insert_with(|| {
            let id = u16::try_from(entry_list_offsets.len()).unwrap();
            entry_list_offsets.push(u16::try_from(entry_modules.len()).unwrap());
            entry_modules.extend_from_slice(&mods);
            id
        });
        let (ns, suffix) = split_entry_prefix(key);
        let (off, len) = pool.insert(suffix);
        entries_by_ns[ns as usize].push((suffix, off, len, list_id));
    }
    entry_list_offsets.push(u16::try_from(entry_modules.len()).unwrap());

    let mut entry_ns_offsets = Vec::<u16>::with_capacity(ENTRY_PREFIXES.len() + 1);
    let mut entry_suffix_offs = Vec::<u16>::new();
    let mut entry_suffix_lens = Vec::<u8>::new();
    let mut entry_list_ids = Vec::<u16>::new();
    for bucket in &mut entries_by_ns {
        entry_ns_offsets.push(u16::try_from(entry_list_ids.len()).unwrap());
        bucket.sort_by(|a, b| a.0.cmp(b.0));
        for &(_, off, len, list_id) in bucket.iter() {
            entry_suffix_offs.push(off);
            entry_suffix_lens.push(len);
            entry_list_ids.push(list_id);
        }
    }
    entry_ns_offsets.push(u16::try_from(entry_list_ids.len()).unwrap());

    // 4. builtin.json -> deduplicated u16 global lists + compact parallel arrays.
    let mut builtin_globals = Vec::<u16>::new();
    let mut globals_dedup = HashMap::<Vec<u16>, (u16, u8)>::new();

    let mut builtin_types = Vec::<(&str, u16, u8, u16, u8)>::new();
    for (key, desc) in builtin_val["built_ins"].as_object().unwrap() {
        let (off, len) = pool.insert(key);
        let (g_start, g_len) =
            push_globals(&module_ids, &mut builtin_globals, &mut globals_dedup, desc);
        builtin_types.push((key.as_str(), off, len, g_start, g_len));
    }
    builtin_types.sort_by(|a, b| a.0.cmp(b.0));

    let mut instance_props = Vec::<(&str, u16, u8, u16, u8)>::new();
    for (key, desc) in builtin_val["instance_properties"].as_object().unwrap() {
        let (off, len) = pool.insert(key);
        let (g_start, g_len) =
            push_globals(&module_ids, &mut builtin_globals, &mut globals_dedup, desc);
        instance_props.push((key.as_str(), off, len, g_start, g_len));
    }
    instance_props.sort_by(|a, b| a.0.cmp(b.0));

    let mut static_props_inner = Vec::<(u16, u8, u16, u8)>::new();
    let mut static_props_outer = Vec::<(&str, u16, u8, u16, u16)>::new();
    for (obj_key, props_val) in builtin_val["static_properties"].as_object().unwrap() {
        let (obj_off, obj_len) = pool.insert(obj_key);
        let start = u16::try_from(static_props_inner.len()).unwrap();
        let mut inner = Vec::<(&str, u16, u8, u16, u8)>::new();
        for (prop_key, desc) in props_val.as_object().unwrap() {
            let (prop_off, prop_len) = pool.insert(prop_key);
            let (g_start, g_len) =
                push_globals(&module_ids, &mut builtin_globals, &mut globals_dedup, desc);
            inner.push((prop_key.as_str(), prop_off, prop_len, g_start, g_len));
        }
        inner.sort_by(|a, b| a.0.cmp(b.0));
        let len = u16::try_from(inner.len()).unwrap();
        for (_, prop_off, prop_len, g_start, g_len) in inner {
            static_props_inner.push((prop_off, prop_len, g_start, g_len));
        }
        static_props_outer.push((obj_key.as_str(), obj_off, obj_len, start, len));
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
    writeln!(
        out,
        "#[inline] pub(super) fn pool_str(off: u16, len: u8) -> &'static str {{ &STR_POOL[off as usize..off as usize + len as usize] }}"
    )
    .unwrap();

    writeln!(out, "pub(super) const ENTRY_PREFIXES: &[&str] = &[").unwrap();
    for p in ENTRY_PREFIXES {
        writeln!(out, "{p:?},").unwrap();
    }
    writeln!(out, "];").unwrap();

    write_slice(&mut out, "MODULE_NAME_OFFS", "u16", &module_name_offs);
    write_slice(&mut out, "MODULE_NAME_LENS", "u8", &module_name_lens);

    writeln!(out, "pub(super) const MODULE_VERSIONS: &[(u8, u8)] = &[").unwrap();
    for &(min, pat) in &module_versions {
        writeln!(out, "({min}, {pat}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(out, "pub(super) const COMPAT_VERSIONS: &[[u8; 3]] = &[").unwrap();
    for &(maj, min, pat) in &compat_versions {
        writeln!(out, "[{maj}, {min}, {pat}],").unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(out, "pub(super) const COMPAT_ENTRIES: &[(Engine, u8)] = &[").unwrap();
    for &(engine, ver_idx) in &compat_entries {
        writeln!(out, "({engine}, {ver_idx}),").unwrap();
    }
    writeln!(out, "];").unwrap();

    write_slice(&mut out, "COMPAT_OFFSETS", "u16", &compat_offsets);
    write_slice(&mut out, "ENTRY_NS_OFFSETS", "u16", &entry_ns_offsets);
    write_slice(&mut out, "ENTRY_SUFFIX_OFFS", "u16", &entry_suffix_offs);
    write_slice(&mut out, "ENTRY_SUFFIX_LENS", "u8", &entry_suffix_lens);
    write_slice(&mut out, "ENTRY_LIST_IDS", "u16", &entry_list_ids);
    write_slice(&mut out, "ENTRY_LIST_OFFSETS", "u16", &entry_list_offsets);
    write_slice(&mut out, "ENTRY_MODULES", "u16", &entry_modules);
    write_slice(&mut out, "BUILTIN_GLOBALS", "u16", &builtin_globals);

    write_prop_table(&mut out, "BUILTIN_TYPE", &builtin_types);
    write_prop_table(&mut out, "INSTANCE_PROP", &instance_props);

    let sp_offs: Vec<u16> = static_props_inner.iter().map(|x| x.0).collect();
    let sp_lens: Vec<u8> = static_props_inner.iter().map(|x| x.1).collect();
    let sp_gstarts: Vec<u16> = static_props_inner.iter().map(|x| x.2).collect();
    let sp_glens: Vec<u8> = static_props_inner.iter().map(|x| x.3).collect();
    write_slice(&mut out, "STATIC_PROP_OFFS", "u16", &sp_offs);
    write_slice(&mut out, "STATIC_PROP_LENS", "u8", &sp_lens);
    write_slice(&mut out, "STATIC_PROP_GSTARTS", "u16", &sp_gstarts);
    write_slice(&mut out, "STATIC_PROP_GLENS", "u8", &sp_glens);

    let so_offs: Vec<u16> = static_props_outer.iter().map(|x| x.1).collect();
    let so_lens: Vec<u8> = static_props_outer.iter().map(|x| x.2).collect();
    let so_starts: Vec<u16> = static_props_outer.iter().map(|x| x.3).collect();
    let so_counts: Vec<u16> = static_props_outer.iter().map(|x| x.4).collect();
    write_slice(&mut out, "STATIC_OUTER_OFFS", "u16", &so_offs);
    write_slice(&mut out, "STATIC_OUTER_LENS", "u8", &so_lens);
    write_slice(&mut out, "STATIC_OUTER_STARTS", "u16", &so_starts);
    write_slice(&mut out, "STATIC_OUTER_COUNTS", "u16", &so_counts);
}

fn write_slice<T: std::fmt::Display>(out: &mut impl Write, name: &str, ty: &str, values: &[T]) {
    writeln!(out, "pub(super) const {name}: &[{ty}] = &[").unwrap();
    for v in values {
        writeln!(out, "{v},").unwrap();
    }
    writeln!(out, "];").unwrap();
}

fn write_prop_table(out: &mut impl Write, prefix: &str, rows: &[(&str, u16, u8, u16, u8)]) {
    let offs: Vec<u16> = rows.iter().map(|x| x.1).collect();
    let lens: Vec<u8> = rows.iter().map(|x| x.2).collect();
    let gstarts: Vec<u16> = rows.iter().map(|x| x.3).collect();
    let glens: Vec<u8> = rows.iter().map(|x| x.4).collect();
    write_slice(out, &format!("{prefix}_OFFS"), "u16", &offs);
    write_slice(out, &format!("{prefix}_LENS"), "u8", &lens);
    write_slice(out, &format!("{prefix}_GSTARTS"), "u16", &gstarts);
    write_slice(out, &format!("{prefix}_GLENS"), "u8", &glens);
}
