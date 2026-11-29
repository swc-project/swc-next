#![allow(dead_code)]

pub(super) const ABSENT: u32 = u32::MAX;

pub(super) struct Ast<'a> {
    rows: &'a [u8],
    strings: &'a [u8],
    pub(super) root: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Row<'a>(&'a [u8]);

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

    pub(super) fn rows(&self) -> impl Iterator<Item = Row<'a>> {
        self.rows.chunks_exact(32).map(Row)
    }

    pub(super) fn row(&self, index: u32) -> Row<'a> {
        let index = index as usize * 32;
        Row(&self.rows[index..][..32])
    }

    pub(super) fn text(&self, row: Row<'a>) -> &'a [u8] {
        let start = word(row.0, 5) as usize;
        let length = word(row.0, 6) as usize;
        &self.strings[start..start + length]
    }

    pub(super) fn named(&self, index: u32, name: &[u8]) -> bool {
        index != ABSENT && self.row(index).kind() == 8 && self.text(self.row(index)) == name
    }

    pub(super) fn static_key(&self, row: Row<'a>) -> Option<&'a [u8]> {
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
    pub(super) fn kind(self) -> u32 {
        word(self.0, 0)
    }
    pub(super) fn parent(self) -> u32 {
        word(self.0, 1)
    }
    pub(super) fn first(self) -> u32 {
        word(self.0, 2)
    }
    pub(super) fn second(self) -> u32 {
        word(self.0, 3)
    }
    pub(super) fn flags(self) -> u32 {
        word(self.0, 4)
    }
}

pub(super) struct Edits {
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
    pub(super) fn word(&mut self, value: u32) {
        self.bytes.extend(value.to_le_bytes());
    }
    pub(super) fn text(&mut self, value: &[u8]) {
        self.word(value.len() as u32);
        self.bytes.extend_from_slice(value);
    }
    pub(super) fn start(&mut self, opcode: u32, index: u32) {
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

pub(super) fn run(bytes: &[u8], transform: impl FnOnce(&Ast<'_>, &mut Edits)) -> Vec<u8> {
    let ast = Ast::new(bytes);
    let mut edits = Edits::new();
    transform(&ast, &mut edits);
    edits.finish()
}
