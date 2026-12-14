use swc_next_ecma_ast::{ImportPhase, ScopeId, Span, SymbolId};

pub(super) trait Wire: Sized {
    type Raw: Copy + PartialEq;

    fn encode(self) -> Self::Raw;
    fn decode(raw: Self::Raw) -> Self;
}

pub(super) trait OptionalWire: Wire {
    const NONE: Self::Raw;
}

/// Raw value used to initialize a newly allocated node before the guest sets
/// each field through the per-field setters.
#[allow(dead_code)]
pub(super) trait WireInit: Wire {
    const INIT: Self::Raw;
}

impl<T: OptionalWire> WireInit for Option<T> {
    const INIT: T::Raw = T::NONE;
}

impl WireInit for bool {
    const INIT: u32 = 0;
}

impl WireInit for f64 {
    const INIT: u64 = 0;
}

impl WireInit for Option<ImportPhase> {
    const INIT: OptionalImportPhase = OptionalImportPhase::None;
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

        impl WireInit for $index {
            const INIT: u32 = 0;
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

            // Scalar AST enums are `#[repr(u8)]`; their initial value is the
            // first variant.
            impl WireInit for $ty {
                const INIT: Self::Raw = unsafe { std::mem::transmute::<u8, Self>(0) };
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
