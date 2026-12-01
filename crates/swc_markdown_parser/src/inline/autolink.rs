use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

use super::LiteralAutolinks;
use crate::Dialect;

pub(super) fn angle(text: &str, dialect: Dialect, work: &mut usize) -> Option<usize> {
    debug_assert!(text.starts_with('<'));
    let bytes = &text.as_bytes()[1..text.len().min(work.saturating_add(1))];
    let closing = bytes
        .iter()
        .position(|byte| matches!(byte, b'<' | b'>' | b' ' | b'\t' | b'\r' | b'\n'));
    *work = work.saturating_sub(closing.map_or(bytes.len(), |index| index + 1));
    let closing = closing.filter(|&index| bytes[index] == b'>')?;
    let value = &text[1..1 + closing];
    let scheme = value.split_once(':').is_some_and(|(key, _)| {
        (2..=32).contains(&key.len())
            && key.as_bytes()[0].is_ascii_alphabetic()
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    let extended = dialect == Dialect::Extended;
    let email = value.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && if extended {
                local
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~.".contains(&b))
                    && domain.split('.').all(|label| {
                        (1..=63).contains(&label.len())
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
            } else {
                domain.contains('.')
            }
    });
    let auto = (scheme || email) && !value.chars().any(|c| c.is_whitespace() || c == '<');
    auto.then_some(closing + 2)
}

fn email_character(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-')
}

fn autolink_host_start(ch: char) -> bool {
    if ch.is_ascii() {
        ch.is_ascii_alphanumeric()
    } else {
        !ch.is_whitespace() && ch.general_category_group() != GeneralCategoryGroup::Punctuation
    }
}

/// A budget boundary is not a token boundary: never accept a partial link.
fn scan_link_part(text: &str, work: &mut usize, stop: impl Fn(char) -> bool) -> Option<usize> {
    let limit = text.floor_char_boundary((*work).min(text.len()));
    if let Some((end, ch)) = text[..limit].char_indices().find(|&(_, ch)| stop(ch)) {
        *work -= end + ch.len_utf8();
        return Some(end);
    }
    if limit < text.len() {
        *work = 0;
        return None;
    }
    *work -= limit;
    Some(limit)
}

/// GFM literal links consume a single word; punctuation outside a balanced URL stays ordinary text.
pub(super) fn literal(
    text: &str,
    previous: Option<u8>,
    dialect: Dialect,
    autolinks: LiteralAutolinks,
    work: &mut usize,
) -> Option<usize> {
    // An ASCII letter would extend the scheme, www prefix, or email name.
    if previous.is_some_and(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    if autolinks.urls
        && let Some(size) = bare_url(text, previous, dialect, work)
    {
        return Some(size);
    }
    if autolinks.emails && !previous.is_some_and(email_character) {
        return bare_email(text, work);
    }
    None
}

fn bare_url(text: &str, previous: Option<u8>, dialect: Dialect, work: &mut usize) -> Option<usize> {
    let lower_prefix = |prefix: &str| {
        text.get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    };
    let scheme = if lower_prefix("https://") {
        8
    } else if lower_prefix("http://") {
        7
    } else if dialect == Dialect::Extended && lower_prefix("ftp://") {
        6
    } else if lower_prefix("www.") {
        if previous.is_some_and(|byte| {
            !byte.is_ascii_whitespace() && !matches!(byte, b'*' | b'_' | b'~' | b'(')
        }) {
            return None;
        }
        0
    } else {
        return None;
    };
    let after_scheme = &text[scheme..];
    if !after_scheme.starts_with(autolink_host_start) {
        return None;
    }
    let terminates = |ch: char| {
        ch.is_whitespace() || ch == '<' || dialect != Dialect::Extended && matches!(ch, '>' | '"')
    };
    *work = work.saturating_sub(scheme);
    let host_end = scheme
        + scan_link_part(after_scheme, work, |ch| {
            matches!(ch, '/' | ':' | '?' | '#') || terminates(ch)
        })?;
    let authority = &text[scheme..host_end];
    if authority.contains('_') {
        // cmark-gfm checks underscores in the initial ASCII hostname labels.
        let host = authority
            .split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_')))
            .next()?;
        // cmark-gfm leaves the final byte of the inline input for punctuation
        // trimming. Earlier underscores in the last two domain labels count.
        let host = if scheme + host.len() == text.len() {
            host.strip_suffix('_').unwrap_or(host)
        } else {
            host
        };
        if host.rsplit('.').take(2).any(|label| label.contains('_')) {
            return None;
        }
    }
    let rest = &text[host_end..];
    let end = if let Some(path) = rest.strip_prefix(['/', ':', '?', '#']) {
        host_end + 1 + scan_link_part(path, work, terminates)?
    } else {
        host_end
    };
    let url = &text[..end];
    let mut extra_closes = memchr::memchr_iter(b')', url.as_bytes())
        .count()
        .saturating_sub(memchr::memchr_iter(b'(', url.as_bytes()).count());
    // GFM excludes a trailing entity-shaped suffix from a literal URL, even
    // when the name itself is unknown.
    let mut adjusted = url;
    while let Some(last) = adjusted.as_bytes().last() {
        if dialect == Dialect::Extended
            && *last == b';'
            && let Some(before) = adjusted[..adjusted.len() - 1]
                .trim_end_matches(|c: char| c.is_ascii_alphanumeric())
                .strip_suffix('&')
            && before.len() + 2 < adjusted.len()
        {
            adjusted = before;
        } else if *last == b')' && extra_closes > 0 {
            extra_closes -= 1;
            adjusted = &adjusted[..adjusted.len() - 1];
        } else if matches!(
            last,
            b'.' | b',' | b'!' | b'?' | b':' | b';' | b'*' | b'_' | b'~' | b'\'' | b'"'
        ) {
            adjusted = &adjusted[..adjusted.len() - 1];
        } else {
            break;
        }
    }
    Some(adjusted.len())
}

fn bare_email(text: &str, work: &mut usize) -> Option<usize> {
    let at = scan_link_part(text, work, |ch| {
        !ch.is_ascii() || !email_character(ch as u8)
    })?;
    if text.as_bytes().get(at) != Some(&b'@') {
        return None;
    }
    let domain = &text[at + 1..];
    let count = scan_link_part(domain, work, |ch| {
        !ch.is_ascii_alphanumeric() && !matches!(ch, '-' | '.')
    })?;
    let domain = domain[..count].trim_end_matches('.');
    (domain
        .as_bytes()
        .last()
        .is_some_and(u8::is_ascii_alphabetic)
        && domain.contains('.')
        && domain.split('.').all(|segment| {
            !segment.is_empty() && !segment.starts_with('-') && !segment.ends_with('-')
        }))
    .then_some(at + 1 + domain.len())
}
