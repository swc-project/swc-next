use swc_next_simd::memchr::AsciiByteSet;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

use super::LiteralAutolinks;

pub(super) fn angle(text: &str, work: &mut usize) -> Option<usize> {
    debug_assert!(text.starts_with('<'));
    let bytes = &text.as_bytes()[1..text.len().min(work.saturating_add(1))];
    let closing = bytes
        .iter()
        .position(|&byte| matches!(byte, 0..=b' ' | b'<' | b'>' | 0x7f));
    *work = work.saturating_sub(closing.map_or(bytes.len(), |index| index + 1));
    let closing = closing.filter(|&index| bytes[index] == b'>')?;
    let value = &text[1..1 + closing];
    (is_angle_uri(value) || is_angle_email(value)).then_some(closing + 2)
}

fn is_angle_uri(value: &str) -> bool {
    value.split_once(':').is_some_and(|(scheme, _)| {
        (2..=32).contains(&scheme.len())
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    })
}

fn is_angle_email(value: &str) -> bool {
    value.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && local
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
    })
}

pub(super) const EMAIL_LOCAL_BYTES: AsciiByteSet = AsciiByteSet::new(b"._+-")
    .with_range(b'a', b'z')
    .with_range(b'A', b'Z')
    .with_range(b'0', b'9');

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
pub(super) fn literal<'a>(
    text: &str,
    previous: Option<u8>,
    autolinks: LiteralAutolinks,
    preceding_link: impl FnOnce() -> Option<&'a str>,
    work: &mut usize,
) -> Option<usize> {
    // An ASCII letter would extend the scheme, www prefix, or email name.
    if previous.is_some_and(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    if autolinks.urls
        && let Some(size) = bare_url(text, previous, work)
    {
        return Some(size);
    }
    if autolinks.emails
        && !previous.is_some_and(|byte| EMAIL_LOCAL_BYTES.contains(byte))
        && (previous != Some(b'/') || preceding_link().is_some_and(is_bare_email))
    {
        return bare_email(text, work);
    }
    None
}

#[cold]
fn is_bare_email(text: &str) -> bool {
    // A slash can separate immediately adjacent email links. In other
    // contexts it keeps a possible email inside the surrounding path.
    let mut work = text.len();
    bare_email(text, &mut work) == Some(text.len())
}

const HTTPS: &[u8] = b"https://";
const HTTP: &[u8] = b"http://";
const WWW: &[u8] = b"www.";
pub(super) const MAX_PREFIX: usize = HTTPS.len();

/// Whether a word contains a literal URL prefix or begins with a literal
/// email address. A following delimiter can still affect host validation.
pub fn has_literal_autolink_prefix(word: &str) -> bool {
    let bytes = word.as_bytes();
    let mut work = bytes.len();
    memchr::memchr2_iter(b'.', b':', bytes).any(|pos| url_start(bytes, pos).is_some())
        || bytes.contains(&b'@') && bare_email(word, &mut work).is_some()
}

/// Locate a possible literal URL from the punctuation in its prefix.
/// The regular link parser checks the boundary and host.
#[inline]
pub(super) fn url_start(bytes: &[u8], pos: usize) -> Option<usize> {
    let prefix_start = |end: usize, prefix: &[u8]| {
        let start = end.checked_sub(prefix.len())?;
        bytes[start..end]
            .eq_ignore_ascii_case(prefix)
            .then_some(start)
    };
    if bytes[pos] == b'.' {
        return prefix_start(pos + 1, WWW);
    }
    if !bytes[pos + 1..].starts_with(b"//") {
        return None;
    }
    [HTTPS, HTTP]
        .into_iter()
        .find_map(|prefix| prefix_start(pos + 3, prefix))
}

fn bare_url(text: &str, previous: Option<u8>, work: &mut usize) -> Option<usize> {
    let lower_prefix = |prefix: &[u8]| {
        text.as_bytes()
            .get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
    };
    let scheme = match text.as_bytes()[0].to_ascii_lowercase() {
        b'h' if lower_prefix(HTTPS) => HTTPS.len(),
        b'h' if lower_prefix(HTTP) => HTTP.len(),
        b'w' if lower_prefix(WWW) => {
            if previous.is_some_and(|byte| {
                !byte.is_ascii_whitespace() && !matches!(byte, b'*' | b'_' | b'~' | b'(')
            }) {
                return None;
            }
            0
        }
        _ => return None,
    };
    let after_scheme = &text[scheme..];
    if !after_scheme.starts_with(autolink_host_start) {
        return None;
    }
    let terminates = |ch: char| ch.is_whitespace() || matches!(ch, '<' | '>' | '"');
    *work = work.saturating_sub(scheme);
    let host_end = scheme
        + scan_link_part(after_scheme, work, |ch| {
            matches!(ch, '/' | ':' | '?' | '#') || terminates(ch)
        })?;
    // cmark-gfm checks initial ASCII hostname labels before the last byte
    // of the inline range, where punctuation such as a final period can occur.
    let domain_end = host_end.min(text.len() - 1);
    let authority = &text.as_bytes()[scheme..domain_end];
    if authority.contains(&b'_') {
        let host = authority
            .split(|&b| !(b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')))
            .next()?;
        if host
            .rsplit(|&b| b == b'.')
            .take(2)
            .any(|label| label.contains(&b'_'))
        {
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
    let mut extra_closes = None;
    // GFM excludes a trailing entity-shaped suffix from a literal URL, even
    // when the name itself is unknown.
    let mut adjusted = url;
    while let Some(last) = adjusted.as_bytes().last() {
        if *last == b';'
            && let Some(before) = adjusted[..adjusted.len() - 1]
                .trim_end_matches(|c: char| c.is_ascii_alphanumeric())
                .strip_suffix('&')
            && before.len() + 2 < adjusted.len()
        {
            adjusted = before;
        } else if *last == b')' {
            // Only a trailing ')' needs the parenthesis balance, once per URL.
            let remaining = extra_closes.get_or_insert_with(|| {
                memchr::memchr_iter(b')', url.as_bytes())
                    .count()
                    .saturating_sub(memchr::memchr_iter(b'(', url.as_bytes()).count())
            });
            if *remaining == 0 {
                break;
            }
            *remaining -= 1;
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
    (scheme != 0 || adjusted.len() > WWW.len()).then_some(adjusted.len())
}

fn bare_email(text: &str, work: &mut usize) -> Option<usize> {
    let at = scan_link_part(text, work, |ch| {
        !ch.is_ascii() || !EMAIL_LOCAL_BYTES.contains(ch as u8)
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
