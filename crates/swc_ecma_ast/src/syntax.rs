use crate::{
    AssignmentOperator, Ast, BinaryOperator, DeclData, LogicalOperator, Stmt, StmtData,
    TsTypeOperatorKind, UnaryOperator, UpdateOperator,
};
use unicode_id_start::{is_id_continue, is_id_start};

impl Stmt {
    /// Whether this statement marks its containing program as a ES module.
    pub fn is_module_indicator(self, ast: &Ast<'_>) -> bool {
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

pub fn is_identifier(text: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(text) else {
        return false;
    };
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|code_point| matches!(code_point, '$' | '_') || is_id_start(code_point))
        && chars.all(|code_point| {
            matches!(code_point, '$' | '_' | '\u{200c}' | '\u{200d}') || is_id_continue(code_point)
        })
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

/// JSX entity decoding ported from [Yuku](https://github.com/yuku-toolchain/yuku/blob/c0d3690cb8e0c67b4e60d006ad30e13c7d1073f9/src/spec/jsx_entities.zig).
#[doc(hidden)]
pub mod jsx_entities {
    use std::{borrow::Cow, iter, ops::Range};

    use phf::{Map, phf_map};
    use swc_next_allocator::wtf8::{CodePoint, Wtf8, Wtf8Buf};

    /// Decode JSX entities, preserving unrecognized references verbatim.
    pub fn decode(raw: &str) -> Cow<'_, Wtf8> {
        let mut entities = references(raw);
        let Some(first_entity) = entities.next() else {
            return Cow::Borrowed(Wtf8::from_str(raw));
        };

        let mut output = Wtf8Buf::with_capacity(raw.len());
        let mut run_start = 0;
        for (span, code_point) in iter::once(first_entity).chain(entities) {
            output.push_str(&raw[run_start..span.start]);
            output.push(code_point);
            run_start = span.end;
        }
        output.push_str(&raw[run_start..]);
        Cow::Owned(output)
    }

    /// Find each recognized entity's source range and decoded code point.
    pub fn references(raw: &str) -> impl Iterator<Item = (Range<usize>, CodePoint)> {
        let mut cursor = 0;
        iter::from_fn(move || {
            while let Some(offset) = raw[cursor..].find('&') {
                let amp = cursor + offset;
                if let Some((code_point, end)) = entity_at(raw, amp) {
                    cursor = end;
                    return Some((amp..end, code_point));
                }
                cursor = amp + 1;
            }
            None
        })
    }

    fn entity_at(raw: &str, amp: usize) -> Option<(CodePoint, usize)> {
        let bytes = raw.as_bytes();
        debug_assert_eq!(bytes[amp], b'&');
        let mut cursor = amp + 1;
        let value = if bytes.get(cursor) == Some(&b'#') {
            cursor += 1;
            let radix = if bytes.get(cursor) == Some(&b'x') {
                cursor += 1;
                16
            } else {
                10
            };
            let digits = cursor;
            let mut value = 0;
            while let Some(digit) = bytes
                .get(cursor)
                .and_then(|&byte| char::from(byte).to_digit(radix))
            {
                // Saturate beyond the last code point so long numeric references cannot overflow.
                value = (value * radix + digit).min(0x110000);
                cursor += 1;
            }
            if cursor == digits || value > 0x10ffff {
                return None;
            }
            value
        } else {
            let name = cursor;
            while bytes.get(cursor).is_some_and(u8::is_ascii_alphanumeric) {
                cursor += 1;
            }
            u32::from(*CODE_POINTS.get(&raw[name..cursor])?)
        };
        if bytes.get(cursor) != Some(&b';') {
            return None;
        }
        Some((CodePoint::from_u32(value)?, cursor + 1))
    }

    /// Return the contents of a quoted JSX attribute.
    pub fn quoted_contents(raw: &str) -> Option<&str> {
        let quote = *raw.as_bytes().first()?;
        if raw.len() < 2 || !matches!(quote, b'\'' | b'"') || raw.as_bytes().last() != Some(&quote)
        {
            return None;
        }
        let contents = &raw[1..raw.len() - 1];
        (!contents.as_bytes().contains(&quote)).then_some(contents)
    }

    // https://www.w3.org/TR/xhtml1/dtds.html#h-A2
    const CODE_POINTS: Map<&'static str, u16> = phf_map! {
        "Aacute" => 0x00C1,
        "aacute" => 0x00E1,
        "Acirc" => 0x00C2,
        "acirc" => 0x00E2,
        "acute" => 0x00B4,
        "AElig" => 0x00C6,
        "aelig" => 0x00E6,
        "Agrave" => 0x00C0,
        "agrave" => 0x00E0,
        "alefsym" => 0x2135,
        "Alpha" => 0x0391,
        "alpha" => 0x03B1,
        "amp" => 0x0026,
        "and" => 0x2227,
        "ang" => 0x2220,
        "apos" => 0x0027,
        "Aring" => 0x00C5,
        "aring" => 0x00E5,
        "asymp" => 0x2248,
        "Atilde" => 0x00C3,
        "atilde" => 0x00E3,
        "Auml" => 0x00C4,
        "auml" => 0x00E4,
        "bdquo" => 0x201E,
        "Beta" => 0x0392,
        "beta" => 0x03B2,
        "brvbar" => 0x00A6,
        "bull" => 0x2022,
        "cap" => 0x2229,
        "Ccedil" => 0x00C7,
        "ccedil" => 0x00E7,
        "cedil" => 0x00B8,
        "cent" => 0x00A2,
        "Chi" => 0x03A7,
        "chi" => 0x03C7,
        "circ" => 0x02C6,
        "clubs" => 0x2663,
        "cong" => 0x2245,
        "copy" => 0x00A9,
        "crarr" => 0x21B5,
        "cup" => 0x222A,
        "curren" => 0x00A4,
        "dagger" => 0x2020,
        "Dagger" => 0x2021,
        "darr" => 0x2193,
        "dArr" => 0x21D3,
        "deg" => 0x00B0,
        "Delta" => 0x0394,
        "delta" => 0x03B4,
        "diams" => 0x2666,
        "divide" => 0x00F7,
        "Eacute" => 0x00C9,
        "eacute" => 0x00E9,
        "Ecirc" => 0x00CA,
        "ecirc" => 0x00EA,
        "Egrave" => 0x00C8,
        "egrave" => 0x00E8,
        "empty" => 0x2205,
        "emsp" => 0x2003,
        "ensp" => 0x2002,
        "Epsilon" => 0x0395,
        "epsilon" => 0x03B5,
        "equiv" => 0x2261,
        "Eta" => 0x0397,
        "eta" => 0x03B7,
        "ETH" => 0x00D0,
        "eth" => 0x00F0,
        "Euml" => 0x00CB,
        "euml" => 0x00EB,
        "euro" => 0x20AC,
        "exist" => 0x2203,
        "fnof" => 0x0192,
        "forall" => 0x2200,
        "frac12" => 0x00BD,
        "frac14" => 0x00BC,
        "frac34" => 0x00BE,
        "frasl" => 0x2044,
        "Gamma" => 0x0393,
        "gamma" => 0x03B3,
        "ge" => 0x2265,
        "gt" => 0x003E,
        "harr" => 0x2194,
        "hArr" => 0x21D4,
        "hearts" => 0x2665,
        "hellip" => 0x2026,
        "Iacute" => 0x00CD,
        "iacute" => 0x00ED,
        "Icirc" => 0x00CE,
        "icirc" => 0x00EE,
        "iexcl" => 0x00A1,
        "Igrave" => 0x00CC,
        "igrave" => 0x00EC,
        "image" => 0x2111,
        "infin" => 0x221E,
        "int" => 0x222B,
        "Iota" => 0x0399,
        "iota" => 0x03B9,
        "iquest" => 0x00BF,
        "isin" => 0x2208,
        "Iuml" => 0x00CF,
        "iuml" => 0x00EF,
        "Kappa" => 0x039A,
        "kappa" => 0x03BA,
        "Lambda" => 0x039B,
        "lambda" => 0x03BB,
        "lang" => 0x2329,
        "laquo" => 0x00AB,
        "larr" => 0x2190,
        "lArr" => 0x21D0,
        "lceil" => 0x2308,
        "ldquo" => 0x201C,
        "le" => 0x2264,
        "lfloor" => 0x230A,
        "lowast" => 0x2217,
        "loz" => 0x25CA,
        "lrm" => 0x200E,
        "lsaquo" => 0x2039,
        "lsquo" => 0x2018,
        "lt" => 0x003C,
        "macr" => 0x00AF,
        "mdash" => 0x2014,
        "micro" => 0x00B5,
        "middot" => 0x00B7,
        "minus" => 0x2212,
        "Mu" => 0x039C,
        "mu" => 0x03BC,
        "nabla" => 0x2207,
        "nbsp" => 0x00A0,
        "ndash" => 0x2013,
        "ne" => 0x2260,
        "ni" => 0x220B,
        "not" => 0x00AC,
        "notin" => 0x2209,
        "nsub" => 0x2284,
        "Ntilde" => 0x00D1,
        "ntilde" => 0x00F1,
        "Nu" => 0x039D,
        "nu" => 0x03BD,
        "Oacute" => 0x00D3,
        "oacute" => 0x00F3,
        "Ocirc" => 0x00D4,
        "ocirc" => 0x00F4,
        "OElig" => 0x0152,
        "oelig" => 0x0153,
        "Ograve" => 0x00D2,
        "ograve" => 0x00F2,
        "oline" => 0x203E,
        "Omega" => 0x03A9,
        "omega" => 0x03C9,
        "Omicron" => 0x039F,
        "omicron" => 0x03BF,
        "oplus" => 0x2295,
        "or" => 0x2228,
        "ordf" => 0x00AA,
        "ordm" => 0x00BA,
        "Oslash" => 0x00D8,
        "oslash" => 0x00F8,
        "Otilde" => 0x00D5,
        "otilde" => 0x00F5,
        "otimes" => 0x2297,
        "Ouml" => 0x00D6,
        "ouml" => 0x00F6,
        "para" => 0x00B6,
        "part" => 0x2202,
        "permil" => 0x2030,
        "perp" => 0x22A5,
        "Phi" => 0x03A6,
        "phi" => 0x03C6,
        "Pi" => 0x03A0,
        "pi" => 0x03C0,
        "piv" => 0x03D6,
        "plusmn" => 0x00B1,
        "pound" => 0x00A3,
        "prime" => 0x2032,
        "Prime" => 0x2033,
        "prod" => 0x220F,
        "prop" => 0x221D,
        "Psi" => 0x03A8,
        "psi" => 0x03C8,
        "quot" => 0x0022,
        "radic" => 0x221A,
        "rang" => 0x232A,
        "raquo" => 0x00BB,
        "rarr" => 0x2192,
        "rArr" => 0x21D2,
        "rceil" => 0x2309,
        "rdquo" => 0x201D,
        "real" => 0x211C,
        "reg" => 0x00AE,
        "rfloor" => 0x230B,
        "Rho" => 0x03A1,
        "rho" => 0x03C1,
        "rlm" => 0x200F,
        "rsaquo" => 0x203A,
        "rsquo" => 0x2019,
        "sbquo" => 0x201A,
        "Scaron" => 0x0160,
        "scaron" => 0x0161,
        "sdot" => 0x22C5,
        "sect" => 0x00A7,
        "shy" => 0x00AD,
        "Sigma" => 0x03A3,
        "sigma" => 0x03C3,
        "sigmaf" => 0x03C2,
        "sim" => 0x223C,
        "spades" => 0x2660,
        "sub" => 0x2282,
        "sube" => 0x2286,
        "sum" => 0x2211,
        "sup" => 0x2283,
        "sup1" => 0x00B9,
        "sup2" => 0x00B2,
        "sup3" => 0x00B3,
        "supe" => 0x2287,
        "szlig" => 0x00DF,
        "Tau" => 0x03A4,
        "tau" => 0x03C4,
        "there4" => 0x2234,
        "Theta" => 0x0398,
        "theta" => 0x03B8,
        "thetasym" => 0x03D1,
        "thinsp" => 0x2009,
        "THORN" => 0x00DE,
        "thorn" => 0x00FE,
        "tilde" => 0x02DC,
        "times" => 0x00D7,
        "trade" => 0x2122,
        "Uacute" => 0x00DA,
        "uacute" => 0x00FA,
        "uarr" => 0x2191,
        "uArr" => 0x21D1,
        "Ucirc" => 0x00DB,
        "ucirc" => 0x00FB,
        "Ugrave" => 0x00D9,
        "ugrave" => 0x00F9,
        "uml" => 0x00A8,
        "upsih" => 0x03D2,
        "Upsilon" => 0x03A5,
        "upsilon" => 0x03C5,
        "Uuml" => 0x00DC,
        "uuml" => 0x00FC,
        "weierp" => 0x2118,
        "Xi" => 0x039E,
        "xi" => 0x03BE,
        "Yacute" => 0x00DD,
        "yacute" => 0x00FD,
        "yen" => 0x00A5,
        "yuml" => 0x00FF,
        "Yuml" => 0x0178,
        "Zeta" => 0x0396,
        "zeta" => 0x03B6,
        "zwj" => 0x200D,
        "zwnj" => 0x200C,
    };

    #[cfg(test)]
    mod tests {
        use super::decode;

        #[test]
        fn entities() {
            let value = decode("Fish &amp; Chips &copy; &#x41;&#66;");
            assert_eq!(value.as_str(), Some("Fish & Chips © AB"));

            let value = decode("&amp;lt; &&amp;");
            assert_eq!(value.as_str(), Some("&lt; &&"));

            let value = decode("&nope; &amp &#; &#x; &#X41; &#x110000;");
            assert_eq!(
                value.as_str(),
                Some("&nope; &amp &#; &#x; &#X41; &#x110000;")
            );

            let value = decode("&#xD800;");
            assert_eq!(value.to_ill_formed_utf16().next(), Some(0xd800));

            let value = decode("&#xD83D;&#xDE00;");
            assert_eq!(value.as_str(), Some("😀"));
        }
    }
}
