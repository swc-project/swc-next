#[path = "../projection.rs"]
mod projection;

pub(crate) fn run(bytes: &[u8]) -> Vec<u8> {
    projection::run(bytes, |_, _| {})
}
