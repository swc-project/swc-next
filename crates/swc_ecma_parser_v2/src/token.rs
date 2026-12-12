use swc_next_ecma_ast::{Precedence, Span};

/// Compact, densely packed 1-byte token kind ordered by syntactic role so
/// category predicates compile to single range comparisons and `match`
/// statements compile to compact `u8` jump tables.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TokenKind {
    // 0..=1: Special
    Eof = 0,
    Invalid,

    // 2..=11: Non-template literals
    /// Pure ASCII decimal integer without dot, exponent, separator, or leading zero
    /// (except standalone `0`). Enables zero-branch fast numeric parsing.
    DecimalInt,
    /// General decimal float / scientific / separated / legacy-octal numeric literal.
    Number,
    HexInt,
    OctalInt,
    BinaryInt,
    BigInt,
    Str,
    Regex,
    TemplateMiddle,
    TemplateTail,

    // CONTIGUOUS Postfix-start tokens (Dot..=TemplateHead = 6 JS postfix tokens,
    // followed immediately by Bang, Lt, LShift for TS postfix = 9 contiguous tokens!)
    Dot,           // .
    LParen,        // (
    LBracket,      // [
    OptionalChain, // ?.
    NoSubTemplate, // `...`
    TemplateHead,  // `...${
    // TS-only postfix continuations immediately adjacent:
    Bang,   // !
    Lt,     // <
    LShift, // <<

    // Delimiters & structural punctuators
    RParen,   // )
    LBrace,   // {
    RBrace,   // }
    RBracket, // ]
    Semi,     // ;
    Comma,    // ,
    Spread,   // ...
    Colon,    // :
    Question, // ?
    Arrow,    // =>
    At,       // @

    // Unary / update punctuators (non-binary)
    PlusPlus,   // ++
    MinusMinus, // --
    Tilde,      // ~

    // Assignment operators (CONTIGUOUS: Eq..=NullishEq)
    Eq,         // =
    PlusEq,     // +=
    MinusEq,    // -=
    StarEq,     // *=
    SlashEq,    // /=
    PercentEq,  // %=
    StarStarEq, // **=
    LShiftEq,   // <<=
    RShiftEq,   // >>=
    URShiftEq,  // >>>=
    BitAndEq,   // &=
    BitOrEq,    // |=
    BitXorEq,   // ^=
    AndEq,      // &&=
    OrEq,       // ||=
    NullishEq,  // ??=

    // Logical operators (CONTIGUOUS: Or..=Nullish)
    Or,      // ||
    And,     // &&
    Nullish, // ??

    // Punctuator binary operators (CONTIGUOUS: BitOr..=StarStar, plus Lt/LShift)
    BitOr,    // |
    BitXor,   // ^
    BitAnd,   // &
    EqEq,     // ==
    NotEq,    // !=
    EqEqEq,   // ===
    NotEqEq,  // !==
    Gt,       // >
    LtEq,     // <=
    GtEq,     // >=
    RShift,   // >>
    URShift,  // >>>
    Plus,     // +
    Minus,    // -
    Star,     // *
    Slash,    // /
    Percent,  // %
    StarStar, // **

    // Non-identifier-name special names
    PrivateIdent, // #name
    JsxIdent,
    JsxText,

    // =========================================================================
    // Identifier-like tokens (CONTIGUOUS: Ident..=Debugger)
    // =========================================================================
    // Group A: Ident + Contextual keywords (Ident..=Unknown)
    Ident,
    Async,
    Await,
    From,
    As,
    Of,
    Get,
    Set,
    Using,
    Accessor,
    Constructor,
    Assert,
    Source,
    Defer,
    // TypeScript contextual keywords
    Type,
    Declare,
    Abstract,
    Override,
    Readonly,
    Keyof,
    Unique,
    Infer,
    Out,
    Asserts,
    Satisfies,
    Intrinsic,
    Is,
    Global,
    Module,
    Namespace,
    Require,
    Any,
    Bigint,
    Boolean,
    Never,
    NumberKw,
    Object,
    StringKw,
    Symbol,
    Undefined,
    Unknown,

    // Group B: Strict-mode reserved words (Let..=Public)
    Let,
    Yield,
    Static,
    Implements,
    Interface,
    Package,
    Private,
    Protected,
    Public,

    // Group C: Unconditionally reserved words (True..=Debugger)
    True,
    False,
    Null,
    If,
    Else,
    Switch,
    Case,
    Default,
    For,
    While,
    Do,
    Break,
    Continue,
    Function,
    Return,
    Var,
    Const,
    Class,
    Extends,
    Super,
    Enum,
    Import,
    Export,
    Try,
    Catch,
    Finally,
    Throw,
    New,
    This,
    Typeof,
    Instanceof,
    In,
    Delete,
    Void,
    With,
    Debugger,
}

pub const TOKEN_KIND_COUNT: usize = TokenKind::Debugger as usize + 1;

/// Per-token flags stored in a single byte.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TokenFlags(pub u8);

impl TokenFlags {
    pub const NONE: u8 = 0;
    pub const LINE_BREAK_BEFORE: u8 = 1 << 0;
    pub const ESCAPED: u8 = 1 << 1;
    pub const INVALID_ESCAPE: u8 = 1 << 2;
    pub const LONE_SURROGATES: u8 = 1 << 3;
    pub const LEGACY_OCTAL: u8 = 1 << 4;
}

/// Compact 12-byte token value (used for public token stream & API).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Token {
    pub start: u32,
    pub end: u32,
    pub kind: TokenKind,
    pub flags: u8,
}

impl Token {
    #[inline(always)]
    pub const fn new(kind: TokenKind, start: u32, end: u32, flags: u8) -> Self {
        Self {
            start,
            end,
            kind,
            flags,
        }
    }

    #[inline(always)]
    pub const fn eof(pos: u32) -> Self {
        Self::new(TokenKind::Eof, pos, pos, 0)
    }

    #[inline(always)]
    pub const fn span(self) -> Span {
        Span {
            start: self.start,
            end: self.end,
        }
    }

    #[inline(always)]
    pub const fn has_line_break_before(self) -> bool {
        (self.flags & TokenFlags::LINE_BREAK_BEFORE) != 0
    }

    #[inline(always)]
    pub const fn is_escaped(self) -> bool {
        (self.flags & TokenFlags::ESCAPED) != 0
    }

    #[inline(always)]
    pub const fn has_invalid_escape(self) -> bool {
        (self.flags & TokenFlags::INVALID_ESCAPE) != 0
    }

    #[inline(always)]
    pub const fn has_lone_surrogates(self) -> bool {
        (self.flags & TokenFlags::LONE_SURROGATES) != 0
    }

    #[inline(always)]
    pub const fn has_legacy_octal(self) -> bool {
        (self.flags & TokenFlags::LEGACY_OCTAL) != 0
    }
}

/// Binary/infix precedence lookup table (1 byte per TokenKind; fits in 3 L1 cache lines).
/// `0` means not an infix operator in the Pratt loop.
pub static INFIX_PRECEDENCE: [u8; 256] = {
    let mut t = [0u8; 256];
    // Assignment operators (handled at Assignment precedence)
    let mut k = TokenKind::Eq as usize;
    while k <= TokenKind::NullishEq as usize {
        t[k] = Precedence::Assignment as u8;
        k += 1;
    }
    t[TokenKind::Question as usize] = Precedence::Conditional as u8;
    t[TokenKind::Or as usize] = Precedence::LogicalOr as u8;
    // Use LogicalOr precedence for `??` for left-associative recovery of mixed chains.
    t[TokenKind::Nullish as usize] = Precedence::LogicalOr as u8;
    t[TokenKind::And as usize] = Precedence::LogicalAnd as u8;
    t[TokenKind::BitOr as usize] = Precedence::BitwiseOr as u8;
    t[TokenKind::BitXor as usize] = Precedence::BitwiseXor as u8;
    t[TokenKind::BitAnd as usize] = Precedence::BitwiseAnd as u8;
    t[TokenKind::EqEq as usize] = Precedence::Equality as u8;
    t[TokenKind::NotEq as usize] = Precedence::Equality as u8;
    t[TokenKind::EqEqEq as usize] = Precedence::Equality as u8;
    t[TokenKind::NotEqEq as usize] = Precedence::Equality as u8;
    t[TokenKind::Lt as usize] = Precedence::Compare as u8;
    t[TokenKind::Gt as usize] = Precedence::Compare as u8;
    t[TokenKind::LtEq as usize] = Precedence::Compare as u8;
    t[TokenKind::GtEq as usize] = Precedence::Compare as u8;
    t[TokenKind::Instanceof as usize] = Precedence::Compare as u8;
    t[TokenKind::In as usize] = Precedence::Compare as u8;
    t[TokenKind::As as usize] = Precedence::Compare as u8;
    t[TokenKind::Satisfies as usize] = Precedence::Compare as u8;
    t[TokenKind::LShift as usize] = Precedence::Shift as u8;
    t[TokenKind::RShift as usize] = Precedence::Shift as u8;
    t[TokenKind::URShift as usize] = Precedence::Shift as u8;
    t[TokenKind::Plus as usize] = Precedence::Add as u8;
    t[TokenKind::Minus as usize] = Precedence::Add as u8;
    t[TokenKind::Star as usize] = Precedence::Multiply as u8;
    t[TokenKind::Slash as usize] = Precedence::Multiply as u8;
    t[TokenKind::Percent as usize] = Precedence::Multiply as u8;
    t[TokenKind::StarStar as usize] = Precedence::Exponent as u8;
    t
};

/// Fast table of whether a token can have a trailing block comment attached.
pub static CAN_HAVE_TRAILING_COMMENT: [bool; 256] = {
    let mut t = [false; 256];
    t[TokenKind::DecimalInt as usize] = true;
    t[TokenKind::Number as usize] = true;
    t[TokenKind::HexInt as usize] = true;
    t[TokenKind::OctalInt as usize] = true;
    t[TokenKind::BinaryInt as usize] = true;
    t[TokenKind::BigInt as usize] = true;
    t[TokenKind::Str as usize] = true;
    t[TokenKind::Regex as usize] = true;
    t[TokenKind::NoSubTemplate as usize] = true;
    t[TokenKind::TemplateHead as usize] = true;
    t[TokenKind::TemplateMiddle as usize] = true;
    t[TokenKind::TemplateTail as usize] = true;
    t[TokenKind::LBrace as usize] = true;
    t[TokenKind::RBrace as usize] = true;
    t[TokenKind::Semi as usize] = true;
    t[TokenKind::Ident as usize] = true;
    t[TokenKind::JsxIdent as usize] = true;
    t[TokenKind::JsxText as usize] = true;
    t
};

impl TokenKind {
    #[inline(always)]
    pub const fn is_numeric_literal(self) -> bool {
        let v = self as u8;
        v >= Self::DecimalInt as u8 && v <= Self::BigInt as u8
    }

    #[inline(always)]
    pub const fn is_assign_op(self) -> bool {
        let v = self as u8;
        v >= Self::Eq as u8 && v <= Self::NullishEq as u8
    }

    #[inline(always)]
    pub const fn is_logical_op(self) -> bool {
        let v = self as u8;
        v >= Self::Or as u8 && v <= Self::Nullish as u8
    }

    #[inline(always)]
    pub const fn is_punct_binary_op(self) -> bool {
        let v = self as u8;
        v >= Self::BitOr as u8 && v <= Self::StarStar as u8
    }

    #[inline(always)]
    pub const fn can_start_js_postfix(self) -> bool {
        (self as u8).wrapping_sub(Self::Dot as u8) <= (Self::TemplateHead as u8 - Self::Dot as u8)
    }

    #[inline(always)]
    pub const fn can_start_postfix(self, is_ts: bool) -> bool {
        let off = (self as u8).wrapping_sub(Self::Dot as u8);
        if is_ts {
            off <= (Self::LShift as u8 - Self::Dot as u8)
        } else {
            off <= (Self::TemplateHead as u8 - Self::Dot as u8)
        }
    }

    #[inline(always)]
    pub const fn is_binary_or_logical_op(self) -> bool {
        let v = self as u8;
        (v >= Self::Or as u8 && v <= Self::StarStar as u8)
            || matches!(self, Self::Lt | Self::LShift | Self::In | Self::Instanceof)
    }

    /// Any `IdentifierName` in ECMA-262 (identifiers + all keywords).
    #[inline(always)]
    pub const fn is_ident_name(self) -> bool {
        (self as u8) >= Self::Ident as u8
    }

    /// Context-free identifier candidate (not unconditionally reserved).
    #[inline(always)]
    pub const fn is_ident_candidate(self) -> bool {
        let v = self as u8;
        v >= Self::Ident as u8 && v < Self::True as u8
    }

    /// Contextual keyword (valid as identifier even in strict mode, except
    /// `await` in module/async contexts).
    #[inline(always)]
    pub const fn is_contextual_keyword(self) -> bool {
        let v = self as u8;
        v > Self::Ident as u8 && v < Self::Let as u8
    }

    /// Strict-mode reserved word (`let`, `yield`, `static`, `implements`,
    /// `interface`, `package`, `private`, `protected`, `public`).
    #[inline(always)]
    pub const fn is_strict_reserved(self) -> bool {
        let v = self as u8;
        v >= Self::Let as u8 && v <= Self::Public as u8
    }

    /// Unconditionally reserved word (cannot be used as identifier even in sloppy mode).
    #[inline(always)]
    pub const fn is_unconditionally_reserved(self) -> bool {
        (self as u8) >= Self::True as u8
    }

    #[inline(always)]
    pub const fn is_keyword(self) -> bool {
        (self as u8) > Self::Ident as u8
    }

    #[inline(always)]
    pub fn infix_precedence(self) -> u8 {
        INFIX_PRECEDENCE[self as usize]
    }

    #[inline(always)]
    pub fn can_have_trailing_comment(self) -> bool {
        CAN_HAVE_TRAILING_COMMENT[self as usize]
    }

    #[inline(always)]
    pub const fn can_have_trailing_line_comment(self) -> bool {
        !self.is_binary_or_logical_op()
    }

    /// Heuristic for whether a `/` token immediately following `self` is likely
    /// to start a RegExp literal rather than division. Used by the batch lexer
    /// to stop batching right after `/` so we never waste work lexing regex
    /// interiors as bogus JS tokens.
    #[inline(always)]
    pub const fn slash_after_likely_regex(self) -> bool {
        !matches!(
            self,
            Self::Ident
                | Self::DecimalInt
                | Self::Number
                | Self::HexInt
                | Self::OctalInt
                | Self::BinaryInt
                | Self::BigInt
                | Self::Str
                | Self::Regex
                | Self::NoSubTemplate
                | Self::TemplateTail
                | Self::True
                | Self::False
                | Self::Null
                | Self::This
                | Self::Super
                | Self::RParen
                | Self::RBracket
                | Self::PlusPlus
                | Self::MinusMinus
                | Self::PrivateIdent
        )
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eof => "<eof>",
            Self::Invalid => "<invalid>",
            Self::DecimalInt | Self::Number | Self::HexInt | Self::OctalInt | Self::BinaryInt => {
                "<number>"
            }
            Self::BigInt => "<bigint>",
            Self::Str => "<string>",
            Self::Regex => "<regex>",
            Self::NoSubTemplate
            | Self::TemplateHead
            | Self::TemplateMiddle
            | Self::TemplateTail => "<template>",
            Self::LParen => "(",
            Self::RParen => ")",
            Self::LBrace => "{",
            Self::RBrace => "}",
            Self::LBracket => "[",
            Self::RBracket => "]",
            Self::Semi => ";",
            Self::Comma => ",",
            Self::Dot => ".",
            Self::Spread => "...",
            Self::Colon => ":",
            Self::Question => "?",
            Self::Arrow => "=>",
            Self::At => "@",
            Self::OptionalChain => "?.",
            Self::PlusPlus => "++",
            Self::MinusMinus => "--",
            Self::Bang => "!",
            Self::Tilde => "~",
            Self::Eq => "=",
            Self::PlusEq => "+=",
            Self::MinusEq => "-=",
            Self::StarEq => "*=",
            Self::SlashEq => "/=",
            Self::PercentEq => "%=",
            Self::StarStarEq => "**=",
            Self::LShiftEq => "<<=",
            Self::RShiftEq => ">>=",
            Self::URShiftEq => ">>>=",
            Self::BitAndEq => "&=",
            Self::BitOrEq => "|=",
            Self::BitXorEq => "^=",
            Self::AndEq => "&&=",
            Self::OrEq => "||=",
            Self::NullishEq => "??=",
            Self::Or => "||",
            Self::And => "&&",
            Self::Nullish => "??",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::BitAnd => "&",
            Self::EqEq => "==",
            Self::NotEq => "!=",
            Self::EqEqEq => "===",
            Self::NotEqEq => "!==",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::LtEq => "<=",
            Self::GtEq => ">=",
            Self::LShift => "<<",
            Self::RShift => ">>",
            Self::URShift => ">>>",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Percent => "%",
            Self::StarStar => "**",
            Self::PrivateIdent => "<private>",
            Self::JsxIdent => "<jsx-ident>",
            Self::JsxText => "<jsx-text>",
            Self::Ident => "<ident>",
            Self::Async => "async",
            Self::Await => "await",
            Self::From => "from",
            Self::As => "as",
            Self::Of => "of",
            Self::Get => "get",
            Self::Set => "set",
            Self::Using => "using",
            Self::Accessor => "accessor",
            Self::Constructor => "constructor",
            Self::Assert => "assert",
            Self::Source => "source",
            Self::Defer => "defer",
            Self::Type => "type",
            Self::Declare => "declare",
            Self::Abstract => "abstract",
            Self::Override => "override",
            Self::Readonly => "readonly",
            Self::Keyof => "keyof",
            Self::Unique => "unique",
            Self::Infer => "infer",
            Self::Out => "out",
            Self::Asserts => "asserts",
            Self::Satisfies => "satisfies",
            Self::Intrinsic => "intrinsic",
            Self::Is => "is",
            Self::Global => "global",
            Self::Module => "module",
            Self::Namespace => "namespace",
            Self::Require => "require",
            Self::Any => "any",
            Self::Bigint => "bigint",
            Self::Boolean => "boolean",
            Self::Never => "never",
            Self::NumberKw => "number",
            Self::Object => "object",
            Self::StringKw => "string",
            Self::Symbol => "symbol",
            Self::Undefined => "undefined",
            Self::Unknown => "unknown",
            Self::Let => "let",
            Self::Yield => "yield",
            Self::Static => "static",
            Self::Implements => "implements",
            Self::Interface => "interface",
            Self::Package => "package",
            Self::Private => "private",
            Self::Protected => "protected",
            Self::Public => "public",
            Self::True => "true",
            Self::False => "false",
            Self::Null => "null",
            Self::If => "if",
            Self::Else => "else",
            Self::Switch => "switch",
            Self::Case => "case",
            Self::Default => "default",
            Self::For => "for",
            Self::While => "while",
            Self::Do => "do",
            Self::Break => "break",
            Self::Continue => "continue",
            Self::Function => "function",
            Self::Return => "return",
            Self::Var => "var",
            Self::Const => "const",
            Self::Class => "class",
            Self::Extends => "extends",
            Self::Super => "super",
            Self::Enum => "enum",
            Self::Import => "import",
            Self::Export => "export",
            Self::Try => "try",
            Self::Catch => "catch",
            Self::Finally => "finally",
            Self::Throw => "throw",
            Self::New => "new",
            Self::This => "this",
            Self::Typeof => "typeof",
            Self::Instanceof => "instanceof",
            Self::In => "in",
            Self::Delete => "delete",
            Self::Void => "void",
            Self::With => "with",
            Self::Debugger => "debugger",
        }
    }
}

/// Packed 2-byte token metadata (kind + flags) for single-store batch writes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TokenMeta {
    pub kind: TokenKind,
    pub flags: u8,
}

impl TokenMeta {
    pub const EOF: Self = Self {
        kind: TokenKind::Eof,
        flags: 0,
    };
}

/// L1-resident Structure-of-Arrays token batch.
///
/// Uses 2 arrays (`meta`: 2 bytes/tok, `spans`: 8 bytes/tok) so each token
/// write is just TWO instructions (`movw` + `movq`), while keeping the entire
/// 128-token batch in 1.3 KB (~20 L1d cache lines).
pub const BATCH_CAP: usize = 128;

#[repr(align(64))]
pub struct TokenBatch {
    pub meta: [TokenMeta; BATCH_CAP + 4],
    pub spans: [Span; BATCH_CAP + 4],
    pub len: u32,
}

impl Default for TokenBatch {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenBatch {
    pub const fn new() -> Self {
        Self {
            meta: [TokenMeta::EOF; BATCH_CAP + 4],
            spans: [Span { start: 0, end: 0 }; BATCH_CAP + 4],
            len: 0,
        }
    }

    /// Writes a token entry directly at `idx` without bounds checks.
    ///
    /// # Safety
    ///
    /// `idx` must be strictly less than `BATCH_CAP + 4`.
    #[inline(always)]
    pub unsafe fn write_unchecked(
        &mut self,
        idx: usize,
        kind: TokenKind,
        flags: u8,
        start: u32,
        end: u32,
    ) {
        debug_assert!(idx < BATCH_CAP + 4);
        unsafe {
            *self.meta.get_unchecked_mut(idx) = TokenMeta { kind, flags };
            *self.spans.get_unchecked_mut(idx) = Span { start, end };
        }
    }

    #[inline(always)]
    pub fn kind(&self, idx: usize) -> TokenKind {
        unsafe { self.meta.get_unchecked(idx).kind }
    }

    #[inline(always)]
    pub fn flags(&self, idx: usize) -> u8 {
        unsafe { self.meta.get_unchecked(idx).flags }
    }

    #[inline(always)]
    pub fn span(&self, idx: usize) -> Span {
        unsafe { *self.spans.get_unchecked(idx) }
    }
}
