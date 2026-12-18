//! Little-endian reader for packed bridge options.

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8], offset: usize) -> Self {
        Self { bytes, offset }
    }

    /// Whether every byte has been read.
    pub(crate) fn is_done(&self) -> bool {
        self.offset == self.bytes.len()
    }

    fn read_array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self.offset.checked_add(N)?;
        let slice = self.bytes.get(self.offset..end)?.try_into().ok()?;
        self.offset = end;
        Some(slice)
    }

    pub(crate) fn read_u8(&mut self) -> Option<u8> {
        self.read_array::<1>().map(|[value]| value)
    }

    pub(crate) fn read_u16(&mut self) -> Option<u16> {
        self.read_array().map(u16::from_le_bytes)
    }

    pub(crate) fn read_u32(&mut self) -> Option<u32> {
        self.read_array().map(u32::from_le_bytes)
    }

    #[cfg(feature = "js_minifier")]
    pub(crate) fn read_f64(&mut self) -> Option<f64> {
        self.read_array().map(f64::from_le_bytes)
    }

    pub(crate) fn read_string(&mut self) -> Option<String> {
        let length = self.read_u32()? as usize;
        let end = self.offset.checked_add(length)?;
        let value = std::str::from_utf8(self.bytes.get(self.offset..end)?).ok()?;
        self.offset = end;
        Some(value.to_owned())
    }
}

/// Decode a two-bit optional boolean: `0` absent, `1` false, `2` true.
pub(crate) fn decode_opt_bool(bits: u32) -> Option<Option<bool>> {
    match bits & 3 {
        0 => Some(None),
        1 => Some(Some(false)),
        2 => Some(Some(true)),
        _ => None,
    }
}
