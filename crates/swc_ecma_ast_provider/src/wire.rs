use swc_next_ecma_ast::{AstUtf8, AstWtf8, ExtraDataId, ImportPhase, ScopeId, Span, SymbolId};

use crate::SubRange;

pub(super) trait Wire: Sized {
    type Raw: Copy + PartialEq;

    fn encode(self) -> Self::Raw;
    fn decode(raw: Self::Raw) -> Self;
}

pub(super) trait OptionalWire: Wire {
    const NONE: Self::Raw;
}

impl<T: OptionalWire> Wire for Option<T> {
    type Raw = T::Raw;

    fn encode(self) -> Self::Raw {
        self.map_or(T::NONE, T::encode)
    }

    fn decode(raw: Self::Raw) -> Self {
        (raw != T::NONE).then(|| T::decode(raw))
    }
}

impl<T> Wire for SubRange<T> {
    type Raw = u64;

    fn encode(self) -> u64 {
        let (start, end) = self.raw_bounds();
        pack(start.index() as u32, end.index() as u32)
    }

    fn decode(raw: u64) -> Self {
        let (start, end) = unpack(raw);
        // SAFETY: The matching module provides a typed range belonging to this AST.
        unsafe {
            SubRange::from_raw_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    }
}

impl Wire for Span {
    type Raw = u64;

    fn encode(self) -> u64 {
        pack(self.start, self.end)
    }

    fn decode(raw: u64) -> Self {
        let (start, end) = unpack(raw);
        Self { start, end }
    }
}

impl<B> Wire for AstUtf8<B> {
    type Raw = u64;

    fn encode(self) -> u64 {
        self.raw()
    }

    fn decode(raw: u64) -> Self {
        // SAFETY: String handles refer to a valid string in the shared AST.
        unsafe { Self::from_raw_unchecked(raw) }
    }
}

impl<B> OptionalWire for AstUtf8<B> {
    const NONE: u64 = u64::MAX;
}

impl<B> Wire for AstWtf8<B> {
    type Raw = u64;

    fn encode(self) -> u64 {
        self.raw()
    }

    fn decode(raw: u64) -> Self {
        // SAFETY: String handles refer to a valid string in the shared AST.
        unsafe { Self::from_raw_unchecked(raw) }
    }
}

impl Wire for f64 {
    type Raw = u64;

    fn encode(self) -> u64 {
        self.to_bits()
    }

    fn decode(raw: u64) -> Self {
        Self::from_bits(raw)
    }
}

impl Wire for bool {
    type Raw = u32;

    fn encode(self) -> u32 {
        u32::from(self)
    }

    fn decode(raw: u32) -> Self {
        raw != 0
    }
}

macro_rules! wire_index {
    ($index:ty) => {
        impl Wire for $index {
            type Raw = u32;

            fn encode(self) -> u32 {
                swc_next_allocator::Idx::index(self) as u32
            }

            fn decode(raw: u32) -> Self {
                <Self as swc_next_allocator::Idx>::from_usize(raw as usize)
            }
        }

        impl OptionalWire for $index {
            const NONE: u32 = u32::MAX;
        }
    };
}

wire_index!(ScopeId);
wire_index!(SymbolId);

/// ABI representation of an optional import phase.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OptionalImportPhase {
    Source = ImportPhase::Source as u32,
    Defer = ImportPhase::Defer as u32,
    None = u32::MAX,
}

impl Wire for Option<ImportPhase> {
    type Raw = OptionalImportPhase;

    fn encode(self) -> OptionalImportPhase {
        match self {
            Some(ImportPhase::Source) => OptionalImportPhase::Source,
            Some(ImportPhase::Defer) => OptionalImportPhase::Defer,
            None => OptionalImportPhase::None,
        }
    }

    fn decode(raw: OptionalImportPhase) -> Self {
        match raw {
            OptionalImportPhase::Source => Some(ImportPhase::Source),
            OptionalImportPhase::Defer => Some(ImportPhase::Defer),
            OptionalImportPhase::None => None,
        }
    }
}

macro_rules! wasm_enum {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Wire for $ty {
                type Raw = Self;

                fn encode(self) -> Self {
                    self
                }

                fn decode(raw: Self) -> Self {
                    raw
                }
            }
        )*
    };
}

pub(super) use wasm_enum;

pub(super) fn pack(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

pub(super) fn unpack(raw: u64) -> (u32, u32) {
    (raw as u32, (raw >> 32) as u32)
}
