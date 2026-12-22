//! Literal token emission and normalization.

mod string;

use std::borrow::Cow;

use swc_next_ecma_ast::{BigIntLiteral, NumericLiteral, RegExpLiteral, StringLiteral};
use swc_next_formatter_core::format_number;

pub(super) use string::StringContext;

use super::Formatter;
use crate::document::Writer;

fn lowercase(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Owned(text.to_ascii_lowercase())
    } else {
        Cow::Borrowed(text)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    pub(super) fn format_string_literal(
        &self,
        literal: StringLiteral,
        context: StringContext,
        writer: &mut Writer<'ast>,
    ) {
        writer.literal_text(self.string_literal_text(literal, context));
    }

    pub(in crate::formatter) fn string_literal_text(
        &self,
        literal: StringLiteral,
        context: StringContext,
    ) -> Cow<'ast, str> {
        let raw = self.ast.get_utf8(literal.raw(self.ast));
        let context = if matches!(
            self.fragment_boundary,
            super::fragments::Boundary::Attribute { .. }
        ) && matches!(context, StringContext::Expression)
        {
            StringContext::Attribute
        } else {
            context
        };
        string::format_string(raw, self.options.quote_style, context)
    }

    pub(super) fn string_literal_raw_content(&self, literal: StringLiteral) -> &'ast str {
        string::raw_content(self.ast.get_utf8(literal.raw(self.ast)))
    }

    pub(super) fn format_numeric_literal(
        &self,
        literal: NumericLiteral,
        writer: &mut Writer<'ast>,
    ) {
        writer.text(self.numeric_literal_text(literal));
    }

    pub(in crate::formatter) fn numeric_literal_text(
        &self,
        literal: NumericLiteral,
    ) -> Cow<'ast, str> {
        let Some(raw) = literal.raw(self.ast) else {
            let mut buffer = zmij_ecma::Buffer::new();
            return Cow::Borrowed(
                self.allocator
                    .alloc_str(buffer.format(literal.value(self.ast))),
            );
        };
        let raw = self.ast.get_utf8(raw);
        match raw.as_bytes() {
            [b'0', b'x' | b'X' | b'o' | b'O' | b'b' | b'B', ..] => lowercase(raw),
            _ => format_number(raw),
        }
    }

    pub(super) fn format_bigint_literal(&self, literal: BigIntLiteral, writer: &mut Writer<'ast>) {
        writer.text(lowercase(self.ast.get_utf8(literal.raw(self.ast))));
        writer.text("n");
    }

    pub(super) fn format_regexp_literal(&self, literal: RegExpLiteral, writer: &mut Writer<'ast>) {
        writer.text("/");
        writer.text(self.ast.get_utf8(literal.pattern(self.ast)));
        writer.text("/");

        let flags = self.ast.get_utf8(literal.flags(self.ast));
        if flags.as_bytes().windows(2).all(|pair| pair[0] <= pair[1]) {
            writer.text(flags);
        } else {
            let mut sorted: Vec<_> = flags.chars().collect();
            sorted.sort_unstable();
            let sorted: String = sorted.into_iter().collect();
            writer.text(sorted);
        }
    }
}
