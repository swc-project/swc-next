#[inline]
pub(crate) fn can_start_id(c: char) -> bool {
    unicode_id_start::is_id_start_unicode(c)
}

#[inline]
pub(crate) fn can_continue_id(c: char) -> bool {
    c == '\u{200C}' || c == '\u{200D}' || unicode_id_start::is_id_continue_unicode(c)
}
