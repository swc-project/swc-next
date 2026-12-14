use swc_next_ecma_ast::{ImportPhase, ScopeId, Span, SymbolId};

pub(super) trait Wire: Sized {
    type Raw: Copy + PartialEq;

    fn encode(self) -> Self::Raw;
    fn decode(raw: Self::Raw) -> Self;
}

pub(super) trait OptionalWire: Wire {
    const NONE: Self::Raw;
}

/// Converts wire values to and from the 64-bit words used by the dynamic
/// builder field buffer. Both sides share the same little-endian layout.
#[allow(dead_code)]
pub(super) trait WireWord: Wire {
    fn to_word(raw: Self::Raw) -> u64 {
        assert!(std::mem::size_of::<Self::Raw>() <= 8);
        let mut word = 0u64;
        // SAFETY: `word` is zero-initialized and large enough for every raw
        // type; the raw value is initialized and `Copy`.
        unsafe {
            std::ptr::copy_nonoverlapping(
                &raw as *const Self::Raw as *const u8,
                &mut word as *mut u64 as *mut u8,
                std::mem::size_of::<Self::Raw>(),
            );
        }
        word
    }

    fn from_word(word: u64) -> Self::Raw {
        assert!(std::mem::size_of::<Self::Raw>() <= 8);
        let mut raw = std::mem::MaybeUninit::<Self::Raw>::uninit();
        // SAFETY: The guest supplies a value encoded by `to_word`; the target
        // is large enough for the raw type.
        unsafe {
            std::ptr::copy_nonoverlapping(
                &word as *const u64 as *const u8,
                raw.as_mut_ptr() as *mut u8,
                std::mem::size_of::<Self::Raw>(),
            );
            raw.assume_init()
        }
    }
}

impl<T: Wire> WireWord for T {}

/// Default raw value used when a newer provider adds a trailing field and an
/// older guest omits it. `None` marks a required field.
#[allow(dead_code)]
pub(super) trait WireDefault: Wire {
    const DEFAULT: Option<Self::Raw>;
}

impl<T: OptionalWire> WireDefault for Option<T> {
    const DEFAULT: Option<T::Raw> = Some(T::NONE);
}

impl WireDefault for bool {
    const DEFAULT: Option<u32> = Some(0);
}

impl WireDefault for f64 {
    const DEFAULT: Option<u64> = Some(0);
}

impl WireDefault for Span {
    const DEFAULT: Option<u64> = Some(0);
}

impl WireDefault for Option<ImportPhase> {
    const DEFAULT: Option<OptionalImportPhase> = Some(OptionalImportPhase::None);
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

        impl WireDefault for $index {
            const DEFAULT: Option<u32> = Some(0);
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

            // Scalar AST enums are `#[repr(u8)]`; a missing trailing field
            // defaults to the first variant.
            impl WireDefault for $ty {
                const DEFAULT: Option<Self::Raw> =
                    Some(unsafe { std::mem::transmute::<u8, Self>(0) });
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
