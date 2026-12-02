/// Scan after `[^`. Return the bytes through `]`, or the number inspected on failure.
pub(super) fn scan_label(bytes: &[u8]) -> Result<usize, usize> {
    let mut pos = 0;
    while let Some(&byte) = bytes.get(pos) {
        pos += 1;
        match byte {
            b'\\' if matches!(bytes.get(pos), Some(b'[' | b']' | b'\\')) => pos += 1,
            b']' if pos > 1 => return Ok(pos),
            b'[' | b']' | b' ' | b'\t' | b'\n' => return Err(pos),
            _ => {}
        }
    }
    Err(pos)
}
