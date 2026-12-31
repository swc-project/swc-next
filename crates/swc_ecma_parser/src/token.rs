use std::num::NonZeroU128;

use bitflags::bitflags;
use swc_next_ecma_ast::{AssignmentOperator, BinaryOperator, Precedence, Span};

bitflags! {
    #[derive(Clone, Copy)]
    struct TokenFlags: u32 {
        const IS_NUMERIC_LITERAL = 1 << 13;
        const IS_BINARY_OP = 1 << 14;
        const IS_LOGICAL_OP = 1 << 15;
        const IS_UNARY_OP = 1 << 16;
        const IS_ASSIGNMENT_OP = 1 << 17;
        const IS_IDENTIFIER_LIKE = 1 << 18;
        const IS_UNCONDITIONALLY_RESERVED = 1 << 19;
        const IS_STRICT_MODE_RESERVED = 1 << 20;
        const IS_KEYWORD = 1 << 21;
        const IS_IDENTIFIER_CANDIDATE = 1 << 23;
        const CONTEXTUAL_INFIX_PREC = 1 << 24;
        const IS_TYPE_START = 1 << 25;
        const IS_EXPR_START = 1 << 26;
        const IS_ANGLE_CLOSE = 1 << 27;
        const IS_TS_POSTFIX_START = 1 << 28;
        const IS_ANGLE_OPEN = 1 << 29;
        const IS_BINARY_OP_LIKE = 1 << 30;
        const IS_FN_OR_CTOR_TYPE_START = 1 << 31;

        const CAN_PARSE_TYPE_FOR_RECOVERY =
            Self::IS_TYPE_START.bits() | Self::IS_IDENTIFIER_LIKE.bits();
    }
}

macro_rules! flags {
    ($first:ident $(| $rest:ident)*) => {
        tag_flags(TokenFlags::$first.bits() $(| TokenFlags::$rest.bits())*)
    };
}

// Cache derived grammar predicates when discriminants are evaluated.
const fn tag_flags(mut bits: u32) -> u32 {
    if bits & TokenFlags::IS_IDENTIFIER_LIKE.bits() != 0
        && bits & TokenFlags::IS_UNCONDITIONALLY_RESERVED.bits() == 0
    {
        bits |= TokenFlags::IS_IDENTIFIER_CANDIDATE.bits();
    }
    if bits
        & (TokenFlags::IS_IDENTIFIER_CANDIDATE.bits()
            | TokenFlags::IS_NUMERIC_LITERAL.bits()
            | TokenFlags::IS_ANGLE_OPEN.bits())
        != 0
    {
        bits |= TokenFlags::IS_TYPE_START.bits();
    }
    if bits
        & (TokenFlags::IS_IDENTIFIER_CANDIDATE.bits()
            | TokenFlags::IS_UNARY_OP.bits()
            | TokenFlags::IS_NUMERIC_LITERAL.bits())
        != 0
    {
        bits |= TokenFlags::IS_EXPR_START.bits();
    }
    if bits & TokenFlags::IS_ANGLE_OPEN.bits() != 0 {
        bits |=
            TokenFlags::IS_TS_POSTFIX_START.bits() | TokenFlags::IS_FN_OR_CTOR_TYPE_START.bits();
    }
    if bits
        & (TokenFlags::IS_BINARY_OP.bits()
            | TokenFlags::IS_LOGICAL_OP.bits()
            | TokenFlags::IS_ASSIGNMENT_OP.bits())
        != 0
    {
        bits |= TokenFlags::IS_BINARY_OP_LIKE.bits();
    }
    bits
}

pub(crate) const BIN_OP_ID_BASE: u8 = 1;
pub(crate) const ASSIGN_OP_ID_BASE: u8 = 23;
const TOKEN_TAG_COUNT: usize = 159;

const PREC_SHIFT: u32 = 8;
const PREC_OVERLAP: u32 = 0b11111;
const NUMERIC_LITERAL_FLAGS: u32 = flags!(IS_NUMERIC_LITERAL);

#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq)]
pub enum TokenTag {
    NumericLiteral = 39 | NUMERIC_LITERAL_FLAGS,
    HexLiteral = 40 | NUMERIC_LITERAL_FLAGS,
    OctalLiteral = 41 | NUMERIC_LITERAL_FLAGS,
    BinaryLiteral = 42 | NUMERIC_LITERAL_FLAGS,
    BigIntLiteral = 43 | NUMERIC_LITERAL_FLAGS,
    StringLiteral = 44 | flags!(IS_TYPE_START | IS_EXPR_START),
    RegexLiteral = 45 | flags!(IS_EXPR_START),
    NoSubstitutionTemplate =
        46 | ((Precedence::Call as u32) << PREC_SHIFT) | flags!(IS_TYPE_START | IS_EXPR_START),
    TemplateHead =
        47 | ((Precedence::Call as u32) << PREC_SHIFT) | flags!(IS_TYPE_START | IS_EXPR_START),
    TemplateMiddle = 48,
    TemplateTail = 49,

    True = 50
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
        ),
    False = 51
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
        ),
    NullLiteral = 52
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
        ),

    Plus = 9 | ((Precedence::Add as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_UNARY_OP),
    Minus = 10
        | ((Precedence::Add as u32) << PREC_SHIFT)
        | flags!(IS_BINARY_OP | IS_UNARY_OP | IS_TYPE_START),
    Star = 11 | ((Precedence::Multiply as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    Slash =
        12 | ((Precedence::Multiply as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_EXPR_START),
    Percent = 13 | ((Precedence::Multiply as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    Exponent = 14 | ((Precedence::Exponent as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),

    Assign = 23 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    PlusAssign = 24 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    MinusAssign = 25 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    StarAssign = 26 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    SlashAssign = 27
        | ((Precedence::Assignment as u32) << PREC_SHIFT)
        | flags!(IS_ASSIGNMENT_OP | IS_EXPR_START),
    PercentAssign = 28 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    ExponentAssign =
        29 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),

    Increment = 53
        | ((Precedence::Postfix as u32) << PREC_SHIFT)
        | flags!(CONTEXTUAL_INFIX_PREC | IS_EXPR_START),
    Decrement = 54
        | ((Precedence::Postfix as u32) << PREC_SHIFT)
        | flags!(CONTEXTUAL_INFIX_PREC | IS_EXPR_START),

    Equal = 1 | ((Precedence::Equality as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    NotEqual = 2 | ((Precedence::Equality as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    StrictEqual = 3 | ((Precedence::Equality as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    StrictNotEqual = 4 | ((Precedence::Equality as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    LessThan =
        5 | ((Precedence::Compare as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_ANGLE_OPEN),
    GreaterThan =
        7 | ((Precedence::Compare as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_ANGLE_CLOSE),
    LessThanEqual = 6 | ((Precedence::Compare as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    GreaterThanEqual =
        8 | ((Precedence::Compare as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_ANGLE_CLOSE),

    LogicalAnd = 55 | ((Precedence::LogicalAnd as u32) << PREC_SHIFT) | flags!(IS_LOGICAL_OP),
    LogicalOr = 56 | ((Precedence::LogicalOr as u32) << PREC_SHIFT) | flags!(IS_LOGICAL_OP),
    LogicalNot = 57
        | ((Precedence::Prefix as u32) << PREC_SHIFT)
        | flags!(IS_UNARY_OP | CONTEXTUAL_INFIX_PREC | IS_TYPE_START | IS_TS_POSTFIX_START),

    BitwiseAnd =
        17 | ((Precedence::BitwiseAnd as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_TYPE_START),
    BitwiseOr =
        15 | ((Precedence::BitwiseOr as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_TYPE_START),
    BitwiseXor = 16 | ((Precedence::BitwiseXor as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP),
    BitwiseNot = 58 | flags!(IS_UNARY_OP),
    LeftShift =
        18 | ((Precedence::Shift as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_ANGLE_OPEN),
    RightShift =
        19 | ((Precedence::Shift as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_ANGLE_CLOSE),
    UnsignedRightShift =
        20 | ((Precedence::Shift as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP | IS_ANGLE_CLOSE),

    BitwiseAndAssign =
        35 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    BitwiseOrAssign =
        33 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    BitwiseXorAssign =
        34 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    LeftShiftAssign =
        30 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    RightShiftAssign = 31
        | ((Precedence::Assignment as u32) << PREC_SHIFT)
        | flags!(IS_ASSIGNMENT_OP | IS_ANGLE_CLOSE),
    UnsignedRightShiftAssign = 32
        | ((Precedence::Assignment as u32) << PREC_SHIFT)
        | flags!(IS_ASSIGNMENT_OP | IS_ANGLE_CLOSE),

    // Use `||`'s precedence for left-associative recovery of mixed `??`/`||` chains.
    // The parser still diagnoses mixing `??` with `||` or `&&`.
    NullishCoalescing = 59 | ((Precedence::LogicalOr as u32) << PREC_SHIFT) | flags!(IS_LOGICAL_OP),
    NullishAssign = 38 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    LogicalAndAssign =
        37 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    LogicalOrAssign =
        36 | ((Precedence::Assignment as u32) << PREC_SHIFT) | flags!(IS_ASSIGNMENT_OP),
    OptionalChaining = 60 | ((Precedence::Call as u32) << PREC_SHIFT),

    LeftParen = 61
        | ((Precedence::Call as u32) << PREC_SHIFT)
        | flags!(IS_TYPE_START | IS_EXPR_START | IS_FN_OR_CTOR_TYPE_START),
    RightParen = 62,
    LeftBrace = 63 | flags!(IS_TYPE_START | IS_EXPR_START),
    RightBrace = 64,
    LeftBracket =
        65 | ((Precedence::Member as u32) << PREC_SHIFT) | flags!(IS_TYPE_START | IS_EXPR_START),
    RightBracket = 66,
    Semicolon = 67,
    Comma = 68 | ((Precedence::Comma as u32) << PREC_SHIFT) | flags!(IS_BINARY_OP_LIKE),
    Dot = 69 | ((Precedence::Member as u32) << PREC_SHIFT),
    Spread = 70 | flags!(IS_TYPE_START | IS_EXPR_START),
    Arrow = 71 | ((Precedence::Assignment as u32) << PREC_SHIFT),
    Question = 72
        | ((Precedence::Conditional as u32) << PREC_SHIFT)
        | flags!(IS_TYPE_START | IS_BINARY_OP_LIKE),
    Colon = 73,
    At = 74 | flags!(IS_EXPR_START),

    If = 75 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Else = 76 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Switch = 77 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Case = 78 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Default = 79 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    For = 80 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    While = 81 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Do = 82 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Break = 83 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Continue = 84 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),

    Function = 85
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
        ),
    Return = 86 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Async = 87 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Await = 88 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Yield = 89 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),

    Var = 90 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Let = 91 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Const = 92 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Using = 93 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),

    Class =
        94 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE | IS_EXPR_START),
    Extends = 95 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Super =
        96 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE | IS_EXPR_START),
    Static = 97 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Enum = 98 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Public = 99 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Private = 100 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Protected = 101 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Interface = 102 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Implements = 103 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),
    Package = 104 | flags!(IS_KEYWORD | IS_STRICT_MODE_RESERVED | IS_IDENTIFIER_LIKE),

    Import = 105
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
        ),
    Export = 106 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    From = 107 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    As = 108
        | ((Precedence::Compare as u32) << PREC_SHIFT)
        | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE | CONTEXTUAL_INFIX_PREC | IS_BINARY_OP_LIKE),
    Namespace = 109 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Assert = 110 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Source = 111 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Defer = 112 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),

    Try = 113 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Catch = 114 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Finally = 115 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Throw = 116 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),

    New = 117
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
                | IS_FN_OR_CTOR_TYPE_START
        ),
    This = 118
        | flags!(
            IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
                | IS_EXPR_START
        ),
    Typeof = 119
        | flags!(
            IS_UNARY_OP
                | IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
        ),
    Instanceof = 22
        | ((Precedence::Compare as u32) << PREC_SHIFT)
        | flags!(
            IS_BINARY_OP
                | IS_KEYWORD
                | CONTEXTUAL_INFIX_PREC
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
        ),
    In = 21
        | ((Precedence::Compare as u32) << PREC_SHIFT)
        | flags!(
            IS_BINARY_OP
                | IS_KEYWORD
                | CONTEXTUAL_INFIX_PREC
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
        ),
    Of = 120 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Delete =
        121 | flags!(IS_UNARY_OP | IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Void = 122
        | flags!(
            IS_UNARY_OP
                | IS_KEYWORD
                | IS_UNCONDITIONALLY_RESERVED
                | IS_IDENTIFIER_LIKE
                | IS_TYPE_START
        ),
    With = 123 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),
    Debugger = 124 | flags!(IS_KEYWORD | IS_UNCONDITIONALLY_RESERVED | IS_IDENTIFIER_LIKE),

    Identifier = 125 | flags!(IS_IDENTIFIER_LIKE),
    PrivateIdentifier = 126 | flags!(IS_EXPR_START),

    Get = 127 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Set = 128 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Accessor = 129 | flags!(IS_IDENTIFIER_LIKE),
    Constructor = 130 | flags!(IS_IDENTIFIER_LIKE),

    Declare = 131 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Type = 132 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Abstract = 133 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE | IS_FN_OR_CTOR_TYPE_START),
    Override = 134 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Readonly = 135 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Keyof = 136 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Unique = 137 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Infer = 138 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Out = 139 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Asserts = 140 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Satisfies = 141
        | ((Precedence::Compare as u32) << PREC_SHIFT)
        | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE | CONTEXTUAL_INFIX_PREC | IS_BINARY_OP_LIKE),
    Intrinsic = 142 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Is = 143 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Global = 144 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Module = 145 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Require = 146 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),

    Any = 147 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Bigint = 148 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Boolean = 149 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Never = 150 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Number = 151 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Object = 152 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    String = 153 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Symbol = 154 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Undefined = 155 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),
    Unknown = 156 | flags!(IS_KEYWORD | IS_IDENTIFIER_LIKE),

    JsxIdentifier = 157,
    JsxText = 158,
    Eof = 159,
}

const _: () = {
    const ALL_TAGS: [TokenTag; TOKEN_TAG_COUNT] = [
        TokenTag::NumericLiteral,
        TokenTag::HexLiteral,
        TokenTag::OctalLiteral,
        TokenTag::BinaryLiteral,
        TokenTag::BigIntLiteral,
        TokenTag::StringLiteral,
        TokenTag::RegexLiteral,
        TokenTag::NoSubstitutionTemplate,
        TokenTag::TemplateHead,
        TokenTag::TemplateMiddle,
        TokenTag::TemplateTail,
        TokenTag::True,
        TokenTag::False,
        TokenTag::NullLiteral,
        TokenTag::Plus,
        TokenTag::Minus,
        TokenTag::Star,
        TokenTag::Slash,
        TokenTag::Percent,
        TokenTag::Exponent,
        TokenTag::Assign,
        TokenTag::PlusAssign,
        TokenTag::MinusAssign,
        TokenTag::StarAssign,
        TokenTag::SlashAssign,
        TokenTag::PercentAssign,
        TokenTag::ExponentAssign,
        TokenTag::Increment,
        TokenTag::Decrement,
        TokenTag::Equal,
        TokenTag::NotEqual,
        TokenTag::StrictEqual,
        TokenTag::StrictNotEqual,
        TokenTag::LessThan,
        TokenTag::GreaterThan,
        TokenTag::LessThanEqual,
        TokenTag::GreaterThanEqual,
        TokenTag::LogicalAnd,
        TokenTag::LogicalOr,
        TokenTag::LogicalNot,
        TokenTag::BitwiseAnd,
        TokenTag::BitwiseOr,
        TokenTag::BitwiseXor,
        TokenTag::BitwiseNot,
        TokenTag::LeftShift,
        TokenTag::RightShift,
        TokenTag::UnsignedRightShift,
        TokenTag::BitwiseAndAssign,
        TokenTag::BitwiseOrAssign,
        TokenTag::BitwiseXorAssign,
        TokenTag::LeftShiftAssign,
        TokenTag::RightShiftAssign,
        TokenTag::UnsignedRightShiftAssign,
        TokenTag::NullishCoalescing,
        TokenTag::NullishAssign,
        TokenTag::LogicalAndAssign,
        TokenTag::LogicalOrAssign,
        TokenTag::OptionalChaining,
        TokenTag::LeftParen,
        TokenTag::RightParen,
        TokenTag::LeftBrace,
        TokenTag::RightBrace,
        TokenTag::LeftBracket,
        TokenTag::RightBracket,
        TokenTag::Semicolon,
        TokenTag::Comma,
        TokenTag::Dot,
        TokenTag::Spread,
        TokenTag::Arrow,
        TokenTag::Question,
        TokenTag::Colon,
        TokenTag::At,
        TokenTag::If,
        TokenTag::Else,
        TokenTag::Switch,
        TokenTag::Case,
        TokenTag::Default,
        TokenTag::For,
        TokenTag::While,
        TokenTag::Do,
        TokenTag::Break,
        TokenTag::Continue,
        TokenTag::Function,
        TokenTag::Return,
        TokenTag::Async,
        TokenTag::Await,
        TokenTag::Yield,
        TokenTag::Var,
        TokenTag::Let,
        TokenTag::Const,
        TokenTag::Using,
        TokenTag::Class,
        TokenTag::Extends,
        TokenTag::Super,
        TokenTag::Static,
        TokenTag::Enum,
        TokenTag::Public,
        TokenTag::Private,
        TokenTag::Protected,
        TokenTag::Interface,
        TokenTag::Implements,
        TokenTag::Package,
        TokenTag::Import,
        TokenTag::Export,
        TokenTag::From,
        TokenTag::As,
        TokenTag::Namespace,
        TokenTag::Assert,
        TokenTag::Source,
        TokenTag::Defer,
        TokenTag::Try,
        TokenTag::Catch,
        TokenTag::Finally,
        TokenTag::Throw,
        TokenTag::New,
        TokenTag::This,
        TokenTag::Typeof,
        TokenTag::Instanceof,
        TokenTag::In,
        TokenTag::Of,
        TokenTag::Delete,
        TokenTag::Void,
        TokenTag::With,
        TokenTag::Debugger,
        TokenTag::Identifier,
        TokenTag::PrivateIdentifier,
        TokenTag::Get,
        TokenTag::Set,
        TokenTag::Accessor,
        TokenTag::Constructor,
        TokenTag::Declare,
        TokenTag::Type,
        TokenTag::Abstract,
        TokenTag::Override,
        TokenTag::Readonly,
        TokenTag::Keyof,
        TokenTag::Unique,
        TokenTag::Infer,
        TokenTag::Out,
        TokenTag::Asserts,
        TokenTag::Satisfies,
        TokenTag::Intrinsic,
        TokenTag::Is,
        TokenTag::Global,
        TokenTag::Module,
        TokenTag::Require,
        TokenTag::Any,
        TokenTag::Bigint,
        TokenTag::Boolean,
        TokenTag::Never,
        TokenTag::Number,
        TokenTag::Object,
        TokenTag::String,
        TokenTag::Symbol,
        TokenTag::Undefined,
        TokenTag::Unknown,
        TokenTag::JsxIdentifier,
        TokenTag::JsxText,
        TokenTag::Eof,
    ];

    const fn check_exhaustive_tag(tag: TokenTag) -> bool {
        match tag {
            TokenTag::NumericLiteral
            | TokenTag::HexLiteral
            | TokenTag::OctalLiteral
            | TokenTag::BinaryLiteral
            | TokenTag::BigIntLiteral
            | TokenTag::StringLiteral
            | TokenTag::RegexLiteral
            | TokenTag::NoSubstitutionTemplate
            | TokenTag::TemplateHead
            | TokenTag::TemplateMiddle
            | TokenTag::TemplateTail
            | TokenTag::True
            | TokenTag::False
            | TokenTag::NullLiteral
            | TokenTag::Plus
            | TokenTag::Minus
            | TokenTag::Star
            | TokenTag::Slash
            | TokenTag::Percent
            | TokenTag::Exponent
            | TokenTag::Assign
            | TokenTag::PlusAssign
            | TokenTag::MinusAssign
            | TokenTag::StarAssign
            | TokenTag::SlashAssign
            | TokenTag::PercentAssign
            | TokenTag::ExponentAssign
            | TokenTag::Increment
            | TokenTag::Decrement
            | TokenTag::Equal
            | TokenTag::NotEqual
            | TokenTag::StrictEqual
            | TokenTag::StrictNotEqual
            | TokenTag::LessThan
            | TokenTag::GreaterThan
            | TokenTag::LessThanEqual
            | TokenTag::GreaterThanEqual
            | TokenTag::LogicalAnd
            | TokenTag::LogicalOr
            | TokenTag::LogicalNot
            | TokenTag::BitwiseAnd
            | TokenTag::BitwiseOr
            | TokenTag::BitwiseXor
            | TokenTag::BitwiseNot
            | TokenTag::LeftShift
            | TokenTag::RightShift
            | TokenTag::UnsignedRightShift
            | TokenTag::BitwiseAndAssign
            | TokenTag::BitwiseOrAssign
            | TokenTag::BitwiseXorAssign
            | TokenTag::LeftShiftAssign
            | TokenTag::RightShiftAssign
            | TokenTag::UnsignedRightShiftAssign
            | TokenTag::NullishCoalescing
            | TokenTag::NullishAssign
            | TokenTag::LogicalAndAssign
            | TokenTag::LogicalOrAssign
            | TokenTag::OptionalChaining
            | TokenTag::LeftParen
            | TokenTag::RightParen
            | TokenTag::LeftBrace
            | TokenTag::RightBrace
            | TokenTag::LeftBracket
            | TokenTag::RightBracket
            | TokenTag::Semicolon
            | TokenTag::Comma
            | TokenTag::Dot
            | TokenTag::Spread
            | TokenTag::Arrow
            | TokenTag::Question
            | TokenTag::Colon
            | TokenTag::At
            | TokenTag::If
            | TokenTag::Else
            | TokenTag::Switch
            | TokenTag::Case
            | TokenTag::Default
            | TokenTag::For
            | TokenTag::While
            | TokenTag::Do
            | TokenTag::Break
            | TokenTag::Continue
            | TokenTag::Function
            | TokenTag::Return
            | TokenTag::Async
            | TokenTag::Await
            | TokenTag::Yield
            | TokenTag::Var
            | TokenTag::Let
            | TokenTag::Const
            | TokenTag::Using
            | TokenTag::Class
            | TokenTag::Extends
            | TokenTag::Super
            | TokenTag::Static
            | TokenTag::Enum
            | TokenTag::Public
            | TokenTag::Private
            | TokenTag::Protected
            | TokenTag::Interface
            | TokenTag::Implements
            | TokenTag::Package
            | TokenTag::Import
            | TokenTag::Export
            | TokenTag::From
            | TokenTag::As
            | TokenTag::Namespace
            | TokenTag::Assert
            | TokenTag::Source
            | TokenTag::Defer
            | TokenTag::Try
            | TokenTag::Catch
            | TokenTag::Finally
            | TokenTag::Throw
            | TokenTag::New
            | TokenTag::This
            | TokenTag::Typeof
            | TokenTag::Instanceof
            | TokenTag::In
            | TokenTag::Of
            | TokenTag::Delete
            | TokenTag::Void
            | TokenTag::With
            | TokenTag::Debugger
            | TokenTag::Identifier
            | TokenTag::PrivateIdentifier
            | TokenTag::Get
            | TokenTag::Set
            | TokenTag::Accessor
            | TokenTag::Constructor
            | TokenTag::Declare
            | TokenTag::Type
            | TokenTag::Abstract
            | TokenTag::Override
            | TokenTag::Readonly
            | TokenTag::Keyof
            | TokenTag::Unique
            | TokenTag::Infer
            | TokenTag::Out
            | TokenTag::Asserts
            | TokenTag::Satisfies
            | TokenTag::Intrinsic
            | TokenTag::Is
            | TokenTag::Global
            | TokenTag::Module
            | TokenTag::Require
            | TokenTag::Any
            | TokenTag::Bigint
            | TokenTag::Boolean
            | TokenTag::Never
            | TokenTag::Number
            | TokenTag::Object
            | TokenTag::String
            | TokenTag::Symbol
            | TokenTag::Undefined
            | TokenTag::Unknown
            | TokenTag::JsxIdentifier
            | TokenTag::JsxText
            | TokenTag::Eof => true,
        }
    }

    const fn expected_binary_op(tag: TokenTag) -> Option<BinaryOperator> {
        match tag {
            TokenTag::Equal => Some(BinaryOperator::Equal),
            TokenTag::NotEqual => Some(BinaryOperator::NotEqual),
            TokenTag::StrictEqual => Some(BinaryOperator::StrictEqual),
            TokenTag::StrictNotEqual => Some(BinaryOperator::StrictNotEqual),
            TokenTag::LessThan => Some(BinaryOperator::LessThan),
            TokenTag::LessThanEqual => Some(BinaryOperator::LessThanOrEqual),
            TokenTag::GreaterThan => Some(BinaryOperator::GreaterThan),
            TokenTag::GreaterThanEqual => Some(BinaryOperator::GreaterThanOrEqual),
            TokenTag::Plus => Some(BinaryOperator::Add),
            TokenTag::Minus => Some(BinaryOperator::Subtract),
            TokenTag::Star => Some(BinaryOperator::Multiply),
            TokenTag::Slash => Some(BinaryOperator::Divide),
            TokenTag::Percent => Some(BinaryOperator::Modulo),
            TokenTag::Exponent => Some(BinaryOperator::Exponent),
            TokenTag::BitwiseOr => Some(BinaryOperator::BitwiseOr),
            TokenTag::BitwiseXor => Some(BinaryOperator::BitwiseXor),
            TokenTag::BitwiseAnd => Some(BinaryOperator::BitwiseAnd),
            TokenTag::LeftShift => Some(BinaryOperator::LeftShift),
            TokenTag::RightShift => Some(BinaryOperator::RightShift),
            TokenTag::UnsignedRightShift => Some(BinaryOperator::UnsignedRightShift),
            TokenTag::In => Some(BinaryOperator::In),
            TokenTag::Instanceof => Some(BinaryOperator::Instanceof),
            _ => None,
        }
    }

    const fn expected_assignment_op(tag: TokenTag) -> Option<AssignmentOperator> {
        match tag {
            TokenTag::Assign => Some(AssignmentOperator::Assign),
            TokenTag::PlusAssign => Some(AssignmentOperator::AddAssign),
            TokenTag::MinusAssign => Some(AssignmentOperator::SubtractAssign),
            TokenTag::StarAssign => Some(AssignmentOperator::MultiplyAssign),
            TokenTag::SlashAssign => Some(AssignmentOperator::DivideAssign),
            TokenTag::PercentAssign => Some(AssignmentOperator::ModuloAssign),
            TokenTag::ExponentAssign => Some(AssignmentOperator::ExponentAssign),
            TokenTag::LeftShiftAssign => Some(AssignmentOperator::LeftShiftAssign),
            TokenTag::RightShiftAssign => Some(AssignmentOperator::RightShiftAssign),
            TokenTag::UnsignedRightShiftAssign => {
                Some(AssignmentOperator::UnsignedRightShiftAssign)
            }
            TokenTag::BitwiseOrAssign => Some(AssignmentOperator::BitwiseOrAssign),
            TokenTag::BitwiseXorAssign => Some(AssignmentOperator::BitwiseXorAssign),
            TokenTag::BitwiseAndAssign => Some(AssignmentOperator::BitwiseAndAssign),
            TokenTag::LogicalOrAssign => Some(AssignmentOperator::LogicalOrAssign),
            TokenTag::LogicalAndAssign => Some(AssignmentOperator::LogicalAndAssign),
            TokenTag::NullishAssign => Some(AssignmentOperator::NullishAssign),
            _ => None,
        }
    }

    const fn check_binary_op_variant(op: BinaryOperator) -> TokenTag {
        match op {
            BinaryOperator::Equal => TokenTag::Equal,
            BinaryOperator::NotEqual => TokenTag::NotEqual,
            BinaryOperator::StrictEqual => TokenTag::StrictEqual,
            BinaryOperator::StrictNotEqual => TokenTag::StrictNotEqual,
            BinaryOperator::LessThan => TokenTag::LessThan,
            BinaryOperator::LessThanOrEqual => TokenTag::LessThanEqual,
            BinaryOperator::GreaterThan => TokenTag::GreaterThan,
            BinaryOperator::GreaterThanOrEqual => TokenTag::GreaterThanEqual,
            BinaryOperator::Add => TokenTag::Plus,
            BinaryOperator::Subtract => TokenTag::Minus,
            BinaryOperator::Multiply => TokenTag::Star,
            BinaryOperator::Divide => TokenTag::Slash,
            BinaryOperator::Modulo => TokenTag::Percent,
            BinaryOperator::Exponent => TokenTag::Exponent,
            BinaryOperator::BitwiseOr => TokenTag::BitwiseOr,
            BinaryOperator::BitwiseXor => TokenTag::BitwiseXor,
            BinaryOperator::BitwiseAnd => TokenTag::BitwiseAnd,
            BinaryOperator::LeftShift => TokenTag::LeftShift,
            BinaryOperator::RightShift => TokenTag::RightShift,
            BinaryOperator::UnsignedRightShift => TokenTag::UnsignedRightShift,
            BinaryOperator::In => TokenTag::In,
            BinaryOperator::Instanceof => TokenTag::Instanceof,
        }
    }

    const fn check_assignment_op_variant(op: AssignmentOperator) -> TokenTag {
        match op {
            AssignmentOperator::Assign => TokenTag::Assign,
            AssignmentOperator::AddAssign => TokenTag::PlusAssign,
            AssignmentOperator::SubtractAssign => TokenTag::MinusAssign,
            AssignmentOperator::MultiplyAssign => TokenTag::StarAssign,
            AssignmentOperator::DivideAssign => TokenTag::SlashAssign,
            AssignmentOperator::ModuloAssign => TokenTag::PercentAssign,
            AssignmentOperator::ExponentAssign => TokenTag::ExponentAssign,
            AssignmentOperator::LeftShiftAssign => TokenTag::LeftShiftAssign,
            AssignmentOperator::RightShiftAssign => TokenTag::RightShiftAssign,
            AssignmentOperator::UnsignedRightShiftAssign => TokenTag::UnsignedRightShiftAssign,
            AssignmentOperator::BitwiseOrAssign => TokenTag::BitwiseOrAssign,
            AssignmentOperator::BitwiseXorAssign => TokenTag::BitwiseXorAssign,
            AssignmentOperator::BitwiseAndAssign => TokenTag::BitwiseAndAssign,
            AssignmentOperator::LogicalOrAssign => TokenTag::LogicalOrAssign,
            AssignmentOperator::LogicalAndAssign => TokenTag::LogicalAndAssign,
            AssignmentOperator::NullishAssign => TokenTag::NullishAssign,
        }
    }

    assert!(std::mem::size_of::<BinaryOperator>() == 1);
    assert!(std::mem::size_of::<AssignmentOperator>() == 1);

    let mut seen = [false; TOKEN_TAG_COUNT + 1];
    let mut bin_count = 0usize;
    let mut assign_count = 0usize;
    let mut i = 0;
    while i < ALL_TAGS.len() {
        let tag = ALL_TAGS[i];
        assert!(check_exhaustive_tag(tag));

        let raw = tag as u32;
        let id = raw as u8;
        assert!(id >= 1 && (id as usize) <= TOKEN_TAG_COUNT);
        assert!(!seen[id as usize]);
        seen[id as usize] = true;

        let is_binary = (raw & TokenFlags::IS_BINARY_OP.bits()) != 0;
        match expected_binary_op(tag) {
            Some(op) => {
                assert!(is_binary);
                assert!(id - BIN_OP_ID_BASE == op as u8);
                assert!(check_binary_op_variant(op) as u32 == raw);
                bin_count += 1;
            }
            None => {
                assert!(!is_binary);
            }
        }

        let is_assignment = (raw & TokenFlags::IS_ASSIGNMENT_OP.bits()) != 0;
        match expected_assignment_op(tag) {
            Some(op) => {
                assert!(is_assignment);
                assert!(id - ASSIGN_OP_ID_BASE == op as u8);
                assert!(check_assignment_op_variant(op) as u32 == raw);
                assign_count += 1;
            }
            None => {
                assert!(!is_assignment);
            }
        }

        i += 1;
    }

    assert!(bin_count == BinaryOperator::Instanceof as usize + 1);
    assert!(assign_count == AssignmentOperator::NullishAssign as usize + 1);
};


/// Dense `u8` token discriminants matching [`TokenTag::id`] for jump-table
/// switches without 32-bit flag constants.
#[allow(non_upper_case_globals)]
pub(crate) mod tag_id {
    use super::TokenTag;
    pub(crate) const Abstract: u8 = TokenTag::Abstract.id();
    pub(crate) const Arrow: u8 = TokenTag::Arrow.id();
    pub(crate) const As: u8 = TokenTag::As.id();
    pub(crate) const Async: u8 = TokenTag::Async.id();
    pub(crate) const At: u8 = TokenTag::At.id();
    pub(crate) const Await: u8 = TokenTag::Await.id();
    pub(crate) const BitwiseNot: u8 = TokenTag::BitwiseNot.id();
    pub(crate) const Break: u8 = TokenTag::Break.id();
    pub(crate) const Class: u8 = TokenTag::Class.id();
    pub(crate) const Comma: u8 = TokenTag::Comma.id();
    pub(crate) const Const: u8 = TokenTag::Const.id();
    pub(crate) const Continue: u8 = TokenTag::Continue.id();
    pub(crate) const Debugger: u8 = TokenTag::Debugger.id();
    pub(crate) const Declare: u8 = TokenTag::Declare.id();
    pub(crate) const Decrement: u8 = TokenTag::Decrement.id();
    pub(crate) const Delete: u8 = TokenTag::Delete.id();
    pub(crate) const Do: u8 = TokenTag::Do.id();
    pub(crate) const Dot: u8 = TokenTag::Dot.id();
    pub(crate) const Enum: u8 = TokenTag::Enum.id();
    pub(crate) const Export: u8 = TokenTag::Export.id();
    pub(crate) const False: u8 = TokenTag::False.id();
    pub(crate) const For: u8 = TokenTag::For.id();
    pub(crate) const Function: u8 = TokenTag::Function.id();
    pub(crate) const Global: u8 = TokenTag::Global.id();
    pub(crate) const Identifier: u8 = TokenTag::Identifier.id();
    pub(crate) const If: u8 = TokenTag::If.id();
    pub(crate) const Import: u8 = TokenTag::Import.id();
    pub(crate) const Increment: u8 = TokenTag::Increment.id();
    pub(crate) const Interface: u8 = TokenTag::Interface.id();
    pub(crate) const LeftBrace: u8 = TokenTag::LeftBrace.id();
    pub(crate) const LeftBracket: u8 = TokenTag::LeftBracket.id();
    pub(crate) const LeftParen: u8 = TokenTag::LeftParen.id();
    pub(crate) const LeftShift: u8 = TokenTag::LeftShift.id();
    pub(crate) const LessThan: u8 = TokenTag::LessThan.id();
    pub(crate) const Let: u8 = TokenTag::Let.id();
    pub(crate) const LogicalNot: u8 = TokenTag::LogicalNot.id();
    pub(crate) const Minus: u8 = TokenTag::Minus.id();
    pub(crate) const Module: u8 = TokenTag::Module.id();
    pub(crate) const Namespace: u8 = TokenTag::Namespace.id();
    pub(crate) const New: u8 = TokenTag::New.id();
    pub(crate) const NoSubstitutionTemplate: u8 = TokenTag::NoSubstitutionTemplate.id();
    pub(crate) const NullLiteral: u8 = TokenTag::NullLiteral.id();
    pub(crate) const OptionalChaining: u8 = TokenTag::OptionalChaining.id();
    pub(crate) const Plus: u8 = TokenTag::Plus.id();
    pub(crate) const PrivateIdentifier: u8 = TokenTag::PrivateIdentifier.id();
    pub(crate) const Question: u8 = TokenTag::Question.id();
    pub(crate) const Return: u8 = TokenTag::Return.id();
    pub(crate) const Satisfies: u8 = TokenTag::Satisfies.id();
    pub(crate) const Semicolon: u8 = TokenTag::Semicolon.id();
    pub(crate) const Slash: u8 = TokenTag::Slash.id();
    pub(crate) const SlashAssign: u8 = TokenTag::SlashAssign.id();
    pub(crate) const StringLiteral: u8 = TokenTag::StringLiteral.id();
    pub(crate) const Super: u8 = TokenTag::Super.id();
    pub(crate) const Switch: u8 = TokenTag::Switch.id();
    pub(crate) const TemplateHead: u8 = TokenTag::TemplateHead.id();
    pub(crate) const This: u8 = TokenTag::This.id();
    pub(crate) const Throw: u8 = TokenTag::Throw.id();
    pub(crate) const True: u8 = TokenTag::True.id();
    pub(crate) const Try: u8 = TokenTag::Try.id();
    pub(crate) const Type: u8 = TokenTag::Type.id();
    pub(crate) const Typeof: u8 = TokenTag::Typeof.id();
    pub(crate) const Using: u8 = TokenTag::Using.id();
    pub(crate) const Var: u8 = TokenTag::Var.id();
    pub(crate) const Void: u8 = TokenTag::Void.id();
    pub(crate) const While: u8 = TokenTag::While.id();
    pub(crate) const With: u8 = TokenTag::With.id();
    pub(crate) const Yield: u8 = TokenTag::Yield.id();
}

impl PartialEq for TokenTag {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl std::hash::Hash for TokenTag {
    #[inline(always)]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id().hash(state);
    }
}

impl TokenTag {
    /// Dense 1-based identifier in `1..=159` stored in the low byte of every
    /// [`TokenTag`] discriminant. Comparing or switching on `id()` avoids
    /// materializing 32-bit flag constants and enables dense jump tables.
    #[inline(always)]
    pub(crate) const fn id(self) -> u8 {
        self as u32 as u8
    }

    #[inline]
    pub fn raw(self) -> u32 {
        self as u32
    }

    #[inline]
    pub fn precedence(self) -> Precedence {
        let precedence = ((self.raw() >> PREC_SHIFT) & PREC_OVERLAP) as u8;
        debug_assert!(precedence <= Precedence::Primary as u8);
        // SAFETY: `Precedence` is a contiguous `u8` enum starting at zero,
        // and token precedence is restricted to its range above.
        unsafe { std::mem::transmute(precedence) }
    }

    #[inline]
    fn has_flag(self, flag: TokenFlags) -> bool {
        TokenFlags::from_bits_retain(self.raw()).contains(flag)
    }

    #[inline]
    pub fn has_contextual_infix_prec(self) -> bool {
        self.has_flag(TokenFlags::CONTEXTUAL_INFIX_PREC)
    }

    #[inline]
    pub fn is_numeric_literal(self) -> bool {
        self.has_flag(TokenFlags::IS_NUMERIC_LITERAL)
    }

    #[inline]
    pub fn is_binary_operator(self) -> bool {
        self.has_flag(TokenFlags::IS_BINARY_OP)
    }

    #[inline]
    pub fn is_logical_operator(self) -> bool {
        self.has_flag(TokenFlags::IS_LOGICAL_OP)
    }

    #[inline]
    pub fn is_unary_operator(self) -> bool {
        self.has_flag(TokenFlags::IS_UNARY_OP)
    }

    #[inline]
    pub fn is_assignment_operator(self) -> bool {
        self.has_flag(TokenFlags::IS_ASSIGNMENT_OP)
    }

    /// Lexical IdentifierName, including reserved words. This is not a
    /// binding/reference or expression/type-start grammar predicate.
    #[inline]
    pub fn is_identifier_like(self) -> bool {
        self.has_flag(TokenFlags::IS_IDENTIFIER_LIKE)
    }

    /// Context-free identifier candidate. Await, Yield and strict-mode words
    /// still need validation in their grammar role. Reserved words excluded
    /// here may nevertheless be consumed as names during parser recovery.
    #[inline]
    pub fn is_identifier_candidate(self) -> bool {
        self.has_flag(TokenFlags::IS_IDENTIFIER_CANDIDATE)
    }

    #[inline]
    pub fn is_keyword(self) -> bool {
        self.has_flag(TokenFlags::IS_KEYWORD)
    }

    #[inline]
    pub fn is_unconditionally_reserved(self) -> bool {
        self.has_flag(TokenFlags::IS_UNCONDITIONALLY_RESERVED)
    }

    #[inline]
    pub fn is_strict_mode_reserved(self) -> bool {
        self.has_flag(TokenFlags::IS_STRICT_MODE_RESERVED)
    }

    #[inline]
    pub fn is_reserved(self) -> bool {
        self.is_unconditionally_reserved() || self.is_strict_mode_reserved()
    }

    #[inline]
    pub(crate) fn is_start_of_type(self) -> bool {
        self.has_flag(TokenFlags::IS_TYPE_START)
    }

    #[inline]
    pub(crate) fn can_parse_type_for_recovery(self) -> bool {
        TokenFlags::from_bits_retain(self.raw()).intersects(TokenFlags::CAN_PARSE_TYPE_FOR_RECOVERY)
    }

    #[inline]
    pub(crate) fn is_start_of_expression(self) -> bool {
        self.has_flag(TokenFlags::IS_EXPR_START)
    }

    #[inline]
    pub(crate) fn is_angle_open(self) -> bool {
        self.has_flag(TokenFlags::IS_ANGLE_OPEN)
    }

    #[inline(always)]
    pub(crate) fn is_angle_close(self) -> bool {
        self.has_flag(TokenFlags::IS_ANGLE_CLOSE)
    }

    #[inline]
    pub(crate) fn is_ts_postfix_start(self) -> bool {
        self.has_flag(TokenFlags::IS_TS_POSTFIX_START)
    }

    #[inline]
    pub(crate) fn is_binary_operator_like(self) -> bool {
        self.has_flag(TokenFlags::IS_BINARY_OP_LIKE)
    }

    #[inline]
    pub(crate) fn may_start_function_or_constructor_type(self) -> bool {
        self.has_flag(TokenFlags::IS_FN_OR_CTOR_TYPE_START)
    }

    pub fn to_str(self) -> Option<&'static str> {
        Some(match self {
            Self::True => "true",
            Self::False => "false",
            Self::NullLiteral => "null",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Percent => "%",
            Self::Exponent => "**",
            Self::Assign => "=",
            Self::PlusAssign => "+=",
            Self::MinusAssign => "-=",
            Self::StarAssign => "*=",
            Self::SlashAssign => "/=",
            Self::PercentAssign => "%=",
            Self::ExponentAssign => "**=",
            Self::Increment => "++",
            Self::Decrement => "--",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::StrictEqual => "===",
            Self::StrictNotEqual => "!==",
            Self::LessThan => "<",
            Self::GreaterThan => ">",
            Self::LessThanEqual => "<=",
            Self::GreaterThanEqual => ">=",
            Self::LogicalAnd => "&&",
            Self::LogicalOr => "||",
            Self::LogicalNot => "!",
            Self::BitwiseAnd => "&",
            Self::BitwiseOr => "|",
            Self::BitwiseXor => "^",
            Self::BitwiseNot => "~",
            Self::LeftShift => "<<",
            Self::RightShift => ">>",
            Self::UnsignedRightShift => ">>>",
            Self::BitwiseAndAssign => "&=",
            Self::BitwiseOrAssign => "|=",
            Self::BitwiseXorAssign => "^=",
            Self::LeftShiftAssign => "<<=",
            Self::RightShiftAssign => ">>=",
            Self::UnsignedRightShiftAssign => ">>>=",
            Self::NullishCoalescing => "??",
            Self::NullishAssign => "??=",
            Self::LogicalAndAssign => "&&=",
            Self::LogicalOrAssign => "||=",
            Self::OptionalChaining => "?.",
            Self::LeftParen => "(",
            Self::RightParen => ")",
            Self::LeftBrace => "{",
            Self::RightBrace => "}",
            Self::LeftBracket => "[",
            Self::RightBracket => "]",
            Self::Semicolon => ";",
            Self::Comma => ",",
            Self::Dot => ".",
            Self::Spread => "...",
            Self::Arrow => "=>",
            Self::Question => "?",
            Self::Colon => ":",
            Self::At => "@",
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
            Self::Async => "async",
            Self::Await => "await",
            Self::Yield => "yield",
            Self::Var => "var",
            Self::Let => "let",
            Self::Const => "const",
            Self::Using => "using",
            Self::Class => "class",
            Self::Extends => "extends",
            Self::Super => "super",
            Self::Static => "static",
            Self::Enum => "enum",
            Self::Public => "public",
            Self::Private => "private",
            Self::Protected => "protected",
            Self::Interface => "interface",
            Self::Implements => "implements",
            Self::Package => "package",
            Self::Import => "import",
            Self::Export => "export",
            Self::From => "from",
            Self::As => "as",
            Self::Namespace => "namespace",
            Self::Assert => "assert",
            Self::Source => "source",
            Self::Defer => "defer",
            Self::Try => "try",
            Self::Catch => "catch",
            Self::Finally => "finally",
            Self::Throw => "throw",
            Self::New => "new",
            Self::This => "this",
            Self::Typeof => "typeof",
            Self::Instanceof => "instanceof",
            Self::In => "in",
            Self::Of => "of",
            Self::Delete => "delete",
            Self::Void => "void",
            Self::With => "with",
            Self::Debugger => "debugger",
            Self::Declare => "declare",
            Self::Get => "get",
            Self::Set => "set",
            Self::Accessor => "accessor",
            Self::Constructor => "constructor",
            Self::Type => "type",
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
            Self::Require => "require",
            Self::Any => "any",
            Self::Bigint => "bigint",
            Self::Boolean => "boolean",
            Self::Never => "never",
            Self::Number => "number",
            Self::Object => "object",
            Self::String => "string",
            Self::Symbol => "symbol",
            Self::Undefined => "undefined",
            Self::Unknown => "unknown",
            Self::Eof
            | Self::NumericLiteral
            | Self::HexLiteral
            | Self::OctalLiteral
            | Self::BinaryLiteral
            | Self::BigIntLiteral
            | Self::StringLiteral
            | Self::RegexLiteral
            | Self::NoSubstitutionTemplate
            | Self::TemplateHead
            | Self::TemplateMiddle
            | Self::TemplateTail
            | Self::Identifier
            | Self::PrivateIdentifier
            | Self::JsxIdentifier
            | Self::JsxText => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TokenFlag {
    LineTerminatorBefore,
    InvalidEscape,
    Escaped,
    LoneSurrogates,
}

pub fn flag_mask(flag: TokenFlag) -> u8 {
    1 << (flag as u8)
}

const START_SHIFT: u32 = 64;
const END_SHIFT: u32 = 96;
const FLAGS_SHIFT: u32 = 32;

// Bits 0..32: tag, 32..40: flags, 64..96: start, 96..128: end.
// Every tag is nonzero, so the packed value is nonzero even for an empty span.
// The transparent scalar representation preserves u128 alignment and value passing.
#[derive(Clone, Copy, Eq, PartialEq)]
#[repr(transparent)]
pub struct Token(NonZeroU128);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("span", &self.span())
            .field("tag", &self.tag())
            .field("flags", &self.flags())
            .finish()
    }
}

impl Token {
    #[inline]
    pub const fn new(start: u32, end: u32, tag: TokenTag, flags: u8) -> Self {
        let data = ((start as u128) << START_SHIFT)
            | ((end as u128) << END_SHIFT)
            | (tag as u128)
            | ((flags as u128) << FLAGS_SHIFT);
        // SAFETY: Every TokenTag has a nonzero discriminant. The other fields
        // occupy separate bits and cannot clear the tag.
        Self(unsafe { NonZeroU128::new_unchecked(data) })
    }

    #[inline]
    pub const fn start(self) -> u32 {
        (self.0.get() >> START_SHIFT) as u32
    }

    #[inline]
    pub const fn end(self) -> u32 {
        (self.0.get() >> END_SHIFT) as u32
    }

    #[inline]
    pub const fn span(self) -> Span {
        Span {
            start: self.start(),
            end: self.end(),
        }
    }

    #[inline]
    pub const fn tag(self) -> TokenTag {
        // SAFETY: Only `new` writes the low 32 bits, using a valid TokenTag.
        unsafe { std::mem::transmute::<u32, TokenTag>(self.0.get() as u32) }
    }

    #[inline]
    pub const fn flags(self) -> u8 {
        (self.0.get() >> FLAGS_SHIFT) as u8
    }

    #[inline]
    pub fn set_flags(&mut self, flags: u8) {
        let data = (self.0.get() & !(0xff_u128 << FLAGS_SHIFT)) | ((flags as u128) << FLAGS_SHIFT);
        // SAFETY: Updating flags preserves the nonzero tag in the low 32 bits.
        self.0 = unsafe { NonZeroU128::new_unchecked(data) };
    }

    #[inline]
    pub fn eof(pos: u32) -> Self {
        Self::new(pos, pos, TokenTag::Eof, 0)
    }

    #[inline]
    pub fn text(self, source: &str) -> &str {
        &source[self.start() as usize..self.end() as usize]
    }

    #[inline]
    pub fn has(self, flag: TokenFlag) -> bool {
        (self.flags() & flag_mask(flag)) != 0
    }

    #[inline]
    pub fn has_line_terminator_before(self) -> bool {
        self.has(TokenFlag::LineTerminatorBefore)
    }

    /// Match a grammar keyword terminal, rather than an escaped identifier.
    #[inline]
    pub fn is_keyword(self, tag: TokenTag) -> bool {
        self.tag() == tag && !self.is_escaped()
    }

    #[inline]
    pub fn is_escaped(self) -> bool {
        self.has(TokenFlag::Escaped)
    }

    #[inline]
    pub fn has_invalid_escape(self) -> bool {
        self.has(TokenFlag::InvalidEscape)
    }

    #[inline]
    pub fn has_lone_surrogates(self) -> bool {
        self.has(TokenFlag::LoneSurrogates)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenTag;

    const ALL_TAGS: [TokenTag; 159] = [
        TokenTag::NumericLiteral,
        TokenTag::HexLiteral,
        TokenTag::OctalLiteral,
        TokenTag::BinaryLiteral,
        TokenTag::BigIntLiteral,
        TokenTag::StringLiteral,
        TokenTag::RegexLiteral,
        TokenTag::NoSubstitutionTemplate,
        TokenTag::TemplateHead,
        TokenTag::TemplateMiddle,
        TokenTag::TemplateTail,
        TokenTag::True,
        TokenTag::False,
        TokenTag::NullLiteral,
        TokenTag::Plus,
        TokenTag::Minus,
        TokenTag::Star,
        TokenTag::Slash,
        TokenTag::Percent,
        TokenTag::Exponent,
        TokenTag::Assign,
        TokenTag::PlusAssign,
        TokenTag::MinusAssign,
        TokenTag::StarAssign,
        TokenTag::SlashAssign,
        TokenTag::PercentAssign,
        TokenTag::ExponentAssign,
        TokenTag::Increment,
        TokenTag::Decrement,
        TokenTag::Equal,
        TokenTag::NotEqual,
        TokenTag::StrictEqual,
        TokenTag::StrictNotEqual,
        TokenTag::LessThan,
        TokenTag::GreaterThan,
        TokenTag::LessThanEqual,
        TokenTag::GreaterThanEqual,
        TokenTag::LogicalAnd,
        TokenTag::LogicalOr,
        TokenTag::LogicalNot,
        TokenTag::BitwiseAnd,
        TokenTag::BitwiseOr,
        TokenTag::BitwiseXor,
        TokenTag::BitwiseNot,
        TokenTag::LeftShift,
        TokenTag::RightShift,
        TokenTag::UnsignedRightShift,
        TokenTag::BitwiseAndAssign,
        TokenTag::BitwiseOrAssign,
        TokenTag::BitwiseXorAssign,
        TokenTag::LeftShiftAssign,
        TokenTag::RightShiftAssign,
        TokenTag::UnsignedRightShiftAssign,
        TokenTag::NullishCoalescing,
        TokenTag::NullishAssign,
        TokenTag::LogicalAndAssign,
        TokenTag::LogicalOrAssign,
        TokenTag::OptionalChaining,
        TokenTag::LeftParen,
        TokenTag::RightParen,
        TokenTag::LeftBrace,
        TokenTag::RightBrace,
        TokenTag::LeftBracket,
        TokenTag::RightBracket,
        TokenTag::Semicolon,
        TokenTag::Comma,
        TokenTag::Dot,
        TokenTag::Spread,
        TokenTag::Arrow,
        TokenTag::Question,
        TokenTag::Colon,
        TokenTag::At,
        TokenTag::If,
        TokenTag::Else,
        TokenTag::Switch,
        TokenTag::Case,
        TokenTag::Default,
        TokenTag::For,
        TokenTag::While,
        TokenTag::Do,
        TokenTag::Break,
        TokenTag::Continue,
        TokenTag::Function,
        TokenTag::Return,
        TokenTag::Async,
        TokenTag::Await,
        TokenTag::Yield,
        TokenTag::Var,
        TokenTag::Let,
        TokenTag::Const,
        TokenTag::Using,
        TokenTag::Class,
        TokenTag::Extends,
        TokenTag::Super,
        TokenTag::Static,
        TokenTag::Enum,
        TokenTag::Public,
        TokenTag::Private,
        TokenTag::Protected,
        TokenTag::Interface,
        TokenTag::Implements,
        TokenTag::Package,
        TokenTag::Import,
        TokenTag::Export,
        TokenTag::From,
        TokenTag::As,
        TokenTag::Namespace,
        TokenTag::Assert,
        TokenTag::Source,
        TokenTag::Defer,
        TokenTag::Try,
        TokenTag::Catch,
        TokenTag::Finally,
        TokenTag::Throw,
        TokenTag::New,
        TokenTag::This,
        TokenTag::Typeof,
        TokenTag::Instanceof,
        TokenTag::In,
        TokenTag::Of,
        TokenTag::Delete,
        TokenTag::Void,
        TokenTag::With,
        TokenTag::Debugger,
        TokenTag::Identifier,
        TokenTag::PrivateIdentifier,
        TokenTag::Get,
        TokenTag::Set,
        TokenTag::Accessor,
        TokenTag::Constructor,
        TokenTag::Declare,
        TokenTag::Type,
        TokenTag::Abstract,
        TokenTag::Override,
        TokenTag::Readonly,
        TokenTag::Keyof,
        TokenTag::Unique,
        TokenTag::Infer,
        TokenTag::Out,
        TokenTag::Asserts,
        TokenTag::Satisfies,
        TokenTag::Intrinsic,
        TokenTag::Is,
        TokenTag::Global,
        TokenTag::Module,
        TokenTag::Require,
        TokenTag::Any,
        TokenTag::Bigint,
        TokenTag::Boolean,
        TokenTag::Never,
        TokenTag::Number,
        TokenTag::Object,
        TokenTag::String,
        TokenTag::Symbol,
        TokenTag::Undefined,
        TokenTag::Unknown,
        TokenTag::JsxIdentifier,
        TokenTag::JsxText,
        TokenTag::Eof,
    ];

    fn reference_is_angle_open(tag: TokenTag) -> bool {
        matches!(tag, TokenTag::LessThan | TokenTag::LeftShift)
    }

    fn reference_is_angle_close(tag: TokenTag) -> bool {
        matches!(
            tag,
            TokenTag::GreaterThan
                | TokenTag::RightShift
                | TokenTag::UnsignedRightShift
                | TokenTag::GreaterThanEqual
                | TokenTag::RightShiftAssign
                | TokenTag::UnsignedRightShiftAssign
        )
    }

    fn reference_is_ts_postfix_start(tag: TokenTag) -> bool {
        reference_is_angle_open(tag) || tag == TokenTag::LogicalNot
    }

    fn reference_may_start_function_or_constructor_type(tag: TokenTag) -> bool {
        matches!(
            tag,
            TokenTag::New | TokenTag::Abstract | TokenTag::LeftParen
        ) || reference_is_angle_open(tag)
    }

    fn reference_is_start_of_type(tag: TokenTag) -> bool {
        matches!(
            tag,
            TokenTag::Function
                | TokenTag::Any
                | TokenTag::Bigint
                | TokenTag::Boolean
                | TokenTag::Never
                | TokenTag::NullLiteral
                | TokenTag::Number
                | TokenTag::Object
                | TokenTag::String
                | TokenTag::Symbol
                | TokenTag::This
                | TokenTag::Undefined
                | TokenTag::Unknown
                | TokenTag::Void
                | TokenTag::True
                | TokenTag::False
                | TokenTag::StringLiteral
                | TokenTag::NumericLiteral
                | TokenTag::HexLiteral
                | TokenTag::OctalLiteral
                | TokenTag::BinaryLiteral
                | TokenTag::BigIntLiteral
                | TokenTag::NoSubstitutionTemplate
                | TokenTag::TemplateHead
                | TokenTag::Minus
                | TokenTag::LeftParen
                | TokenTag::LeftBracket
                | TokenTag::LeftBrace
                | TokenTag::LessThan
                | TokenTag::LeftShift
                | TokenTag::Keyof
                | TokenTag::Unique
                | TokenTag::Readonly
                | TokenTag::Infer
                | TokenTag::Typeof
                | TokenTag::Import
                | TokenTag::New
                | TokenTag::Abstract
                | TokenTag::Asserts
                | TokenTag::Question
                | TokenTag::LogicalNot
                | TokenTag::Spread
                | TokenTag::BitwiseAnd
                | TokenTag::BitwiseOr
        ) || tag.is_identifier_candidate()
    }

    fn reference_can_parse_type_for_recovery(tag: TokenTag) -> bool {
        reference_is_start_of_type(tag) || tag.is_identifier_like()
    }

    fn reference_is_binary_operator_like(tag: TokenTag) -> bool {
        tag.is_binary_operator()
            || tag.is_logical_operator()
            || tag.is_assignment_operator()
            || matches!(
                tag,
                TokenTag::Comma | TokenTag::Question | TokenTag::As | TokenTag::Satisfies
            )
    }

    fn reference_is_start_of_expression(tag: TokenTag) -> bool {
        matches!(
            tag,
            TokenTag::This
                | TokenTag::Super
                | TokenTag::True
                | TokenTag::False
                | TokenTag::NullLiteral
                | TokenTag::Function
                | TokenTag::Class
                | TokenTag::New
                | TokenTag::Import
                | TokenTag::Identifier
                | TokenTag::PrivateIdentifier
                | TokenTag::StringLiteral
                | TokenTag::NoSubstitutionTemplate
                | TokenTag::TemplateHead
                | TokenTag::RegexLiteral
                | TokenTag::LeftParen
                | TokenTag::LeftBracket
                | TokenTag::LeftBrace
                | TokenTag::Plus
                | TokenTag::Minus
                | TokenTag::LogicalNot
                | TokenTag::BitwiseNot
                | TokenTag::Increment
                | TokenTag::Decrement
                | TokenTag::Spread
                | TokenTag::At
                | TokenTag::Slash
                | TokenTag::SlashAssign
        ) || tag.is_identifier_candidate()
            || tag.is_unary_operator()
            || tag.is_numeric_literal()
    }

    #[test]
    fn token_tag_bitflag_predicates_match_reference() {
        let mut seen = [false; ALL_TAGS.len() + 1];
        for tag in ALL_TAGS {
            // Exhaustive match ensures newly added TokenTag variants are covered here.
            match tag {
                TokenTag::NumericLiteral
                | TokenTag::HexLiteral
                | TokenTag::OctalLiteral
                | TokenTag::BinaryLiteral
                | TokenTag::BigIntLiteral
                | TokenTag::StringLiteral
                | TokenTag::RegexLiteral
                | TokenTag::NoSubstitutionTemplate
                | TokenTag::TemplateHead
                | TokenTag::TemplateMiddle
                | TokenTag::TemplateTail
                | TokenTag::True
                | TokenTag::False
                | TokenTag::NullLiteral
                | TokenTag::Plus
                | TokenTag::Minus
                | TokenTag::Star
                | TokenTag::Slash
                | TokenTag::Percent
                | TokenTag::Exponent
                | TokenTag::Assign
                | TokenTag::PlusAssign
                | TokenTag::MinusAssign
                | TokenTag::StarAssign
                | TokenTag::SlashAssign
                | TokenTag::PercentAssign
                | TokenTag::ExponentAssign
                | TokenTag::Increment
                | TokenTag::Decrement
                | TokenTag::Equal
                | TokenTag::NotEqual
                | TokenTag::StrictEqual
                | TokenTag::StrictNotEqual
                | TokenTag::LessThan
                | TokenTag::GreaterThan
                | TokenTag::LessThanEqual
                | TokenTag::GreaterThanEqual
                | TokenTag::LogicalAnd
                | TokenTag::LogicalOr
                | TokenTag::LogicalNot
                | TokenTag::BitwiseAnd
                | TokenTag::BitwiseOr
                | TokenTag::BitwiseXor
                | TokenTag::BitwiseNot
                | TokenTag::LeftShift
                | TokenTag::RightShift
                | TokenTag::UnsignedRightShift
                | TokenTag::BitwiseAndAssign
                | TokenTag::BitwiseOrAssign
                | TokenTag::BitwiseXorAssign
                | TokenTag::LeftShiftAssign
                | TokenTag::RightShiftAssign
                | TokenTag::UnsignedRightShiftAssign
                | TokenTag::NullishCoalescing
                | TokenTag::NullishAssign
                | TokenTag::LogicalAndAssign
                | TokenTag::LogicalOrAssign
                | TokenTag::OptionalChaining
                | TokenTag::LeftParen
                | TokenTag::RightParen
                | TokenTag::LeftBrace
                | TokenTag::RightBrace
                | TokenTag::LeftBracket
                | TokenTag::RightBracket
                | TokenTag::Semicolon
                | TokenTag::Comma
                | TokenTag::Dot
                | TokenTag::Spread
                | TokenTag::Arrow
                | TokenTag::Question
                | TokenTag::Colon
                | TokenTag::At
                | TokenTag::If
                | TokenTag::Else
                | TokenTag::Switch
                | TokenTag::Case
                | TokenTag::Default
                | TokenTag::For
                | TokenTag::While
                | TokenTag::Do
                | TokenTag::Break
                | TokenTag::Continue
                | TokenTag::Function
                | TokenTag::Return
                | TokenTag::Async
                | TokenTag::Await
                | TokenTag::Yield
                | TokenTag::Var
                | TokenTag::Let
                | TokenTag::Const
                | TokenTag::Using
                | TokenTag::Class
                | TokenTag::Extends
                | TokenTag::Super
                | TokenTag::Static
                | TokenTag::Enum
                | TokenTag::Public
                | TokenTag::Private
                | TokenTag::Protected
                | TokenTag::Interface
                | TokenTag::Implements
                | TokenTag::Package
                | TokenTag::Import
                | TokenTag::Export
                | TokenTag::From
                | TokenTag::As
                | TokenTag::Namespace
                | TokenTag::Assert
                | TokenTag::Source
                | TokenTag::Defer
                | TokenTag::Try
                | TokenTag::Catch
                | TokenTag::Finally
                | TokenTag::Throw
                | TokenTag::New
                | TokenTag::This
                | TokenTag::Typeof
                | TokenTag::Instanceof
                | TokenTag::In
                | TokenTag::Of
                | TokenTag::Delete
                | TokenTag::Void
                | TokenTag::With
                | TokenTag::Debugger
                | TokenTag::Identifier
                | TokenTag::PrivateIdentifier
                | TokenTag::Get
                | TokenTag::Set
                | TokenTag::Accessor
                | TokenTag::Constructor
                | TokenTag::Declare
                | TokenTag::Type
                | TokenTag::Abstract
                | TokenTag::Override
                | TokenTag::Readonly
                | TokenTag::Keyof
                | TokenTag::Unique
                | TokenTag::Infer
                | TokenTag::Out
                | TokenTag::Asserts
                | TokenTag::Satisfies
                | TokenTag::Intrinsic
                | TokenTag::Is
                | TokenTag::Global
                | TokenTag::Module
                | TokenTag::Require
                | TokenTag::Any
                | TokenTag::Bigint
                | TokenTag::Boolean
                | TokenTag::Never
                | TokenTag::Number
                | TokenTag::Object
                | TokenTag::String
                | TokenTag::Symbol
                | TokenTag::Undefined
                | TokenTag::Unknown
                | TokenTag::JsxIdentifier
                | TokenTag::JsxText
                | TokenTag::Eof => {}
            }

            let id = (tag.raw() & 0xff) as usize;
            assert!(
                (1..=ALL_TAGS.len()).contains(&id) && !seen[id],
                "duplicate or out-of-range id {id} for {tag:?}"
            );
            seen[id] = true;
            assert_eq!(tag.is_angle_open(), reference_is_angle_open(tag), "{tag:?}");
            assert_eq!(
                tag.is_angle_close(),
                reference_is_angle_close(tag),
                "{tag:?}"
            );
            assert_eq!(
                tag.is_ts_postfix_start(),
                reference_is_ts_postfix_start(tag),
                "{tag:?}"
            );
            assert_eq!(
                tag.may_start_function_or_constructor_type(),
                reference_may_start_function_or_constructor_type(tag),
                "{tag:?}"
            );
            assert_eq!(
                tag.is_start_of_type(),
                reference_is_start_of_type(tag),
                "{tag:?}"
            );
            assert_eq!(
                tag.can_parse_type_for_recovery(),
                reference_can_parse_type_for_recovery(tag),
                "{tag:?}"
            );
            assert_eq!(
                tag.is_binary_operator_like(),
                reference_is_binary_operator_like(tag),
                "{tag:?}"
            );
            assert_eq!(
                tag.is_start_of_expression(),
                reference_is_start_of_expression(tag),
                "{tag:?}"
            );
        }
    }
}
