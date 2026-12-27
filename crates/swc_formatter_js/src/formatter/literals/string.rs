//! Source-based string normalization preserves escape spelling and directives.

use swc_next_allocator::{Allocator, vec::ArenaVec};

use crate::QuoteStyle;

#[derive(Clone, Copy)]
pub(in crate::formatter) enum StringContext {
    Expression,
    Attribute,
    Directive,
}

/// The spelling between the quotes, including escape sequences.
pub(super) fn raw_content(raw: &str) -> &str {
    &raw[1..raw.len() - 1]
}

/// Choose the delimiters once. Layout can measure the same spelling without
/// allocating text that will never enter the document.
pub(super) struct StringSpelling<'a> {
    raw: &'a str,
    current: u8,
    quote: u8,
    rewrite: Option<StringContext>,
}

pub(super) fn spelling(
    raw: &str,
    preferred: QuoteStyle,
    context: StringContext,
) -> StringSpelling<'_> {
    let current = match raw.as_bytes() {
        [b'"', .., b'"'] => b'"',
        [b'\'', .., b'\''] => b'\'',
        _ => panic!("string literal raw must contain matching quote delimiters"),
    };
    let content = raw_content(raw);
    let (preferred, alternate) = match preferred {
        QuoteStyle::Double => (b'"', b'\''),
        QuoteStyle::Single => (b'\'', b'"'),
    };
    let first_quote = memchr::memchr2(preferred, alternate, content.as_bytes());
    let quote = match (context, first_quote) {
        (_, None) | (StringContext::Attribute, _) => preferred,
        (StringContext::Directive, Some(_)) => current,
        (StringContext::Expression, Some(start)) => {
            let quoted = &content.as_bytes()[start..];
            if memchr::memchr_iter(preferred, quoted).count()
                > memchr::memchr_iter(alternate, quoted).count()
            {
                alternate
            } else {
                preferred
            }
        }
    };
    StringSpelling {
        raw,
        current,
        quote,
        rewrite: (current != quote && first_quote.is_some()).then_some(context),
    }
}

impl<'a> StringSpelling<'a> {
    pub(super) fn into_text(self, allocator: &'a Allocator) -> &'a str {
        if self.current == self.quote {
            return self.raw;
        }
        let mut capacity = self.raw.len();
        if let Some(StringContext::Attribute) = self.rewrite {
            // Only a host can force a delimiter that needs more escapes.
            // Growing the arena vector would retain its original buffer.
            capacity += memchr::memchr_iter(self.quote, self.raw.as_bytes()).count();
        }
        let mut output = ArenaVec::with_capacity_in(capacity, allocator);
        output.push(self.quote);
        self.write_content(|text| output.extend_from_slice_copy(text.as_bytes()));
        output.push(self.quote);
        std::str::from_utf8(output.into_bump_slice()).expect("quoting replaces only ASCII bytes")
    }

    pub(super) fn utf16_len_at_most(&self, max_utf16: usize) -> bool {
        if self.rewrite.is_none() && self.raw.len() <= max_utf16 {
            return true;
        }
        let mut length = 2; // Delimiters.
        self.write_content(|text| length += text.encode_utf16().count());
        length <= max_utf16
    }

    fn write_content(&self, mut write: impl FnMut(&str)) {
        let content = raw_content(self.raw);
        if self.rewrite.is_none() {
            write(content);
            return;
        }
        let mut copy_start = 0;
        let mut bytes = content.bytes().enumerate();
        while let Some((index, byte)) = bytes.next() {
            match byte {
                b'\\' => {
                    if let Some((escaped_index, escaped)) = bytes.next()
                        && escaped == self.current
                    {
                        write(&content[copy_start..index]);
                        copy_start = escaped_index;
                    }
                }
                _ if byte == self.quote => {
                    write(&content[copy_start..index]);
                    write("\\");
                    copy_start = index;
                }
                _ => {}
            }
        }
        write(&content[copy_start..]);
    }
}
