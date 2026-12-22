use crate::{
    AssignmentOperator, Ast, BinaryOperator, BindingPattern, DeclData, FormalParameterPattern,
    LogicalOperator, Stmt, StmtData, TsTypeOperatorKind, UnaryOperator, UpdateOperator,
};
use unicode_id_start::{is_id_continue, is_id_start};

impl<B> Stmt<B> {
    /// Whether this statement marks its containing program as a ES module.
    pub fn is_module_indicator(self, ast: &Ast<'_, B>) -> bool {
        match ast.stmt_data(self) {
            StmtData::ImportDeclaration(_)
            | StmtData::ExportNamedDeclaration(_)
            | StmtData::ExportDefaultDeclaration(_)
            | StmtData::ExportAllDeclaration(_)
            | StmtData::TsExportAssignment(_) => true,
            StmtData::Declaration(declaration) => {
                let DeclData::TsImportEqualsDeclaration(declaration) = ast.decl_data(declaration)
                else {
                    return false;
                };
                declaration
                    .module_reference(ast)
                    .is_ts_external_module_reference(ast)
            }
            _ => false,
        }
    }
}

impl BinaryOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::StrictEqual => "===",
            Self::StrictNotEqual => "!==",
            Self::LessThan => "<",
            Self::LessThanOrEqual => "<=",
            Self::GreaterThan => ">",
            Self::GreaterThanOrEqual => ">=",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Modulo => "%",
            Self::Exponent => "**",
            Self::BitwiseOr => "|",
            Self::BitwiseXor => "^",
            Self::BitwiseAnd => "&",
            Self::LeftShift => "<<",
            Self::RightShift => ">>",
            Self::UnsignedRightShift => ">>>",
            Self::In => "in",
            Self::Instanceof => "instanceof",
        }
    }

    pub const fn precedence(self) -> Precedence {
        match self {
            Self::Equal | Self::NotEqual | Self::StrictEqual | Self::StrictNotEqual => {
                Precedence::Equality
            }
            Self::LessThan
            | Self::LessThanOrEqual
            | Self::GreaterThan
            | Self::GreaterThanOrEqual
            | Self::In
            | Self::Instanceof => Precedence::Compare,
            Self::Add | Self::Subtract => Precedence::Add,
            Self::Multiply | Self::Divide | Self::Modulo => Precedence::Multiply,
            Self::Exponent => Precedence::Exponent,
            Self::BitwiseOr => Precedence::BitwiseOr,
            Self::BitwiseXor => Precedence::BitwiseXor,
            Self::BitwiseAnd => Precedence::BitwiseAnd,
            Self::LeftShift | Self::RightShift | Self::UnsignedRightShift => Precedence::Shift,
        }
    }
}

impl LogicalOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::And => "&&",
            Self::Or => "||",
            Self::NullishCoalescing => "??",
        }
    }

    pub const fn precedence(self) -> Precedence {
        match self {
            Self::And => Precedence::LogicalAnd,
            Self::Or => Precedence::LogicalOr,
            Self::NullishCoalescing => Precedence::Nullish,
        }
    }
}

impl UnaryOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Negate => "-",
            Self::Positive => "+",
            Self::LogicalNot => "!",
            Self::BitwiseNot => "~",
            Self::Typeof => "typeof",
            Self::Void => "void",
            Self::Delete => "delete",
        }
    }
}

impl UpdateOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Increment => "++",
            Self::Decrement => "--",
        }
    }
}

impl AssignmentOperator {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::AddAssign => "+=",
            Self::SubtractAssign => "-=",
            Self::MultiplyAssign => "*=",
            Self::DivideAssign => "/=",
            Self::ModuloAssign => "%=",
            Self::ExponentAssign => "**=",
            Self::LeftShiftAssign => "<<=",
            Self::RightShiftAssign => ">>=",
            Self::UnsignedRightShiftAssign => ">>>=",
            Self::BitwiseOrAssign => "|=",
            Self::BitwiseXorAssign => "^=",
            Self::BitwiseAndAssign => "&=",
            Self::LogicalOrAssign => "||=",
            Self::LogicalAndAssign => "&&=",
            Self::NullishAssign => "??=",
        }
    }
}

impl TsTypeOperatorKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Keyof => "keyof",
            Self::Unique => "unique",
            Self::Readonly => "readonly",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Precedence {
    Lowest,
    Comma,
    Yield,
    Assignment,
    Conditional,
    Nullish,
    LogicalOr,
    LogicalAnd,
    BitwiseOr,
    BitwiseXor,
    BitwiseAnd,
    Equality,
    Compare,
    Shift,
    Add,
    Multiply,
    Exponent,
    Prefix,
    Postfix,
    New,
    Call,
    Member,
    Primary,
}

impl Precedence {
    /// Returns the next tighter precedence level, saturating at [`Self::Primary`].
    pub const fn next(self) -> Self {
        match self {
            Self::Lowest => Self::Comma,
            Self::Comma => Self::Yield,
            Self::Yield => Self::Assignment,
            Self::Assignment => Self::Conditional,
            Self::Conditional => Self::Nullish,
            Self::Nullish => Self::LogicalOr,
            Self::LogicalOr => Self::LogicalAnd,
            Self::LogicalAnd => Self::BitwiseOr,
            Self::BitwiseOr => Self::BitwiseXor,
            Self::BitwiseXor => Self::BitwiseAnd,
            Self::BitwiseAnd => Self::Equality,
            Self::Equality => Self::Compare,
            Self::Compare => Self::Shift,
            Self::Shift => Self::Add,
            Self::Add => Self::Multiply,
            Self::Multiply => Self::Exponent,
            Self::Exponent => Self::Prefix,
            Self::Prefix => Self::Postfix,
            Self::Postfix => Self::New,
            Self::New => Self::Call,
            Self::Call => Self::Member,
            Self::Member => Self::Primary,
            Self::Primary => Self::Primary,
        }
    }
}

impl<B> From<FormalParameterPattern<B>> for BindingPattern<B> {
    fn from(pattern: FormalParameterPattern<B>) -> Self {
        use crate::handle::AstNode;
        // SAFETY: all formal parameter binding variants are also BindingPattern variants.
        unsafe { Self::from_node_id_unchecked(pattern.node_id()) }
    }
}

pub fn is_identifier(text: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(text) else {
        return false;
    };
    let mut chars = text.chars();
    chars.next().is_some_and(is_identifier_start) && chars.all(is_identifier_continue)
}

#[inline]
pub fn is_identifier_start(ch: char) -> bool {
    matches!(ch, '$' | '_') || is_id_start(ch)
}

#[inline]
pub fn is_identifier_continue(ch: char) -> bool {
    matches!(ch, '$' | '_' | '\u{200c}' | '\u{200d}') || is_id_continue(ch)
}

static ASCII_IDENT_CONTINUE: [bool; 256] = {
    let mut table = [false; 256];
    let mut byte = 0;
    while byte < 128 {
        let c = byte as u8;
        table[byte] = c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
        byte += 1;
    }
    table
};

pub fn is_ident_start_ascii(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$'
}

#[inline]
pub fn is_ident_continue_ascii(byte: u8) -> bool {
    ASCII_IDENT_CONTINUE[byte as usize]
}

pub fn is_identifier_es5_and_esnext(text: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(text) else {
        return false;
    };
    let mut chars = text.chars();
    chars.next().is_some_and(is_identifier_start_es5_and_esnext)
        && chars.all(is_identifier_continue_es5_and_esnext)
}

pub fn is_identifier_start_es5_and_esnext(code_point: char) -> bool {
    matches!(code_point, '$' | '_')
        || (code_point <= '\u{ffff}'
            && !matches!(code_point, '\u{30fb}' | '\u{ff65}')
            && is_id_start(code_point))
}

pub fn is_identifier_continue_es5_and_esnext(code_point: char) -> bool {
    matches!(code_point, '$' | '_' | '\u{200c}' | '\u{200d}')
        || (code_point <= '\u{ffff}'
            && !matches!(code_point, '\u{30fb}' | '\u{ff65}')
            && is_id_continue(code_point))
}

pub mod jsx {
    use swc_next_allocator::wtf8::{CodePoint, Wtf8Buf};

    /// Decodes the JSX HTML/XHTML character reference at the start of `input`.
    ///
    /// Returns its JavaScript code point and the number of source bytes consumed,
    /// including `&` and `;`. Numeric entities may produce lone surrogates because
    /// JSX values are JavaScript strings.
    #[cold]
    #[inline(never)]
    pub fn decode_jsx_entity(input: &str) -> Option<(CodePoint, usize)> {
        let word = input.strip_prefix('&')?;
        if let Some(number) = word.strip_prefix('#') {
            let (digits, radix, prefix_len) = match number.strip_prefix('x') {
                Some(hex) => (hex, 16, 3),
                None => (number, 10, 2),
            };
            let mut value = 0u32;
            for (index, byte) in digits.bytes().enumerate() {
                let digit = match byte {
                    b';' if index != 0 => {
                        let code_point = CodePoint::from_u32(value)?;
                        return Some((code_point, prefix_len + index + 1));
                    }
                    b'0'..=b'9' => u32::from(byte - b'0'),
                    b'a'..=b'f' if radix == 16 => u32::from(byte - b'a') + 10,
                    b'A'..=b'F' if radix == 16 => u32::from(byte - b'A') + 10,
                    _ => return None,
                };
                value = value.checked_mul(radix)?.checked_add(digit)?;
            }
            return None;
        }

        let end = word
            .bytes()
            .position(|byte| !byte.is_ascii_alphanumeric())?;
        if word.as_bytes()[end] != b';' {
            return None;
        }
        let value = lookup_xhtml_entity(&word.as_bytes()[..end])?;
        Some((CodePoint::from_u32(u32::from(value))?, end + 2))
    }

    /// Decodes HTML/XHTML character references in `input` into a UTF-8 `String`.
    ///
    /// Returns `None` when no entity in `input` was decoded (including lone
    /// surrogates, which cannot be represented in UTF-8).
    #[cold]
    #[inline(never)]
    pub fn decode_jsx_entities_utf8(input: &str) -> Option<String> {
        let first = input.find('&')?;
        let mut output = String::with_capacity(input.len());
        output.push_str(&input[..first]);
        let mut changed = false;
        let mut remainder = &input[first..];
        while let Some(amp) = remainder.find('&') {
            output.push_str(&remainder[..amp]);
            remainder = &remainder[amp..];
            if let Some((code_point, len)) = decode_jsx_entity(remainder)
                && let Some(character) = code_point.to_char()
            {
                output.push(character);
                remainder = &remainder[len..];
                changed = true;
            } else {
                output.push('&');
                remainder = &remainder[1..];
            }
        }
        output.push_str(remainder);
        changed.then_some(output)
    }

    /// Decodes HTML/XHTML character references in `input` into a WTF-8 buffer,
    /// preserving lone surrogates. Returns `None` when no entity was decoded.
    #[cold]
    #[inline(never)]
    pub fn decode_jsx_entities_wtf8(input: &str) -> Option<Wtf8Buf> {
        let first = input.find('&')?;
        let mut output = Wtf8Buf::with_capacity(input.len());
        output.push_str(&input[..first]);
        let mut changed = false;
        let mut remainder = &input[first..];
        while let Some(amp) = remainder.find('&') {
            output.push_str(&remainder[..amp]);
            remainder = &remainder[amp..];
            if let Some((code_point, len)) = decode_jsx_entity(remainder) {
                output.push(code_point);
                remainder = &remainder[len..];
                changed = true;
            } else {
                output.push_char('&');
                remainder = &remainder[1..];
            }
        }
        output.push_str(remainder);
        changed.then_some(output)
    }

    #[cold]
    #[inline(never)]
    fn lookup_xhtml_entity(word: &[u8]) -> Option<u16> {
        let mut low = 0usize;
        let mut high = XHTML_ENTITY_COUNT;
        while low < high {
            let mid = low + ((high - low) >> 1);
            let start = usize::from(XHTML_ENTITY_OFFSETS[mid]);
            let end = usize::from(XHTML_ENTITY_OFFSETS[mid + 1]);
            match XHTML_ENTITY_NAMES[start..end].cmp(word) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => return Some(XHTML_ENTITY_VALUES[mid]),
            }
        }
        None
    }

    // Sorted by ASCII byte order for binary search. Packed at compile time into
    // flat byte/u16 tables so the binary carries zero pointer relocations.
    const XHTML_ENTITIES: &[(&str, u16)] = &[
        ("AElig", 0x00C6),
        ("Aacute", 0x00C1),
        ("Acirc", 0x00C2),
        ("Agrave", 0x00C0),
        ("Alpha", 0x0391),
        ("Aring", 0x00C5),
        ("Atilde", 0x00C3),
        ("Auml", 0x00C4),
        ("Beta", 0x0392),
        ("Ccedil", 0x00C7),
        ("Chi", 0x03A7),
        ("Dagger", 0x2021),
        ("Delta", 0x0394),
        ("ETH", 0x00D0),
        ("Eacute", 0x00C9),
        ("Ecirc", 0x00CA),
        ("Egrave", 0x00C8),
        ("Epsilon", 0x0395),
        ("Eta", 0x0397),
        ("Euml", 0x00CB),
        ("Gamma", 0x0393),
        ("Iacute", 0x00CD),
        ("Icirc", 0x00CE),
        ("Igrave", 0x00CC),
        ("Iota", 0x0399),
        ("Iuml", 0x00CF),
        ("Kappa", 0x039A),
        ("Lambda", 0x039B),
        ("Mu", 0x039C),
        ("Ntilde", 0x00D1),
        ("Nu", 0x039D),
        ("OElig", 0x0152),
        ("Oacute", 0x00D3),
        ("Ocirc", 0x00D4),
        ("Ograve", 0x00D2),
        ("Omega", 0x03A9),
        ("Omicron", 0x039F),
        ("Oslash", 0x00D8),
        ("Otilde", 0x00D5),
        ("Ouml", 0x00D6),
        ("Phi", 0x03A6),
        ("Pi", 0x03A0),
        ("Prime", 0x2033),
        ("Psi", 0x03A8),
        ("Rho", 0x03A1),
        ("Scaron", 0x0160),
        ("Sigma", 0x03A3),
        ("THORN", 0x00DE),
        ("Tau", 0x03A4),
        ("Theta", 0x0398),
        ("Uacute", 0x00DA),
        ("Ucirc", 0x00DB),
        ("Ugrave", 0x00D9),
        ("Upsilon", 0x03A5),
        ("Uuml", 0x00DC),
        ("Xi", 0x039E),
        ("Yacute", 0x00DD),
        ("Yuml", 0x0178),
        ("Zeta", 0x0396),
        ("aacute", 0x00E1),
        ("acirc", 0x00E2),
        ("acute", 0x00B4),
        ("aelig", 0x00E6),
        ("agrave", 0x00E0),
        ("alefsym", 0x2135),
        ("alpha", 0x03B1),
        ("amp", 0x0026),
        ("and", 0x2227),
        ("ang", 0x2220),
        ("apos", 0x0027),
        ("aring", 0x00E5),
        ("asymp", 0x2248),
        ("atilde", 0x00E3),
        ("auml", 0x00E4),
        ("bdquo", 0x201E),
        ("beta", 0x03B2),
        ("brvbar", 0x00A6),
        ("bull", 0x2022),
        ("cap", 0x2229),
        ("ccedil", 0x00E7),
        ("cedil", 0x00B8),
        ("cent", 0x00A2),
        ("chi", 0x03C7),
        ("circ", 0x02C6),
        ("clubs", 0x2663),
        ("cong", 0x2245),
        ("copy", 0x00A9),
        ("crarr", 0x21B5),
        ("cup", 0x222A),
        ("curren", 0x00A4),
        ("dArr", 0x21D3),
        ("dagger", 0x2020),
        ("darr", 0x2193),
        ("deg", 0x00B0),
        ("delta", 0x03B4),
        ("diams", 0x2666),
        ("divide", 0x00F7),
        ("eacute", 0x00E9),
        ("ecirc", 0x00EA),
        ("egrave", 0x00E8),
        ("empty", 0x2205),
        ("emsp", 0x2003),
        ("ensp", 0x2002),
        ("epsilon", 0x03B5),
        ("equiv", 0x2261),
        ("eta", 0x03B7),
        ("eth", 0x00F0),
        ("euml", 0x00EB),
        ("euro", 0x20AC),
        ("exist", 0x2203),
        ("fnof", 0x0192),
        ("forall", 0x2200),
        ("frac12", 0x00BD),
        ("frac14", 0x00BC),
        ("frac34", 0x00BE),
        ("frasl", 0x2044),
        ("gamma", 0x03B3),
        ("ge", 0x2265),
        ("gt", 0x003E),
        ("hArr", 0x21D4),
        ("harr", 0x2194),
        ("hearts", 0x2665),
        ("hellip", 0x2026),
        ("iacute", 0x00ED),
        ("icirc", 0x00EE),
        ("iexcl", 0x00A1),
        ("igrave", 0x00EC),
        ("image", 0x2111),
        ("infin", 0x221E),
        ("int", 0x222B),
        ("iota", 0x03B9),
        ("iquest", 0x00BF),
        ("isin", 0x2208),
        ("iuml", 0x00EF),
        ("kappa", 0x03BA),
        ("lArr", 0x21D0),
        ("lambda", 0x03BB),
        ("lang", 0x2329),
        ("laquo", 0x00AB),
        ("larr", 0x2190),
        ("lceil", 0x2308),
        ("ldquo", 0x201C),
        ("le", 0x2264),
        ("lfloor", 0x230A),
        ("lowast", 0x2217),
        ("loz", 0x25CA),
        ("lrm", 0x200E),
        ("lsaquo", 0x2039),
        ("lsquo", 0x2018),
        ("lt", 0x003C),
        ("macr", 0x00AF),
        ("mdash", 0x2014),
        ("micro", 0x00B5),
        ("middot", 0x00B7),
        ("minus", 0x2212),
        ("mu", 0x03BC),
        ("nabla", 0x2207),
        ("nbsp", 0x00A0),
        ("ndash", 0x2013),
        ("ne", 0x2260),
        ("ni", 0x220B),
        ("not", 0x00AC),
        ("notin", 0x2209),
        ("nsub", 0x2284),
        ("ntilde", 0x00F1),
        ("nu", 0x03BD),
        ("oacute", 0x00F3),
        ("ocirc", 0x00F4),
        ("oelig", 0x0153),
        ("ograve", 0x00F2),
        ("oline", 0x203E),
        ("omega", 0x03C9),
        ("omicron", 0x03BF),
        ("oplus", 0x2295),
        ("or", 0x2228),
        ("ordf", 0x00AA),
        ("ordm", 0x00BA),
        ("oslash", 0x00F8),
        ("otilde", 0x00F5),
        ("otimes", 0x2297),
        ("ouml", 0x00F6),
        ("para", 0x00B6),
        ("part", 0x2202),
        ("permil", 0x2030),
        ("perp", 0x22A5),
        ("phi", 0x03C6),
        ("pi", 0x03C0),
        ("piv", 0x03D6),
        ("plusmn", 0x00B1),
        ("pound", 0x00A3),
        ("prime", 0x2032),
        ("prod", 0x220F),
        ("prop", 0x221D),
        ("psi", 0x03C8),
        ("quot", 0x0022),
        ("rArr", 0x21D2),
        ("radic", 0x221A),
        ("rang", 0x232A),
        ("raquo", 0x00BB),
        ("rarr", 0x2192),
        ("rceil", 0x2309),
        ("rdquo", 0x201D),
        ("real", 0x211C),
        ("reg", 0x00AE),
        ("rfloor", 0x230B),
        ("rho", 0x03C1),
        ("rlm", 0x200F),
        ("rsaquo", 0x203A),
        ("rsquo", 0x2019),
        ("sbquo", 0x201A),
        ("scaron", 0x0161),
        ("sdot", 0x22C5),
        ("sect", 0x00A7),
        ("shy", 0x00AD),
        ("sigma", 0x03C3),
        ("sigmaf", 0x03C2),
        ("sim", 0x223C),
        ("spades", 0x2660),
        ("sub", 0x2282),
        ("sube", 0x2286),
        ("sum", 0x2211),
        ("sup", 0x2283),
        ("sup1", 0x00B9),
        ("sup2", 0x00B2),
        ("sup3", 0x00B3),
        ("supe", 0x2287),
        ("szlig", 0x00DF),
        ("tau", 0x03C4),
        ("there4", 0x2234),
        ("theta", 0x03B8),
        ("thetasym", 0x03D1),
        ("thinsp", 0x2009),
        ("thorn", 0x00FE),
        ("tilde", 0x02DC),
        ("times", 0x00D7),
        ("trade", 0x2122),
        ("uArr", 0x21D1),
        ("uacute", 0x00FA),
        ("uarr", 0x2191),
        ("ucirc", 0x00FB),
        ("ugrave", 0x00F9),
        ("uml", 0x00A8),
        ("upsih", 0x03D2),
        ("upsilon", 0x03C5),
        ("uuml", 0x00FC),
        ("weierp", 0x2118),
        ("xi", 0x03BE),
        ("yacute", 0x00FD),
        ("yen", 0x00A5),
        ("yuml", 0x00FF),
        ("zeta", 0x03B6),
        ("zwj", 0x200D),
        ("zwnj", 0x200C),
    ];

    const XHTML_ENTITY_COUNT: usize = XHTML_ENTITIES.len();

    const XHTML_ENTITY_NAMES_LEN: usize = {
        let mut len = 0;
        let mut i = 0;
        while i < XHTML_ENTITY_COUNT {
            len += XHTML_ENTITIES[i].0.len();
            i += 1;
        }
        len
    };

    static XHTML_ENTITY_NAMES: [u8; XHTML_ENTITY_NAMES_LEN] = {
        let mut buf = [0u8; XHTML_ENTITY_NAMES_LEN];
        let mut pos = 0;
        let mut i = 0;
        while i < XHTML_ENTITY_COUNT {
            let bytes = XHTML_ENTITIES[i].0.as_bytes();
            let mut j = 0;
            while j < bytes.len() {
                buf[pos] = bytes[j];
                pos += 1;
                j += 1;
            }
            i += 1;
        }
        buf
    };

    static XHTML_ENTITY_OFFSETS: [u16; XHTML_ENTITY_COUNT + 1] = {
        let mut offsets = [0u16; XHTML_ENTITY_COUNT + 1];
        let mut pos = 0usize;
        let mut i = 0;
        while i < XHTML_ENTITY_COUNT {
            offsets[i] = pos as u16;
            pos += XHTML_ENTITIES[i].0.len();
            i += 1;
        }
        offsets[XHTML_ENTITY_COUNT] = pos as u16;
        offsets
    };

    static XHTML_ENTITY_VALUES: [u16; XHTML_ENTITY_COUNT] = {
        let mut values = [0u16; XHTML_ENTITY_COUNT];
        let mut i = 0;
        while i < XHTML_ENTITY_COUNT {
            values[i] = XHTML_ENTITIES[i].1;
            i += 1;
        }
        values
    };

    const _: () = {
        let mut i = 1;
        while i < XHTML_ENTITY_COUNT {
            let prev = XHTML_ENTITIES[i - 1].0.as_bytes();
            let curr = XHTML_ENTITIES[i].0.as_bytes();
            let mut j = 0;
            let min_len = if prev.len() < curr.len() {
                prev.len()
            } else {
                curr.len()
            };
            let mut ordered = false;
            while j < min_len {
                if prev[j] != curr[j] {
                    assert!(prev[j] < curr[j], "XHTML_ENTITIES must be sorted");
                    ordered = true;
                    break;
                }
                j += 1;
            }
            if !ordered {
                assert!(
                    prev.len() < curr.len(),
                    "XHTML_ENTITIES must be strictly sorted"
                );
            }
            i += 1;
        }
    };

    #[cfg(test)]
    mod tests {
        use super::{decode_jsx_entities_utf8, decode_jsx_entities_wtf8, decode_jsx_entity};
        use swc_next_allocator::wtf8::CodePoint;

        #[test]
        fn jsx_entity_decoding() {
            assert_eq!(decode_jsx_entities_utf8("plain text"), None);
            assert_eq!(decode_jsx_entities_utf8("a & b"), None);
            assert_eq!(
                decode_jsx_entities_utf8(
                    "&unknown; &amp &; &#; &#x; &#X41; &#+32; &#xD800; &#1114112;"
                ),
                None
            );

            assert_eq!(
                decode_jsx_entities_utf8("\n &#32;A&#32;\n").as_deref(),
                Some("\n  A \n")
            );
            assert_eq!(
                decode_jsx_entities_utf8(" &amp; A ").as_deref(),
                Some(" & A ")
            );
            assert_eq!(decode_jsx_entities_utf8("A&#9;B").as_deref(), Some("A\tB"));
            assert_eq!(decode_jsx_entities_utf8("A&#10;B").as_deref(), Some("A\nB"));
            assert_eq!(decode_jsx_entities_utf8("A&#13;B").as_deref(), Some("A\rB"));
            assert_eq!(decode_jsx_entities_utf8("&#32;").as_deref(), Some(" "));
            assert_eq!(
                decode_jsx_entities_utf8("&amp;#x20;").as_deref(),
                Some("&#x20;")
            );
            assert_eq!(
                decode_jsx_entities_utf8("&&&&amp;&lt;&amp").as_deref(),
                Some("&&&&<&amp")
            );
            assert_eq!(
                decode_jsx_entities_utf8("&#x1F600; &#x61; &Alpha;").as_deref(),
                Some("😀 a Α")
            );

            assert_eq!(
                decode_jsx_entity("&#xD800;"),
                Some((CodePoint::from_u32(0xD800).unwrap(), 8))
            );
            assert_eq!(
                decode_jsx_entities_wtf8("&#xD800;").unwrap().as_bytes(),
                &[0xED, 0xA0, 0x80]
            );
        }
    }
}
