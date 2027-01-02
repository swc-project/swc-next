/// Exercise the public preset names, including editions that currently
/// share the same syntax capabilities.
pub fn presets() -> impl Iterator<Item = (String, Option<u16>)> {
    let years = (2015..=2026)
        .rev()
        .map(|year| (format!("es{year}"), Some(year)));
    std::iter::once(("esnext".to_owned(), None)).chain(years)
}
