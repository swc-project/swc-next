//! Native AST transfer between the SWC host and its Wasm AST provider.
//! Plugins use the separate `swc_next_ecma_ast_plugin` API.
//!
//! The ABI transfers little-endian native tables plus 32-bit root and language
//! metadata. A descriptor contains the root and flags followed by a byte
//! offset and byte length for each table, in [`Sections`] order. Offsets are
//! relative to the shared linear memory.

mod input;
pub use input::Input;

#[doc(hidden)]
pub mod storage;

use std::{mem::size_of, slice};

use swc_next_allocator::vec::ArenaVec;

use swc_next_allocator::vec::ArenaIndexVec;

use crate::{
    AstCtx, Comment, ExtraDataUnit, Lang, NodeData, NodeId, NodeKind, NodePayload, SourceType, Span,
};

/// Version of the AST table layout and transfer protocol.
#[doc(hidden)]
pub const ABI_VERSION: u64 = 2;

#[doc(hidden)]
pub const SECTION_COUNT: usize = 8;
#[doc(hidden)]
pub const DESCRIPTOR_WORDS: usize = 2 + 2 * SECTION_COUNT;

const KINDS: usize = 1;
const EXTRA: usize = 4;
#[doc(hidden)]
pub const SOURCE: usize = 5;
const STRINGS: usize = 6;
const COMMENTS: usize = 7;

const _: () = {
    assert!(size_of::<Span>() == 8);
    assert!(size_of::<NodeKind>() == 1);
    assert!(size_of::<NodePayload>() == 8);
    assert!(size_of::<ExtraDataUnit>() == 4);
    assert!(size_of::<Comment>() == 16);
};

#[doc(hidden)]
pub struct Sections<'a> {
    pub root: u32,
    pub flags: u32,
    pub bytes: [&'a [u8]; SECTION_COUNT],
}

impl<'a> Sections<'a> {
    pub fn from_ast(ctx: &'a AstCtx<'_>) -> Option<Self> {
        // SAFETY: The owner maintains the AST's handle invariants.
        let ast = unsafe { ctx.ast() };
        let root = ast.root?;
        if ast.node_kind(root) != NodeKind::Program {
            return None;
        }
        let count = ast.node_count();
        // SAFETY: The native tables consist of initialized bytes. Comment,
        // NodeKind and flag tables have no padding.
        let bytes = unsafe {
            [
                table_bytes(ast.nodes.span.as_ptr(), count),
                table_bytes(ast.nodes.kind.as_ptr(), count),
                table_bytes(ast.nodes.flags.as_ptr(), count),
                table_bytes(ast.nodes.data.as_ptr(), count),
                table_bytes(ast.extra_data.as_raw_slice().as_ptr(), ast.extra_data.len()),
                ast.source().as_bytes(),
                ast.strings.extra_bytes(),
                table_bytes(ast.comments().as_ptr(), ast.comments().len()),
            ]
        };
        Some(Self {
            root: root.index() as u32,
            flags: ast.source_type as u32 | (ast.lang as u32) << 8,
            bytes,
        })
    }

    pub fn dimensions(&self) -> Option<(u32, u32, u32, u32, u32)> {
        for section in self.bytes {
            u32::try_from(section.len()).ok()?;
        }
        Some((
            self.bytes[KINDS].len() as u32,
            (self.bytes[EXTRA].len() / size_of::<ExtraDataUnit>()) as u32,
            self.bytes[SOURCE].len() as u32,
            self.bytes[STRINGS].len() as u32,
            (self.bytes[COMMENTS].len() / size_of::<Comment>()) as u32,
        ))
    }

    /// Apply a trusted result to the original AST.
    ///
    /// # Safety
    ///
    /// The sections must be produced by a compatible, trusted provider and
    /// preserve Rust validity and every AST invariant, including an unchanged
    /// source, valid typed handles and a traversable program.
    pub unsafe fn apply(self, ctx: &mut AstCtx<'_>) -> Option<()> {
        let [
            spans,
            kinds,
            flags,
            payloads,
            extra,
            source,
            strings,
            comments,
        ] = self.bytes;
        let count = kinds.len();
        let root = self.root as usize;
        let (source_type, lang) = metadata(self.flags)?;
        if count >= u32::MAX as usize
            || kinds.get(root).copied() != Some(NodeKind::Program as u8)
            || spans.len() != count.checked_mul(size_of::<Span>())?
            || flags.len() != count
            || payloads.len() != count.checked_mul(size_of::<NodePayload>())?
            || !extra.len().is_multiple_of(size_of::<ExtraDataUnit>())
            || !comments.len().is_multiple_of(size_of::<Comment>())
            || source.len() != ctx.source().len()
            || u32::try_from(source.len().checked_add(strings.len())?).is_err()
        {
            return None;
        }
        // SAFETY: The caller guarantees that the replacement preserves AST invariants.
        let ast = unsafe { ctx.ast_mut() };
        let extra_count = extra.len() / size_of::<ExtraDataUnit>();
        let comment_count = comments.len() / size_of::<Comment>();
        let nodes = (count > ast.nodes.capacity())
            .then(|| NodeData::with_capacity_in(count, ast.allocator));
        let extra_data = (extra_count > ast.extra_data.capacity())
            .then(|| ArenaIndexVec::with_capacity_in(extra_count, ast.allocator));
        let attached_comments = (comment_count > ast.attached_comments.capacity())
            .then(|| ArenaVec::with_capacity_in(comment_count, ast.allocator));
        ast.strings.replace_extra_bytes(strings);
        if let Some(nodes) = nodes {
            ast.nodes = nodes;
        }
        if let Some(extra_data) = extra_data {
            ast.extra_data = extra_data;
        }
        if let Some(attached_comments) = attached_comments {
            ast.attached_comments = attached_comments;
        }

        // SAFETY: The table sizes and capacities were checked above. The result
        // bytes are disjoint from the host AST and have valid native values.
        unsafe {
            copy_table(spans, ast.nodes.span.as_ptr());
            copy_table(kinds, ast.nodes.kind.as_ptr());
            copy_table(flags, ast.nodes.flags.as_ptr());
            copy_table(payloads, ast.nodes.data.as_ptr());
            copy_table(extra, ast.extra_data.as_mut_ptr());
            copy_table(comments, ast.attached_comments.as_mut_ptr());
            ast.nodes.len = count as u32;
            ast.extra_data.set_len(extra_count);
            ast.attached_comments.set_len(comment_count);
        }
        ast.root = Some(NodeId::from_usize(root));
        ast.set_source_metadata(source_type, lang);
        Some(())
    }
}

fn metadata(flags: u32) -> Option<(SourceType, Lang)> {
    if flags & 255 > SourceType::Unambiguous as u32 || flags >> 8 > Lang::Dts as u32 {
        return None;
    }
    // SAFETY: Both enums use dense u8 discriminants in these ranges.
    Some(unsafe {
        (
            std::mem::transmute::<u8, SourceType>(flags as u8),
            std::mem::transmute::<u8, Lang>((flags >> 8) as u8),
        )
    })
}

unsafe fn table_bytes<'a, T>(ptr: *const T, len: usize) -> &'a [u8] {
    unsafe { slice::from_raw_parts(ptr.cast(), len * size_of::<T>()) }
}

unsafe fn copy_table<T>(bytes: &[u8], target: *mut T) {
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len()) }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use super::*;
    use crate::{AstUtf8, CommentKind, DUMMY_SP, SubRange};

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
        let result = Sections::from_ast(&guest).unwrap();
        // SAFETY: The result is from an independent AST with the same source.
        unsafe { result.apply(&mut host) }.unwrap();

        assert_eq!(old, "old");
        assert_eq!(host.source_type(), SourceType::Script);
        assert_eq!(host.lang(), Lang::Ts);
        assert_eq!(host.comments(), guest.comments());
        let host = Sections::from_ast(&host).unwrap();
        let guest = Sections::from_ast(&guest).unwrap();
        assert_eq!(host.root, guest.root);
        assert_eq!(host.flags, guest.flags);
        assert_eq!(host.bytes, guest.bytes);
    }
}
