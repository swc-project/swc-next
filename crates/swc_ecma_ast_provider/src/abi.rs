//! Wasm plugin ABI for loading PIC modules and transferring AST tables through shared memory.
//!
//! The host-visible [`InputHeader`] is the first field of the provider's input
//! object. It stores the root and metadata flags followed by an address, byte
//! length, and byte capacity for each AST section, plus the filename and
//! diagnostics regions.

use std::mem::size_of;

use swc_next_ecma_ast::{Ast, AstCtx, Comment, Lang, NodeId, NodeKind, SourceType, ffi::repr};

/// After the first release, bump when changing guest/provider contracts or loader
/// semantics, including changes that must invalidate previously compiled modules.
pub const ABI_VERSION: u64 = 1;
pub const SECTION_COUNT: usize = 8;

const KINDS: usize = 1;
const EXTRA: usize = 4;
const SOURCE: usize = 5;
const STRINGS: usize = 6;
const COMMENTS: usize = 7;

pub const SOURCE_SECTION: usize = SOURCE;
pub const KINDS_SECTION: usize = KINDS;
pub const NO_ROOT: u32 = u32::MAX;

/// A byte region in the instance's linear memory.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputBuffer {
    pub addr: u32,
    pub len: u32,
    pub cap: u32,
}

impl InputBuffer {
    pub const WORDS: usize = 3;

    fn from_words(words: &[u32]) -> Self {
        Self {
            addr: words[0],
            len: words[1],
            cap: words[2],
        }
    }
}

/// The AST portion of [`InputHeader`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputAst {
    pub root: u32,
    pub flags: u32,
    pub sections: [InputBuffer; SECTION_COUNT],
}

/// The metadata portion of [`InputHeader`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputMetadata {
    pub filename: InputBuffer,
    pub diagnostics: InputBuffer,
}

/// Fixed layout at the start of the provider's input object.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputHeader {
    pub ast: InputAst,
    pub metadata: InputMetadata,
}

pub const INPUT_HEADER_WORDS: usize =
    2 + SECTION_COUNT * InputBuffer::WORDS + 2 * InputBuffer::WORDS;
pub const INPUT_HEADER_BYTES: usize = INPUT_HEADER_WORDS * size_of::<u32>();

const _: () = assert!(size_of::<InputHeader>() == INPUT_HEADER_BYTES);

impl InputHeader {
    pub fn from_words(words: &[u32; INPUT_HEADER_WORDS]) -> Self {
        let buffer =
            |offset: usize| InputBuffer::from_words(&words[offset..offset + InputBuffer::WORDS]);
        let sections = std::array::from_fn(|index| buffer(2 + index * InputBuffer::WORDS));
        let metadata = 2 + SECTION_COUNT * InputBuffer::WORDS;
        Self {
            ast: InputAst {
                root: words[0],
                flags: words[1],
                sections,
            },
            metadata: InputMetadata {
                filename: buffer(metadata),
                diagnostics: buffer(metadata + InputBuffer::WORDS),
            },
        }
    }

    pub fn from_bytes(bytes: &[u8; INPUT_HEADER_BYTES]) -> Self {
        let words = std::array::from_fn(|index| {
            let start = index * size_of::<u32>();
            u32::from_le_bytes(bytes[start..start + size_of::<u32>()].try_into().unwrap())
        });
        Self::from_words(&words)
    }
}

pub struct Sections<'a> {
    pub root: u32,
    pub flags: u32,
    pub bytes: [&'a [u8]; SECTION_COUNT],
}

impl<'a> Sections<'a> {
    pub fn from_ast(ast: &'a Ast<'_>) -> Option<Self> {
        let root = repr::root(ast)?;
        if ast.node_kind(root) != NodeKind::Program {
            return None;
        }
        Some(Self {
            root: root.index() as u32,
            flags: ast.source_type() as u32 | (ast.lang() as u32) << 8,
            bytes: sections(repr::export_tables(ast), ast.source().as_bytes()),
        })
    }

    pub fn from_ctx(ctx: &'a AstCtx<'_>) -> Option<Self> {
        // SAFETY: The owner upholds the AST's handle invariants.
        Self::from_ast(unsafe { ctx.ast() })
    }

    pub fn dimensions(&self) -> Option<(u32, u32, u32, u32, u32)> {
        for section in self.bytes {
            u32::try_from(section.len()).ok()?;
        }
        Some((
            self.bytes[KINDS].len() as u32,
            (self.bytes[EXTRA].len() / size_of::<u32>()) as u32,
            self.bytes[SOURCE].len() as u32,
            self.bytes[STRINGS].len() as u32,
            (self.bytes[COMMENTS].len() / size_of::<Comment>()) as u32,
        ))
    }

    /// Apply a trusted result to the original AST.
    ///
    /// # Safety
    ///
    /// The sections must come from a compatible, trusted provider and
    /// preserve Rust validity and every AST invariant, including an unchanged
    /// source, valid typed handles and a traversable program. The section
    /// lengths, flags and root must describe a valid native AST layout.
    pub unsafe fn apply(self, ctx: &mut AstCtx<'_>) {
        let [spans, kinds, flags, payloads, extra, _, strings, comments] = self.bytes;
        let tables = repr::Tables {
            spans,
            kinds,
            flags,
            payloads,
            extra,
            strings,
            comments,
        };
        // SAFETY: The trusted provider returns valid native data and metadata.
        unsafe {
            let (source_type, lang) = decode_metadata(self.flags);
            let ast = ctx.ast_mut();
            repr::import_tables(ast, tables, NodeId::from_raw(self.root));
            ast.set_source_metadata(source_type, lang);
        }
    }
}

pub(crate) fn sections<T>(tables: repr::Tables<T>, source: T) -> [T; SECTION_COUNT] {
    [
        tables.spans,
        tables.kinds,
        tables.flags,
        tables.payloads,
        tables.extra,
        source,
        tables.strings,
        tables.comments,
    ]
}

/// # Safety
///
/// The low two bytes must contain valid `SourceType` and `Lang` discriminants.
pub(crate) unsafe fn decode_metadata(flags: u32) -> (SourceType, Lang) {
    unsafe {
        (
            std::mem::transmute::<u8, SourceType>(flags as u8),
            std::mem::transmute::<u8, Lang>((flags >> 8) as u8),
        )
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use super::*;
    use swc_next_allocator::vec::ArenaVec;
    use swc_next_ecma_ast::{AstUtf8, CommentKind, DUMMY_SP, Span, SubRange};

    fn program<'a>(
        allocator: &'a Allocator,
        name: &str,
        statements: usize,
    ) -> (AstCtx<'a>, AstUtf8) {
        let mut ctx = AstCtx::new("// hi", allocator);
        // SAFETY: All handles are created in this AST and used with their own kinds.
        let ast = unsafe { ctx.ast_mut() };
        let name = ast.add_utf8(name);
        let identifier = ast.expr_identifier_reference(DUMMY_SP, name);
        let statement = ast.stmt_expression_statement(DUMMY_SP, identifier);
        let mut body = vec![statement];
        body.extend((1..statements).map(|_| ast.stmt_empty_statement(DUMMY_SP)));
        let body = ast.add_sub_range(body);
        let program = ast.program(DUMMY_SP, SubRange::empty(), body, None);
        ast.set_root_program(program);
        ast.set_source_metadata(SourceType::Script, Lang::Ts);
        let mut comments = ArenaVec::new_in(allocator);
        comments.push(Comment::new(Span::new(0, 5), CommentKind::Line));
        ast.set_attached_comments(comments);
        (ctx, name)
    }

    #[test]
    fn transfer() {
        let allocator = Allocator::new();
        let (mut host, name) = program(&allocator, "old", 1);
        let (guest, _) = program(&allocator, "new", 8);

        // SAFETY: The name was created in the host AST above.
        let old = unsafe { host.ast() }.get_utf8(name);
        let result = Sections::from_ctx(&guest).unwrap();
        // SAFETY: The result is from an independent AST with the same source.
        unsafe { result.apply(&mut host) };

        assert_eq!(old, "old");
        assert_eq!(host.source_type(), SourceType::Script);
        assert_eq!(host.lang(), Lang::Ts);
        assert_eq!(host.comments(), guest.comments());
        let host = Sections::from_ctx(&host).unwrap();
        let guest = Sections::from_ctx(&guest).unwrap();
        assert_eq!(host.root, guest.root);
        assert_eq!(host.flags, guest.flags);
        assert_eq!(host.bytes, guest.bytes);
    }
}
