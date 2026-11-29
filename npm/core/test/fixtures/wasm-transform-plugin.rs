const ABSENT: u32 = u32::MAX;
static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_abi() -> u32 {
    if cfg!(invalid_abi) { 2 } else { 1 }
}

#[unsafe(no_mangle)]
pub extern "C" fn swc_next_plugin_alloc(length: u32) -> *mut u8 {
    Box::into_raw(vec![0; length as usize].into_boxed_slice()).cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn swc_next_plugin_transform(
    pointer: *const u8,
    ast_len: usize,
    config_len: usize,
) -> u64 {
    let bytes = unsafe { std::slice::from_raw_parts(pointer, ast_len + config_len) };
    let (ast, config) = bytes.split_at(ast_len);
    match config {
        b"empty" => return 0,
        b"invalid-pointer" => return (16_u64 << 32) | u64::from(ABSENT),
        b"invalid-target" => return packet([1, 1, ABSENT, 0, 0]),
        b"truncated" => return packet([1, 1, 0]),
        b"diagnostic" => {
            return packed([&ABSENT.to_le_bytes()[..], b"fixture rejected input"].concat());
        }
        b"trap" => std::arch::wasm32::unreachable(),
        b"fuel" => loop {
            std::hint::black_box(());
        },
        b"fresh" if CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) != 0 => {
            return packed([&ABSENT.to_le_bytes()[..], b"instance was reused"].concat());
        }
        _ => {}
    }
    let count = word(ast, 1) as usize;
    let mut edits = vec![0_u32];
    for index in 0..count {
        let row = &ast[16 + index * 32..][..32];
        if word(row, 0) == 18 {
            let value = f64::from_bits(u64::from(word(row, 2)) | (u64::from(word(row, 3)) << 32));
            let value = match config {
                b"add" | b"fresh" => value + 1.0,
                b"double" => value * 2.0,
                _ => value,
            }
            .to_bits();
            edits[0] += 1;
            edits.extend_from_slice(&[1, index as u32, value as u32, (value >> 32) as u32]);
        }
    }
    packet(edits)
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..][..4].try_into().unwrap())
}

fn packet(words: impl IntoIterator<Item = u32>) -> u64 {
    packed(words.into_iter().flat_map(u32::to_le_bytes).collect())
}

fn packed(bytes: Vec<u8>) -> u64 {
    ((bytes.len() as u64) << 32)
        | u64::from(Box::into_raw(bytes.into_boxed_slice()).cast::<u8>() as u32)
}
