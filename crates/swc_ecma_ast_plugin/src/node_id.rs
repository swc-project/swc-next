mod ast_node;
mod sub_range;

pub use ast_node::AstNode;
pub use sub_range::*;
pub use swc_next_ecma_ast::{ExtraDataId, NodeId};

use crate::{AstUtf8, AstWtf8, Span};

/// One four-byte storage unit in the AST extra-data table.
#[repr(C)]
#[derive(Clone, Copy)]
pub union ExtraDataUnit {
    pub(crate) word: u32,
    pub(crate) node_id: NodeId,
    pub(crate) optional_node_id: u32,
    pub(crate) optional_import_phase: u32,
}

impl ExtraDataUnit {
    #[inline]
    pub(crate) fn raw(self) -> u32 {
        // SAFETY: Every field initializes the full unit and accepts a u32 representation.
        unsafe { self.word }
    }
}

/// A typed view over two consecutive extra-data units.
#[repr(C)]
#[derive(Clone, Copy)]
pub union ExtraData {
    pub(crate) units: [ExtraDataUnit; 2],
    pub(crate) sub_range: SubRange<()>,
    pub(crate) utf8: AstUtf8,
    pub(crate) wtf8: AstWtf8,
    pub(crate) span: Span,
}

pub(crate) mod sealed {
    pub trait AstNode {}
    pub trait SubRangeNode {}
}
